mod agent_panel;
mod chat;
mod health;
mod voice;
pub use chat::ChatApp;
mod launcher;
pub mod theme;
pub use launcher::{check_local_core, start_local_core};

use eframe::egui::{self, RichText};
pub use health::{Connection, ENDPOINT};
use std::{
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};
use theme::Theme;

const POLL_INTERVAL: Duration = Duration::from_secs(5);

pub fn window_options() -> eframe::NativeOptions {
    eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([850., 580.])
            .with_min_inner_size([340., 400.]),
        renderer: eframe::Renderer::Glow,
        ..Default::default()
    }
}

pub struct HealthApp {
    theme: Theme,
    connection: Connection,
    pending: Option<mpsc::Receiver<Connection>>,
    next_poll: Instant,
    endpoint: String,
}

impl HealthApp {
    pub fn new(ctx: &egui::Context) -> Self {
        let theme = Theme::Dark;
        theme.apply(ctx);
        Self {
            theme,
            connection: Connection::Checking,
            pending: None,
            next_poll: Instant::now(),
            endpoint: ENDPOINT.into(),
        }
    }

    pub fn connection(&self) -> &Connection {
        &self.connection
    }
    fn set_endpoint(&mut self, ctx: &egui::Context, endpoint: String) {
        self.endpoint = endpoint;
        self.pending = None;
        self.next_poll = Instant::now();
        self.refresh(ctx);
    }

    pub fn set_theme(&mut self, ctx: &egui::Context, theme: Theme) {
        self.theme = theme;
        theme.apply(ctx);
    }

    pub fn refresh(&mut self, ctx: &egui::Context) {
        if self.pending.is_some() {
            return;
        }
        self.connection = Connection::Checking;
        let (sender, receiver) = mpsc::channel();
        self.pending = Some(receiver);
        let ctx = ctx.clone();
        let endpoint = self.endpoint.clone();
        thread::spawn(move || {
            let _ = sender.send(health::fetch_health(&endpoint));
            ctx.request_repaint();
        });
    }
}

impl eframe::App for HealthApp {
    fn clear_color(&self, _: &egui::Visuals) -> [f32; 4] {
        egui::Rgba::from(self.theme.background()).to_array()
    }

    fn logic(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        if let Some(receiver) = &self.pending {
            let result = match receiver.try_recv() {
                Ok(result) => Some(result),
                Err(mpsc::TryRecvError::Disconnected) => Some(Connection::Offline),
                Err(mpsc::TryRecvError::Empty) => None,
            };
            if let Some(result) = result {
                self.connection = match result {
                    Connection::Online(version) if version != env!("CARGO_PKG_VERSION") => {
                        Connection::Incompatible(version)
                    }
                    result => result,
                };
                self.pending = None;
                self.next_poll = Instant::now() + POLL_INTERVAL;
            }
        }
        let minimized = ctx.input(|input| input.viewport().minimized.unwrap_or(false));
        if !minimized && self.pending.is_none() {
            if Instant::now() >= self.next_poll {
                self.refresh(ctx);
            } else {
                ctx.request_repaint_after(self.next_poll.saturating_duration_since(Instant::now()));
            }
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _: &mut eframe::Frame) {
        self.render(ui);
    }
}

impl HealthApp {
    fn render(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        egui::ScrollArea::vertical().show(ui, |ui| {
            let width = (ui.available_width() - 24.).clamp(0., 680.);
            ui.vertical_centered(|ui| {
                ui.add_space(28.);
                ui.set_width(width);
                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        RichText::new("Xanode")
                            .size(30.)
                            .strong()
                            .color(self.theme.accent()),
                    );
                    ui.label(RichText::new("Local Core").color(self.theme.muted()));
                    let label = if self.theme == Theme::Dark {
                        "Light theme"
                    } else {
                        "Dark theme"
                    };
                    if self.theme.action(ui, label).clicked() {
                        let theme = if self.theme == Theme::Dark {
                            Theme::Light
                        } else {
                            Theme::Dark
                        };
                        self.set_theme(&ctx, theme);
                    }
                });
                ui.add_space(20.);
                self.theme.card().show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| {
                        ui.heading("Core connection");
                        let (label, detail) = match &self.connection {
                            Connection::Checking => {
                                ("Checking", "Checking the local health endpoint.")
                            }
                            Connection::Online(_) => {
                                ("Online", "The local Xanode Core is responding.")
                            }
                            Connection::Incompatible(_) => {
                                ("Incompatible", "Install matching client and Core versions.")
                            }
                            Connection::Offline => (
                                "Offline",
                                "Start the local Core and refresh the connection.",
                            ),
                            Connection::InvalidResponse => (
                                "Error",
                                "The Core returned an invalid health response. Try refreshing.",
                            ),
                        };
                        self.theme.status(
                            ui,
                            label,
                            matches!(self.connection, Connection::Online(_)),
                        );
                        ui.label(detail);
                        ui.add_space(8.);
                        ui.separator();
                        ui.label(RichText::new("Endpoint").color(self.theme.muted()));
                        ui.add(egui::Label::new(RichText::new(ENDPOINT).monospace()).wrap());
                        ui.label(RichText::new("Core version").color(self.theme.muted()));
                        ui.label(match &self.connection {
                            Connection::Online(version) | Connection::Incompatible(version) => {
                                version.as_str()
                            }
                            _ => "Unavailable",
                        });
                        ui.add_space(8.);
                        if ui
                            .add_enabled_ui(self.pending.is_none(), |ui| {
                                self.theme.action(ui, "Refresh status")
                            })
                            .inner
                            .clicked()
                        {
                            self.refresh(&ctx);
                        }
                    });
                });
            });
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(key: egui::Key) -> egui::RawInput {
        egui::RawInput {
            events: vec![egui::Event::Key {
                key,
                physical_key: Some(key),
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            }],
            ..Default::default()
        }
    }

    #[test]
    fn keyboard_focus_activates_theme_and_refresh() {
        let ctx = egui::Context::default();
        let mut app = HealthApp::new(&ctx);
        // This headless test exercises input, so it intentionally discards texture uploads.
        ctx.run_ui(egui::RawInput::default(), |ui| app.render(ui))
            .textures_delta
            .clear();
        ctx.run_ui(key(egui::Key::Tab), |ui| app.render(ui))
            .textures_delta
            .clear();
        assert!(ctx.memory(|memory| memory.focused()).is_some());
        ctx.run_ui(key(egui::Key::Enter), |ui| app.render(ui))
            .textures_delta
            .clear();
        assert!(app.theme == Theme::Light);
        ctx.run_ui(key(egui::Key::Tab), |ui| app.render(ui))
            .textures_delta
            .clear();
        ctx.run_ui(key(egui::Key::Enter), |ui| app.render(ui))
            .textures_delta
            .clear();
        assert!(app.pending.is_some());
    }
}
