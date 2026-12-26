//! Core-owned execution of scoped task plans using the ordinary provider/approval path.
use crate::chat::{ApiError, Chat, ScopedChat};
use axum::{
    Json, Router,
    extract::{Path, Query},
    http::StatusCode,
    response::{
        IntoResponse, Sse,
        sse::{Event, KeepAlive},
    },
    routing::{get, post},
};
use serde::Deserialize;
use std::time::Duration;
use tokio::time::Instant;
use tokio_util::sync::CancellationToken;
use uuid::Uuid;
use xanode_core::{
    agent::{AgentPlan, PlanDraft, TaskState},
    store::{NewTurn, StoreError, Turn},
};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Revision {
    revision: i64,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Replan {
    revision: i64,
    draft: PlanDraft,
}
#[derive(Deserialize, Default)]
struct Cursor {
    #[serde(default)]
    after: i64,
}

#[derive(Deserialize)]
struct Filter {
    conversation: Option<String>,
}

async fn list(
    ScopedChat(chat): ScopedChat,
    Query(filter): Query<Filter>,
) -> Result<Json<Vec<AgentPlan>>, ApiError> {
    Ok(Json(match filter.conversation {
        Some(id) => chat.store().agent_plans_for_conversation(&id)?,
        None => chat.store().agent_plans()?,
    }))
}
async fn create(
    ScopedChat(chat): ScopedChat,
    Json(draft): Json<PlanDraft>,
) -> Result<(StatusCode, Json<AgentPlan>), ApiError> {
    chat.profile(&draft.profile_id)?;
    Ok((
        StatusCode::CREATED,
        Json(chat.store().create_agent_plan(draft, None)?),
    ))
}
async fn get_plan(
    ScopedChat(chat): ScopedChat,
    Path(id): Path<String>,
) -> Result<Json<AgentPlan>, ApiError> {
    Ok(Json(chat.store().agent_plan(&id)?))
}
async fn replan(
    ScopedChat(chat): ScopedChat,
    Path(id): Path<String>,
    Json(input): Json<Replan>,
) -> Result<Json<AgentPlan>, ApiError> {
    Ok(Json(chat.store().replan_agent(
        &id,
        input.revision,
        input.draft,
    )?))
}
async fn events(
    ScopedChat(chat): ScopedChat,
    Path(id): Path<String>,
    Query(cursor): Query<Cursor>,
) -> Result<Json<Vec<xanode_core::agent::PlanEvent>>, ApiError> {
    Ok(Json(chat.store().agent_events(&id, cursor.after)?))
}

async fn stream(
    ScopedChat(chat): ScopedChat,
    Path(id): Path<String>,
    Query(cursor): Query<Cursor>,
) -> Result<impl IntoResponse, ApiError> {
    let initial = chat.store().agent_plan(&id)?;
    if cursor.after < 0 || cursor.after > initial.revision {
        return Err(StoreError::Invalid.into());
    }
    let shutdown = chat.voice_shutdown();
    let events = async_stream::stream! {
        let mut after=cursor.after;
        loop {
            let Ok(page)=chat.store().agent_events(&id,after) else {return;};
            for record in page {
                after=record.revision;
                let Ok(event)=Event::default().event("plan.revision").id(after.to_string()).json_data(&record) else{return;};
                yield Ok::<_,std::convert::Infallible>(event);
            }
            let Ok(current)=chat.store().agent_plan(&id) else{return;};
            if after<current.revision {continue;}
            if current.state!=TaskState::Running {
                yield Ok(Event::default().event("plan.idle").data(after.to_string()));
                break;
            }
            tokio::select!{_=shutdown.cancelled()=>return,_=tokio::time::sleep(Duration::from_millis(250))=>{}}
        }
    };
    Ok(Sse::new(events).keep_alive(KeepAlive::new().interval(Duration::from_secs(10))))
}

async fn run(
    ScopedChat(chat): ScopedChat,
    Path(id): Path<String>,
    Json(revision): Json<Revision>,
) -> Result<(StatusCode, Json<AgentPlan>), ApiError> {
    let plan = chat.store().agent_plan(&id)?;
    chat.profile(&plan.profile_id)?;
    let mut runs = chat.agent_runs().lock().await;
    if runs.contains_key(&id) || plan.ready_step().is_none() {
        return Err(StoreError::Conflict.into());
    }
    let cancel = chat.voice_shutdown();
    if cancel.is_cancelled() {
        return Err(ApiError(
            StatusCode::SERVICE_UNAVAILABLE,
            "shutting_down",
            "The Core is shutting down.",
        ));
    }
    let plan = chat.store().change_agent_plan(
        &id,
        revision.revision,
        "execution_started",
        None,
        |plan| {
            if matches!(
                plan.state,
                TaskState::Running | TaskState::Completed | TaskState::Cancelled
            ) {
                return Err(StoreError::Conflict);
            }
            plan.state = TaskState::Running;
            Ok(())
        },
    )?;
    runs.insert(id.clone(), cancel.clone());
    drop(runs);
    let initial = plan.clone();
    tokio::spawn(async move {
        if execute(&chat, initial, &cancel).await.is_err() {
            // A storage error is never evidence of completion or safe replay.
            if let Ok(current) = chat.store().agent_plan(&id) {
                let _ = chat.store().change_agent_plan(
                    &id,
                    current.revision,
                    "execution_error",
                    None,
                    |plan| {
                        for step in &mut plan.steps {
                            if step.state == TaskState::Running {
                                step.state = TaskState::Blocked;
                                step.error = Some("execution_state_unknown".into());
                            }
                        }
                        plan.finish_execution(false, false);
                        Ok(())
                    },
                );
            }
            tracing::warn!("Agent execution stopped before its state could be verified");
        }
        chat.agent_runs().lock().await.remove(&id);
    });
    Ok((StatusCode::ACCEPTED, Json(plan)))
}

async fn cancel(
    ScopedChat(chat): ScopedChat,
    Path(id): Path<String>,
    Json(revision): Json<Revision>,
) -> Result<Json<AgentPlan>, ApiError> {
    let plan = chat.store().agent_plan(&id)?;
    let runs = chat.agent_runs().lock().await;
    if let Some(token) = runs.get(&id) {
        token.cancel();
        return Ok(Json(plan));
    }
    let plan =
        chat.store()
            .change_agent_plan(&id, revision.revision, "cancelled", None, |plan| {
                if matches!(
                    plan.state,
                    TaskState::Completed | TaskState::Cancelled | TaskState::Running
                ) {
                    return Err(StoreError::Conflict);
                }
                for step in &mut plan.steps {
                    if step.state == TaskState::Pending {
                        step.state = TaskState::Cancelled;
                        step.error = Some("cancelled".into());
                    }
                }
                plan.finish_execution(true, false);
                Ok(())
            })?;
    Ok(Json(plan))
}

async fn wait_turn(
    chat: &Chat,
    initial: Turn,
    cancel: &CancellationToken,
    deadline: Instant,
) -> Result<Turn, StoreError> {
    let id = initial.id.clone();
    let Some(mut updates) = chat.agent_turn_updates(&id).await else {
        return chat.store().turn(&id);
    };
    loop {
        let current = updates.borrow_and_update().clone();
        if current.status != "partial" {
            return Ok(current);
        }
        tokio::select! {biased;
            _=cancel.cancelled()=>break,
            _=tokio::time::sleep_until(deadline)=>break,
            changed=updates.changed()=>if changed.is_err(){return chat.store().turn(&id);},
        }
    }
    chat.cancel_agent_turn(&id).await;
    let _ = tokio::time::timeout(Duration::from_secs(8), async {
        loop {
            if updates.borrow_and_update().status != "partial" {
                break;
            }
            if updates.changed().await.is_err() {
                break;
            }
        }
    })
    .await;
    chat.store().turn(&id)
}

async fn execute(
    chat: &Chat,
    mut plan: AgentPlan,
    cancel: &CancellationToken,
) -> Result<(), StoreError> {
    let deadline = Instant::now() + Duration::from_secs(plan.limits.max_seconds);
    while !cancel.is_cancelled() && Instant::now() < deadline {
        let Some(id) = plan.ready_step() else {
            break;
        };
        let turn_id = Uuid::new_v4().to_string();
        plan = chat.store().change_agent_plan(
            &plan.id,
            plan.revision,
            "step_started",
            Some(&id),
            |plan| {
                let step = plan
                    .steps
                    .iter_mut()
                    .find(|step| step.spec.id == id)
                    .ok_or(StoreError::NotFound)?;
                step.state = TaskState::Running;
                step.attempts += 1;
                step.turn_id = Some(turn_id.clone());
                step.request_id = None;
                step.error = None;
                plan.refresh_groups();
                Ok(())
            },
        )?;
        if cancel.is_cancelled() || Instant::now() >= deadline {
            plan = chat.store().change_agent_plan(
                &plan.id,
                plan.revision,
                "step_not_started",
                Some(&id),
                |plan| {
                    let step = plan
                        .steps
                        .iter_mut()
                        .find(|step| step.spec.id == id)
                        .ok_or(StoreError::NotFound)?;
                    step.state = if cancel.is_cancelled() {
                        TaskState::Cancelled
                    } else {
                        TaskState::Blocked
                    };
                    step.error = Some(
                        if cancel.is_cancelled() {
                            "cancelled"
                        } else {
                            "execution_deadline"
                        }
                        .into(),
                    );
                    step.turn_id = None;
                    plan.refresh_groups();
                    Ok(())
                },
            )?;
            break;
        }
        let step = plan
            .steps
            .iter()
            .find(|step| step.spec.id == id)
            .ok_or(StoreError::NotFound)?
            .clone();
        let operation=step.spec.required_tool.as_ref().map_or_else(||"Produce a textual result only; make no external changes.".to_owned(),|tool|format!("Request the single {tool} operation using its authorized schema. Report only verified results."));
        let prompt = format!(
            "Agent objective: {}\nCurrent task: {}\nInstructions: {}\n{}",
            plan.objective, step.spec.title, step.spec.instruction, operation
        );
        let input = NewTurn {
            client_message_id: turn_id.clone(),
            profile_id: plan.profile_id.clone(),
            text: prompt,
            retry_of: None,
            attachment_ids: vec![],
        };
        let result = chat
            .start_agent_turn(
                &plan.conversation_id,
                input,
                step.spec.required_tool.clone(),
            )
            .await;
        let (state, error, receipt, retry, has_turn) = match result {
            Ok(turn) => {
                // Clients can now attach the ordinary turn stream, including owner approvals.
                plan = chat.store().change_agent_plan(
                    &plan.id,
                    plan.revision,
                    "turn_attached",
                    Some(&id),
                    |_| Ok(()),
                )?;
                let turn = wait_turn(chat, turn, cancel, deadline).await?;
                let receipt = match &step.spec.required_tool {
                    Some(name) => chat.store().agent_tool_receipt(&turn.id, name)?,
                    None => None,
                };
                if turn.status == "committed"
                    && !turn.text.trim().is_empty()
                    && (step.spec.required_tool.is_none() || receipt.is_some())
                {
                    (TaskState::Completed, None, receipt, false, true)
                } else if turn.status == "partial" {
                    (
                        TaskState::Blocked,
                        Some("execution_state_unknown".into()),
                        receipt,
                        false,
                        true,
                    )
                } else if turn.status == "cancelled" {
                    (
                        if cancel.is_cancelled() {
                            TaskState::Cancelled
                        } else {
                            TaskState::Blocked
                        },
                        Some(
                            if cancel.is_cancelled() {
                                "cancelled"
                            } else {
                                "execution_deadline"
                            }
                            .into(),
                        ),
                        receipt,
                        false,
                        true,
                    )
                } else if step.spec.required_tool.is_some() {
                    (
                        TaskState::Blocked,
                        Some(
                            turn.error
                                .unwrap_or_else(|| "tool_result_not_verified".into()),
                        ),
                        receipt,
                        false,
                        true,
                    )
                } else {
                    let error = turn
                        .error
                        .unwrap_or_else(|| "generation_not_verified".into());
                    let retryable = matches!(
                        error.as_str(),
                        "provider_offline" | "provider_timeout" | "provider_disconnected"
                    ) && !turn
                        .activities
                        .iter()
                        .any(|activity| activity.kind == "tool");
                    let retry = retryable
                        && step.attempts < plan.limits.max_attempts
                        && !cancel.is_cancelled()
                        && Instant::now() < deadline;
                    let error = if retryable && !retry && step.attempts >= plan.limits.max_attempts
                    {
                        format!("retry_exhausted:{error}")
                    } else {
                        error
                    };
                    (
                        if retry {
                            TaskState::Pending
                        } else {
                            TaskState::Failed
                        },
                        Some(error),
                        None,
                        retry,
                        true,
                    )
                }
            }
            Err(error) => (TaskState::Blocked, Some(error.1.into()), None, false, false),
        };
        plan = chat.store().change_agent_plan(
            &plan.id,
            plan.revision,
            if retry {
                "retry_scheduled"
            } else {
                "step_finished"
            },
            Some(&id),
            |plan| {
                let step = plan
                    .steps
                    .iter_mut()
                    .find(|step| step.spec.id == id)
                    .ok_or(StoreError::NotFound)?;
                step.state = state;
                step.error = error;
                step.request_id = receipt;
                if !has_turn {
                    step.turn_id = None;
                }
                plan.refresh_groups();
                Ok(())
            },
        )?;
        if state == TaskState::Blocked
            && plan
                .steps
                .iter()
                .any(|step| step.error.as_deref() == Some("execution_state_unknown"))
        {
            break;
        }
        if retry {
            tokio::select! {_=cancel.cancelled()=>break,_=tokio::time::sleep(Duration::from_millis(250*u64::from(step.attempts)))=>{}}
        }
    }
    chat.store().change_agent_plan(
        &plan.id,
        plan.revision,
        "execution_finished",
        None,
        |plan| {
            plan.finish_execution(cancel.is_cancelled(), Instant::now() >= deadline);
            Ok(())
        },
    )?;
    Ok(())
}

pub fn routes(chat: Chat) -> Router {
    Router::new()
        .route("/v1/agent/plans", get(list).post(create))
        .route("/v1/agent/plans/{id}", get(get_plan))
        .route("/v1/agent/plans/{id}/replan", post(replan))
        .route("/v1/agent/plans/{id}/run", post(run))
        .route("/v1/agent/plans/{id}/cancel", post(cancel))
        .route("/v1/agent/plans/{id}/events", get(events))
        .route("/v1/agent/plans/{id}/stream", get(stream))
        .with_state(chat)
}
