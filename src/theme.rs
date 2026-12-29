//! Wygląd w stylu Libadwaita Dark.
use eframe::egui::{self, Color32, Rounding, Stroke};

pub const BG: Color32 = Color32::from_rgb(0x1e, 0x1e, 0x1e);
pub const CARD: Color32 = Color32::from_rgb(0x2a, 0x2a, 0x2a);
pub const BORDER: Color32 = Color32::from_rgb(0x3b, 0x3b, 0x3b);
pub const BUTTON: Color32 = Color32::from_rgb(0x36, 0x36, 0x36);
pub const BLUE: Color32 = Color32::from_rgb(0x35, 0x84, 0xe4);
pub const BLUE_HOVER: Color32 = Color32::from_rgb(0x4a, 0x93, 0xea);
pub const GREEN: Color32 = Color32::from_rgb(0x2e, 0xc2, 0x7e);
pub const RED: Color32 = Color32::from_rgb(0xc0, 0x1c, 0x28);
pub const ORANGE: Color32 = Color32::from_rgb(0xc6, 0x46, 0x00);

pub fn apply(ctx: &egui::Context) {
    ctx.set_theme(egui::Theme::Dark);
    let mut v = egui::Visuals::dark();
    v.panel_fill = BG;
    v.window_fill = CARD;
    v.window_stroke = Stroke::new(1.0, BORDER);
    v.window_rounding = Rounding::same(12.0);
    v.selection.bg_fill = BLUE;
    v.selection.stroke = Stroke::new(1.0, Color32::WHITE);
    for w in [&mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active, &mut v.widgets.open] {
        w.rounding = Rounding::same(6.0);
        w.weak_bg_fill = BUTTON;
    }
    v.widgets.inactive.bg_fill = BUTTON;
    v.widgets.hovered.weak_bg_fill = Color32::from_rgb(0x45, 0x45, 0x45);
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, BORDER);
    ctx.set_visuals(v);
    ctx.style_mut(|s| s.spacing.button_padding = egui::vec2(10.0, 5.0));
}

/// Przycisk o własnych kolorach w spoczynku i pod kursorem.
pub fn button(ui: &mut egui::Ui, enabled: bool, text: &str, fill: Color32, hover: Color32) -> bool {
    ui.scope(|ui| {
        let w = &mut ui.visuals_mut().widgets;
        w.inactive.weak_bg_fill = fill;
        w.hovered.weak_bg_fill = hover;
        w.active.weak_bg_fill = hover;
        let text = egui::RichText::new(text).color(Color32::WHITE);
        ui.add_enabled(enabled, egui::Button::new(text)).clicked()
    }).inner
}

/// Mała odznaka przyklejona do rogu; zwraca zajętą szerokość.
pub fn badge(painter: &egui::Painter, pos: egui::Pos2, align: egui::Align2, text: &str, fill: Color32) -> f32 {
    let galley = painter.layout_no_wrap(text.into(), egui::FontId::proportional(10.5), Color32::WHITE);
    let rect = align.anchor_size(pos, galley.size() + egui::vec2(12.0, 6.0));
    painter.rect_filled(rect, 8.0, fill);
    painter.galley(rect.min + egui::vec2(6.0, 3.0), galley, Color32::WHITE);
    rect.width()
}
