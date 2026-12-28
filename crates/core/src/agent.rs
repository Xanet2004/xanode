//! Scoped task graphs built on the existing durable project-task records.
use crate::{
    devices::now,
    store::{Store, StoreError},
};
use rusqlite::{Connection, OptionalExtension, Transaction, params};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use uuid::Uuid;

type Result<T> = std::result::Result<T, StoreError>;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TaskState {
    #[default]
    Pending,
    Paused,
    Running,
    Blocked,
    Completed,
    Failed,
    Cancelled,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Limits {
    pub max_steps: usize,
    pub max_attempts: u8,
    pub max_seconds: u64,
    pub idle_seconds: u64,
}
impl Default for Limits {
    fn default() -> Self {
        Self {
            max_steps: 12,
            max_attempts: 2,
            max_seconds: 300,
            idle_seconds: 120,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StepSpec {
    pub id: String,
    pub title: String,
    pub instruction: String,
    #[serde(default)]
    pub parent: Option<String>,
    #[serde(default)]
    pub dependencies: Vec<String>,
    #[serde(default)]
    pub required_tool: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Step {
    pub spec: StepSpec,
    pub state: TaskState,
    pub attempts: u8,
    pub turn_id: Option<String>,
    pub request_id: Option<String>,
    pub error: Option<String>,
}
impl From<StepSpec> for Step {
    fn from(spec: StepSpec) -> Self {
        Self {
            spec,
            state: TaskState::Pending,
            attempts: 0,
            turn_id: None,
            request_id: None,
            error: None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlanDraft {
    pub title: String,
    pub objective: String,
    pub conversation_id: String,
    pub profile_id: String,
    pub steps: Vec<StepSpec>,
    #[serde(default)]
    pub limits: Limits,
    #[serde(default)]
    pub existing_task: Option<ExistingTask>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExistingTask {
    pub id: String,
    pub revision: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Progress {
    pub turn_id: String,
    pub step_id: String,
    pub prompt_tokens: Option<u64>,
    pub output_tokens: Option<u64>,
    pub context_tokens: Option<u64>,
    pub completion_reason: Option<String>,
    pub compacted: bool,
    pub restored: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentPlan {
    pub id: String,
    pub title: String,
    pub objective: String,
    pub conversation_id: String,
    pub profile_id: String,
    pub source_turn_id: Option<String>,
    #[serde(default)]
    pub last_proposal_turn_id: Option<String>,
    pub legacy_plan: Option<String>,
    pub revision: i64,
    pub state: TaskState,
    pub steps: Vec<Step>,
    pub limits: Limits,
    #[serde(default)]
    pub elapsed_ms: u64,
    #[serde(default)]
    pub checkpoint: Option<Progress>,
    #[serde(default)]
    pub restored_revision: Option<i64>,
    pub updated_at: i64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PlanEvent {
    pub revision: i64,
    pub kind: String,
    pub step_id: Option<String>,
    pub created_at: i64,
    pub plan: AgentPlan,
}

impl AgentPlan {
    pub fn is_group(&self, id: &str) -> bool {
        self.steps
            .iter()
            .any(|step| step.spec.parent.as_deref() == Some(id))
    }

    /// Re-arm only interrupted generation with no requested operation. A checkpoint
    /// restores evidence, not execution authority. Pending requests require new review.
    pub fn reauthorize(&mut self, review: &str) -> Result<()> {
        // This only permits asking the broker again. No previous argument or nonce
        // is accepted as approval. Unknown and completed requests are never rearmed.
        let step = self
            .steps
            .iter_mut()
            .find(|step| {
                step.request_id.as_deref() == Some(review)
                    && step.error.as_deref() == Some("permission_review_required")
                    && step.state == TaskState::Blocked
                    && step.spec.required_tool.is_some()
                    && step.attempts < self.limits.max_attempts
            })
            .ok_or(StoreError::Conflict)?;
        step.state = TaskState::Pending;
        step.error = None;
        Ok(())
    }

    pub fn restore(&mut self, profile: Option<&str>) -> Result<()> {
        if matches!(
            self.state,
            TaskState::Running | TaskState::Completed | TaskState::Cancelled
        ) || self.elapsed_ms >= self.limits.max_seconds * 1000
        {
            return Err(StoreError::Conflict);
        }
        if self.state != TaskState::Pending {
            self.restored_revision = Some(self.revision);
        }
        let switching = profile.is_some_and(|p| p != self.profile_id);
        let groups = self
            .steps
            .iter()
            .filter_map(|s| s.spec.parent.clone())
            .collect::<HashSet<_>>();
        for step in &mut self.steps {
            if matches!(step.state, TaskState::Blocked | TaskState::Failed)
                && !groups.contains(&step.spec.id)
                && step.attempts < self.limits.max_attempts
                && (matches!(
                    step.error
                        .as_deref()
                        .map(|e| e.strip_prefix("retry_exhausted:").unwrap_or(e)),
                    Some(
                        "core_restarted"
                            | "dependency_not_completed"
                            | "transient_failure"
                            | "provider_offline"
                            | "provider_timeout"
                            | "no_provider_progress"
                            | "provider_disconnected"
                    )
                ) || switching
                    && step.spec.required_tool.is_none()
                    && matches!(
                        step.error
                            .as_deref()
                            .map(|e| e.strip_prefix("retry_exhausted:").unwrap_or(e)),
                        Some("model_unavailable" | "context_limit" | "output_token_limit")
                    ))
            {
                step.state = TaskState::Pending;
            }
        }
        if let Some(next) = profile {
            self.profile_id = next.to_owned();
        }
        self.refresh_groups();
        if self.ready_step().is_none()
            || self.steps.iter().any(|s| {
                matches!(
                    s.error.as_deref(),
                    Some(
                        "execution_state_unknown"
                            | "receipt_needs_review"
                            | "permission_review_required"
                    )
                )
            })
        {
            return Err(StoreError::Conflict);
        }
        if let Some(progress) = self.checkpoint.as_mut() {
            progress.restored = true;
        }
        self.state = TaskState::Running;
        Ok(())
    }

    pub fn ready_step(&self) -> Option<String> {
        self.ready_step_in(None)
    }

    /// The owner may restrict a run to one node and its descendants.
    pub fn ready_step_in(&self, root: Option<&str>) -> Option<String> {
        self.steps
            .iter()
            .find(|step| {
                step.state == TaskState::Pending
                    && !self.is_group(&step.spec.id)
                    && root.is_none_or(|id| {
                        let mut node = Some(step.spec.id.as_str());
                        while let Some(key) = node {
                            if key == id {
                                return true;
                            }
                            node = self
                                .steps
                                .iter()
                                .find(|s| s.spec.id == key)
                                .and_then(|s| s.spec.parent.as_deref());
                        }
                        false
                    })
                    && step.attempts < self.limits.max_attempts
                    && step.spec.dependencies.iter().all(|id| {
                        self.steps.iter().any(|candidate| {
                            candidate.spec.id == *id && candidate.state == TaskState::Completed
                        })
                    })
            })
            .map(|step| step.spec.id.clone())
    }

    pub fn refresh_groups(&mut self) {
        // A bounded acyclic hierarchy converges after at most its number of nodes.
        for _ in 0..self.steps.len() {
            let mut changed = false;
            for index in 0..self.steps.len() {
                let id = &self.steps[index].spec.id;
                let children: Vec<_> = self
                    .steps
                    .iter()
                    .filter(|step| step.spec.parent.as_deref() == Some(id))
                    .map(|step| step.state)
                    .collect();
                if children.is_empty() {
                    continue;
                }
                let state = if children.iter().all(|state| *state == TaskState::Completed) {
                    TaskState::Completed
                } else if children.contains(&TaskState::Running) {
                    TaskState::Running
                } else if children.contains(&TaskState::Failed) {
                    TaskState::Failed
                } else if children.contains(&TaskState::Blocked) {
                    TaskState::Blocked
                } else if children.contains(&TaskState::Pending) {
                    TaskState::Pending
                } else {
                    TaskState::Cancelled
                };
                changed |= self.steps[index].state != state;
                self.steps[index].state = state;
            }
            if !changed {
                break;
            }
        }
    }

    pub fn finish_execution(&mut self, cancelled: bool, deadline: bool) {
        let groups: HashSet<_> = self
            .steps
            .iter()
            .filter_map(|step| step.spec.parent.clone())
            .collect();
        for step in &mut self.steps {
            if !groups.contains(&step.spec.id) && step.state == TaskState::Pending {
                step.state = if cancelled {
                    TaskState::Cancelled
                } else {
                    TaskState::Blocked
                };
                step.error = Some(
                    if cancelled {
                        "cancelled"
                    } else if deadline {
                        "execution_deadline"
                    } else {
                        "dependency_not_completed"
                    }
                    .into(),
                );
            }
        }
        self.refresh_groups();
        self.state = if self
            .steps
            .iter()
            .all(|step| step.state == TaskState::Completed)
        {
            TaskState::Completed
        } else if cancelled {
            TaskState::Cancelled
        } else if self
            .steps
            .iter()
            .any(|step| step.state == TaskState::Failed)
        {
            TaskState::Failed
        } else {
            TaskState::Blocked
        };
    }
}

fn text(value: &str, max: usize) -> bool {
    !value.trim().is_empty() && value.len() <= max && !value.contains('\0')
}
fn key(value: &str) -> bool {
    text(value, 64)
        && value
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-'))
}

impl PlanDraft {
    pub fn validate(&self) -> Result<()> {
        if !text(&self.title, 200)
            || !text(&self.objective, 8192)
            || !text(&self.conversation_id, 64)
            || !text(&self.profile_id, 128)
            || !(1..=32).contains(&self.limits.max_steps)
            || !(1..=3).contains(&self.limits.max_attempts)
            || !(10..=1800).contains(&self.limits.max_seconds)
            || !(5..=1800).contains(&self.limits.idle_seconds)
            || self.steps.is_empty()
            || self.steps.len() > self.limits.max_steps
        {
            return Err(StoreError::Invalid);
        }
        let by_id: HashMap<_, _> = self
            .steps
            .iter()
            .map(|step| (step.id.as_str(), step))
            .collect();
        if by_id.len() != self.steps.len() {
            return Err(StoreError::Invalid);
        }
        let parents: HashSet<_> = self
            .steps
            .iter()
            .filter_map(|step| step.parent.as_deref())
            .collect();
        for step in &self.steps {
            if !key(&step.id)
                || !text(&step.title, 200)
                || !text(&step.instruction, 2048)
                || step
                    .parent
                    .as_ref()
                    .is_some_and(|parent| !by_id.contains_key(parent.as_str()))
                || step.required_tool.as_ref().is_some_and(|name| !key(name))
                || step.dependencies.len() > self.steps.len()
                || step.dependencies.iter().collect::<HashSet<_>>().len() != step.dependencies.len()
                || step
                    .dependencies
                    .iter()
                    .any(|id| !by_id.contains_key(id.as_str()) || parents.contains(id.as_str()))
                || (parents.contains(step.id.as_str())
                    && (!step.dependencies.is_empty() || step.required_tool.is_some()))
            {
                return Err(StoreError::Invalid);
            }
            let mut seen = HashSet::new();
            let mut current = Some(step.id.as_str());
            while let Some(id) = current {
                if !seen.insert(id) {
                    return Err(StoreError::Invalid);
                }
                current = by_id[id].parent.as_deref();
            }
        }
        // A dependency must be an executable leaf; topological elimination rejects cycles.
        let mut visited = HashSet::new();
        while visited.len() < self.steps.len() {
            let before = visited.len();
            for step in &self.steps {
                if step
                    .dependencies
                    .iter()
                    .all(|dependency| visited.contains(dependency.as_str()))
                {
                    visited.insert(step.id.as_str());
                }
            }
            if visited.len() == before {
                return Err(StoreError::Invalid);
            }
        }
        Ok(())
    }
}

fn decode(value: &str) -> Result<AgentPlan> {
    serde_json::from_str(value).map_err(|_| StoreError::Database)
}
fn encode(plan: &AgentPlan) -> Result<String> {
    serde_json::to_string(plan).map_err(|_| StoreError::Database)
}

fn load(tx: &Connection, workspace: &str, id: &str) -> Result<AgentPlan> {
    let data: String = tx.query_row("SELECT orchestration FROM project_tasks WHERE workspace_id=?1 AND id=?2 AND orchestration IS NOT NULL", params![workspace,id], |row| row.get(0)).optional()?.ok_or(StoreError::NotFound)?;
    decode(&data)
}

fn event(
    tx: &Transaction<'_>,
    workspace: &str,
    plan: &AgentPlan,
    kind: &str,
    step: Option<&str>,
    snapshot: &str,
) -> Result<()> {
    tx.execute("INSERT INTO agent_plan_revisions(plan_id,workspace_id,revision,kind,step_id,snapshot,created_at) VALUES(?1,?2,?3,?4,?5,?6,?7)",params![plan.id,workspace,plan.revision,kind,step,snapshot,plan.updated_at])?;
    Ok(())
}

fn save(
    tx: &Transaction<'_>,
    workspace: &str,
    plan: &mut AgentPlan,
    kind: &str,
    step: Option<&str>,
) -> Result<()> {
    let previous = plan.revision;
    plan.revision += 1;
    plan.updated_at = now();
    let snapshot = encode(plan)?;
    let updated = tx.execute("UPDATE project_tasks SET title=?1,plan=?2,revision=?3,updated_at=?4,orchestration=?5 WHERE id=?6 AND workspace_id=?7 AND revision=?8",params![plan.title,plan.objective,plan.revision,plan.updated_at,snapshot,plan.id,workspace,previous])?;
    if updated != 1 {
        return Err(StoreError::Conflict);
    }
    event(tx, workspace, plan, kind, step, &snapshot)
}

impl Store {
    /// Only actual completed Core tool requests can satisfy a tool-backed step.
    pub fn agent_tool_receipt(&self, turn: &str, name: &str) -> Result<Option<String>> {
        let db = self.db()?;
        let mut query = db.prepare("SELECT id,status FROM tool_requests WHERE workspace_id=?1 AND turn_id=?2 AND name=?3 ORDER BY rowid")?;
        let requests = query
            .query_map(params![self.workspace_id(), turn, name], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        // Read-only memory lookups use no approval row. Bind only the actual
        // successful dispatch, not provider text or a model-supplied call ID.
        if requests.is_empty() && matches!(name, "memory_search" | "memory_get" | "memory_list") {
            return Ok(db.query_row("SELECT e.turn_id||':'||MIN(e.ordinal) FROM execution_evidence e JOIN turns t ON t.id=e.turn_id JOIN conversations c ON c.id=t.conversation_id WHERE e.turn_id=?1 AND e.operation=?2 AND c.workspace_id=?3 AND c.deleted_at IS NULL AND json_type(e.result,'$.error') IS NULL AND json_type(e.result)='object' AND COALESCE(json_extract(e.result,'$.success'),1)=1 HAVING COUNT(*)=1",params![turn,name,self.workspace_id()],|r|r.get(0)).optional()?);
        }
        Ok(match requests.as_slice() {
            [(id, status)] if status == "completed" => Some(id.clone()),
            _ => None,
        })
    }
    pub fn create_agent_plan(
        &self,
        draft: PlanDraft,
        source_turn: Option<&str>,
    ) -> Result<AgentPlan> {
        draft.validate()?;
        let mut db = self.db()?;
        let tx = db.transaction()?;
        let allowed: bool = tx.query_row("SELECT EXISTS(SELECT 1 FROM conversations WHERE id=?1 AND workspace_id=?2 AND deleted_at IS NULL)",params![draft.conversation_id,self.workspace_id()],|row| row.get(0))?;
        if !allowed {
            return Err(StoreError::NotFound);
        }
        if let Some(turn) = source_turn {
            let matches: bool = tx.query_row(
                "SELECT EXISTS(SELECT 1 FROM turns WHERE id=?1 AND conversation_id=?2)",
                params![turn, draft.conversation_id],
                |row| row.get(0),
            )?;
            if !matches {
                return Err(StoreError::NotFound);
            }
            let existing: Option<String> = tx.query_row("SELECT orchestration FROM project_tasks WHERE workspace_id=?1 AND json_extract(orchestration,'$.source_turn_id')=?2",params![self.workspace_id(),turn],|row|row.get(0)).optional()?;
            if let Some(snapshot) = existing {
                return decode(&snapshot);
            }
        }
        let mut plan = AgentPlan {
            id: Uuid::new_v4().to_string(),
            title: draft.title,
            objective: draft.objective,
            conversation_id: draft.conversation_id,
            profile_id: draft.profile_id,
            source_turn_id: source_turn.map(str::to_owned),
            last_proposal_turn_id: source_turn.map(str::to_owned),
            legacy_plan: None,
            revision: 1,
            state: TaskState::Pending,
            steps: draft.steps.into_iter().map(Step::from).collect(),
            limits: draft.limits,
            elapsed_ms: 0,
            checkpoint: None,
            restored_revision: None,
            updated_at: now(),
        };
        if let Some(existing) = draft.existing_task {
            let previous: String = tx.query_row("SELECT plan FROM project_tasks WHERE workspace_id=?1 AND id=?2 AND revision=?3 AND orchestration IS NULL",params![self.workspace_id(),existing.id,existing.revision],|row|row.get(0)).optional()?.ok_or(StoreError::Conflict)?;
            plan.id = existing.id;
            plan.revision = existing.revision;
            plan.legacy_plan = Some(previous);
            save(&tx, self.workspace_id(), &mut plan, "adopted", None)?;
        } else {
            let snapshot = encode(&plan)?;
            tx.execute("INSERT INTO project_tasks(id,workspace_id,title,plan,revision,created_at,updated_at,orchestration) VALUES(?1,?2,?3,?4,1,?5,?5,?6)",params![plan.id,self.workspace_id(),plan.title,plan.objective,plan.updated_at,snapshot])?;
            event(&tx, self.workspace_id(), &plan, "created", None, &snapshot)?;
        }
        tx.commit()?;
        Ok(plan)
    }

    pub fn agent_plan(&self, id: &str) -> Result<AgentPlan> {
        let db = self.db()?;
        load(&db, self.workspace_id(), id)
    }

    pub fn agent_plans(&self) -> Result<Vec<AgentPlan>> {
        let db = self.db()?;
        let mut query = db.prepare("SELECT orchestration FROM project_tasks WHERE workspace_id=?1 AND orchestration IS NOT NULL ORDER BY updated_at DESC,id LIMIT 100")?;
        query
            .query_map([self.workspace_id()], |row| row.get::<_, String>(0))?
            .map(|row| decode(&row?))
            .collect()
    }

    pub fn agent_plans_for_conversation(&self, conversation: &str) -> Result<Vec<AgentPlan>> {
        let db = self.db()?;
        let mut query=db.prepare("SELECT orchestration FROM project_tasks WHERE workspace_id=?1 AND json_extract(orchestration,'$.conversation_id')=?2 ORDER BY updated_at DESC,id LIMIT 100")?;
        query
            .query_map(params![self.workspace_id(), conversation], |row| {
                row.get::<_, String>(0)
            })?
            .map(|row| decode(&row?))
            .collect()
    }

    pub fn agent_events(&self, id: &str, after: i64) -> Result<Vec<PlanEvent>> {
        let db = self.db()?;
        load(&db, self.workspace_id(), id)?;
        let mut query = db.prepare("SELECT revision,kind,step_id,snapshot,created_at FROM agent_plan_revisions WHERE workspace_id=?1 AND plan_id=?2 AND revision>?3 ORDER BY revision LIMIT 100")?;
        query
            .query_map(params![self.workspace_id(), id, after], |row| {
                Ok((
                    row.get(0)?,
                    row.get(1)?,
                    row.get(2)?,
                    row.get::<_, String>(3)?,
                    row.get(4)?,
                ))
            })?
            .map(|row| {
                let (revision, kind, step_id, snapshot, created_at) = row?;
                Ok(PlanEvent {
                    revision,
                    kind,
                    step_id,
                    created_at,
                    plan: decode(&snapshot)?,
                })
            })
            .collect()
    }

    pub fn replan_agent(&self, id: &str, revision: i64, draft: PlanDraft) -> Result<AgentPlan> {
        self.replan_agent_from_turn(id, revision, draft, None)
    }

    pub fn replan_agent_from_turn(
        &self,
        id: &str,
        revision: i64,
        draft: PlanDraft,
        source_turn: Option<&str>,
    ) -> Result<AgentPlan> {
        draft.validate()?;
        if let Some(turn) = source_turn
            && self.turn(turn)?.conversation_id != draft.conversation_id
        {
            return Err(StoreError::NotFound);
        }
        self.change_agent_plan(id, revision, "replanned", None, |plan| {
            if plan.state == TaskState::Running
                || draft.existing_task.is_some()
                || plan.conversation_id != draft.conversation_id
                || plan.profile_id != draft.profile_id
            {
                return Err(StoreError::Conflict);
            }
            if source_turn.is_some() && plan.last_proposal_turn_id.as_deref() == source_turn {
                return Err(StoreError::Conflict);
            }
            if plan.title == draft.title
                && plan.objective == draft.objective
                && plan.limits == draft.limits
                && plan
                    .steps
                    .iter()
                    .map(|step| &step.spec)
                    .eq(draft.steps.iter())
            {
                return Err(StoreError::Conflict);
            }
            for previous in &plan.steps {
                if previous.attempts > 0
                    && draft
                        .steps
                        .iter()
                        .any(|step| step.parent.as_deref() == Some(&previous.spec.id))
                {
                    return Err(StoreError::Conflict);
                }
                if previous.attempts > 0 && !draft.steps.iter().any(|step| step == &previous.spec) {
                    // A revised plan may discard an abandoned read-only attempt, but cannot
                    // repurpose its ID or silently discard completion/uncertain action evidence.
                    if previous.state == TaskState::Completed
                        || previous.spec.required_tool.is_some()
                        || previous.error.as_deref() == Some("execution_state_unknown")
                        || draft.steps.iter().any(|step| step.id == previous.spec.id)
                    {
                        return Err(StoreError::Conflict);
                    }
                }
            }
            let old = std::mem::take(&mut plan.steps);
            plan.steps = draft
                .steps
                .into_iter()
                .map(|spec| {
                    old.iter()
                        .find(|step| step.spec == spec && step.attempts > 0)
                        .cloned()
                        .unwrap_or_else(|| Step::from(spec))
                })
                .collect();
            plan.title = draft.title;
            plan.objective = draft.objective;
            plan.limits = draft.limits;
            plan.last_proposal_turn_id = source_turn.map(str::to_owned);
            plan.refresh_groups();
            plan.state = if plan
                .steps
                .iter()
                .all(|step| step.state == TaskState::Completed)
            {
                TaskState::Completed
            } else if plan.ready_step().is_some() {
                TaskState::Pending
            } else {
                TaskState::Blocked
            };
            Ok(())
        })
    }

    /// Core-authorized state transitions share one optimistic transaction and revision ledger.
    pub fn change_agent_plan(
        &self,
        id: &str,
        revision: i64,
        kind: &str,
        step: Option<&str>,
        change: impl FnOnce(&mut AgentPlan) -> Result<()>,
    ) -> Result<AgentPlan> {
        let mut db = self.db()?;
        let tx = db.transaction()?;
        let mut plan = load(&tx, self.workspace_id(), id)?;
        if plan.revision != revision {
            return Err(StoreError::Conflict);
        }
        let pending = plan
            .steps
            .iter()
            .filter(|s| s.error.as_deref() == Some("permission_review_required"))
            .filter_map(|s| Some((s.spec.id.clone(), s.request_id.clone()?, s.turn_id.clone()?)))
            .collect::<Vec<_>>();
        let was_running = plan.state == TaskState::Running;
        change(&mut plan)?;
        for (step, op, turn) in pending {
            let renewed = plan
                .steps
                .iter()
                .any(|s| s.spec.id == step && s.state == TaskState::Pending);
            if !renewed {
                continue;
            }
            if kind != "checkpoint_restored" {
                return Err(StoreError::Conflict);
            }
            let retired = tx.execute(
                "UPDATE tool_requests SET status='cancelled',arguments=NULL,nonce=''
                 WHERE workspace_id=?1 AND id=?2 AND turn_id=?3 AND status='pending'
                   AND NOT EXISTS(SELECT 1 FROM tool_requests t WHERE t.turn_id=?3 AND t.id<>?2)",
                params![self.workspace_id(), op, turn],
            )?;
            if retired != 1 {
                return Err(StoreError::Conflict);
            }
        }
        if !was_running && plan.state == TaskState::Running {
            if !crate::store::visible(&tx, &plan.conversation_id, self.workspace_id())? {
                return Err(StoreError::NotFound);
            }
            let busy:bool=tx.query_row("SELECT EXISTS(SELECT 1 FROM turns WHERE conversation_id=?1 AND status='partial') OR EXISTS(SELECT 1 FROM project_tasks WHERE workspace_id=?2 AND json_extract(orchestration,'$.conversation_id')=?1 AND json_extract(orchestration,'$.state')='running')",params![plan.conversation_id,self.workspace_id()],|row|row.get(0))?;
            if busy {
                return Err(StoreError::Conflict);
            }
        }
        save(&tx, self.workspace_id(), &mut plan, kind, step)?;
        tx.commit()?;
        Ok(plan)
    }
}

/// Reconcile the narrow crash window between turn commit and task revision. Never run a tool here.
pub(crate) fn recover_interrupted_plans(db: &mut Connection) -> Result<()> {
    let plans = {
        let mut query = db.prepare(
            "SELECT workspace_id,orchestration FROM project_tasks WHERE orchestration IS NOT NULL",
        )?;
        query
            .query_map([], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?
    };
    let tx = db.transaction()?;
    for (workspace, snapshot) in plans {
        let mut plan = decode(&snapshot)?;
        if plan.state == TaskState::Running {
            plan.state = TaskState::Blocked;
            // Do not refund the interrupted active interval or charge offline time.
            let boundary:i64=tx.query_row("SELECT COALESCE(MAX(created_at),0) FROM agent_plan_revisions WHERE plan_id=?1 AND workspace_id=?2 AND kind IN ('execution_started','checkpoint_restored','step_finished','retry_scheduled')",params![plan.id,workspace],|row|row.get(0))?;
            if boundary > 0 {
                plan.elapsed_ms = plan.elapsed_ms.saturating_add(
                    (plan.updated_at.saturating_sub(boundary).max(0) as u64).saturating_mul(1000),
                );
            }
            let groups: HashSet<_> = plan
                .steps
                .iter()
                .filter_map(|s| s.spec.parent.clone())
                .collect();
            for step in &mut plan.steps {
                if step.state == TaskState::Running && !groups.contains(&step.spec.id) {
                    step.state = TaskState::Blocked;
                    step.error = Some("core_restarted".into());
                    if let Some(id) = &step.turn_id {
                        let committed:bool=tx.query_row("SELECT EXISTS(SELECT 1 FROM turns t JOIN messages m ON m.id=t.assistant_message_id JOIN conversations c ON c.id=t.conversation_id WHERE t.id=?1 AND t.conversation_id=?2 AND c.workspace_id=?3 AND t.status='committed' AND trim(m.text)<>'' AND c.deleted_at IS NULL)",params![id,plan.conversation_id,workspace],|r|r.get(0))?;
                        let mut q=tx.prepare("SELECT id,name,status FROM tool_requests WHERE turn_id=?1 AND workspace_id=?2")?;
                        let ops = q
                            .query_map(params![id, workspace], |r| {
                                Ok((
                                    r.get::<_, String>(0)?,
                                    r.get::<_, String>(1)?,
                                    r.get::<_, String>(2)?,
                                ))
                            })?
                            .collect::<rusqlite::Result<Vec<_>>>()?;
                        let read_receipt: Option<String> = if ops.is_empty()
                            && let Some(name) = step.spec.required_tool.as_deref()
                            && matches!(name, "memory_list" | "memory_search" | "memory_get")
                        {
                            tx.query_row("SELECT turn_id||':'||MIN(ordinal) FROM execution_evidence WHERE turn_id=?1 AND operation=?2 AND json_type(result,'$.error') IS NULL AND json_type(result)='object' AND COALESCE(json_extract(result,'$.success'),1)=1 HAVING COUNT(*)=1",params![id,name],|r|r.get(0)).optional()?
                        } else {
                            None
                        };
                        if let Some(request) = read_receipt {
                            step.request_id = Some(request);
                            step.error = Some("receipt_needs_review".into());
                            if committed {
                                step.state = TaskState::Completed;
                                step.error = None;
                            }
                        } else if let [(request, name, status)] = ops.as_slice() {
                            step.request_id = Some(request.clone());
                            if status == "pending" {
                                step.error = Some("permission_review_required".into());
                            } else if status == "completed"
                                && step.spec.required_tool.as_ref() == Some(name)
                            {
                                // The original receipt proves the operation, never a missing model reply.
                                step.error = Some("receipt_needs_review".into());
                                if committed {
                                    step.state = TaskState::Completed;
                                    step.error = None;
                                }
                            } else {
                                step.error = Some("execution_state_unknown".into());
                            }
                        } else if !ops.is_empty() {
                            step.error = Some("execution_state_unknown".into());
                        } else if committed && step.spec.required_tool.is_none() {
                            step.state = TaskState::Completed;
                            step.error = None;
                        }
                    }
                }
            }
            plan.refresh_groups();
            if plan.steps.iter().all(|s| s.state == TaskState::Completed) {
                plan.state = TaskState::Completed;
            }
            save(&tx, &workspace, &mut plan, "interrupted", None)?;
        }
    }
    tx.commit()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn spec(id: &str, parent: Option<&str>, deps: &[&str]) -> StepSpec {
        StepSpec {
            id: id.into(),
            title: id.into(),
            instruction: "Synthetic task".into(),
            parent: parent.map(str::to_owned),
            dependencies: deps.iter().map(|s| s.to_string()).collect(),
            required_tool: None,
        }
    }
    fn draft(conversation: &str) -> PlanDraft {
        PlanDraft {
            title: "Synthetic plan".into(),
            objective: "Prepare synthetic report".into(),
            conversation_id: conversation.into(),
            profile_id: "mock".into(),
            steps: vec![
                spec("group", None, &[]),
                spec("read", Some("group"), &[]),
                spec("write", Some("group"), &["read"]),
            ],
            limits: Limits::default(),
            existing_task: None,
        }
    }
    #[test]
    fn restart_reconciles_real_receipts_and_preserves_pending_review() {
        for status in ["completed", "pending", "executing"] {
            let dir = tempfile::tempdir().unwrap();
            let path = dir.path().join("recover.sqlite");
            let store = Store::open(&path).unwrap();
            let c = store.create_conversation("Synthetic", "mock").unwrap();
            let mut input = draft(&c.id);
            input.steps = vec![spec("op", None, &[])];
            input.steps[0].required_tool = Some("memory_create".into());
            let plan = store.create_agent_plan(input, None).unwrap();
            let id = Uuid::new_v4().to_string();
            store
                .change_agent_plan(&plan.id, 1, "step_started", Some("op"), |plan| {
                    plan.state = TaskState::Running;
                    let step = &mut plan.steps[0];
                    step.state = TaskState::Running;
                    step.attempts = 1;
                    step.turn_id = Some(id.clone());
                    Ok(())
                })
                .unwrap();
            store
                .begin_agent_step(
                    &c.id,
                    &crate::store::NewTurn {
                        client_message_id: id.clone(),
                        profile_id: "mock".into(),
                        text: "Synthetic".into(),
                        attachment_ids: vec![],
                        retry_of: None,
                    },
                )
                .unwrap();
            let op = store
                .propose_tool(
                    &id,
                    "memory_create",
                    &serde_json::json!({"text":"Synthetic"}),
                )
                .unwrap();
            if status != "pending" {
                store
                    .db()
                    .unwrap()
                    .execute(
                        "UPDATE tool_requests SET status='executing' WHERE id=?1",
                        [&op.id],
                    )
                    .unwrap();
            }
            if status == "completed" {
                store.finish_tool(&op.id, "completed", "verified").unwrap();
                store.finish(&id, "committed", "Verified", None).unwrap();
            }
            drop(store);
            let db = Store::open(&path).unwrap();
            let recovered = db.agent_plan(&plan.id).unwrap();
            assert_eq!(
                recovered.steps[0].request_id.as_deref(),
                Some(op.id.as_str())
            );
            assert_eq!(
                recovered.state == TaskState::Completed,
                status == "completed"
            );
            assert!(recovered.ready_step().is_none());
            assert!(db.claim_tool(&op.id).is_err());
            if status == "pending" {
                assert!(
                    db.change_agent_plan(
                        &plan.id,
                        recovered.revision,
                        "checkpoint_restored",
                        None,
                        |p| p.restore(None)
                    )
                    .is_err()
                );
                let next = db
                    .change_agent_plan(
                        &plan.id,
                        recovered.revision,
                        "checkpoint_restored",
                        None,
                        |p| {
                            p.reauthorize(&op.id)?;
                            p.restore(None)
                        },
                    )
                    .unwrap();
                assert_eq!(next.steps[0].state, TaskState::Pending);
                assert!(db.claim_tool(&op.id).is_err());
                assert_eq!(db.tool_request(&op.id).unwrap().status, "cancelled");
                continue;
            }
            assert!(recovered.clone().reauthorize(&op.id).is_err());
            assert_eq!(
                db.tool_request(&op.id).unwrap().status,
                if status == "executing" {
                    "unknown"
                } else {
                    status
                }
            );
        }
    }

    #[test]
    fn graph_rejects_cycles_and_unknown_references() {
        let mut plan = draft("conversation");
        assert!(plan.validate().is_ok());
        plan.steps[1].dependencies = vec!["write".into()];
        assert!(plan.validate().is_err());
        plan.steps[1].dependencies.clear();
        plan.steps[0].parent = Some("read".into());
        assert!(plan.validate().is_err());
        plan.steps[0].parent = None;
        plan.steps[2].dependencies = vec!["other".into()];
        assert!(plan.validate().is_err());
    }
    #[test]
    fn plan_lease_protects_conversation_and_completed_leaf_evidence() {
        let store = Store::memory().unwrap();
        let conversation = store.create_conversation("Synthetic", "mock").unwrap();
        let mut input = draft(&conversation.id);
        input.steps = vec![spec("single", None, &[])];
        let first = store.create_agent_plan(input.clone(), None).unwrap();
        let second = store.create_agent_plan(input.clone(), None).unwrap();
        let claim = |plan: &mut AgentPlan| {
            plan.state = TaskState::Running;
            Ok(())
        };
        let running = store
            .change_agent_plan(&first.id, first.revision, "execution_started", None, claim)
            .unwrap();
        assert!(
            store
                .change_agent_plan(
                    &second.id,
                    second.revision,
                    "execution_started",
                    None,
                    claim
                )
                .is_err()
        );
        assert!(store.delete_conversation(&conversation.id).is_err());
        let message = crate::store::NewTurn {
            client_message_id: Uuid::new_v4().to_string(),
            profile_id: "mock".into(),
            text: "Synthetic".into(),
            retry_of: None,
            attachment_ids: vec![],
        };
        assert!(store.begin(&conversation.id, &message).is_err());
        assert!(store.begin_agent_step(&conversation.id, &message).is_err());
        let completed = store
            .change_agent_plan(
                &first.id,
                running.revision,
                "fixture_completed",
                Some("single"),
                |plan| {
                    plan.steps[0].attempts = 1;
                    plan.steps[0].state = TaskState::Completed;
                    plan.steps[0].turn_id = Some(message.client_message_id.clone());
                    plan.state = TaskState::Completed;
                    Ok(())
                },
            )
            .unwrap();
        assert!(
            store
                .replan_agent(&first.id, completed.revision, input.clone())
                .is_err()
        );
        input.steps.push(spec("unrelated", Some("single"), &[]));
        assert!(
            store
                .replan_agent(&first.id, completed.revision, input)
                .is_err()
        );
        assert_eq!(store.agent_plan(&first.id).unwrap(), completed);
    }

    #[test]
    fn durable_scoped_plan_and_revision_recovery() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("agent.sqlite");
        let store = Store::open(&path).unwrap();
        let conversation = store.create_conversation("Synthetic", "mock").unwrap();
        let plan = store
            .create_agent_plan(draft(&conversation.id), None)
            .unwrap();
        let other = store.create_workspace("project", "Other").unwrap();
        let other = store.for_workspace(&other.id).unwrap();
        assert!(other.agent_plan(&plan.id).is_err());
        assert!(other.agent_events(&plan.id, 0).is_err());
        assert!(
            other
                .create_agent_plan(draft(&conversation.id), None)
                .is_err()
        );
        let running = store
            .change_agent_plan(&plan.id, 1, "running", Some("read"), |plan| {
                plan.state = TaskState::Running;
                plan.steps[1].state = TaskState::Running;
                plan.steps[1].attempts = 1;
                Ok(())
            })
            .unwrap();
        assert!(
            store
                .replan_agent(&plan.id, 1, draft(&conversation.id))
                .is_err()
        );
        drop(other);
        drop(store);
        let reopened = Store::open(&path).unwrap();
        let recovered = reopened.agent_plan(&plan.id).unwrap();
        assert_eq!(recovered.state, TaskState::Blocked);
        assert_eq!(recovered.steps[1].error.as_deref(), Some("core_restarted"));
        assert_eq!(recovered.revision, running.revision + 1);
        assert_eq!(reopened.agent_events(&plan.id, 0).unwrap().len(), 3);
    }

    #[test]
    fn migration_preserves_and_adopts_legacy_project_task() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("legacy.sqlite");
        let store = Store::open(&path).unwrap();
        let project = store
            .create_workspace("project", "Synthetic project")
            .unwrap();
        let scoped = store.for_workspace(&project.id).unwrap();
        let legacy = scoped
            .create_project_task(&crate::project::TaskInput {
                title: "Legacy task".into(),
                plan: "Original plan text".into(),
            })
            .unwrap();
        let conversation = scoped.create_conversation("Synthetic", "mock").unwrap();
        drop(scoped);
        drop(store);
        let db = Connection::open(&path).unwrap();
        db.execute_batch("DROP TABLE agent_plan_revisions; ALTER TABLE project_tasks DROP COLUMN orchestration; PRAGMA user_version=15;").unwrap();
        drop(db);
        let store = Store::open(&path).unwrap();
        let scoped = store.for_workspace(&project.id).unwrap();
        assert_eq!(scoped.project_tasks().unwrap()[0].plan, legacy.plan);
        let mut input = draft(&conversation.id);
        input.existing_task = Some(ExistingTask {
            id: legacy.id.clone(),
            revision: legacy.revision,
        });
        let plan = scoped.create_agent_plan(input, None).unwrap();
        assert_eq!(plan.id, legacy.id);
        assert_eq!(plan.legacy_plan.as_deref(), Some("Original plan text"));
        assert_eq!(scoped.project_tasks().unwrap().len(), 1);
        assert_eq!(scoped.agent_events(&plan.id, 0).unwrap()[0].kind, "adopted");
        assert!(
            scoped
                .update_project_task(
                    &plan.id,
                    plan.revision,
                    &crate::project::TaskInput {
                        title: "Overwritten".into(),
                        plan: String::new()
                    }
                )
                .is_err()
        );
    }
}
