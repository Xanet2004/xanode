use crate::chat::{ApiError, ScopedChat};
use axum::{
    Json, Router,
    extract::{DefaultBodyLimit, Path},
    http::{StatusCode, header},
    response::IntoResponse,
    routing::get,
};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use serde::Deserialize;
use serde_json::{Value, json};
use xanode_core::{
    attachments::{MAX_BYTES, encode_preview},
    store::StoreError,
};

static IMAGE_SLOTS: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(2);

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Upload {
    mime: String,
    data: String,
    filename: Option<String>,
}
fn unsupported_file() -> ApiError {
    ApiError(
        StatusCode::BAD_REQUEST,
        "unsupported_file",
        "Select a supported UTF-8 text or source file up to 128 KiB, or a supported image. Binary and unsupported file formats are unavailable.",
    )
}
fn invalid_image() -> ApiError {
    ApiError(
        StatusCode::BAD_REQUEST,
        "invalid_image",
        "Use a valid PNG, JPEG or WebP image up to 6 MiB, 4096 pixels per side, with at most four attachments and 12 MiB per draft.",
    )
}
fn busy() -> ApiError {
    ApiError(
        StatusCode::TOO_MANY_REQUESTS,
        "image_busy",
        "Image processing is busy. Try again shortly.",
    )
}
async fn upload(
    ScopedChat(chat): ScopedChat,
    Path(conversation): Path<String>,
    Json(input): Json<Upload>,
) -> Result<Json<Value>, ApiError> {
    let is_image = matches!(
        input.mime.as_str(),
        "image/png" | "image/jpeg" | "image/webp"
    );
    if input.data.len() > MAX_BYTES.div_ceil(3) * 4 {
        return Err(if is_image {
            invalid_image()
        } else {
            unsupported_file()
        });
    }
    if !is_image
        && (input.filename.is_none()
            || input.data.len() > xanode_core::attachments::MAX_TEXT_FILE_BYTES.div_ceil(3) * 4)
    {
        return Err(unsupported_file());
    }
    let slot = IMAGE_SLOTS.try_acquire().map_err(|_| busy())?;
    let store = chat.store().clone();
    let result = tokio::task::spawn_blocking(move || {
        let _slot = slot;
        store.draft_attachments(&conversation)?;
        let bytes = STANDARD
            .decode(input.data)
            .map_err(|_| StoreError::Invalid)?;
        if is_image {
            store.add_attachment(&conversation, &input.mime, bytes)
        } else {
            store.add_file_attachment(
                &conversation,
                input.filename.as_deref().ok_or(StoreError::Invalid)?,
                bytes,
            )
        }
    })
    .await
    .map_err(|_| {
        if is_image {
            invalid_image()
        } else {
            unsupported_file()
        }
    })?;
    let attachment = result.map_err(|error| {
        if error == StoreError::Invalid {
            if is_image {
                invalid_image()
            } else {
                unsupported_file()
            }
        } else {
            error.into()
        }
    })?;
    Ok(Json(json!(attachment)))
}
async fn drafts(
    ScopedChat(chat): ScopedChat,
    Path(conversation): Path<String>,
) -> Result<Json<Value>, ApiError> {
    Ok(Json(json!(chat.store().draft_attachments(&conversation)?)))
}
async fn preview(
    ScopedChat(chat): ScopedChat,
    Path((conversation, id)): Path<(String, String)>,
) -> Result<impl IntoResponse, ApiError> {
    let slot = IMAGE_SLOTS.try_acquire().map_err(|_| busy())?;
    let (filename, bytes) = chat.store().attachment_payload(&conversation, &id)?;
    if let Some(filename) = filename {
        return Ok((
            [(header::CACHE_CONTROL, "no-store")],
            Json(json!({"data":STANDARD.encode(bytes),"mime":"text/plain","filename":filename})),
        ));
    }
    let data = tokio::task::spawn_blocking(move || {
        let _slot = slot;
        encode_preview(&bytes, 384)
    })
    .await
    .map_err(|_| invalid_image())??;
    Ok((
        [(header::CACHE_CONTROL, "no-store")],
        Json(json!({"data":data,"mime":"image/png"})),
    ))
}
async fn remove(
    ScopedChat(chat): ScopedChat,
    Path((conversation, id)): Path<(String, String)>,
) -> Result<StatusCode, ApiError> {
    chat.store().remove_attachment(&conversation, &id)?;
    Ok(StatusCode::NO_CONTENT)
}
async fn reuse(
    ScopedChat(chat): ScopedChat,
    Path((conversation, id)): Path<(String, String)>,
) -> Result<Json<Value>, ApiError> {
    let slot = IMAGE_SLOTS.try_acquire().map_err(|_| busy())?;
    let store = chat.store().clone();
    let item = tokio::task::spawn_blocking(move || {
        let _slot = slot;
        store.reuse_attachment(&conversation, &id)
    })
    .await
    .map_err(|_| invalid_image())??;
    Ok(Json(json!(item)))
}
pub fn routes() -> Router<crate::chat::Chat> {
    Router::new()
        .route(
            "/v1/conversations/{conversation}/attachments",
            get(drafts)
                .post(upload)
                .layer(DefaultBodyLimit::max(MAX_BYTES.div_ceil(3) * 4 + 1024)),
        )
        .route(
            "/v1/conversations/{conversation}/attachments/{id}",
            get(preview).delete(remove),
        )
        .route(
            "/v1/conversations/{conversation}/attachments/{id}/reuse",
            axum::routing::post(reuse),
        )
}
