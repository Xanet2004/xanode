//! Capture only the application's rendered viewport. Synthetic chat never enters production.
use eframe::{
    App,
    egui::{self, RichText},
};
use egui_commonmark::{CommonMarkCache, CommonMarkViewer};
use std::{
    path::PathBuf,
    time::{Duration, Instant},
};
use xanode_desktop::{Connection, HealthApp, theme::Theme, window_options};

struct Preview {
    health: Option<HealthApp>,
    theme: Theme,
    output: Option<PathBuf>,
    expected: Option<String>,
    resize: bool,
    started: Instant,
    cache: CommonMarkCache,
    draft: String,
    fixture: serde_json::Value,
}

impl App for Preview {
    fn clear_color(&self, visuals: &egui::Visuals) -> [f32; 4] {
        if let Some(health) = &self.health {
            health.clear_color(visuals)
        } else {
            egui::Rgba::from(self.theme.background()).to_array()
        }
    }

    fn logic(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        if self.resize {
            ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(egui::vec2(520., 500.)));
            self.resize = false;
        }
        if let Some(health) = &mut self.health {
            health.logic(ctx, frame);
        }
        if self.output.is_some() {
            ctx.request_repaint_after(Duration::from_millis(100));
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        if let Some(health) = &mut self.health {
            health.ui(ui, frame);
        } else {
            self.chat(ui);
        }
        let settled = self
            .health
            .as_ref()
            .is_none_or(|app| *app.connection() != Connection::Checking);
        if settled && self.started.elapsed() > Duration::from_secs(1) {
            if let Some(output) = self.output.take() {
                if let Some(expected) = &self.expected {
                    let connection = self.health.as_ref().unwrap().connection();
                    assert!(
                        match expected.as_str() {
                            "online" => matches!(connection, Connection::Online(_)),
                            "offline" => *connection == Connection::Offline,
                            "error" => *connection == Connection::InvalidResponse,
                            _ => false,
                        },
                        "Unexpected health state: {connection:?}"
                    );
                }
                let ctx = ui.ctx().clone();
                ui.ctx().request_screenshot(move |image| {
                    let bytes: Vec<u8> = image
                        .pixels
                        .iter()
                        .flat_map(|pixel| pixel.to_srgba_unmultiplied())
                        .collect();
                    image::save_buffer(
                        output,
                        &bytes,
                        image.width() as u32,
                        image.height() as u32,
                        image::ColorType::Rgba8,
                    )
                    .expect("Write viewport PNG");
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                });
            }
        } else if self.started.elapsed() > Duration::from_secs(12) {
            panic!("The preview did not settle");
        }
    }
}

impl Preview {
    fn chat(&mut self, ui: &mut egui::Ui) {
        let theme = self.theme;
        egui::Frame::new().inner_margin(20).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("Xanode")
                        .size(28.)
                        .color(theme.accent())
                        .strong(),
                );
                ui.label(RichText::new("Interface preview").color(theme.muted()));
            });
            ui.add_space(12.);
            ui.horizontal_top(|ui| {
                if ui.available_width() > 650. {
                    ui.allocate_ui_with_layout(
                        egui::vec2(230., 0.),
                        egui::Layout::top_down(egui::Align::Min),
                        |ui| {
                            theme.card().show(ui, |ui| {
                                ui.set_width(180.);
                                ui.label(RichText::new("Conversations").size(20.).strong());
                                ui.add_space(12.);
                                for (index, item) in self.fixture["conversations"]
                                    .as_array()
                                    .unwrap()
                                    .iter()
                                    .enumerate()
                                {
                                    let text = RichText::new(item.as_str().unwrap()).color(
                                        if index == 1 {
                                            theme.accent()
                                        } else {
                                            theme.text()
                                        },
                                    );
                                    ui.label(text);
                                }
                                ui.add_space(26.);
                                ui.label(RichText::new("Local workspace").color(theme.muted()));
                            });
                        },
                    );
                }
                ui.vertical(|ui| {
                    ui.heading("Coding review");
                    ui.label(RichText::new("Synthetic conversation").color(theme.muted()));
                    ui.add_space(6.);
                    egui::ScrollArea::vertical()
                        .max_height((ui.available_height() - 115.).max(100.))
                        .show(ui, |ui| {
                            theme.card().show(ui, |ui| {
                                ui.set_min_width(ui.available_width());
                                ui.label(RichText::new("You").strong());
                                ui.label("Review the local health endpoint and client lifecycle.");
                            });
                            theme.card().show(ui, |ui| {
                                ui.set_min_width(ui.available_width());
                                ui.label(RichText::new("Xanode").strong().color(theme.accent()));
                                CommonMarkViewer::new().show(
                                    ui,
                                    &mut self.cache,
                                    self.fixture["rich"].as_str().unwrap(),
                                );
                            });
                        });
                    theme.card().show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.add_sized(
                                [((ui.available_width() - 90.).max(100.)), 35.],
                                egui::TextEdit::singleline(&mut self.draft)
                                    .hint_text("Message Xanode"),
                            );
                            let _ = theme.action(ui, "Send");
                        });
                    });
                });
            });
        });
    }
}

fn main() -> eframe::Result {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mode = args.first().map(String::as_str).unwrap_or("chat");
    let theme = if mode == "health-light" {
        Theme::Light
    } else {
        Theme::Dark
    };
    let output = args.get(1).map(PathBuf::from);
    let expected = args.get(2).cloned();
    let mut options = window_options();
    if mode == "chat" {
        options.viewport = options.viewport.with_inner_size([1000., 700.]);
    }
    eframe::run_native(
        "Xanode visual preview",
        options,
        Box::new(move |cc| {
            let health = if mode == "chat" {
                None
            } else {
                let mut health = HealthApp::new(&cc.egui_ctx);
                health.set_theme(&cc.egui_ctx, theme);
                Some(health)
            };
            theme.apply(&cc.egui_ctx);
            Ok(Box::new(Preview {
                health,
                theme,
                output,
                expected,
                resize: mode == "health-light",
                started: Instant::now(),
                cache: CommonMarkCache::default(),
                draft: String::new(),
                fixture: serde_json::from_str(include_str!(
                    "../../../../experiments/ui-frameworks/fixture.json"
                ))
                .unwrap(),
            }))
        }),
    )
}
