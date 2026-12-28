//! Lightweight view of the Core-owned plan graph. No client-side state transitions.
use eframe::egui;
use serde::Deserialize;
use serde_json::{Value, json};
use std::time::{Duration, Instant};

#[derive(Deserialize)]
pub(crate) struct Plan {
    id: String,
    title: String,
    objective: String,
    state: String,
    revision: i64,
    #[serde(default)]
    checkpoint: Option<Checkpoint>,
    #[serde(default)]
    profile_id: String,
    steps: Vec<Step>,
}
#[derive(Deserialize)]
struct Checkpoint {
    step_id: String,
    prompt_tokens: Option<u64>,
    output_tokens: Option<u64>,
    context_tokens: Option<u64>,
    compacted: bool,
    restored: bool,
    completion_reason: Option<String>,
}
#[derive(Deserialize)]
struct Step {
    spec: Spec,
    state: String,
    attempts: u8,
    turn_id: Option<String>,
    request_id: Option<String>,
    error: Option<String>,
}
#[derive(Deserialize)]
struct Spec {
    id: String,
    title: String,
    instruction: String,
    parent: Option<String>,
    dependencies: Vec<String>,
    required_tool: Option<String>,
}

impl Plan {
    fn leaves(&self) -> impl Iterator<Item = &Step> + Clone {
        self.steps.iter().filter(|s| {
            !self
                .steps
                .iter()
                .any(|other| other.spec.parent.as_deref() == Some(&s.spec.id))
        })
    }
    fn progress(&self) -> (usize, usize) {
        let leaves = self.leaves();
        (
            leaves.clone().filter(|s| s.state == "completed").count(),
            leaves.count(),
        )
    }
    fn checklist(&self, ui: &mut egui::Ui) {
        let (done, total) = self.progress();
        if total > 0 {
            let ratio = done as f32 / total as f32;
            ui.add(
                egui::ProgressBar::new(ratio)
                    .desired_width(ui.available_width())
                    .fill(egui::Color32::from_rgb(27, 162, 100))
                    .text(format!("{done} / {total} completed ({:.0}%)", ratio * 100.)),
            );
        }
    }
}

fn toggle(
    ui: &mut egui::Ui,
    expanded: &mut std::collections::HashSet<String>,
    key: &str,
    title: String,
) -> bool {
    let open = expanded.contains(key);
    if ui.add(egui::Button::new(title).wrap()).clicked() {
        if open {
            expanded.remove(key);
        } else {
            expanded.insert(key.to_owned());
        }
    }
    expanded.contains(key)
}

fn children<'a>(steps: &'a [Step], parent: Option<&'a str>) -> impl Iterator<Item = &'a Step> {
    steps
        .iter()
        .filter(move |s| s.spec.parent.as_deref() == parent)
}

// The displayed ordinal is resolved against the same snapshot used for the POST.
fn numbered_step<'a>(steps: &'a [Step], number: &str) -> Option<&'a Step> {
    let mut parent = None;
    let mut selected = None;
    for part in number.split('.') {
        let offset = part.parse::<usize>().ok()?.checked_sub(1)?;
        let step = children(steps, parent).nth(offset)?;
        selected = Some(step);
        parent = Some(step.spec.id.as_str());
    }
    selected
}

fn manual_steps(text: &str) -> Option<Vec<Value>> {
    let mut steps = Vec::new();
    let mut ancestors: Vec<String> = Vec::new();
    let mut prior = None::<String>;
    for line in text.lines().filter(|l| !l.trim().is_empty()) {
        let depth = line
            .chars()
            .take_while(|c| c.is_whitespace())
            .map(|c| if c == '\t' { 2 } else { 1 })
            .sum::<usize>();
        if depth % 2 != 0 || depth / 2 > ancestors.len() || steps.len() >= 32 {
            return None;
        }
        ancestors.truncate(depth / 2);
        let id = format!("task-{}", steps.len() + 1);
        let title = line.trim();
        steps.push(json!({"id":id,"title":title.chars().take(120).collect::<String>(),"instruction":title,"parent":ancestors.last(),"dependencies":[]}));
        ancestors.push(id);
    }
    // A group summarizes its children. Only leaves participate in the sequence.
    for index in 0..steps.len() {
        if steps
            .get(index + 1)
            .is_some_and(|s| s["parent"] == steps[index]["id"])
        {
            continue;
        }
        if let Some(previous) = prior.take() {
            steps[index]["dependencies"] = json!([previous]);
        }
        prior = Some(steps[index]["id"].as_str()?.to_owned());
    }
    (!steps.is_empty()).then_some(steps)
}

fn tree(
    ui: &mut egui::Ui,
    steps: &[Step],
    parent: Option<&str>,
    plan: &str,
    prefix: &str,
    expanded: &mut std::collections::HashSet<String>,
) {
    for (index, step) in children(steps, parent).enumerate() {
        let number = if prefix.is_empty() {
            (index + 1).to_string()
        } else {
            format!("{prefix}.{}", index + 1)
        };
        let key = format!("{plan}:{}", step.spec.id);
        let open = ui
            .horizontal(|ui| {
                ui.strong(number.as_str());
                match step.state.as_str() {
                    "completed" => {
                        ui.colored_label(egui::Color32::from_rgb(27, 162, 100), "\u{2713}");
                    }
                    "running" => {
                        ui.spinner();
                    }
                    "blocked" | "failed" => {
                        ui.colored_label(ui.visuals().warn_fg_color, "!");
                    }
                    _ => {
                        ui.label("\u{25cb}");
                    }
                }
                toggle(
                    ui,
                    expanded,
                    &key,
                    format!("{} \u{b7} {}", step.spec.title, step.state),
                )
            })
            .inner;
        if open {
            ui.indent(&key, |ui| {
                ui.label(&step.spec.instruction);
                if !step.spec.dependencies.is_empty() {
                    ui.small(format!("Requires: {}", step.spec.dependencies.join(", ")));
                }
                if let Some(tool) = &step.spec.required_tool {
                    ui.small(format!("Required tool: {tool}"));
                } else if !steps
                    .iter()
                    .any(|child| child.spec.parent.as_deref() == Some(&step.spec.id))
                {
                    ui.small("Text response only");
                }
                if let Some(error) = &step.error {
                    ui.label(error);
                }
                if step.attempts > 0 {
                    ui.small(format!("Attempts: {}", step.attempts));
                }
                if let Some(id) = &step.turn_id {
                    ui.small(format!("Turn: {id}"));
                }
                if let Some(id) = &step.request_id {
                    ui.small(format!("Verified receipt: {id}"));
                }
                tree(ui, steps, Some(&step.spec.id), plan, &number, expanded);
            });
        }
    }
}

pub(crate) type Action = (String, Value);
pub(crate) struct Panel {
    open: bool,
    refresh_queued: bool,
    expanded: std::collections::HashSet<String>,
    plans: Vec<Plan>,
    pending: bool,
    next: Instant,
    title: String,
    instructions: String,
    attempts: u8,
    seconds: u64,
    idle: u64,
    error: String,
}
impl Default for Panel {
    fn default() -> Self {
        Self {
            open: false,
            refresh_queued: false,
            expanded: Default::default(),
            plans: vec![],
            pending: false,
            next: Instant::now(),
            title: String::new(),
            instructions: String::new(),
            attempts: 2,
            seconds: 300,
            idle: 120,
            error: String::new(),
        }
    }
}
fn run_action(plan: &Plan) -> Action {
    (
        format!("/agent/plans/{}/run", plan.id),
        json!({"revision":plan.revision}),
    )
}

impl Panel {
    pub(crate) fn waiting_task(&self, turn: &str) -> Option<&str> {
        self.plans
            .iter()
            .flat_map(|plan| &plan.steps)
            .find(|step| step.turn_id.as_deref() == Some(turn))
            .map(|step| step.spec.title.as_str())
    }

    pub fn start_command(&mut self, text: &str) -> Option<Result<Action, String>> {
        let command = text.trim().trim_end_matches(['.', '!']).to_lowercase();
        let single = [
            "haz la tarea ",
            "haz tarea ",
            "haz la subtarea ",
            "ejecuta la tarea ",
            "ejecuta la subtarea ",
            "run task ",
            "do task ",
            "run subtask ",
            "/run-task ",
        ]
        .into_iter()
        .find_map(|prefix| command.strip_prefix(prefix));
        if let Some(number) = single {
            if !number
                .split('.')
                .all(|part| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit()))
            {
                return None;
            }
        } else if !matches!(
            command.as_str(),
            "/run-plan" | "ejecuta el plan" | "ejecuta todas las tareas del plan" | "run the plan"
        ) {
            return None;
        }
        self.open = true;
        if self.running() || !self.error.is_empty() {
            return Some(Err("Review the current plan in Agent tasks.".into()));
        }
        let mut pending = self
            .plans
            .iter()
            .filter(|p| p.state == "pending" || single.is_some() && p.state == "paused");
        let Some(plan) = pending.next() else {
            return Some(Err("No pending plan. Review Agent tasks.".into()));
        };
        if pending.next().is_some() {
            return Some(Err("Choose the plan to run in Agent tasks.".into()));
        }
        if let Some(number) = single {
            let Some(step) = numbered_step(&plan.steps, number) else {
                return Some(Err(
                    "Task not found. Check the numbering in Agent tasks.".into()
                ));
            };
            if step.state != "pending" {
                return Some(Err(format!("Task {number} is {}.", step.state)));
            }
            if step.spec.dependencies.iter().any(|id| {
                !plan
                    .steps
                    .iter()
                    .any(|s| s.spec.id == *id && s.state == "completed")
            }) {
                return Some(Err("Finish the prerequisite tasks first.".into()));
            }
            let (path, mut body) = run_action(plan);
            body["step_id"] = json!(step.spec.id);
            return Some(Ok((path, body)));
        }
        Some(Ok(run_action(plan)))
    }
    pub fn visible(&self) -> bool {
        self.open
    }
    pub fn toggle_panel(&mut self) {
        self.open = !self.open;
        self.refresh();
    }
    pub fn refresh(&mut self) {
        // A plan can be saved while a previous list request is in flight.
        self.refresh_queued = true;
        self.next = Instant::now();
    }
    pub fn summary(&self) -> Option<String> {
        let plan = self.plans.iter().min_by_key(|p| match p.state.as_str() {
            "running" => 0,
            "paused" | "blocked" | "failed" => 1,
            "pending" => 2,
            _ => 3,
        })?;
        let leaves = plan.leaves();
        let (done, total) = plan.progress();
        let current = leaves.clone().find(|s| s.state == "running");
        let next = leaves.clone().find(|s| {
            s.state == "pending"
                && s.spec.dependencies.iter().all(|id| {
                    plan.steps
                        .iter()
                        .any(|prior| prior.spec.id == *id && prior.state == "completed")
                })
        });
        let status = if let Some(step) = current {
            format!("Now: {}", step.spec.title)
        } else if matches!(plan.state.as_str(), "blocked" | "failed") {
            format!(
                "{}: {}",
                plan.state,
                leaves
                    .filter(|s| s.error.is_some())
                    .find_map(|s| s.error.as_deref())
                    .unwrap_or("Review required")
            )
        } else if let Some(step) = next {
            format!("{} · Next: {}", plan.state, step.spec.title)
        } else {
            plan.state.clone()
        };
        Some(format!("{done}/{total} done · {status}"))
    }

    pub fn running(&self) -> bool {
        self.plans.iter().any(|plan| plan.state == "running")
    }
    pub fn received(&mut self, result: Result<Vec<Plan>, String>, created: bool) -> bool {
        self.pending = false;
        let mut refresh = false;
        match result {
            Ok(plans) => {
                if created {
                    self.title.clear();
                    self.instructions.clear();
                }
                self.error.clear();
                refresh = plans.iter().any(|plan| {
                    let previous = self.plans.iter().find(|old| old.id == plan.id);
                    previous.is_none_or(|old| old.revision < plan.revision)
                        && (plan.state == "running"
                            || previous.is_some_and(|old| old.state == "running"))
                });
                for plan in &plans {
                    if self
                        .plans
                        .iter()
                        .all(|old| old.id != plan.id || old.revision < plan.revision)
                    {
                        if !self.plans.iter().any(|old| old.id == plan.id) {
                            self.expanded.insert(plan.id.clone());
                            if matches!(
                                plan.state.as_str(),
                                "pending" | "running" | "blocked" | "paused"
                            ) {
                                self.open = true;
                            }
                        }
                        for group in plan.steps.iter().filter_map(|s| s.spec.parent.as_ref()) {
                            if !self.plans.iter().any(|old| {
                                old.id == plan.id
                                    && old
                                        .steps
                                        .iter()
                                        .any(|s| s.spec.parent.as_ref() == Some(group))
                            }) {
                                self.expanded.insert(format!("{}:{group}", plan.id));
                            }
                        }
                    }
                }
                self.plans = plans;
            }
            Err(error) => self.error = error,
        }
        self.next = Instant::now()
            + if self.refresh_queued {
                Duration::ZERO
            } else if self.running() {
                Duration::from_millis(450)
            } else {
                Duration::from_secs(2)
            };
        refresh
    }
    pub fn due(&self) -> bool {
        !self.pending && self.next <= Instant::now()
    }
    pub fn schedule(&self, ctx: &egui::Context) {
        if !self.pending {
            ctx.request_repaint_after(self.next.saturating_duration_since(Instant::now()));
        }
    }
    pub fn requesting(&mut self) {
        self.refresh_queued = false;
        self.pending = true;
    }
    pub fn render(
        &mut self,
        ui: &mut egui::Ui,
        enabled: bool,
        conversation: &str,
        profile: &str,
    ) -> Option<Action> {
        ui.shrink_clip_rect(ui.available_rect_before_wrap());
        ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
        ui.spacing_mut().scroll.floating = false;
        let mut action = None;
        let running = self.running();
        self.schedule(ui.ctx());
        ui.horizontal_wrapped(|ui| {
            ui.strong("Agent tasks");
            if ui.button("Refresh plans").clicked() {
                self.refresh();
            }
        });
        ui.separator();
        {
            egui::ScrollArea::vertical().id_salt(("agent-plans",conversation)).min_scrolled_height(0.).auto_shrink([false,false]).show(ui,|ui|{
                ui.set_width(ui.available_width());
                if let Some(summary)=self.summary(){
                    ui.add(egui::Label::new(summary).wrap());
                }else if self.error.is_empty(){
                    ui.small(if self.pending {"Loading plans..."}else{"Ask the model to add steps to Agent tasks, or create a plan below."});
                }
                ui.separator();
                if !self.error.is_empty(){ui.label(&self.error);}
                let mut ordered:Vec<_>=self.plans.iter().collect();
                ordered.sort_by_key(|p|match p.state.as_str(){"running"=>0,"blocked"|"paused"|"failed"=>1,"pending"=>2,_=>3});
                for plan in ordered {
                    if toggle(ui,&mut self.expanded,&plan.id,format!("{} · {} · r{}",plan.title,plan.state,plan.revision)) {
                        plan.checklist(ui);
                        if !running && plan.state=="pending" {
                            ui.small("Run plan starts all ready tasks. For one task or group, type /run-task 1 or /run-task 1.2 in chat.");
                            if ui.add_enabled(enabled && !self.pending,egui::Button::new("Run plan")).clicked(){
                                action=Some(run_action(plan));
                            }
                        }
                        tree(ui,&plan.steps,None,&plan.id,"",&mut self.expanded);
                        ui.collapsing("Plan details",|ui|{ui.label(&plan.objective);});

                        if let Some(cp)=&plan.checkpoint {
                            let count=|v:Option<u64>|v.map_or_else(||"?".to_string(),|n|n.to_string());
                            ui.small(format!("Checkpoint · {} · {}{} · Prompt {} / {} · Output {} · {}",cp.step_id,if cp.restored{"restored"}else{"saved"},if cp.compacted{" · context compacted"}else{""},count(cp.prompt_tokens),count(cp.context_tokens),count(cp.output_tokens),cp.completion_reason.as_deref().unwrap_or("no provider reason")));
                        }
                        ui.horizontal_wrapped(|ui|{

                            if plan.state=="running" {
                                for (verb,label) in [("pause","Pause after step"),("stop","Stop now")]{
                                    if ui.add_enabled(!self.pending,egui::Button::new(label)).clicked(){
                                        action=Some((format!("/agent/plans/{}/{verb}",plan.id),json!({"revision":plan.revision})));
                                    }
                                }
                            }
                            if enabled&&!running&&!self.pending&&matches!(plan.state.as_str(),"paused"|"blocked"|"failed"){
                                let path=format!("/agent/plans/{}/resume",plan.id);
                                if ui.button("Resume").clicked(){action=Some((path.clone(),json!({"revision":plan.revision})));}
                                if !profile.is_empty()&&profile!=plan.profile_id&&ui.button(format!("Resume with {profile}")).clicked(){action=Some((path,json!({"revision":plan.revision,"profile_id":profile})));}
                            }
                            if ui.add_enabled(!self.pending&&matches!(plan.state.as_str(),"running"|"pending"|"paused"|"blocked"),egui::Button::new("Cancel plan")).clicked(){
                                action=Some((format!("/agent/plans/{}/cancel",plan.id),json!({"revision":plan.revision})));
                            }
                        });
                        for step in &plan.steps{
                            if enabled&&!self.pending&&!running &&step.error.as_deref()==Some("permission_review_required")&&let Some(request)=&step.request_id&&ui.button(format!("Request fresh approval · {}",step.spec.title)).clicked(){
                                action=Some((format!("/agent/plans/{}/resume",plan.id),json!({"revision":plan.revision,"review_request_id":request})));
                            }
                        }
                    }
                }
                ui.collapsing("New plan",|ui|{
                    let label=ui.label("Plan title").id;
                    ui.add(egui::TextEdit::singleline(&mut self.title).desired_width(ui.available_width()).char_limit(200)).labelled_by(label);
                    let label=ui.label("One task per line. Indent subtasks with two spaces.").id;
                    ui.add(egui::TextEdit::multiline(&mut self.instructions).desired_width(ui.available_width()).desired_rows(2).char_limit(8192)).labelled_by(label);
                    ui.horizontal_wrapped(|ui|{
                        ui.label("Attempt limit");ui.add(egui::DragValue::new(&mut self.attempts).range(1..=3));
                        ui.label("Idle limit (seconds)");ui.add(egui::DragValue::new(&mut self.idle).range(5..=1800));
                        ui.label("Time limit (seconds)");ui.add(egui::DragValue::new(&mut self.seconds).range(10..=1800));
                    });
                    let parsed=manual_steps(&self.instructions);
                    if !self.instructions.trim().is_empty() && parsed.is_none(){ui.small("Use two spaces per level without skipping a parent. Limit: 32 rows.");}
                    if ui.add_enabled(enabled&&!self.pending&&!running&&!self.title.trim().is_empty()&&parsed.is_some()&&!profile.is_empty(),egui::Button::new("Save plan")).clicked()
                        && let Some(steps)=parsed{
                        action=Some(("/agent/plans".into(),json!({"title":self.title.trim(),"objective":self.title.trim(),"conversation_id":conversation,"profile_id":profile,"steps":steps,"limits":{"max_attempts":self.attempts,"max_steps":32,"max_seconds":self.seconds,"idle_seconds":self.idle}})));
                    }
                });
            });
        }
        action
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn snapshot(revision: i64, state: &str) -> Vec<Plan> {
        serde_json::from_value(json!([{
            "id":"a","title":"Review","objective":"Verify changes","revision":revision,"state":state,
            "steps":[
                {"spec":{"id":"g","title":"Work","instruction":"Group","dependencies":[]},"state":state,"attempts":0},
                {"spec":{"id":"s","title":"Check","instruction":"Check draft","parent":"g","dependencies":[]},"state":state,"attempts":1}
            ]
        }])).unwrap()
    }

    #[test]
    fn long_plan_labels_stay_inside_the_resized_column() {
        let ctx = egui::Context::default();
        let mut panel = Panel::default();
        let mut plans = snapshot(1, "completed");
        plans[0].title = "Prepare the React frontend and verify Spring Boot integration ".repeat(3);
        plans[0].steps[1].spec.title =
            "Configure a production controller with CORS, validation and documentation ".repeat(2);
        panel.received(Ok(plans), false);
        panel.expanded.insert("a".into());
        panel.expanded.insert("a:g".into());
        for width in [415., 192., 245., 192., 400.] {
            ctx.run_ui(egui::RawInput::default(), |ui| {
                ui.set_width(width);
                ui.set_height(350.);
                panel.render(ui, true, "fixture", "mock");
                assert!(
                    ui.min_rect().width() <= width + 1.,
                    "Panel overflow: {:?} for {width}",
                    ui.min_rect()
                );
                assert!(ui.min_rect().height() <= 351.);
            })
            .textures_delta
            .clear();
        }
    }

    #[test]
    fn numbered_tasks_use_the_visible_hierarchy_and_preserve_scope() {
        let mut panel = Panel::default();
        panel.received(Ok(snapshot(4, "pending")), false);
        for (command, id) in [("Haz la tarea 1", "g"), ("haz la subtarea 1.1", "s")] {
            let (_, body) = panel.start_command(command).unwrap().unwrap();
            assert_eq!(body["step_id"], id);
            assert_eq!(body["revision"], 4);
        }
        assert!(panel.start_command("no hagas la tarea 1").is_none());
        assert!(panel.start_command("haz la tarea 1 y luego 2").is_none());
        assert!(panel.start_command("haz la tarea 1.9").unwrap().is_err());
        let tasks = manual_steps("Frontend\n  Setup\n  Test\nBackend").unwrap();
        assert_eq!(tasks[0]["dependencies"], json!([]));
        assert_eq!(tasks[1]["parent"], "task-1");
        assert_eq!(tasks[2]["dependencies"], json!(["task-2"]));
        assert_eq!(tasks[3]["dependencies"], json!(["task-3"]));
        assert!(manual_steps("  Orphan").is_none());
        assert_eq!(manual_steps("Only one").unwrap().len(), 1);
    }

    #[test]
    fn one_owner_command_runs_only_an_unambiguous_pending_revision() {
        let mut panel = Panel::default();
        panel.received(Ok(snapshot(3, "pending")), false);
        assert!(panel.start_command("actualiza las tareas").is_none());
        assert!(panel.start_command("Do not run the plan").is_none());
        let (path, body) = panel.start_command("Ejecuta el plan.").unwrap().unwrap();
        assert_eq!(path, "/agent/plans/a/run");
        assert_eq!(body["revision"], 3);
        panel.plans.extend(snapshot(2, "pending"));
        assert!(panel.start_command("/run-plan").unwrap().is_err());
    }

    #[test]
    fn new_plans_expand_and_track_core_revisions_even_when_hidden() {
        let mut panel = Panel::default();
        panel.requesting();
        panel.refresh();
        assert!(!panel.due());
        assert!(!panel.received(Ok(snapshot(1, "pending")), false));
        assert!(panel.due() && panel.visible());
        assert!(panel.expanded.contains("a:g"));
        assert!(panel.summary().unwrap().contains("Next: Check"));
        panel.toggle_panel();
        panel.requesting();
        assert!(panel.received(Ok(snapshot(2, "running")), false));
        assert!(!panel.visible());
        assert!(panel.summary().unwrap().contains("Now: Check"));
        assert!(panel.received(Ok(snapshot(3, "completed")), false));
        assert_eq!(panel.summary().as_deref(), Some("1/1 done · completed"));
    }
}
