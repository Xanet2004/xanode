//! Durable project metadata owned by the existing isolated workspace.
use crate::{
    devices::now,
    store::{Store, StoreError},
};
use rusqlite::{OptionalExtension, params};
use serde::{Deserialize, Serialize};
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

fn validate_text(text: &str, max: usize) -> bool {
    !text.trim().is_empty() && text.len() <= max && !text.contains('\0')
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
        let rows = self.db()?.execute("UPDATE project_tasks SET title=?1,plan=?2,revision=revision+1,updated_at=?3 WHERE workspace_id=?4 AND id=?5 AND revision=?6", params![input.title.trim(),input.plan,now(),self.workspace_id(),id,revision])?;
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
    }
}
