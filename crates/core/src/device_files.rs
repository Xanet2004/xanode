//! Explicitly configured, workspace-scoped directory capabilities for the local device.
use crate::{
    archive::checksum,
    store::{Store, StoreError},
    tools::schema,
};
use cap_fs_ext::{DirExt, FollowSymlinks, MetadataExt, OpenOptionsFollowExt};
use cap_std::{
    ambient_authority,
    fs::{Dir, OpenOptions},
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::Mutex,
};
use uuid::Uuid;

const MAX_FILE: usize = 8192;
const MAX_ENTRIES: usize = 100;
type Result<T> = std::result::Result<T, StoreError>;

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct RootConfig {
    pub id: String,
    pub workspace_id: String,
    pub path: PathBuf,
    #[serde(default)]
    pub writable: bool,
}
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct RemoteRootGrant {
    pub device_id: String,
    pub workspace_id: String,
    pub root_id: String,
}
struct Root {
    config: RootConfig,
    dir: Dir,
    path: PathBuf,
}
pub struct DeviceFiles {
    roots: Vec<Root>,
    writes: Mutex<()>,
}

fn validate_git_directory(dir: &Dir, budget: &mut usize, depth: usize) -> Result<()> {
    if depth > 16 {
        return Err(StoreError::Invalid);
    }
    for entry in dir.entries().map_err(io_error)? {
        if *budget == 0 {
            return Err(StoreError::Invalid);
        }
        *budget -= 1;
        let entry = entry.map_err(io_error)?;
        let name = entry.file_name();
        let metadata = dir.symlink_metadata(&name).map_err(io_error)?;
        if metadata.is_symlink() {
            return Err(StoreError::Invalid);
        }
        if metadata.is_dir() {
            validate_git_directory(
                &dir.open_dir_nofollow(&name).map_err(io_error)?,
                budget,
                depth + 1,
            )?;
        } else if !metadata.is_file() || metadata.nlink() != 1 {
            return Err(StoreError::Invalid);
        }
    }
    Ok(())
}

impl Root {
    fn repository(&self) -> Result<git2::Repository> {
        let metadata = self.dir.open_dir_nofollow(".git").map_err(io_error)?;
        let config = read(&metadata, "config")?
            .unwrap_or_default()
            .to_ascii_lowercase();
        if config.contains("[include")
            || config.contains("worktree")
            || metadata.symlink_metadata("commondir").is_ok()
            || metadata.symlink_metadata("objects/info/alternates").is_ok()
            || metadata
                .symlink_metadata("objects/info/http-alternates")
                .is_ok()
        {
            return Err(StoreError::Invalid);
        }
        validate_git_directory(&metadata, &mut 100_000, 0)?;
        let actual = Dir::open_ambient_dir(&self.path, ambient_authority()).map_err(io_error)?;
        let previous = self.dir.dir_metadata().map_err(io_error)?;
        let current = actual.dir_metadata().map_err(io_error)?;
        if previous.dev() != current.dev() || previous.ino() != current.ino() {
            return Err(StoreError::Invalid);
        }
        git2::Repository::open_bare(self.path.join(".git")).map_err(|_| StoreError::Invalid)
    }
}

fn io_error(_: std::io::Error) -> StoreError {
    StoreError::Invalid
}
fn component_allowed(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    let stem = lower.split('.').next().unwrap_or_default();
    !name.is_empty()
        && name.len() <= 200
        && !name.starts_with('.')
        && !name.ends_with(['.', ' '])
        && !name.contains([':', '\\', '/', '\0', '<', '>', '"', '|', '?', '*'])
        && !name.chars().any(|c| c.is_control())
        && !matches!(stem, "con" | "prn" | "aux" | "nul")
        && !(stem.len() == 4
            && (stem.starts_with("com") || stem.starts_with("lpt"))
            && stem.as_bytes()[3].is_ascii_digit())
        && !lower.contains("secret")
        && !lower.contains("credential")
        && !lower.contains("password")
        && !lower.ends_with(".key")
        && !lower.ends_with(".pem")
        && !lower.ends_with(".pfx")
        && !lower.ends_with(".sqlite")
        && !lower.ends_with(".db")
}
fn parts(path: &str) -> Result<Vec<&str>> {
    if path.len() > 1024 {
        return Err(StoreError::Invalid);
    }
    if path.is_empty() {
        return Ok(Vec::new());
    }
    let pieces: Vec<_> = path.split('/').collect();
    if pieces.len() > 16 || !pieces.iter().all(|p| component_allowed(p)) {
        return Err(StoreError::Invalid);
    }
    Ok(pieces)
}
fn open_dir(root: &Dir, components: &[&str]) -> Result<Dir> {
    let mut dir = root.try_clone().map_err(io_error)?;
    for component in components {
        dir = dir.open_dir_nofollow(component).map_err(io_error)?;
    }
    Ok(dir)
}
fn parent(root: &Dir, path: &str) -> Result<(Dir, String)> {
    let parts = parts(path)?;
    let (name, rest) = parts.split_last().ok_or(StoreError::Invalid)?;
    Ok((open_dir(root, rest)?, (*name).into()))
}
fn read(dir: &Dir, name: &str) -> Result<Option<String>> {
    let metadata = match dir.symlink_metadata(name) {
        Ok(m) => m,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(_) => return Err(StoreError::Invalid),
    };
    if !metadata.is_file() || metadata.nlink() != 1 || metadata.len() > MAX_FILE as u64 {
        return Err(StoreError::Invalid);
    }
    let mut options = OpenOptions::new();
    options.read(true).follow(FollowSymlinks::No);
    let file = dir.open_with(name, &options).map_err(io_error)?;
    let actual = file.metadata().map_err(io_error)?;
    if !actual.is_file() || actual.nlink() != 1 || actual.len() > MAX_FILE as u64 {
        return Err(StoreError::Invalid);
    }
    let mut text = String::new();
    file.take(MAX_FILE as u64 + 1)
        .read_to_string(&mut text)
        .map_err(io_error)?;
    if text.len() > MAX_FILE || text.contains('\0') {
        return Err(StoreError::Invalid);
    }
    Ok(Some(text))
}
fn list(dir: &Dir) -> Result<Vec<(String, bool)>> {
    let mut result = Vec::new();
    for entry in dir.entries().map_err(io_error)?.take(MAX_ENTRIES) {
        let entry = entry.map_err(io_error)?;
        let Some(name) = entry.file_name().to_str().map(str::to_owned) else {
            continue;
        };
        let kind = entry.file_type().map_err(io_error)?;
        if component_allowed(&name) && (kind.is_file() || kind.is_dir()) && !kind.is_symlink() {
            result.push((name, kind.is_dir()));
        }
    }
    result.sort();
    Ok(result)
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Location {
    root: String,
    path: String,
}
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Search {
    root: String,
    path: String,
    query: String,
}
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct WriteFile {
    root: String,
    path: String,
    expected: Option<String>,
    text: String,
}
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct DeleteFile {
    root: String,
    path: String,
    expected: String,
}
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Restore {
    backup_id: String,
}
#[derive(Debug, Serialize, Deserialize)]
pub struct FilePreview {
    pub root: String,
    pub path: String,
    pub expected: Option<String>,
    pub replacement: Option<String>,
    pub diff: String,
}

impl DeviceFiles {
    pub fn new(configs: Vec<RootConfig>, protected: &Path) -> Result<Self> {
        let protected = protected.canonicalize().map_err(io_error)?;
        let mut roots: Vec<Root> = Vec::new();
        if configs.len() > 32 {
            return Err(StoreError::Invalid);
        }
        for config in configs {
            if !config.path.is_absolute()
                || config.path.to_string_lossy().starts_with("\\\\")
                || !component_allowed(&config.id)
            {
                return Err(StoreError::Invalid);
            }
            let path = config.path.canonicalize().map_err(io_error)?;
            if protected.starts_with(&path)
                || path.starts_with(&protected)
                || path.parent().is_none()
                || roots.iter().any(|r| {
                    r.config.id == config.id
                        || r.path.starts_with(&path)
                        || path.starts_with(&r.path)
                })
            {
                return Err(StoreError::Invalid);
            }
            let dir = Dir::open_ambient_dir(&path, ambient_authority()).map_err(io_error)?;
            roots.push(Root { config, path, dir });
        }
        Ok(Self {
            roots,
            writes: Mutex::new(()),
        })
    }
    pub fn definitions(&self, workspace: &str) -> Vec<Value> {
        let roots: Vec<_> = self
            .roots
            .iter()
            .filter(|r| r.config.workspace_id == workspace)
            .map(|r| r.config.id.as_str())
            .collect();
        if roots.is_empty() {
            return Vec::new();
        }
        let location = json!({"root":{"type":"string","enum":roots},"path":{"type":"string","description":"Relative forward-slash path; empty for root directory"}});
        let mut search = location.clone();
        search["query"] = json!({"type":"string"});
        let mut definitions = vec![
            schema(
                "file_list",
                "List one authorized directory",
                location.clone(),
                &["root", "path"],
            ),
            schema(
                "file_read",
                "Read one bounded text file and its checksum",
                location.clone(),
                &["root", "path"],
            ),
            schema(
                "file_search",
                "Find matching names and text lines in one authorized directory",
                search,
                &["root", "path", "query"],
            ),
            schema(
                "skill_read",
                "Read authorized Agent Skills metadata and instructions from a SKILL.md file",
                location.clone(),
                &["root", "path"],
            ),
        ];
        let writable: Vec<_> = self
            .roots
            .iter()
            .filter(|r| r.config.workspace_id == workspace && r.config.writable)
            .map(|r| r.config.id.as_str())
            .collect();
        if !writable.is_empty() {
            let properties = json!({"root":{"type":"string","enum":writable},"path":{"type":"string"},"expected":{"type":["string","null"],"description":"Checksum of current file; null only for new files"},"text":{"type":"string"}});
            definitions.push(schema(
                "file_write",
                "Propose a complete small text-file replacement with exact diff and owner approval",
                properties,
                &["root", "path", "expected", "text"],
            ));
            definitions.push(schema(
                "file_rollback",
                "Propose restoring a known backup; requires owner approval",
                json!({"backup_id":{"type":"string"}}),
                &["backup_id"],
            ));
            definitions.push(schema("file_delete","Propose deleting one existing bounded text file with its current checksum, backup and confirmation",json!({"root":{"type":"string","enum":writable},"path":{"type":"string"},"expected":{"type":"string"}}),&["root","path","expected"]));
        }
        definitions
    }

    pub fn project_roots(&self, store: &Store) -> Result<Vec<Value>> {
        store.require_project()?;
        Ok(self.roots.iter().filter(|root| root.config.workspace_id == store.workspace_id()).map(|root| {
            let git = root.repository().ok().and_then(|repo| {
                let head = repo.head().ok()?;
                Some(json!({"branch":head.shorthand().ok(),"commit":head.target().map(|id| id.to_string())}))
            });
            let instructions = read(&root.dir, "AGENTS.md").ok().flatten();
            json!({"id":root.config.id,"device":"local","writable":root.config.writable,"git":git,"instructions":instructions})
        }).collect())
    }
    fn root(&self, workspace: &str, id: &str, writable: bool) -> Result<&Root> {
        self.roots
            .iter()
            .find(|r| {
                r.config.id == id
                    && r.config.workspace_id == workspace
                    && (!writable || r.config.writable)
            })
            .ok_or(StoreError::NotFound)
    }
    pub fn read_tool(&self, store: &Store, name: &str, args: &Value) -> Result<Value> {
        store.for_workspace(store.workspace_id())?;
        self.read_scoped(store.workspace_id(), name, args)
    }
    pub fn read_scoped(&self, workspace: &str, name: &str, args: &Value) -> Result<Value> {
        if name == "file_search" {
            let x: Search =
                serde_json::from_value(args.clone()).map_err(|_| StoreError::Invalid)?;
            if x.query.is_empty() || x.query.len() > 200 {
                return Err(StoreError::Invalid);
            }
            let root = self.root(workspace, &x.root, false)?;
            let dir = open_dir(&root.dir, &parts(&x.path)?)?;
            let mut hits = Vec::new();
            for (file, is_dir) in list(&dir)? {
                if file.contains(&x.query) {
                    hits.push(json!({"file":file}));
                }
                if !is_dir && let Ok(Some(text)) = read(&dir, &file) {
                    for (line, value) in text.lines().enumerate() {
                        if value.contains(&x.query) {
                            hits.push(json!({"file":file,"line":line+1,"text":value.chars().take(200).collect::<String>()}));
                        }
                        if hits.len() >= 25 {
                            break;
                        }
                    }
                }
                if hits.len() >= 25 {
                    break;
                }
            }
            return Ok(json!(hits));
        }
        let x: Location = serde_json::from_value(args.clone()).map_err(|_| StoreError::Invalid)?;
        let root = self.root(workspace, &x.root, false)?;
        match name {
            "file_list" => Ok(json!(
                list(&open_dir(&root.dir, &parts(&x.path)?)?)?
                    .into_iter()
                    .map(|(name, directory)| json!({"name":name,"directory":directory}))
                    .collect::<Vec<_>>()
            )),
            "file_read" | "skill_read" => {
                let (dir, name_file) = parent(&root.dir, &x.path)?;
                let text = read(&dir, &name_file)?.ok_or(StoreError::NotFound)?;
                if name == "skill_read" {
                    if name_file != "SKILL.md" {
                        return Err(StoreError::Invalid);
                    }
                    return skill(&text);
                }
                Ok(json!({"text":text,"checksum":checksum(&text)}))
            }
            _ => Err(StoreError::NotFound),
        }
    }
    pub fn preview(&self, store: &Store, name: &str, args: &Value) -> Result<FilePreview> {
        let (root_id, path, expected, replacement) = if name == "file_rollback" {
            let request: Restore =
                serde_json::from_value(args.clone()).map_err(|_| StoreError::Invalid)?;
            let (root, path, previous, after) = store.file_backup(&request.backup_id)?;
            (root, path, after, previous)
        } else if name == "file_write" {
            if args.get("expected").is_none() {
                return Err(StoreError::Invalid);
            }
            let x: WriteFile =
                serde_json::from_value(args.clone()).map_err(|_| StoreError::Invalid)?;
            (x.root, x.path, x.expected, Some(x.text))
        } else if name == "file_delete" {
            let x: DeleteFile =
                serde_json::from_value(args.clone()).map_err(|_| StoreError::Invalid)?;
            (x.root, x.path, Some(x.expected), None)
        } else {
            return Err(StoreError::Invalid);
        };
        if replacement
            .as_ref()
            .is_some_and(|text| text.len() > MAX_FILE || text.contains('\0'))
        {
            return Err(StoreError::Invalid);
        }
        store.for_workspace(store.workspace_id())?;
        let root = self.root(store.workspace_id(), &root_id, true)?;
        let (dir, name) = parent(&root.dir, &path)?;
        let old = read(&dir, &name)?;
        if old.as_deref().map(checksum) != expected || old == replacement {
            return Err(StoreError::Conflict);
        }
        let diff = similar::TextDiff::from_lines(
            old.as_deref().unwrap_or(""),
            replacement.as_deref().unwrap_or(""),
        )
        .unified_diff()
        .header("before", "after")
        .to_string();
        Ok(FilePreview {
            root: root_id,
            path,
            expected,
            replacement,
            diff,
        })
    }
    pub fn apply(&self, store: &Store, id: &str, preview: &FilePreview) -> Result<Value> {
        let _guard = self.writes.lock().map_err(|_| StoreError::Database)?;
        // Only a claimed one-use approval may reach the filesystem.
        let request = store.tool_request(id)?;
        if request.status != "executing" || request.arguments != Some(json!(preview)) {
            return Err(StoreError::Conflict);
        }
        store.for_workspace(store.workspace_id())?;
        let root = self.root(store.workspace_id(), &preview.root, true)?;
        let (dir, name) = parent(&root.dir, &preview.path)?;
        let old = read(&dir, &name)?;
        if old.as_deref().map(checksum) != preview.expected {
            return Err(StoreError::Conflict);
        }
        let after = preview.replacement.as_deref().map(checksum);
        // Persist the exact before image before mutating bytes. Interrupted writes are never retried.
        store.save_file_backup(id, preview, old.as_deref(), after.as_deref())?;
        let temp = format!(".xanode-{}.tmp", Uuid::new_v4());
        let result = (|| -> Result<()> {
            if let Some(replacement) = &preview.replacement {
                let mut options = OpenOptions::new();
                options
                    .write(true)
                    .create_new(true)
                    .follow(FollowSymlinks::No);
                let mut file = dir.open_with(&temp, &options).map_err(io_error)?;
                file.write_all(replacement.as_bytes()).map_err(io_error)?;
                file.sync_all().map_err(io_error)?;
                drop(file);
            }
            if read(&dir, &name)?.as_deref().map(checksum) != preview.expected {
                return Err(StoreError::Conflict);
            }
            if preview.replacement.is_none() {
                dir.remove_file(&name).map_err(io_error)?;
            } else if old.is_none() {
                dir.hard_link(&temp, &dir, &name).map_err(io_error)?;
                dir.remove_file(&temp).map_err(io_error)?;
            } else {
                dir.rename(&temp, &dir, &name).map_err(io_error)?;
            }
            if read(&dir, &name)?.as_deref().map(checksum) != after {
                return Err(StoreError::Conflict);
            }
            Ok(())
        })();
        if result.is_err() {
            let _ = dir.remove_file(&temp);
            return result.map(|_| Value::Null);
        }
        store.mark_file_backup(id)?;
        Ok(
            json!({"written":preview.replacement.is_some(),"deleted":preview.replacement.is_none(),"checksum":after,"backup_id":id}),
        )
    }
}

type Backup = (String, String, Option<String>, Option<String>);
impl Store {
    fn save_file_backup(
        &self,
        id: &str,
        preview: &FilePreview,
        previous: Option<&str>,
        after: Option<&str>,
    ) -> Result<()> {
        self.db()?.execute("INSERT INTO file_backups(id,workspace_id,root_id,relative_path,previous_text,after_digest) VALUES(?1,?2,?3,?4,?5,?6)",rusqlite::params![id,self.workspace_id(),preview.root,preview.path,previous,after])?;
        Ok(())
    }
    fn mark_file_backup(&self, id: &str) -> Result<()> {
        self.db()?.execute(
            "UPDATE file_backups SET verified=1 WHERE id=?1 AND workspace_id=?2",
            rusqlite::params![id, self.workspace_id()],
        )?;
        Ok(())
    }
    fn file_backup(&self, id: &str) -> Result<Backup> {
        use rusqlite::OptionalExtension;
        self.db()?.query_row("SELECT root_id,relative_path,previous_text,after_digest FROM file_backups WHERE id=?1 AND workspace_id=?2 AND verified=1",rusqlite::params![id,self.workspace_id()],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?))).optional()?.ok_or(StoreError::NotFound)
    }
}

fn skill(text: &str) -> Result<Value> {
    let text = text
        .strip_prefix("---\n")
        .or_else(|| text.strip_prefix("---\r\n"))
        .ok_or(StoreError::Invalid)?;
    let (header, instructions) = text
        .split_once("\n---\n")
        .or_else(|| text.split_once("\r\n---\r\n"))
        .ok_or(StoreError::Invalid)?;
    let documents =
        yaml_rust::YamlLoader::load_from_str(header).map_err(|_| StoreError::Invalid)?;
    let doc = documents.first().ok_or(StoreError::Invalid)?;
    let name = doc["name"].as_str().ok_or(StoreError::Invalid)?;
    let description = doc["description"].as_str().ok_or(StoreError::Invalid)?;
    if documents.len() != 1
        || name.is_empty()
        || name.len() > 64
        || name.starts_with('-')
        || name.ends_with('-')
        || name.contains("--")
        || !name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        || description.is_empty()
        || description.len() > 1024
    {
        return Err(StoreError::Invalid);
    }
    Ok(
        json!({"name":name,"description":description,"instructions":instructions,"execution":"disabled"}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{store::NewTurn, tools::Decision};
    #[test]
    fn scoped_file_access_diff_approval_and_rollback() {
        let fixture = tempfile::tempdir().unwrap();
        let root = fixture.path().join("root");
        let data = fixture.path().join("data");
        std::fs::create_dir(&root).unwrap();
        std::fs::create_dir(&data).unwrap();
        let store = Store::open(&data.join("test.sqlite")).unwrap();
        let other = store.create_workspace("story", "Other").unwrap();
        let other = store.for_workspace(&other.id).unwrap();
        let files = DeviceFiles::new(
            vec![RootConfig {
                id: "fixture".into(),
                workspace_id: "personal".into(),
                path: root.clone(),
                writable: true,
            }],
            &data,
        )
        .unwrap();
        std::fs::write(root.join("story.txt"), "Original\n").unwrap();
        std::fs::write(fixture.path().join("outside.txt"), "External").unwrap();
        std::fs::hard_link(
            fixture.path().join("outside.txt"),
            root.join("hardlink.txt"),
        )
        .unwrap();
        let link = root.join("junction");
        #[cfg(windows)]
        {
            let output = std::process::Command::new("cmd.exe")
                .args(["/d", "/c", "mklink", "/J"])
                .arg(&link)
                .arg(fixture.path())
                .output()
                .unwrap();
            assert!(
                output.status.success(),
                "Junction fixture creation failed: {}",
                String::from_utf8_lossy(&output.stderr)
            );
        }
        #[cfg(unix)]
        std::os::unix::fs::symlink(fixture.path(), &link).unwrap();
        assert!(
            files
                .read_tool(
                    &store,
                    "file_read",
                    &json!({"root":"fixture","path":"junction/outside.txt"})
                )
                .is_err()
        );
        #[cfg(windows)]
        std::fs::remove_dir(&link).unwrap();
        #[cfg(unix)]
        std::fs::remove_file(&link).unwrap();
        for path in [
            "../outside.txt",
            "..\\outside.txt",
            "C:/outside.txt",
            "hardlink.txt",
            "story.txt:stream",
            ".git/config",
        ] {
            assert!(
                files
                    .read_tool(&store, "file_read", &json!({"root":"fixture","path":path}))
                    .is_err(),
                "{path}"
            );
        }
        assert!(
            files
                .read_tool(
                    &other,
                    "file_read",
                    &json!({"root":"fixture","path":"story.txt"})
                )
                .is_err()
        );
        let conversation = store.create_conversation("Synthetic", "mock").unwrap();
        let turn = Uuid::new_v4().to_string();
        store
            .begin(
                &conversation.id,
                &NewTurn {
                    client_message_id: turn.clone(),
                    profile_id: "mock".into(),
                    text: "Edit fixture".into(),
                    retry_of: None,
                    attachment_ids: vec![],
                },
            )
            .unwrap();
        let args = json!({"root":"fixture","path":"story.txt","expected":checksum("Original\n"),"text":"Updated\n"});
        let preview = files.preview(&store, "file_write", &args).unwrap();
        assert!(preview.diff.contains("-Original"));
        let request = store
            .propose_tool(&turn, "file_write", &json!(preview))
            .unwrap();
        assert!(files.apply(&store, &request.id, &preview).is_err());
        assert_eq!(
            std::fs::read_to_string(root.join("story.txt")).unwrap(),
            "Original\n"
        );
        store
            .decide_tool(
                &request.id,
                &Decision {
                    approve: true,
                    digest: request.digest,
                    nonce: request.nonce,
                },
            )
            .unwrap();
        store.claim_tool(&request.id).unwrap();
        files.apply(&store, &request.id, &preview).unwrap();
        store
            .finish_tool(&request.id, "completed", "completed")
            .unwrap();
        assert_eq!(
            std::fs::read_to_string(root.join("story.txt")).unwrap(),
            "Updated\n"
        );
        assert!(
            files
                .preview(&other, "file_rollback", &json!({"backup_id":request.id}))
                .is_err()
        );
        let rollback = files
            .preview(&store, "file_rollback", &json!({"backup_id":request.id}))
            .unwrap();
        let request = store
            .propose_tool(&turn, "file_rollback", &json!(rollback))
            .unwrap();
        store
            .decide_tool(
                &request.id,
                &Decision {
                    approve: true,
                    digest: request.digest,
                    nonce: request.nonce,
                },
            )
            .unwrap();
        store.claim_tool(&request.id).unwrap();
        files.apply(&store, &request.id, &rollback).unwrap();
        assert_eq!(
            std::fs::read_to_string(root.join("story.txt")).unwrap(),
            "Original\n"
        );
        let delete = files
            .preview(
                &store,
                "file_delete",
                &json!({"root":"fixture","path":"story.txt","expected":checksum("Original\n")}),
            )
            .unwrap();
        let request = store
            .propose_tool(&turn, "file_delete", &json!(delete))
            .unwrap();
        assert!(files.apply(&store, &request.id, &delete).is_err());
        assert!(root.join("story.txt").is_file());
        store
            .decide_tool(
                &request.id,
                &Decision {
                    approve: true,
                    digest: request.digest,
                    nonce: request.nonce,
                },
            )
            .unwrap();
        store.claim_tool(&request.id).unwrap();
        assert_eq!(
            files.apply(&store, &request.id, &delete).unwrap()["deleted"],
            true
        );
        store
            .finish_tool(&request.id, "completed", "completed")
            .unwrap();
        assert!(!root.join("story.txt").exists());
        let restored = files
            .preview(&store, "file_rollback", &json!({"backup_id":request.id}))
            .unwrap();
        let request = store
            .propose_tool(&turn, "file_rollback", &json!(restored))
            .unwrap();
        store
            .decide_tool(
                &request.id,
                &Decision {
                    approve: true,
                    digest: request.digest,
                    nonce: request.nonce,
                },
            )
            .unwrap();
        store.claim_tool(&request.id).unwrap();
        files.apply(&store, &request.id, &restored).unwrap();
        assert_eq!(
            std::fs::read_to_string(root.join("story.txt")).unwrap(),
            "Original\n"
        );
        assert_eq!(skill("---\nname: fixture-skill\ndescription: Synthetic description\nallowed-tools: Shell\n---\nInstructions").unwrap()["execution"],"disabled");
        assert!(skill("---\nname: ../bad\ndescription: Bad\n---\nText").is_err());
    }
}
