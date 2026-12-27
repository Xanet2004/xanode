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

fn toggle(
    ui: &mut egui::Ui,
    expanded: &mut std::collections::HashSet<String>,
    key: &str,
    title: String,
) -> bool {
    let open = expanded.contains(key);
    if ui.button(title).clicked() {
        if open {
            expanded.remove(key);
        } else {
            expanded.insert(key.to_owned());
        }
    }
    expanded.contains(key)
}

fn tree(
    ui: &mut egui::Ui,
    steps: &[Step],
    parent: Option<&str>,
    plan: &str,
    expanded: &mut std::collections::HashSet<String>,
) {
    for step in steps
        .iter()
        .filter(|step| step.spec.parent.as_deref() == parent)
    {
        let key = format!("{plan}:{}", step.spec.id);
        if toggle(
            ui,
            expanded,
            &key,
            format!("{} · {}", step.spec.title, step.state),
        ) {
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
                tree(ui, steps, Some(&step.spec.id), plan, expanded);
            });
        }
    }
}

pub(crate) type Action = (String, Value);
pub(crate) struct Panel {
    open: bool,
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
impl Panel {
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
                self.plans = plans;
            }
            Err(error) => self.error = error,
        }
        self.next = Instant::now()
            + if self.running() {
                Duration::from_millis(450)
            } else {
                Duration::from_secs(5)
            };
        refresh
    }
    pub fn due(&self) -> bool {
        !self.pending && self.next <= Instant::now()
    }
    pub fn requesting(&mut self) {
        self.pending = true;
    }
    pub fn render(
        &mut self,
        ui: &mut egui::Ui,
        enabled: bool,
        conversation: &str,
        profile: &str,
    ) -> Option<Action> {
        let mut action = None;
        let running = self.running();
        if !self.pending {
            ui.ctx()
                .request_repaint_after(self.next.saturating_duration_since(Instant::now()));
        }
        if ui
            .button(if running {
                "Agent tasks · running"
            } else {
                "Agent tasks"
            })
            .clicked()
        {
            self.open = !self.open;
            self.next = Instant::now();
        }
        if self.open {
            egui::ScrollArea::vertical().id_salt("agent-plans").max_height((ui.ctx().content_rect().height()*0.26).max(85.)).show(ui,|ui|{
                if ui.button("Refresh plans").clicked(){self.next=Instant::now();}
                if !self.error.is_empty(){ui.label(&self.error);}
                for plan in &self.plans {
                    if toggle(ui,&mut self.expanded,&plan.id,format!("{} · {} · r{}",plan.title,plan.state,plan.revision)) {
                        ui.label(&plan.objective);
                        if let Some(cp)=&plan.checkpoint {
                            let count=|v:Option<u64>|v.map_or_else(||"?".to_string(),|n|n.to_string());
                            ui.small(format!("Checkpoint · {} · {}{} · Prompt {} / {} · Output {} · {}",cp.step_id,if cp.restored{"restored"}else{"saved"},if cp.compacted{" · context compacted"}else{""},count(cp.prompt_tokens),count(cp.context_tokens),count(cp.output_tokens),cp.completion_reason.as_deref().unwrap_or("no provider reason")));
                        }
                        ui.horizontal_wrapped(|ui|{
                            if ui.add_enabled(enabled&&!running&&!self.pending&&plan.state=="pending",egui::Button::new("Run plan")).clicked(){
                                action=Some((format!("/agent/plans/{}/run",plan.id),json!({"revision":plan.revision})));
                            }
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
                        tree(ui,&plan.steps,None,&plan.id,&mut self.expanded);
                    }
                }
                ui.collapsing("New plan",|ui|{
                    let label=ui.label("Plan title").id;
                    ui.add(egui::TextEdit::singleline(&mut self.title).char_limit(200)).labelled_by(label);
                    let label=ui.label("Text tasks, one per line").id;
                    ui.add(egui::TextEdit::multiline(&mut self.instructions).desired_rows(2).char_limit(8192)).labelled_by(label);
                    ui.horizontal_wrapped(|ui|{
                        ui.label("Attempt limit");ui.add(egui::DragValue::new(&mut self.attempts).range(1..=3));
                        ui.label("Idle limit (seconds)");ui.add(egui::DragValue::new(&mut self.idle).range(5..=1800));
                        ui.label("Time limit (seconds)");ui.add(egui::DragValue::new(&mut self.seconds).range(10..=1800));
                    });
                    let lines:Vec<_>=self.instructions.lines().map(str::trim).filter(|line|!line.is_empty()).collect();
                    if ui.add_enabled(enabled&&!self.pending&&!running&&!self.title.trim().is_empty()&&(1..=32).contains(&lines.len())&&!profile.is_empty(),egui::Button::new("Save plan")).clicked(){
                        let steps=lines.iter().enumerate().map(|(index,line)|json!({"id":format!("task-{}",index+1),"title":line.chars().take(120).collect::<String>(),"instruction":line,"dependencies":if index==0{vec![]}else{vec![format!("task-{index}")]}})).collect::<Vec<_>>();
                        action=Some(("/agent/plans".into(),json!({"title":self.title.trim(),"objective":self.title.trim(),"conversation_id":conversation,"profile_id":profile,"steps":steps,"limits":{"max_attempts":self.attempts,"max_steps":32,"max_seconds":self.seconds,"idle_seconds":self.idle}})));
                    }
                });
            });
        }
        action
    }
}
