//! Durable project metadata owned by the existing isolated workspace.
use crate::device_files::ProjectSnapshot;
use crate::{
    devices::now,
    store::{Store, StoreError},
};
use rusqlite::{OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use uuid::Uuid;

type Result<T> = std::result::Result<T, StoreError>;

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct ProjectPreferences {
    pub icon: String,
    pub color: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProjectTask {
    pub id: String,
    pub title: String,
    pub plan: String,
    pub revision: i64,
    pub updated_at: i64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TaskInput {
    pub title: String,
    pub plan: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProjectDecision {
    pub id: String,
    pub text: String,
    pub created_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct ProjectCommand {
    pub id: String,
    pub workspace_id: String,
    pub root: String,
    pub image: String,
    pub argv: Vec<String>,
}

impl ProjectCommand {
    pub fn validate(&self) -> bool {
        crate::mcp::valid_container_image(&self.image)
            && !self.id.is_empty()
            && self.id.len() <= 64
            && !self.workspace_id.is_empty()
            && !self.root.is_empty()
            && self.argv.len() <= 16
            && self.argv.first().is_some_and(|arg| arg.starts_with('/'))
            && self
                .argv
                .iter()
                .all(|arg| arg.len() <= 1024 && !arg.contains(['\0', '\r', '\n']))
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct ProjectRunRequest {
    pub task_id: String,
    pub revision: i64,
    pub command: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct ProjectRunPreview {
    pub request: ProjectRunRequest,
    pub root: String,
    pub image: String,
    pub argv: Vec<String>,
    pub snapshot_digest: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProjectRun {
    pub id: String,
    pub task_id: String,
    pub task_revision: i64,
    pub command: String,
    pub snapshot_digest: String,
    pub status: String,
    pub exit_code: Option<i64>,
    pub stdout: String,
    pub stderr: String,
    pub truncated: bool,
    pub created_at: i64,
}

pub fn workflow_definitions(commands: &[ProjectCommand]) -> Vec<Value> {
    let mut definitions = vec![
        crate::tools::schema(
            "project_plan",
            "Create a durable scoped coding task and plan after owner confirmation",
            json!({"title":{"type":"string"},"plan":{"type":"string"}}),
            &["title", "plan"],
        ),
        crate::tools::schema(
            "project_tasks",
            "List current project tasks and recorded decisions",
            json!({}),
            &[],
        ),
    ];
    if !commands.is_empty() {
        definitions.push(crate::tools::schema("project_test","Run an owner-configured isolated test or formatter check on the exact authorized source snapshot after confirmation. Use an existing task ID and revision.",json!({"task_id":{"type":"string"},"revision":{"type":"integer"},"command":{"type":"string","enum":commands.iter().map(|command|command.id.as_str()).collect::<Vec<_>>()}}),&["task_id","revision","command"]));
    }
    definitions
}

fn validate_text(text: &str, max: usize) -> bool {
    !text.trim().is_empty() && text.len() <= max && !text.contains('\0')
}

#[derive(Debug, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
pub enum SourceQuery {
    Tree {
        #[serde(default)]
        offset: usize,
    },
    Search {
        query: String,
    },
    Read {
        path: String,
        start: usize,
        end: usize,
    },
    Diff {
        #[serde(default)]
        path: Option<String>,
    },
}

impl Store {
    pub fn project_source(
        &self,
        root: &str,
        snapshot: &ProjectSnapshot,
        query: SourceQuery,
    ) -> Result<Value> {
        self.require_project()?;
        match query {
            SourceQuery::Diff { .. } => Err(StoreError::Invalid),
            SourceQuery::Tree { offset } => {
                let files = snapshot
                    .files
                    .iter()
                    .skip(offset)
                    .take(40)
                    .map(|file| json!({"path":file.path,"checksum":file.checksum}))
                    .collect::<Vec<_>>();
                let next = offset.saturating_add(files.len());
                Ok(
                    json!({"root":root,"commit":snapshot.commit,"source":"working_tree","files":files,"next_offset":(next<snapshot.files.len()).then_some(next)}),
                )
            }
            SourceQuery::Read { path, start, end } => {
                if start == 0 || end < start || end - start > 99 {
                    return Err(StoreError::Invalid);
                }
                let file = snapshot
                    .files
                    .iter()
                    .find(|f| f.path == path)
                    .ok_or(StoreError::NotFound)?;
                let lines = file
                    .text
                    .lines()
                    .enumerate()
                    .skip(start - 1)
                    .take(end - start + 1)
                    .map(|(i, line)| json!({"line":i+1,"text":line}))
                    .collect::<Vec<_>>();
                let result = json!({"root":root,"path":file.path,"checksum":file.checksum,"commit":snapshot.commit,"source":"working_tree","lines":lines});
                if result.to_string().len() > 8192 {
                    return Err(StoreError::Invalid);
                }
                Ok(result)
            }
            SourceQuery::Search { query } => {
                let terms = query
                    .split(|c: char| !c.is_alphanumeric() && c != '_')
                    .filter(|v| !v.is_empty())
                    .take(12)
                    .collect::<Vec<_>>();
                if query.len() > 200 || terms.is_empty() {
                    return Err(StoreError::Invalid);
                }
                self.refresh_project_index(root, snapshot)?;
                let expression = terms
                    .iter()
                    .map(|term| format!("\"{term}\""))
                    .collect::<Vec<_>>()
                    .join(" AND ");
                let db = self.db()?;
                let mut statement=db.prepare("SELECT d.path,d.checksum,d.text FROM project_documents_fts f JOIN project_documents d ON d.id=f.rowid WHERE project_documents_fts MATCH ?1 AND d.workspace_id=?2 AND d.root_id=?3 ORDER BY d.path LIMIT 12")?;
                let records = statement
                    .query_map(params![expression, self.workspace_id(), root], |r| {
                        Ok((
                            r.get::<_, String>(0)?,
                            r.get::<_, String>(1)?,
                            r.get::<_, String>(2)?,
                        ))
                    })?
                    .collect::<rusqlite::Result<Vec<_>>>()?;
                let lowered = terms
                    .iter()
                    .map(|term| term.to_lowercase())
                    .collect::<Vec<_>>();
                let hits=records.into_iter().map(|(path,checksum,text)|{
                    let line=text.lines().enumerate().find(|(_,line)|{let line=line.to_lowercase();lowered.iter().any(|term|line.contains(term))});
                    json!({"path":path,"checksum":checksum,"line":line.map(|(i,_)|i+1),"text":line.map(|(_,text)|text.chars().take(240).collect::<String>())})
                }).collect::<Vec<_>>();
                Ok(
                    json!({"root":root,"commit":snapshot.commit,"source":"working_tree","hits":hits}),
                )
            }
        }
    }

    pub fn project_task_revision(&self, id: &str, revision: i64) -> Result<()> {
        self.require_project()?;
        let current: Option<i64> = self
            .db()?
            .query_row(
                "SELECT revision FROM project_tasks WHERE workspace_id=?1 AND id=?2",
                params![self.workspace_id(), id],
                |row| row.get(0),
            )
            .optional()?;
        if current == Some(revision) {
            Ok(())
        } else {
            Err(StoreError::Conflict)
        }
    }

    pub fn record_project_run(
        &self,
        preview: &ProjectRunPreview,
        result: std::result::Result<Value, &str>,
    ) -> Result<ProjectRun> {
        self.require_project()?;
        let (status, exit_code, stdout, stderr, truncated) = match result {
            Ok(value) => {
                let code = value["exit_code"].as_i64();
                (
                    if code == Some(0) {
                        "passed"
                    } else if code.is_some_and(|code| !(125..=127).contains(&code)) {
                        "failed"
                    } else {
                        "error"
                    },
                    code,
                    value["stdout"].as_str().unwrap_or("").to_owned(),
                    value["stderr"].as_str().unwrap_or("").to_owned(),
                    value["truncated"].as_bool().unwrap_or(false),
                )
            }
            Err(error) => (
                "error",
                None,
                String::new(),
                error.chars().take(200).collect(),
                false,
            ),
        };
        let run = ProjectRun {
            id: Uuid::new_v4().to_string(),
            task_id: preview.request.task_id.clone(),
            task_revision: preview.request.revision,
            command: preview.request.command.clone(),
            snapshot_digest: preview.snapshot_digest.clone(),
            status: status.into(),
            exit_code,
            stdout,
            stderr,
            truncated,
            created_at: now(),
        };
        let changed=self.db()?.execute("INSERT INTO project_runs(id,workspace_id,task_id,task_revision,command,snapshot_digest,status,exit_code,stdout,stderr,truncated,created_at) SELECT ?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12 WHERE EXISTS(SELECT 1 FROM project_tasks WHERE id=?3 AND workspace_id=?2 AND revision>=?4)",params![run.id,self.workspace_id(),run.task_id,run.task_revision,run.command,run.snapshot_digest,run.status,run.exit_code,run.stdout,run.stderr,run.truncated,run.created_at])?;
        if changed != 1 {
            return Err(StoreError::Conflict);
        }
        Ok(run)
    }

    pub fn project_runs(&self) -> Result<Vec<ProjectRun>> {
        self.require_project()?;
        let db = self.db()?;
        let mut query=db.prepare("SELECT id,task_id,task_revision,command,snapshot_digest,status,exit_code,stdout,stderr,truncated,created_at FROM project_runs WHERE workspace_id=?1 ORDER BY created_at DESC,rowid DESC LIMIT 20")?;
        Ok(query
            .query_map([self.workspace_id()], |r| {
                Ok(ProjectRun {
                    id: r.get(0)?,
                    task_id: r.get(1)?,
                    task_revision: r.get(2)?,
                    command: r.get(3)?,
                    snapshot_digest: r.get(4)?,
                    status: r.get(5)?,
                    exit_code: r.get(6)?,
                    stdout: r.get(7)?,
                    stderr: r.get(8)?,
                    truncated: r.get(9)?,
                    created_at: r.get(10)?,
                })
            })?
            .collect::<rusqlite::Result<_>>()?)
    }

    fn refresh_project_index(&self, root: &str, snapshot: &ProjectSnapshot) -> Result<()> {
        let mut db = self.db()?;
        let tx = db.transaction()?;
        let current = {
            let mut query = tx.prepare(
                "SELECT path FROM project_documents WHERE workspace_id=?1 AND root_id=?2",
            )?;
            query
                .query_map(params![self.workspace_id(), root], |r| {
                    r.get::<_, String>(0)
                })?
                .collect::<rusqlite::Result<Vec<_>>>()?
        };
        let present = snapshot
            .files
            .iter()
            .map(|file| file.path.as_str())
            .collect::<std::collections::HashSet<_>>();
        for path in current
            .into_iter()
            .filter(|path| !present.contains(path.as_str()))
        {
            tx.execute(
                "DELETE FROM project_documents WHERE workspace_id=?1 AND root_id=?2 AND path=?3",
                params![self.workspace_id(), root, path],
            )?;
        }
        for file in &snapshot.files {
            tx.execute("INSERT INTO project_documents(workspace_id,root_id,path,checksum,text) VALUES(?1,?2,?3,?4,?5) ON CONFLICT(workspace_id,root_id,path) DO UPDATE SET checksum=excluded.checksum,text=excluded.text WHERE project_documents.checksum!=excluded.checksum",params![self.workspace_id(),root,file.path,file.checksum,file.text])?;
        }
        tx.commit()?;
        Ok(())
    }
}

impl Store {
    pub fn require_project(&self) -> Result<()> {
        if self.db()?.query_row(
            "SELECT EXISTS(SELECT 1 FROM workspaces WHERE id=?1 AND kind='project' AND archived=0)",
            [self.workspace_id()],
            |row| row.get::<_, bool>(0),
        )? {
            Ok(())
        } else {
            Err(StoreError::NotFound)
        }
    }

    pub fn project_preferences(&self) -> Result<ProjectPreferences> {
        self.require_project()?;
        Ok(self
            .db()?
            .query_row(
                "SELECT icon,color FROM project_preferences WHERE workspace_id=?1",
                [self.workspace_id()],
                |row| {
                    Ok(ProjectPreferences {
                        icon: row.get(0)?,
                        color: row.get(1)?,
                    })
                },
            )
            .optional()?
            .unwrap_or_default())
    }

    pub fn set_project_preferences(&self, value: &ProjectPreferences) -> Result<()> {
        self.require_project()?;
        if value.icon.len() > 16
            || value.icon.chars().any(char::is_control)
            || !value.color.is_empty()
                && (value.color.len() != 7
                    || !value.color.starts_with('#')
                    || !value.color[1..].bytes().all(|b| b.is_ascii_hexdigit()))
        {
            return Err(StoreError::Invalid);
        }
        self.db()?.execute("INSERT INTO project_preferences(workspace_id,icon,color) VALUES(?1,?2,?3) ON CONFLICT(workspace_id) DO UPDATE SET icon=excluded.icon,color=excluded.color", params![self.workspace_id(),value.icon,value.color])?;
        Ok(())
    }

    pub fn project_tasks(&self) -> Result<Vec<ProjectTask>> {
        self.require_project()?;
        let db = self.db()?;
        let mut query = db.prepare("SELECT id,title,plan,revision,updated_at FROM project_tasks WHERE workspace_id=?1 ORDER BY updated_at DESC,id LIMIT 100")?;
        Ok(query
            .query_map([self.workspace_id()], |row| {
                Ok(ProjectTask {
                    id: row.get(0)?,
                    title: row.get(1)?,
                    plan: row.get(2)?,
                    revision: row.get(3)?,
                    updated_at: row.get(4)?,
                })
            })?
            .collect::<rusqlite::Result<_>>()?)
    }

    pub fn create_project_task(&self, input: &TaskInput) -> Result<ProjectTask> {
        self.require_project()?;
        if !validate_text(&input.title, 200) || input.plan.len() > 8192 || input.plan.contains('\0')
        {
            return Err(StoreError::Invalid);
        }
        let task = ProjectTask {
            id: Uuid::new_v4().to_string(),
            title: input.title.trim().into(),
            plan: input.plan.clone(),
            revision: 1,
            updated_at: now(),
        };
        self.db()?.execute("INSERT INTO project_tasks(id,workspace_id,title,plan,created_at,updated_at) VALUES(?1,?2,?3,?4,?5,?5)", params![task.id,self.workspace_id(),task.title,task.plan,task.updated_at])?;
        Ok(task)
    }

    pub fn update_project_task(&self, id: &str, revision: i64, input: &TaskInput) -> Result<()> {
        self.require_project()?;
        if !validate_text(&input.title, 200) || input.plan.len() > 8192 || input.plan.contains('\0')
        {
            return Err(StoreError::Invalid);
        }
        let rows = self.db()?.execute("UPDATE project_tasks SET title=?1,plan=?2,revision=revision+1,updated_at=?3 WHERE workspace_id=?4 AND id=?5 AND revision=?6 AND orchestration IS NULL", params![input.title.trim(),input.plan,now(),self.workspace_id(),id,revision])?;
        if rows != 1 {
            return Err(StoreError::Conflict);
        }
        Ok(())
    }

    pub fn project_decisions(&self) -> Result<Vec<ProjectDecision>> {
        self.require_project()?;
        let db = self.db()?;
        let mut query = db.prepare("SELECT id,text,created_at FROM project_decisions WHERE workspace_id=?1 ORDER BY created_at DESC,id LIMIT 100")?;
        Ok(query
            .query_map([self.workspace_id()], |row| {
                Ok(ProjectDecision {
                    id: row.get(0)?,
                    text: row.get(1)?,
                    created_at: row.get(2)?,
                })
            })?
            .collect::<rusqlite::Result<_>>()?)
    }

    pub fn record_project_decision(&self, text: &str) -> Result<ProjectDecision> {
        self.require_project()?;
        if !validate_text(text, 4096) {
            return Err(StoreError::Invalid);
        }
        let decision = ProjectDecision {
            id: Uuid::new_v4().to_string(),
            text: text.trim().into(),
            created_at: now(),
        };
        self.db()?.execute(
            "INSERT INTO project_decisions VALUES(?1,?2,?3,?4)",
            params![
                decision.id,
                self.workspace_id(),
                decision.text,
                decision.created_at
            ],
        )?;
        Ok(decision)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn project_index_is_incremental_scoped_and_excludes_private_files() {
        use crate::device_files::{DeviceFiles, RootConfig};
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("repo");
        std::fs::create_dir_all(root.join("src")).unwrap();
        std::fs::create_dir(dir.path().join("protected")).unwrap();
        std::fs::write(root.join(".gitignore"), "ignored.txt\n").unwrap();
        std::fs::write(root.join("src/.gitignore"), "hidden.rs\n").unwrap();
        std::fs::write(
            root.join("src/main.rs"),
            "fn compute_value() { }\n// obsolete\n",
        )
        .unwrap();
        std::fs::write(root.join("src/hidden.rs"), "compute_value").unwrap();
        std::fs::write(root.join("ignored.txt"), "compute_value").unwrap();
        std::fs::write(root.join("password.txt"), "compute_value").unwrap();
        std::fs::write(root.join("data.txt"), b"compute_value\0binary").unwrap();
        std::fs::write(
            root.join("settings.toml"),
            "password = 'synthetic'\ncompute_value = 1",
        )
        .unwrap();
        let store = Store::memory().unwrap();
        let project = store.create_workspace("project", "Fixture").unwrap();
        let other = store.create_workspace("project", "Other").unwrap();
        let scoped = store.for_workspace(&project.id).unwrap();
        let files = DeviceFiles::new(
            vec![RootConfig {
                id: "repo".into(),
                workspace_id: project.id,
                path: root.clone(),
                writable: true,
            }],
            &dir.path().join("protected"),
        )
        .unwrap();
        let snapshot = files.project_snapshot(&scoped, "repo").unwrap();
        assert_eq!(snapshot.files.len(), 1);
        let query = || SourceQuery::Search {
            query: "compute_value".into(),
        };
        let first = scoped.project_source("repo", &snapshot, query()).unwrap();
        assert_eq!(first["hits"][0]["path"], "src/main.rs");
        let read = scoped
            .project_source(
                "repo",
                &snapshot,
                SourceQuery::Read {
                    path: "src/main.rs".into(),
                    start: 1,
                    end: 1,
                },
            )
            .unwrap();
        assert_eq!(read["lines"][0]["text"], "fn compute_value() { }");
        assert!(
            files
                .project_snapshot(&store.for_workspace(&other.id).unwrap(), "repo")
                .is_err()
        );
        let previous = first["hits"][0]["checksum"].clone();
        std::fs::write(
            root.join("src/main.rs"),
            "fn compute_value() { println!(\"updated\"); }\n",
        )
        .unwrap();
        let snapshot = files.project_snapshot(&scoped, "repo").unwrap();
        let changed = scoped.project_source("repo", &snapshot, query()).unwrap();
        assert_ne!(changed["hits"][0]["checksum"], previous);
        assert_eq!(
            scoped
                .project_source(
                    "repo",
                    &snapshot,
                    SourceQuery::Search {
                        query: "obsolete".into()
                    }
                )
                .unwrap()["hits"],
            json!([])
        );
        assert_eq!(
            scoped.project_source("repo", &snapshot, query()).unwrap(),
            changed
        );
    }

    #[test]
    fn project_metadata_survives_restart_and_is_scoped() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("project.sqlite");
        let store = Store::open(&path).unwrap();
        let first = store
            .create_workspace("project", "Synthetic first")
            .unwrap();
        let second = store
            .create_workspace("project", "Synthetic second")
            .unwrap();
        let scoped = store.for_workspace(&first.id).unwrap();
        let other = store.for_workspace(&second.id).unwrap();
        let task = scoped
            .create_project_task(&TaskInput {
                title: "Fix fixture".into(),
                plan: "Inspect and test".into(),
            })
            .unwrap();
        scoped
            .record_project_decision("Keep the existing interface")
            .unwrap();
        scoped
            .set_project_preferences(&ProjectPreferences {
                icon: "R".into(),
                color: "#123456".into(),
            })
            .unwrap();
        assert!(other.project_tasks().unwrap().is_empty());
        assert!(store.project_tasks().is_err());
        assert!(
            other
                .update_project_task(
                    &task.id,
                    1,
                    &TaskInput {
                        title: "Blocked".into(),
                        plan: "".into()
                    }
                )
                .is_err()
        );
        drop(other);
        drop(scoped);
        drop(store);
        let reopened = Store::open(&path)
            .unwrap()
            .for_workspace(&first.id)
            .unwrap();
        assert_eq!(reopened.project_tasks().unwrap()[0].id, task.id);
        assert_eq!(reopened.project_decisions().unwrap().len(), 1);
        assert_eq!(reopened.project_preferences().unwrap().color, "#123456");
    }

    #[test]
    fn project_root_reports_local_git_head_and_instructions() {
        use crate::device_files::{DeviceFiles, RootConfig};
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("repo");
        std::fs::create_dir(&root).unwrap();
        let repository = git2::Repository::init(&root).unwrap();
        std::fs::write(root.join("AGENTS.md"), "Run the fixture test.").unwrap();
        let mut index = repository.index().unwrap();
        index.add_path(std::path::Path::new("AGENTS.md")).unwrap();
        index.write().unwrap();
        let tree = repository.find_tree(index.write_tree().unwrap()).unwrap();
        let signature = git2::Signature::now("Fixture", "fixture@example.invalid").unwrap();
        let commit = repository
            .commit(Some("HEAD"), &signature, &signature, "fixture", &tree, &[])
            .unwrap();
        let store = Store::memory().unwrap();
        let workspace = store.create_workspace("project", "Synthetic").unwrap();
        let other = store.create_workspace("project", "Other").unwrap();
        std::fs::create_dir(dir.path().join("protected")).unwrap();
        let files = DeviceFiles::new(
            vec![RootConfig {
                id: "fixture".into(),
                workspace_id: workspace.id.clone(),
                path: root,
                writable: true,
            }],
            &dir.path().join("protected"),
        )
        .unwrap();
        let roots = files
            .project_roots(&store.for_workspace(&workspace.id).unwrap())
            .unwrap();
        assert_eq!(roots[0]["git"]["commit"], commit.to_string());
        assert_eq!(roots[0]["instructions"], "Run the fixture test.");
        assert!(
            files
                .project_roots(&store.for_workspace(&other.id).unwrap())
                .unwrap()
                .is_empty()
        );
        let scoped = store.for_workspace(&workspace.id).unwrap();
        assert_eq!(
            files
                .authorized_project_directory(&scoped, "fixture")
                .unwrap(),
            dir.path().join("repo").canonicalize().unwrap()
        );
        assert!(
            files
                .authorized_project_directory(&store.for_workspace(&other.id).unwrap(), "fixture")
                .is_err()
        );
        let path = dir.path().join("repo/AGENTS.md");
        std::fs::write(&path, "Review the corrected fixture.\n").unwrap();
        let changes = files
            .project_query(&scoped, "fixture", SourceQuery::Diff { path: None })
            .unwrap();
        assert_eq!(changes["changes"][0]["status"], "modified");
        let diff = files
            .project_query(
                &scoped,
                "fixture",
                SourceQuery::Diff {
                    path: Some("AGENTS.md".into()),
                },
            )
            .unwrap();
        assert!(
            diff["diff"]
                .as_str()
                .unwrap()
                .contains("+Review the corrected fixture.")
        );
        std::fs::remove_file(path).unwrap();
        let changes = files
            .project_query(&scoped, "fixture", SourceQuery::Diff { path: None })
            .unwrap();
        assert_eq!(changes["changes"][0]["status"], "deleted");
    }
}
