//! Conditional task proposals. Planning metadata never authorizes task execution.
use crate::chat::Chat;
use serde::Deserialize;
use serde_json::{Value, json};
use xanode_core::{
    agent::{ExistingTask, Limits, PlanDraft, StepSpec},
    store::{StoreError, Turn},
    tools::ToolCall,
};

pub(crate) fn substantial_request(text: &str) -> bool {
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

pub(crate) fn definitions(existing: bool) -> Vec<Value> {
    let steps = json!({"type":"array","minItems":1,"maxItems":12,"items":{"type":"object","properties":{"id":{"type":"string"},"title":{"type":"string"},"instruction":{"type":"string"},"parent":{"type":"string"},"dependencies":{"type":"array","items":{"type":"string"}},"required_tool":{"type":"string","description":"Only if actual verified operation is needed; omit for text drafts"}},"required":["id","title","instruction"],"additionalProperties":false}});
    let base = json!({"title":{"type":"string"},"objective":{"type":"string"},"steps":steps});
    let mut create = base.clone();
    create["existing_task"] = json!({"type":"object","properties":{"id":{"type":"string"},"revision":{"type":"integer"}},"required":["id","revision"],"additionalProperties":false});
    let mut tools = vec![definition(
        "agent_plan",
        "Propose a bounded multi-step plan for substantial work. Use stable short step IDs and explicit dependency IDs. Execution requires the owner to start it; no operation has executed.",
        create,
        vec!["title", "objective", "steps"],
    )];
    if existing {
        let mut replan = base;
        replan["plan_id"] = json!({"type":"string"});
        replan["revision"] = json!({"type":"integer"});
        tools.push(definition("agent_replan","Revise a current idle plan when requirements change. Keep completed and uncertain operation steps unchanged. Use the exact plan ID and revision.",replan,vec!["plan_id","revision","title","objective","steps"]));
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
    title: String,
    objective: String,
    steps: Vec<StepSpec>,
}

pub(crate) fn execute(chat: &Chat, turn: &Turn, call: &ToolCall) -> Value {
    let result = if call.name == "agent_plan" {
        let Ok(input) = serde_json::from_value::<Proposal>(call.arguments.clone()) else {
            return json!({"error":"invalid_plan_arguments"});
        };
        chat.store().create_agent_plan(
            PlanDraft {
                title: input.title,
                objective: input.objective,
                conversation_id: turn.conversation_id.clone(),
                profile_id: turn.profile_id.clone(),
                steps: input.steps,
                limits: Limits::default(),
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
        chat.store().replan_agent_from_turn(
            &input.plan_id,
            input.revision,
            PlanDraft {
                title: input.title,
                objective: input.objective,
                conversation_id: previous.conversation_id,
                profile_id: previous.profile_id,
                steps: input.steps,
                limits: previous.limits,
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
            json!({"error":"invalid_plan_graph","detail":"Check limits, unique step IDs, parent relationships and acyclic dependencies."})
        }
        Err(_) => json!({"error":"plan_storage_error"}),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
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
