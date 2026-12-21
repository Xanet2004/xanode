use crate::store::{Store, StoreError};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use image::{DynamicImage, ImageFormat, ImageReader, Limits};
use rusqlite::{Connection, OptionalExtension, Transaction, params};
use serde::{Deserialize, Serialize};
use std::{
    io::Cursor,
    time::{SystemTime, UNIX_EPOCH},
};

pub const MAX_BYTES: usize = 6 * 1024 * 1024;
pub const MAX_TOTAL_BYTES: usize = 12 * 1024 * 1024;
pub const MAX_IMAGES: usize = 4;
const MAX_DIMENSION: u32 = 4096;
const MAX_PIXELS: u64 = 16_000_000;

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(default, deny_unknown_fields)]
pub struct VisionConfig {
    pub delegate_profile: Option<String>,
    pub max_dimension: u32,
    pub tokens_per_image: usize,
}
impl Default for VisionConfig {
    fn default() -> Self {
        Self {
            delegate_profile: None,
            max_dimension: 1024,
            tokens_per_image: 1024,
        }
    }
}
impl VisionConfig {
    pub fn validate(&self) -> bool {
        (128..=2048).contains(&self.max_dimension)
            && (256..=8192).contains(&self.tokens_per_image)
            && self.delegate_profile.as_ref().is_none_or(|id| {
                !id.is_empty()
                    && id.len() <= 80
                    && id
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
            })
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Attachment {
    pub id: String,
    pub mime: String,
    pub width: u32,
    pub height: u32,
    pub bytes: usize,
}

pub fn decode(bytes: &[u8]) -> Result<(DynamicImage, &'static str), StoreError> {
    if bytes.is_empty() || bytes.len() > MAX_BYTES {
        return Err(StoreError::Invalid);
    }
    let format = image::guess_format(bytes).map_err(|_| StoreError::Invalid)?;
    let mime = match format {
        ImageFormat::Png => "image/png",
        ImageFormat::Jpeg => "image/jpeg",
        ImageFormat::WebP => "image/webp",
        _ => return Err(StoreError::Invalid),
    };
    let mut reader = ImageReader::with_format(Cursor::new(bytes), format);
    let mut limits = Limits::default();
    limits.max_image_width = Some(MAX_DIMENSION);
    limits.max_image_height = Some(MAX_DIMENSION);
    limits.max_alloc = Some(96 * 1024 * 1024);
    reader.limits(limits);
    let mut decoder = reader.into_decoder().map_err(|_| StoreError::Invalid)?;
    use image::ImageDecoder as _;
    let (width, height) = decoder.dimensions();
    if width == 0 || height == 0 || u64::from(width) * u64::from(height) > MAX_PIXELS {
        return Err(StoreError::Invalid);
    }
    // Apply camera orientation before re-encoding; the original is retained separately.
    let orientation = decoder.orientation().map_err(|_| StoreError::Invalid)?;
    let mut image = DynamicImage::from_decoder(decoder).map_err(|_| StoreError::Invalid)?;
    image.apply_orientation(orientation);
    Ok((image, mime))
}

pub fn encode_preview(bytes: &[u8], max_dimension: u32) -> Result<String, StoreError> {
    let (image, _) = decode(bytes)?;
    let scaled = if image.width().max(image.height()) > max_dimension {
        image.thumbnail(max_dimension, max_dimension)
    } else {
        image
    };
    let mut buffer = Cursor::new(Vec::new());
    scaled
        .write_to(&mut buffer, ImageFormat::Png)
        .map_err(|_| StoreError::Invalid)?;
    Ok(STANDARD.encode(buffer.into_inner()))
}

impl Attachment {
    pub fn token_reserve(&self, dimension: u32, grid: Option<u32>, minimum: usize) -> usize {
        let Some(grid) = grid.filter(|g| *g > 0) else {
            return minimum;
        };
        let longest = self.width.max(self.height).max(1);
        let scale = longest.min(dimension);
        let width = (u64::from(self.width) * u64::from(scale)).div_ceil(u64::from(longest));
        let height = (u64::from(self.height) * u64::from(scale)).div_ceil(u64::from(longest));
        let estimated = width.div_ceil(u64::from(grid)) * height.div_ceil(u64::from(grid)) + 64;
        minimum.max(estimated as usize)
    }
}

fn metadata(row: &rusqlite::Row<'_>) -> rusqlite::Result<Attachment> {
    Ok(Attachment {
        id: row.get(0)?,
        mime: row.get(1)?,
        width: row.get(2)?,
        height: row.get(3)?,
        bytes: row.get::<_, u32>(4)? as usize,
    })
}
pub(crate) fn message_attachments(
    db: &Connection,
    message: &str,
) -> Result<Vec<Attachment>, StoreError> {
    let mut query=db.prepare("SELECT id,mime,width,height,length(original) FROM attachments WHERE message_id=?1 ORDER BY position")?;
    Ok(query
        .query_map([message], metadata)?
        .collect::<rusqlite::Result<_>>()?)
}
pub(crate) fn bind_attachments(
    tx: &Transaction<'_>,
    conversation: &str,
    message: &str,
    ids: &[String],
) -> Result<(), StoreError> {
    if ids.len() > MAX_IMAGES {
        return Err(StoreError::Invalid);
    }
    for (position, id) in ids.iter().enumerate() {
        if tx.execute("UPDATE attachments SET message_id=?1,position=?4 WHERE id=?2 AND conversation_id=?3 AND message_id IS NULL",params![message,id,conversation,position as u32])? != 1 {return Err(StoreError::NotFound);}
    }
    Ok(())
}

impl Store {
    pub fn reuse_attachment(&self, conversation: &str, id: &str) -> Result<Attachment, StoreError> {
        let (mime, bytes): (String, Vec<u8>) = {
            let db = self.db()?;
            if !crate::store::visible(&db, conversation, self.workspace_id())? {
                return Err(StoreError::NotFound);
            }
            db.query_row("SELECT mime,original FROM attachments WHERE conversation_id=?1 AND id=?2 AND message_id IS NOT NULL",params![conversation,id],|row|Ok((row.get(0)?,row.get(1)?))).optional()?.ok_or(StoreError::NotFound)?
        };
        self.add_attachment(conversation, &mime, bytes)
    }
    pub fn draft_attachments(&self, conversation: &str) -> Result<Vec<Attachment>, StoreError> {
        let db = self.db()?;
        if !crate::store::visible(&db, conversation, self.workspace_id())? {
            return Err(StoreError::NotFound);
        }
        let mut query=db.prepare("SELECT id,mime,width,height,length(original) FROM attachments WHERE conversation_id=?1 AND message_id IS NULL ORDER BY created_at,id")?;
        Ok(query
            .query_map([conversation], metadata)?
            .collect::<rusqlite::Result<_>>()?)
    }
    pub fn add_attachment(
        &self,
        conversation: &str,
        mime: &str,
        bytes: Vec<u8>,
    ) -> Result<Attachment, StoreError> {
        let (image, detected) = decode(&bytes)?;
        if mime != detected {
            return Err(StoreError::Invalid);
        }
        let attachment = Attachment {
            id: uuid::Uuid::new_v4().to_string(),
            mime: detected.into(),
            width: image.width(),
            height: image.height(),
            bytes: bytes.len(),
        };
        let mut db = self.db()?;
        let tx = db.transaction()?;
        if !crate::store::visible(&tx, conversation, self.workspace_id())? {
            return Err(StoreError::NotFound);
        }
        let (count,total):(u32,u32)=tx.query_row("SELECT count(*),coalesce(sum(length(original)),0) FROM attachments WHERE conversation_id=?1 AND message_id IS NULL",[conversation],|row|Ok((row.get(0)?,row.get(1)?)))?;
        if count as usize >= MAX_IMAGES || total as usize + bytes.len() > MAX_TOTAL_BYTES {
            return Err(StoreError::Invalid);
        }
        let created = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs() as i64;
        tx.execute("INSERT INTO attachments(id,conversation_id,mime,width,height,original,created_at) VALUES(?1,?2,?3,?4,?5,?6,?7)",params![attachment.id,conversation,attachment.mime,attachment.width,attachment.height,bytes,created])?;
        tx.commit()?;
        Ok(attachment)
    }
    pub fn attachment(&self, conversation: &str, id: &str) -> Result<Vec<u8>, StoreError> {
        let db = self.db()?;
        if !crate::store::visible(&db, conversation, self.workspace_id())? {
            return Err(StoreError::NotFound);
        }
        db.query_row(
            "SELECT original FROM attachments WHERE conversation_id=?1 AND id=?2",
            params![conversation, id],
            |row| row.get(0),
        )
        .optional()?
        .ok_or(StoreError::NotFound)
    }
    pub fn remove_attachment(&self, conversation: &str, id: &str) -> Result<(), StoreError> {
        let db = self.db()?;
        if !crate::store::visible(&db, conversation, self.workspace_id())? {
            return Err(StoreError::NotFound);
        }
        let count = db.execute(
            "DELETE FROM attachments WHERE conversation_id=?1 AND id=?2 AND message_id IS NULL",
            params![conversation, id],
        )?;
        if count != 1 {
            return Err(StoreError::NotFound);
        }
        Ok(())
    }
    pub fn turn_attachments(
        &self,
        conversation: &str,
        message: &str,
    ) -> Result<Vec<Attachment>, StoreError> {
        let db = self.db()?;
        if !crate::store::visible(&db, conversation, self.workspace_id())? {
            return Err(StoreError::NotFound);
        }
        let exists = db.query_row(
            "SELECT EXISTS(SELECT 1 FROM messages WHERE id=?1 AND conversation_id=?2)",
            params![message, conversation],
            |r| r.get::<_, bool>(0),
        )?;
        if !exists {
            return Err(StoreError::NotFound);
        }
        message_attachments(&db, message)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        archive::checksum,
        store::{Begin, NewTurn},
    };

    pub(crate) fn fixture() -> Vec<u8> {
        let image = DynamicImage::ImageRgb8(image::RgbImage::from_pixel(
            32,
            16,
            image::Rgb([240, 32, 12]),
        ));
        let mut bytes = Cursor::new(Vec::new());
        image.write_to(&mut bytes, ImageFormat::Png).unwrap();
        bytes.into_inner()
    }
    #[test]
    fn attachments_keep_originals_and_scope_through_restart_and_archive() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("fixture.sqlite");
        let store = Store::open(&path).unwrap();
        let conversation = store
            .create_conversation("Synthetic image", "mock")
            .unwrap();
        let other = store.create_conversation("Other", "mock").unwrap();
        let project = store.create_workspace("project", "Project").unwrap();
        let scoped = store.for_workspace(&project.id).unwrap();
        let bytes = fixture();
        assert_eq!(
            store.add_attachment(&conversation.id, "image/jpeg", bytes.clone()),
            Err(StoreError::Invalid)
        );
        assert_eq!(
            store.add_attachment(&conversation.id, "image/png", vec![0; 100]),
            Err(StoreError::Invalid)
        );
        let removed = store
            .add_attachment(&conversation.id, "image/png", bytes.clone())
            .unwrap();
        store
            .remove_attachment(&conversation.id, &removed.id)
            .unwrap();
        let image = store
            .add_attachment(&conversation.id, "image/png", bytes.clone())
            .unwrap();
        assert_eq!(
            scoped.attachment(&conversation.id, &image.id),
            Err(StoreError::NotFound)
        );
        assert_eq!(
            store.attachment(&other.id, &image.id),
            Err(StoreError::NotFound)
        );
        let input = NewTurn {
            client_message_id: uuid::Uuid::new_v4().to_string(),
            profile_id: "mock".into(),
            text: "".into(),
            retry_of: None,
            attachment_ids: vec![image.id.clone()],
        };
        assert!(matches!(
            store.begin(&other.id, &input),
            Err(StoreError::NotFound)
        ));
        let Begin::Started(turn) = store.begin(&conversation.id, &input).unwrap() else {
            panic!("Expected new turn")
        };
        assert!(matches!(
            store.begin(&conversation.id, &input),
            Ok(Begin::Existing(_))
        ));
        assert_eq!(
            store.remove_attachment(&conversation.id, &image.id),
            Err(StoreError::NotFound)
        );
        store
            .finish(&turn.id, "failed", "", Some("vision_unavailable"))
            .unwrap();
        drop(scoped);
        drop(store);
        let store = Store::open(&path).unwrap();
        assert_eq!(
            store.attachment(&conversation.id, &image.id).unwrap(),
            bytes
        );
        assert_eq!(
            store.messages(&conversation.id, i64::MAX, 20).unwrap()[0].attachments,
            vec![image]
        );
        let mut found = false;
        while let Some(transfer) = store.stage_archive().unwrap() {
            if transfer.key.record_id == turn.user_message_id {
                let payload: serde_json::Value = serde_json::from_str(&transfer.payload).unwrap();
                assert_eq!(
                    STANDARD
                        .decode(
                            payload["attachments"][0]["original_base64"]
                                .as_str()
                                .unwrap()
                        )
                        .unwrap(),
                    bytes
                );
                assert_eq!(checksum(&transfer.payload), transfer.digest);
                found = true;
            }
            store.acknowledge_archive(&transfer).unwrap();
        }
        assert!(found);
        let preview = STANDARD.decode(encode_preview(&bytes, 8).unwrap()).unwrap();
        let (small, _) = decode(&preview).unwrap();
        assert_eq!((small.width(), small.height()), (8, 4));
        let full = STANDARD
            .decode(encode_preview(&bytes, 1024).unwrap())
            .unwrap();
        let (original_size, _) = decode(&full).unwrap();
        assert_eq!((original_size.width(), original_size.height()), (32, 16));
    }

    #[test]
    fn image_limits_and_metadata_stripping() {
        use image::ImageEncoder as _;
        let pixels = image::RgbImage::from_pixel(32, 16, image::Rgb([5, 90, 160]));
        // A little-endian TIFF EXIF record for orientation 1.
        let exif = vec![
            73, 73, 42, 0, 8, 0, 0, 0, 1, 0, 18, 1, 3, 0, 1, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0,
        ];
        let mut bytes = Vec::new();
        let mut encoder = image::codecs::jpeg::JpegEncoder::new(&mut bytes);
        encoder.set_exif_metadata(exif).unwrap();
        encoder
            .write_image(pixels.as_raw(), 32, 16, image::ExtendedColorType::Rgb8)
            .unwrap();
        assert!(bytes.windows(4).any(|window| window == b"Exif"));
        let preview = STANDARD
            .decode(encode_preview(&bytes, 16).unwrap())
            .unwrap();
        assert!(!preview.windows(4).any(|window| window == b"eXIf"));
        assert_eq!(decode(&preview).unwrap().0.width(), 16);
        assert!(matches!(
            decode(&vec![0; MAX_BYTES + 1]),
            Err(StoreError::Invalid)
        ));
        let mut oversized = Cursor::new(Vec::new());
        DynamicImage::ImageRgb8(image::RgbImage::new(4097, 1))
            .write_to(&mut oversized, ImageFormat::Png)
            .unwrap();
        assert!(matches!(
            decode(&oversized.into_inner()),
            Err(StoreError::Invalid)
        ));
    }
}
