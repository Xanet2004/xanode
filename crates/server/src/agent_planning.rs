//! Conditional task proposals. Planning metadata never authorizes task execution.
use crate::chat::Chat;
use serde::Deserialize;
use serde_json::{Value, json};
use xanode_core::{
    agent::{ExistingTask, Limits, PlanDraft, StepSpec},
    store::{StoreError, Turn},
    tools::ToolCall,
};

pub(crate) fn progress_report(plans: &[xanode_core::agent::AgentPlan]) -> String {
    use xanode_core::agent::TaskState;
    let Some(plan) = plans.iter().min_by_key(|p| match p.state {
        TaskState::Running => 0,
        TaskState::Blocked | TaskState::Failed | TaskState::Paused => 1,
        TaskState::Pending => 2,
        _ => 3,
    }) else {
        return "Core: no saved plan in this conversation.".into();
    };
    let leaves = plan.steps.iter().filter(|step| {
        !plan
            .steps
            .iter()
            .any(|other| other.spec.parent.as_deref() == Some(&step.spec.id))
    });
    let total = leaves.clone().count();
    let done = leaves
        .clone()
        .filter(|step| step.state == TaskState::Completed)
        .count();
    let mut report = format!("Core: {done}/{total} completed. {}", plan.title);
    if plan.state == TaskState::Pending {
        report.push_str(
            "\nSelect Run plan once in Agent tasks. The Core updates progress after each step.",
        );
    }
    for step in leaves {
        report.push_str(&format!("\n- {:?}: {}", step.state, step.spec.title));
    }
    report
}

pub(crate) fn save_previous(text: &str) -> bool {
    let command = text.trim().trim_end_matches(['.', '!']).to_lowercase();
    let command = command.strip_prefix("quiero que ").unwrap_or(&command);
    let Some(rest) = command
        .strip_prefix("pongas ")
        .or_else(|| command.strip_prefix("pon "))
        .or_else(|| command.strip_prefix("guarda "))
    else {
        return false;
    };
    let Some((source, destination)) = rest.split_once(" en ") else {
        return false;
    };
    matches!(
        source,
        "esos tasks"
            | "esas tareas"
            | "estos tasks"
            | "estas tareas"
            | "esos pasos"
            | "estos pasos"
            | "el plan anterior"
            | "el plan"
    ) && matches!(
        destination,
        "la interfaz de xanode"
            | "las agent tasks"
            | "agent tasks"
            | "xanode"
            | "la lista de tareas"
    )
}

pub(crate) fn explicit_tasks(text: &str) -> bool {
    text.to_lowercase()
        .split(['.', '!', '?', ';', '\n'])
        .any(|line| {
            let words: Vec<_> = line
                .split(|c: char| !c.is_alphabetic())
                .filter(|w| !w.is_empty())
                .collect();
            (words.windows(2).any(|p| p == ["agent", "tasks"]) || line.contains("lista de tareas"))
                && words.iter().any(|w| {
                    matches!(
                        *w,
                        "ponlo"
                            | "ponlos"
                            | "ponlas"
                            | "pon"
                            | "apunta"
                            | "guarda"
                            | "crea"
                            | "anota"
                            | "registra"
                            | "add"
                            | "put"
                            | "save"
                            | "create"
                            | "record"
                    )
                })
                && !words
                    .iter()
                    .any(|w| matches!(*w, "no" | "never" | "not" | "don" | "sin"))
        })
}

// Some local providers print the checklist arguments instead of calling the tool.
// Accept one complete, unambiguous draft. Never dispatch model-supplied tool names.
fn reply_checklist(text: &str) -> Option<Checklist> {
    if text.len() > 32 * 1024 {
        return None;
    }
    let text = text.trim();
    if text.starts_with('{') {
        return serde_json::from_str(text).ok();
    }
    let mut lines = text.lines();
    let mut found = None;
    while let Some(line) = lines.next() {
        let line = line.trim();
        if line.starts_with("~~~") || line.starts_with("\x60\x60\x60") {
            let (fence, language) = line.split_at(3);
            if found.is_some()
                || !matches!(language.trim().to_ascii_lowercase().as_str(), "" | "json")
            {
                return None;
            }
            let mut body = String::new();
            loop {
                let next = lines.next()?;
                if next.trim() == fence {
                    break;
                }
                body.push_str(next);
                body.push('\n');
            }
            found = Some(serde_json::from_str(&body).ok()?);
        }
    }
    found
}

pub(crate) fn from_reply(text: &str, require_groups: bool) -> Option<(ToolCall, bool)> {
    if !require_groups
        && text.trim().starts_with('{')
        && let Ok(proposal) = serde_json::from_str::<Proposal>(text)
        && proposal.existing_task.is_none()
        && proposal
            .steps
            .iter()
            .all(|step| step.required_tool.is_none())
    {
        return Some((
            ToolCall {
                id: "draft".into(),
                name: "agent_plan".into(),
                arguments: json!({"title":proposal.title,"objective":proposal.objective,"steps":proposal.steps}),
            },
            false,
        ));
    }
    if let Some(input) = reply_checklist(text) {
        return Some((
            ToolCall {
                id: "checklist".into(),
                name: "agent_plan".into(),
                arguments: serde_json::to_value(input).ok()?,
            },
            true,
        ));
    }
    // Never salvage individual numbered lines from malformed or ambiguous JSON.
    if text.trim_start().starts_with('{') || text.contains("\"subtasks\"") {
        return None;
    }
    let call = outline(text)?;
    if require_groups
        && !call.arguments["steps"]
            .as_array()?
            .iter()
            .any(|s| s["parent"].is_string())
    {
        return None;
    }
    Some((call, false))
}

// Import only a bounded, ordered text checklist. Never infer tools or completion.
fn outline(text: &str) -> Option<ToolCall> {
    let mut hierarchy = Vec::new();
    let mut groups = Vec::new();
    let mut items = Vec::new();
    let mut fenced = false;
    for raw in text.lines() {
        let line = raw.trim_start_matches([' ', '#', '*', '-', '\t']);
        if line.starts_with("\x60\x60\x60") || line.starts_with("~~~") {
            fenced = !fenced;
            continue;
        }
        if fenced {
            continue;
        }
        let lower = line.to_lowercase();
        let group = lower.starts_with("fase ") || lower.starts_with("phase ");
        let numbered = lower.starts_with("paso ") || lower.starts_with("step ") || group;
        let body = if numbered {
            line.split_once(' ')?.1
        } else {
            line
        };
        let Some(n) = body.find(|c: char| !c.is_ascii_digit() && c != '.') else {
            continue;
        };
        if n == 0
            || !body.starts_with(|c: char| c.is_ascii_digit())
            || (!numbered
                && !body[..n].ends_with('.')
                && !body[n..].starts_with(')')
                && !(body[..n].contains('.') && body[n..].starts_with(' ')))
        {
            continue;
        }
        let label = body[n..]
            .trim_start_matches([' ', ':', '-', ')', '*', '\u{2013}'])
            .trim_end_matches(['*', ':', ' ']);
        if label.is_empty() {
            continue;
        }
        let code = body[..n].trim_end_matches('.');
        if !group
            && code
                .split('.')
                .all(|segment| segment.parse::<u32>().is_ok_and(|v| v > 0))
        {
            hierarchy.push((code, label));
        }
        let list = if group { &mut groups } else { &mut items };
        if !list.contains(&label) {
            list.push(label);
        }
    }
    let limit = Limits::default().max_steps;
    let labels = if items.len() >= 2 && items.len() <= limit {
        items
    } else {
        groups
    };
    if !(2..=limit).contains(&labels.len()) {
        return None;
    }
    let mut steps = Vec::new();
    if hierarchy.iter().any(|(number, _)| number.contains('.'))
        && hierarchy.iter().any(|(number, _)| !number.contains('.'))
    {
        if hierarchy.len() > limit {
            return None;
        }
        let mut ids = std::collections::BTreeMap::<&str, String>::new();
        let mut previous = None::<String>;
        for (i, (number, title)) in hierarchy.iter().enumerate() {
            let id = format!("step-{i}");
            let parent = match number.rsplit_once('.') {
                Some((prefix, _)) => Some(ids.get(prefix)?.clone()),
                None => None,
            };
            if ids.insert(*number, id.clone()).is_some() {
                return None;
            }
            let group = hierarchy
                .get(i + 1)
                .is_some_and(|(next, _)| next.starts_with(&format!("{number}.")));
            if !group
                && hierarchy
                    .iter()
                    .skip(i + 1)
                    .any(|(next, _)| next.starts_with(&format!("{number}.")))
            {
                return None;
            }
            let mut item = json!({"id":id,"title":title,"instruction":title,"parent":parent,"dependencies":[]});
            if !group && let Some(prior) = previous.replace(id) {
                item["dependencies"] = json!([prior]);
            }
            steps.push(item);
        }
    } else {
        steps=labels.iter().enumerate().map(|(i,title)|json!({"id":format!("step-{i}"),"title":title,"instruction":title,"dependencies":if i==0{vec![]}else{vec![format!("step-{}",i-1)]}})).collect();
    }
    Some(ToolCall {
        id: "outline".into(),
        name: "agent_plan".into(),
        arguments: json!({"title":format!("{} / {}",labels.first()?,labels.last()?).chars().take(180).collect::<String>(),"objective":labels.join(" / "),"steps":steps}),
    })
}

pub(crate) fn substantial_request(text: &str) -> bool {
    if explicit_tasks(text) {
        return true;
    }
    let text = text.trim().trim_start_matches(['¿', '¡']).to_lowercase();
    if [
        "plan ",
        "planifica ",
        "replan ",
        "replanifica ",
        "make a plan",
        "create a plan",
        "create a task plan",
        "revise the plan",
        "update the plan",
        "change the plan",
        "cambia el plan",
        "actualiza el plan",
        "modifica las tareas",
        "organiza las tareas",
        "elabora un plan",
        "crea un plan",
    ]
    .iter()
    .any(|prefix| text.starts_with(prefix))
    {
        return true;
    }
    if [
        "what ",
        "why ",
        "how ",
        "when ",
        "where ",
        "qué ",
        "por qué ",
        "cómo ",
        "cuándo ",
        "dónde ",
        "cuál ",
    ]
    .iter()
    .any(|prefix| text.starts_with(prefix))
    {
        return false;
    }
    let words: Vec<_> = text
        .split(|character: char| !character.is_alphabetic())
        .filter(|word| !word.is_empty())
        .collect();
    let actions = [
        "implement",
        "investig",
        "research",
        "review",
        "test",
        "build",
        "verif",
        "crea",
        "writ",
        "fix",
        "analy",
        "analiz",
        "document",
        "compar",
        "design",
        "deploy",
        "migrat",
        "revis",
        "prueba",
        "compil",
        "escrib",
        "corrig",
        "diseñ",
        "prepar",
    ];
    let distinct = words
        .iter()
        .filter_map(|word| actions.iter().position(|action| word.starts_with(*action)))
        .collect::<std::collections::HashSet<_>>();
    words.len() >= 7 && distinct.len() >= 2
}

fn definition(name: &str, description: &str, properties: Value, required: Vec<&str>) -> Value {
    json!({"type":"function","function":{"name":name,"description":description,"parameters":{"type":"object","properties":properties,"required":required,"additionalProperties":false}}})
}

pub(crate) fn summary(plan: &xanode_core::agent::AgentPlan) -> String {
    let mut text = format!("### {}\n", plan.title);
    for step in &plan.steps {
        if step.spec.parent.is_none() {
            text.push_str(&format!("\n**{}**\n", step.spec.title));
        } else {
            text.push_str(&format!("- {}\n", step.spec.title));
        }
    }
    text.push_str("\nCore: plan saved. Review Agent tasks before running.");
    text
}

pub(crate) fn wants_children(text: &str) -> bool {
    let lower = text.to_lowercase();
    let mut words = lower
        .split(|c: char| !c.is_alphabetic())
        .filter(|w| !w.is_empty());
    let mut previous = "";
    for word in &mut words {
        if matches!(word, "subtareas" | "subtasks" | "subtarea" | "subtask") {
            return !matches!(previous, "no" | "sin" | "without" | "skip" | "omitir");
        }
        previous = word;
    }
    false
}

/// For explicit outlines the model supplies only text. The Core owns the graph.
pub(crate) fn checklist_definition() -> Value {
    definition(
        "agent_plan",
        "Save a pending checklist. Each step is a group with a title and an array of short subtask strings. At most 6 groups and 12 subtasks in total. No IDs, tools, dependencies or execution.",
        json!({
            "title":{"type":"string","maxLength":160},
            "steps":{"type":"array","minItems":1,"maxItems":6,"items":{
                "type":"object","properties":{
                    "title":{"type":"string","maxLength":120},
                    "subtasks":{"type":"array","minItems":1,"maxItems":12,"items":{"type":"string","maxLength":120}}
                },"required":["title","subtasks"],"additionalProperties":false
            }}
        }),
        vec!["title", "steps"],
    )
}

#[derive(Deserialize, serde::Serialize)]
#[serde(deny_unknown_fields)]
struct Checklist {
    title: String,
    steps: Vec<Group>,
}
#[derive(Deserialize, serde::Serialize)]
#[serde(deny_unknown_fields)]
struct Group {
    title: String,
    subtasks: Vec<String>,
}

fn checklist(args: &Value) -> Result<Proposal, &'static str> {
    let input: Checklist = serde_json::from_value(args.clone()).map_err(|_|r#"Use only {"title":"Web","steps":[{"title":"Setup","subtasks":["Draft","Test"]}]}. Each subtask is a string."#)?;
    if input.title.trim().is_empty() || input.title.len() > 200 {
        return Err("Supply a non-empty project title of at most 200 UTF-8 bytes.");
    }
    let mut remaining = Limits::default().max_steps;
    if input.steps.is_empty() || input.steps.len() > 6 {
        return Err("Use 1-6 groups with at least one subtask each.");
    }
    let mut steps = Vec::new();
    let mut prior = None::<String>;
    let mut labels = std::collections::HashSet::new();
    for (index, group) in input.steps.into_iter().enumerate() {
        // Containers never run. Charge only executable children against the leaf budget.
        if group.subtasks.is_empty() || group.subtasks.len() > remaining {
            return Err(
                "Use at most 12 subtasks across all groups, at least one per group. Try two groups of three strings.",
            );
        }
        remaining -= group.subtasks.len();
        let parent = format!("g{}", index + 1);
        let mut add =
            |id: String, title: String, parent: Option<String>, dependencies: Vec<String>| {
                let title = title.trim().to_owned();
                if title.is_empty()
                    || title.len() > 200
                    || !labels.insert((parent.clone(), title.to_lowercase()))
                {
                    return Err(
                        "Use distinct non-empty labels per group, at most 200 UTF-8 bytes each.",
                    );
                }
                steps.push(StepSpec {
                    id,
                    title: title.clone(),
                    instruction: title,
                    parent,
                    dependencies,
                    required_tool: None,
                });
                Ok(())
            };
        add(parent.clone(), group.title, None, vec![])?;
        for (child, title) in group.subtasks.into_iter().enumerate() {
            let id = format!("{parent}_{}", child + 1);
            add(
                id.clone(),
                title,
                Some(parent.clone()),
                prior.replace(id).into_iter().collect(),
            )?;
        }
    }
    Ok(Proposal {
        title: input.title.clone(),
        objective: input.title,
        steps,
        existing_task: None,
    })
}

pub(crate) fn definitions(existing: bool) -> Vec<Value> {
    let steps = json!({"type":"array","minItems":1,"maxItems":12,"items":{"type":"object","properties":{"id":{"type":"string"},"title":{"type":"string"},"instruction":{"type":"string"},"parent":{"type":"string"},"dependencies":{"type":"array","items":{"type":"string"}},"required_tool":{"type":"string","description":"Only if actual verified operation is needed; omit for text drafts"}},"required":["id","title","instruction"],"additionalProperties":false}});
    let base = json!({"title":{"type":"string"},"objective":{"type":"string"},"steps":steps});
    let mut create = base.clone();
    create["existing_task"] = json!({"type":"object","properties":{"id":{"type":"string"},"revision":{"type":"integer"}},"required":["id","revision"],"additionalProperties":false});
    let mut tools = vec![definition(
        "agent_plan",
        "Propose a bounded multi-step plan for substantial work. Keep simple tasks flat. For detailed projects, group optional subtasks using parent IDs. Groups have no tool or dependencies. Use short IDs and dependencies between leaves only. Execution requires the owner to start it; no operation has executed.",
        create,
        vec!["title", "objective", "steps"],
    )];
    if existing {
        tools.push(definition("agent_tasks","Read saved task IDs, dependencies, progress and errors. Start at offset 0. Use the current revision before editing.",json!({"plan_id":{"type":"string"},"offset":{"type":"integer","minimum":0}}),vec!["plan_id"]));
        tools.push(definition("agent_request","Request owner review of run, continue or cancel. Never executes or cancels work.",json!({"plan_id":{"type":"string"},"revision":{"type":"integer"},"action":{"type":"string","enum":["run","continue","cancel"]},"step_id":{"type":"string"}}),vec!["plan_id","revision","action"]));
        let mut replan = base;
        replan["merge"] = json!({"type":"boolean","description":"true: add or replace only supplied rows. false: replace the graph."});
        replan["plan_id"] = json!({"type":"string"});
        replan["revision"] = json!({"type":"integer"});
        tools.push(definition("agent_replan","Inspect with agent_tasks first. Use merge=true for additions or edits, up to 12 complete rows per call, 32 total. Keep attempted steps.",replan,vec!["plan_id","revision","steps"]));
    }
    tools
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Proposal {
    title: String,
    objective: String,
    steps: Vec<StepSpec>,
    #[serde(default)]
    existing_task: Option<ExistingTask>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RevisionProposal {
    plan_id: String,
    revision: i64,
    title: Option<String>,
    objective: Option<String>,
    #[serde(default)]
    merge: bool,
    steps: Vec<StepSpec>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Page {
    plan_id: String,
    #[serde(default)]
    offset: usize,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct OwnerRequest {
    plan_id: String,
    revision: i64,
    action: String,
    step_id: Option<String>,
}

pub(crate) fn inspect(chat: &Chat, turn: &Turn, call: &ToolCall) -> Value {
    let Ok(page) = serde_json::from_value::<Page>(call.arguments.clone()) else {
        return json!({"error":"invalid_page","detail":"Use plan_id and optional nonnegative offset."});
    };
    let Ok(plan) = chat.store().agent_plan(&page.plan_id) else {
        return json!({"error":"plan_not_found"});
    };
    if plan.conversation_id != turn.conversation_id || page.offset >= plan.steps.len() {
        return json!({"error":"plan_or_page_not_found"});
    }
    let mut rows = vec![];
    for step in plan.steps.iter().skip(page.offset).take(4) {
        let row = json!({"id":step.spec.id,"title":step.spec.title,"instruction":xanode_core::continuity::excerpt(&step.spec.instruction,160),"parent":step.spec.parent,"dependencies":step.spec.dependencies,"required_tool":step.spec.required_tool,"state":step.state,"attempts":step.attempts,"error":step.error});
        rows.push(row);
    }
    let next = page.offset + rows.len();
    json!({"id":plan.id,"revision":plan.revision,"state":plan.state,"steps":rows,"next_offset":(next<plan.steps.len()).then_some(next)})
}

// A model request is only a conversation-scoped suggestion. The owner command
// path rechecks the revision and the runner still verifies individual receipts.
pub(crate) fn request(chat: &Chat, turn: &Turn, call: &ToolCall) -> Value {
    let Ok(input) = serde_json::from_value::<OwnerRequest>(call.arguments.clone()) else {
        return json!({"error":"invalid_owner_request"});
    };
    let Ok(plan) = chat.store().agent_plan(&input.plan_id) else {
        return json!({"error":"plan_not_found"});
    };
    if plan.conversation_id != turn.conversation_id || plan.revision != input.revision {
        return json!({"error":"plan_scope_or_revision_mismatch"});
    }
    let command = match input.action.as_str() {
        "cancel" if input.step_id.is_none() => "Cancel plan",
        "continue" | "run" if input.step_id.is_none() => "Run or resume plan",
        "run"
            if plan
                .steps
                .iter()
                .any(|s| Some(&s.spec.id) == input.step_id.as_ref()) =>
        {
            "Run selected step"
        }
        _ => return json!({"error":"invalid_owner_request"}),
    };
    json!({"status":"owner_review_required","operation":command,"plan_id":plan.id,"step_id":input.step_id,"executed":false})
}

fn revised_steps(
    previous: &xanode_core::agent::AgentPlan,
    changes: Vec<StepSpec>,
    merge: bool,
) -> Result<Vec<StepSpec>, &'static str> {
    if changes.is_empty() || changes.len() > 12 {
        return Err("Supply 1-12 rows per proposal. Use merge=true to expand in later turns.");
    }
    if !merge {
        return Ok(changes);
    }
    let mut steps = previous
        .steps
        .iter()
        .map(|s| s.spec.clone())
        .collect::<Vec<_>>();
    let mut seen = std::collections::HashSet::new();
    for change in changes {
        if !seen.insert(change.id.clone()) {
            return Err("Supply each changed ID exactly once.");
        }
        if let Some(step) = steps.iter_mut().find(|step| step.id == change.id) {
            *step = change;
        } else {
            steps.push(change);
        }
    }
    if steps.len() > 32 {
        return Err("A plan supports 32 rows. Use another plan for additional tasks.");
    }
    Ok(steps)
}

pub(crate) fn record(chat: &Chat, turn: &Turn, call: &ToolCall, grouped: bool) -> Value {
    let result = if call.name == "agent_plan" {
        let input = if grouped {
            checklist(&call.arguments)
        } else {
            serde_json::from_value::<Proposal>(call.arguments.clone()).map_err(|_|"Use title, objective and steps with id, title and instruction. Omit dependencies on groups.")
        };
        let input = match input {
            Ok(proposal) => proposal,
            Err(detail) => return json!({"error":"invalid_plan_arguments","detail":detail}),
        };
        let mut limits = Limits::default();
        if !grouped && input.steps.len() > 12 {
            return json!({"error":"plan_size_limit","detail":"Supply at most 12 rows, then append with agent_replan and merge=true."});
        }
        if grouped {
            // The graph validator counts both structural rows and executable steps.
            // Allocate only the extra rows needed for these validated groups.
            limits.max_steps = limits.max_steps.max(input.steps.len());
        }
        chat.store().create_agent_plan(
            PlanDraft {
                title: input.title,
                objective: input.objective,
                conversation_id: turn.conversation_id.clone(),
                profile_id: turn.profile_id.clone(),
                steps: input.steps,
                limits,
                existing_task: input.existing_task,
            },
            Some(&turn.id),
        )
    } else {
        let Ok(input) = serde_json::from_value::<RevisionProposal>(call.arguments.clone()) else {
            return json!({"error":"invalid_plan_arguments"});
        };
        let Ok(previous) = chat.store().agent_plan(&input.plan_id) else {
            return json!({"error":"plan_not_found"});
        };
        if previous.conversation_id != turn.conversation_id {
            return json!({"error":"plan_scope_denied"});
        }
        let steps = match revised_steps(&previous, input.steps, input.merge) {
            Ok(steps) => steps,
            Err(detail) => return json!({"error":"invalid_plan_batch","detail":detail}),
        };
        let mut limits = previous.limits;
        limits.max_steps = limits.max_steps.max(steps.len());
        chat.store().replan_agent_from_turn(
            &input.plan_id,
            input.revision,
            PlanDraft {
                title: input.title.unwrap_or(previous.title),
                objective: input.objective.unwrap_or(previous.objective),
                conversation_id: previous.conversation_id,
                profile_id: previous.profile_id,
                steps,
                limits,
                existing_task: None,
            },
            Some(&turn.id),
        )
    };
    match result {
        Ok(plan) => {
            json!({"success":true,"status":"planned","id":plan.id,"revision":plan.revision,"state":plan.state,"step_count":plan.steps.len(),"detail":"Plan recorded; execution requires owner action."})
        }
        Err(StoreError::Conflict) => {
            json!({"error":"plan_revision_conflict","detail":"The plan is active, stale, unchanged or would discard attempted operation evidence."})
        }
        Err(StoreError::NotFound) => json!({"error":"plan_scope_denied"}),
        Err(StoreError::Invalid) => {
            json!({"error":"invalid_plan_graph","detail":"Use unique short IDs. Groups have no dependencies or tools. A child uses parent only; dependencies must reference other leaves, never a group. No cycles."})
        }
        Err(_) => json!({"error":"plan_storage_error"}),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn text_only_proposals_cannot_select_operations_or_existing_tasks() {
        let mut draft = json!({"title":"Report","objective":"Draft","steps":[{"id":"a","title":"Draft","instruction":"Write it"}]});
        assert!(from_reply(&draft.to_string(), false).is_some());
        draft["steps"][0]["required_tool"] = json!("file_write");
        assert!(from_reply(&draft.to_string(), false).is_none());
        draft["steps"][0]
            .as_object_mut()
            .unwrap()
            .remove("required_tool");
        draft["existing_task"] = json!({"id":"other","revision":1});
        assert!(from_reply(&draft.to_string(), false).is_none());
    }

    #[test]
    fn only_a_single_complete_checklist_can_be_imported() {
        let raw = r#"{"title":"Web","steps":[{"title":"React","subtasks":["Create gallery","Test routing"]}]}"#;
        let fence = "\x60\x60\x60";
        let reply = format!("Proposal:\n{fence}json\n{raw}\n{fence}\nWould you like changes?");
        for sample in [raw, &reply] {
            let (call, nested) = super::from_reply(sample, true).unwrap();
            assert!(nested);
            assert_eq!(call.name, "agent_plan");
            assert_eq!(super::checklist(&call.arguments).unwrap().steps.len(), 3);
        }
        for bad in [
            format!("{reply}\n{reply}"),
            reply.replace("json", "python"),
            raw[..raw.len() - 1].to_owned(),
            raw.replace("\"subtasks\":", "\"required_tool\":\"shell\",\"subtasks\":"),
            format!("1. Example\n2. Example\n{fence}json\n{raw}"),
        ] {
            assert!(super::from_reply(&bad, true).is_none());
        }
        assert!(super::from_reply("1. Frontend\n2. Backend", true).is_none());
        assert!(super::from_reply("1. Frontend\n2. Backend", false).is_some());
    }

    #[test]
    fn bounded_checklist_builds_only_pending_text_work() {
        let input = serde_json::json!({"title":"Web","steps":[{"title":"React","subtasks":["Scaffold","Gallery"]},{"title":"Spring","subtasks":["API"]}]});
        let proposal = super::checklist(&input).unwrap();
        let six = serde_json::json!({"title":"Catalog","steps":(1..=6).map(|id|serde_json::json!({"title":format!("Group {id}"),"subtasks":["Draft","Test"]})).collect::<Vec<_>>()});
        assert_eq!(super::checklist(&six).unwrap().steps.len(), 18);
        let mut excessive = input.clone();
        excessive["steps"][0]["subtasks"] =
            serde_json::json!((0..12).map(|id| format!("Build{id}")).collect::<Vec<_>>());
        assert!(super::checklist(&excessive).err().unwrap().contains("12"));
        let mut invalid = input.clone();
        invalid["steps"][0]["dependencies"] = serde_json::json!(["g1"]);
        assert!(super::checklist(&invalid).is_err());
        assert_eq!(proposal.steps.len(), 5);
        assert!(proposal.steps[0].dependencies.is_empty());
        assert_eq!(proposal.steps[1].parent.as_deref(), Some("g1"));
        assert_eq!(proposal.steps[4].dependencies, ["g1_2"]);
        assert!(proposal.steps.iter().all(|s| s.required_tool.is_none()));
        assert!(super::wants_children("Tareas y subtareas"));
        assert!(!super::wants_children("Sin subtareas"));
        for bad in [
            serde_json::json!([]),
            serde_json::json!([""]),
            serde_json::json!(["Test", "test"]),
            serde_json::json!([{"title":"Test","required_tool":"shell"}]),
            serde_json::json!(vec!["task"; 13]),
        ] {
            let mut proposal = input.clone();
            proposal["steps"][0]["subtasks"] = bad;
            assert!(super::checklist(&proposal).is_err());
        }
    }

    #[test]
    fn optional_numbered_children_keep_leaf_order() {
        let call = super::outline("1. Frontend\n1.1. Setup\n1.2. Verify\n2. Backend").unwrap();
        let steps = &call.arguments["steps"];
        assert_eq!(steps[1]["parent"], "step-0");
        assert_eq!(steps[2]["dependencies"], serde_json::json!(["step-1"]));
        assert_eq!(steps[3]["dependencies"], serde_json::json!(["step-2"]));
        assert!(
            super::outline("1. Frontend\n2. Backend").unwrap().arguments["steps"][1]
                .get("parent")
                .is_none()
        );
    }

    #[test]
    fn trivial_conversation_bypasses_planning() {
        for text in [
            "Hello",
            "How old am I?",
            "What is the plan?",
            "¿Cómo funciona Rust?",
            "Search for my name",
        ] {
            assert!(!substantial_request(text), "{text}");
        }
        for text in [
            "Plan a multi-step project",
            "Implement the API and test the database integration",
            "Investiga el fallo y documenta las correcciones necesarias",
            "Cambia el plan para añadir pruebas",
        ] {
            assert!(substantial_request(text), "{text}");
        }
    }
}
