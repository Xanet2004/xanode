use eframe::egui::{self, Color32, FontId, RichText, TextStyle};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Theme {
    Dark,
    Light,
}

impl Theme {
    pub fn apply(self, ctx: &egui::Context) {
        let mut style = (*ctx.global_style()).clone();
        let dark = self == Self::Dark;
        style.visuals = if dark {
            egui::Visuals::dark()
        } else {
            egui::Visuals::light()
        };
        style.visuals.panel_fill = self.background();
        style.visuals.window_fill = self.surface();
        style.visuals.override_text_color = Some(self.text());
        style.visuals.selection.bg_fill = self.accent();
        style.visuals.widgets.inactive.bg_fill = self.surface();
        style.visuals.widgets.inactive.weak_bg_fill = self.surface();
        style.spacing.item_spacing = egui::vec2(12., 10.);
        style.spacing.button_padding = egui::vec2(14., 9.);
        style
            .text_styles
            .insert(TextStyle::Heading, FontId::proportional(27.));
        style
            .text_styles
            .insert(TextStyle::Body, FontId::proportional(15.));
        style
            .text_styles
            .insert(TextStyle::Button, FontId::proportional(15.));
        ctx.set_global_style(style);
    }

    pub fn background(self) -> Color32 {
        if self == Self::Dark {
            Color32::from_rgb(15, 21, 28)
        } else {
            Color32::from_rgb(240, 244, 246)
        }
    }
    pub fn surface(self) -> Color32 {
        if self == Self::Dark {
            Color32::from_rgb(25, 34, 43)
        } else {
            Color32::WHITE
        }
    }
    pub fn text(self) -> Color32 {
        if self == Self::Dark {
            Color32::from_rgb(232, 241, 245)
        } else {
            Color32::from_rgb(24, 43, 53)
        }
    }
    pub fn muted(self) -> Color32 {
        if self == Self::Dark {
            Color32::from_rgb(163, 183, 197)
        } else {
            Color32::from_rgb(77, 102, 116)
        }
    }
    pub fn accent(self) -> Color32 {
        if self == Self::Dark {
            Color32::from_rgb(88, 210, 178)
        } else {
            Color32::from_rgb(0, 115, 91)
        }
    }
    pub fn card(self) -> egui::Frame {
        egui::Frame::new()
            .fill(self.surface())
            .corner_radius(15)
            .inner_margin(22)
    }
    pub fn status(self, ui: &mut egui::Ui, label: &str, online: bool) {
        let color = if online { self.accent() } else { self.muted() };
        ui.horizontal(|ui| {
            let (rect, _) = ui.allocate_exact_size(egui::vec2(11., 11.), egui::Sense::hover());
            ui.painter().circle_filled(rect.center(), 5., color);
            ui.label(RichText::new(label).color(color).strong());
        });
    }
    pub fn action(self, ui: &mut egui::Ui, text: &str) -> egui::Response {
        let foreground = if self == Self::Dark {
            Color32::from_rgb(15, 44, 38)
        } else {
            Color32::WHITE
        };
        ui.add(
            egui::Button::new(RichText::new(text).color(foreground).strong()).fill(self.accent()),
        )
    }
}
