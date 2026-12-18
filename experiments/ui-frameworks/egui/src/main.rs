#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use eframe::egui;
use egui_commonmark::{CommonMarkCache, CommonMarkViewer};
use std::{
    sync::mpsc,
    time::{Duration, Instant},
};
use ui_study_common::{
    Fixture, HEALTH_URL, Scenario, frame_stats, mark_ready, token_count, write_frame_stats,
};

struct Study {
    fixture: Fixture,
    scenario: Scenario,
    messages: Vec<String>,
    selected: usize,
    draft: String,
    streaming: String,
    stream_start: Option<Instant>,
    sent: usize,
    started: Instant,
    status: String,
    health_rx: Option<mpsc::Receiver<String>>,
    last_health: Instant,
    cache: CommonMarkCache,
    ready: bool,
    settings: bool,
    dark: bool,
    cycle: u64,
    frame_intervals: Vec<f64>,
    last_frame: Option<Instant>,
    last_metrics: Instant,
}

impl Study {
    fn new(ctx: &egui::Context) -> Self {
        egui_extras::install_image_loaders(ctx);
        let fixture = Fixture::load();
        let scenario = Scenario::from_env();
        let messages = fixture.messages(scenario.count, scenario.rich);
        ctx.set_visuals(egui::Visuals::dark());
        Self {
            fixture,
            scenario,
            messages,
            selected: 0,
            draft: String::new(),
            streaming: String::new(),
            stream_start: None,
            sent: 0,
            started: Instant::now(),
            status: "Checking".into(),
            health_rx: None,
            last_health: Instant::now() - Duration::from_secs(6),
            cache: CommonMarkCache::default(),
            ready: false,
            settings: false,
            dark: true,
            cycle: 0,
            frame_intervals: Vec::new(),
            last_frame: None,
            last_metrics: Instant::now(),
        }
    }

    fn refresh(&mut self, ctx: &egui::Context) {
        if self.health_rx.is_some() {
            return;
        }
        let (tx, rx) = mpsc::channel();
        self.health_rx = Some(rx);
        self.last_health = Instant::now();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let config = ureq::Agent::config_builder()
                .timeout_global(Some(Duration::from_secs(3)))
                .build();
            let agent: ureq::Agent = config.into();
            let status = agent
                .get(HEALTH_URL)
                .call()
                .ok()
                .and_then(|mut response| response.body_mut().read_to_string().ok())
                .and_then(|body| serde_json::from_str::<serde_json::Value>(&body).ok())
                .filter(|data| data["status"] == "ok")
                .map(|data| format!("Online · {}", data["version"].as_str().unwrap_or("unknown")))
                .unwrap_or_else(|| "Offline".into());
            let _ = tx.send(status);
            ctx.request_repaint();
        });
    }

    fn switch(&mut self, selected: usize) {
        self.selected = selected;
        self.messages = self
            .fixture
            .messages(self.scenario.count, self.scenario.rich);
        self.cache = CommonMarkCache::default();
    }
}

impl eframe::App for Study {
    fn logic(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        if let Some(rx) = &self.health_rx {
            if let Ok(status) = rx.try_recv() {
                self.status = status;
                self.health_rx = None;
            }
        }
        let hidden = ctx.input(|i| i.viewport().minimized.unwrap_or(false));
        if !hidden && self.last_health.elapsed() >= Duration::from_secs(5) {
            self.refresh(ctx);
        }
        if !hidden {
            ctx.request_repaint_after(
                Duration::from_secs(5).saturating_sub(self.last_health.elapsed()),
            );
        }
        let elapsed = self.started.elapsed();
        if self.scenario.rate > 0 && self.stream_start.is_none() && self.ready {
            self.stream_start = Some(Instant::now());
        }
        if !hidden {
            if let Some(start) = self.stream_start {
                let rate = if self.scenario.rate == 0 {
                    50
                } else {
                    self.scenario.rate
                };
                let count = token_count(start.elapsed(), rate);
                for index in self.sent..count {
                    self.streaming
                        .push_str(&self.fixture.tokens[index % self.fixture.tokens.len()]);
                }
                self.sent = count;
                ctx.request_repaint_after(Duration::from_millis(16));
            }
        }
        if self.scenario.mode == "switch" || self.scenario.mode == "clear" {
            let cycle = elapsed.as_secs() / 2;
            if cycle != self.cycle {
                self.cycle = cycle;
                if self.scenario.mode == "clear" {
                    self.messages = Vec::new();
                    self.cache = CommonMarkCache::default();
                } else {
                    self.switch(cycle as usize % self.fixture.conversations.len());
                }
            }
            ctx.request_repaint_after(Duration::from_millis(100));
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _: &mut eframe::Frame) {
        if self.scenario.rate > 0
            || self.scenario.mode == "scroll"
            || self.scenario.mode == "resize"
        {
            let now = Instant::now();
            if let Some(last) = self.last_frame {
                self.frame_intervals
                    .push((now - last).as_secs_f64() * 1000.0);
            }
            self.last_frame = Some(now);
            if self.last_metrics.elapsed() >= Duration::from_secs(1) {
                if let Some(stats) = frame_stats(&self.frame_intervals) {
                    write_frame_stats(&stats);
                }
                self.last_metrics = now;
            }
        }
        let ctx = ui.ctx().clone();
        let narrow = ui.available_width() < 650.0;
        ui.horizontal(|ui| {
            ui.heading("Xanode · UI study");
            ui.label(&self.status);
            if ui.button("Refresh").clicked() {
                self.refresh(&ctx);
            }
            if ui.button("Settings").clicked() {
                self.settings = !self.settings;
            }
        });
        ui.separator();
        if self.settings {
            ui.horizontal(|ui| {
                if ui.checkbox(&mut self.dark, "Dark theme").changed() {
                    ctx.set_visuals(if self.dark {
                        egui::Visuals::dark()
                    } else {
                        egui::Visuals::light()
                    });
                }
                if ui.button("Clear conversations").clicked() {
                    self.messages = Vec::new();
                    self.cache = CommonMarkCache::default();
                    self.streaming.clear();
                    self.stream_start = None;
                }
            });
        }
        if narrow {
            egui::ComboBox::from_label("Conversations")
                .selected_text(&self.fixture.conversations[self.selected])
                .show_ui(ui, |ui| {
                    for index in 0..self.fixture.conversations.len() {
                        if ui
                            .selectable_label(
                                index == self.selected,
                                &self.fixture.conversations[index],
                            )
                            .clicked()
                        {
                            self.switch(index);
                        }
                    }
                });
        }
        ui.horizontal_top(|ui| {
            if !narrow {
                ui.vertical(|ui| {
                    ui.set_width(180.0);
                    ui.heading("Conversations");
                    for index in 0..self.fixture.conversations.len() {
                        if ui
                            .selectable_label(
                                index == self.selected,
                                &self.fixture.conversations[index],
                            )
                            .clicked()
                        {
                            self.switch(index);
                        }
                    }
                });
                ui.separator();
            }
            ui.vertical(|ui| {
                ui.set_width(ui.available_width());
                ui.heading(&self.fixture.conversations[self.selected]);
                let height = if self.scenario.rich { 220.0 } else { 96.0 };
                let mut scroll = egui::ScrollArea::vertical()
                    .max_height((ui.available_height() - 115.0).max(100.0));
                if self.scenario.mode == "scroll" || self.scenario.mode == "resize" {
                    let offset = (self.started.elapsed().as_secs_f32() * 480.0)
                        % (self.messages.len() as f32 * height).max(1.0);
                    scroll = scroll.vertical_scroll_offset(offset);
                    ctx.request_repaint_after(Duration::from_millis(16));
                }
                scroll.show_rows(ui, height, self.messages.len(), |ui, rows| {
                    for row in rows {
                        ui.allocate_ui_with_layout(
                            egui::vec2(ui.available_width(), height),
                            egui::Layout::top_down(egui::Align::Min),
                            |ui| {
                                ui.label(
                                    egui::RichText::new(if row % 2 == 0 {
                                        "You"
                                    } else {
                                        "Assistant"
                                    })
                                    .strong(),
                                );
                                CommonMarkViewer::new().show(
                                    ui,
                                    &mut self.cache,
                                    &self.messages[row],
                                );
                                if self.scenario.rich {
                                    ui.add(
                                        egui::Image::new(egui::include_image!("../../preview.png"))
                                            .fit_to_exact_size(egui::vec2(96.0, 48.0)),
                                    );
                                }
                                ui.separator();
                            },
                        );
                    }
                });
                ui.label(egui::RichText::new("Assistant response").strong());
                egui::ScrollArea::vertical()
                    .max_height(45.0)
                    .id_salt("stream")
                    .stick_to_bottom(true)
                    .show(ui, |ui| {
                        ui.label(&self.streaming);
                    });
                ui.horizontal(|ui| {
                    ui.text_edit_singleline(&mut self.draft);
                    if ui.button("Send").clicked() && !self.draft.trim().is_empty() {
                        self.messages.push(std::mem::take(&mut self.draft));
                        self.streaming.clear();
                        self.sent = 0;
                        self.stream_start = Some(Instant::now());
                    }
                });
            });
        });
        if !self.ready {
            self.ready = true;
            mark_ready();
        }
    }
}

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1000.0, 720.0])
            .with_min_inner_size([360.0, 420.0]),
        renderer: eframe::Renderer::Glow,
        ..Default::default()
    };
    eframe::run_native(
        "Xanode UI Study · egui",
        options,
        Box::new(|cc| Ok(Box::new(Study::new(&cc.egui_ctx)))),
    )
}
