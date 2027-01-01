#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

mod icons;
mod preferences;
mod review;
mod setup;
mod theme;
mod voice;

use eframe::egui::{self, Color32, CornerRadius, Margin, RichText, Stroke, ViewportBuilder};
use theme::{Palette, ThemeMode};

pub fn heading(ui: &mut egui::Ui, palette: &Palette, title: &str) {
    ui.label(RichText::new(title).size(20.0).strong().color(palette.ink));
}

pub fn section_label(ui: &mut egui::Ui, palette: &Palette, title: &str) {
    ui.label(
        RichText::new(title)
            .size(11.0)
            .strong()
            .color(palette.ink_muted),
    );
}

/// Subtle, borderless neutral chip or soft semantic badge (no noisy thick colored outlines).
pub fn badge(ui: &mut egui::Ui, text: &str, fg: Color32, bg: Color32) {
    egui::Frame::new()
        .fill(bg)
        .corner_radius(CornerRadius::same(5))
        .inner_margin(Margin::symmetric(7, 2))
        .show(ui, |ui| {
            ui.label(RichText::new(text).size(11.0).strong().color(fg));
        });
}

/// Solid high-contrast primary button (white ink on emerald accent).
pub fn primary_button(
    ui: &mut egui::Ui,
    palette: &Palette,
    text: &str,
    enabled: bool,
) -> egui::Response {
    let fill = if enabled {
        palette.accent
    } else {
        palette.sunken
    };
    let fg = if enabled {
        palette.on_accent
    } else {
        palette.ink_muted
    };
    let stroke = if enabled {
        Stroke::NONE
    } else {
        Stroke::new(1.0_f32, palette.divider)
    };
    let button = egui::Button::new(RichText::new(text).strong().color(fg))
        .fill(fill)
        .stroke(stroke)
        .corner_radius(CornerRadius::same(6));
    let response = ui.add_enabled(enabled, button);
    if enabled && response.hovered() {
        ui.painter()
            .rect_filled(response.rect, CornerRadius::same(6), Color32::from_black_alpha(18));
    }
    response
}

/// Semantic solid/soft action button (e.g., Stop recording in crimson, Continue warn in amber).
pub fn semantic_button(
    ui: &mut egui::Ui,
    text: &str,
    fg: Color32,
    bg: Color32,
    border: Option<Color32>,
) -> egui::Response {
    ui.add(
        egui::Button::new(RichText::new(text).strong().color(fg))
            .fill(bg)
            .stroke(border.map_or(Stroke::NONE, |b| Stroke::new(1.0_f32, b)))
            .corner_radius(CornerRadius::same(6)),
    )
}

fn main() -> eframe::Result {
    let review = std::env::args().nth(1).as_deref() == Some("--review");
    let options = eframe::NativeOptions {
        viewport: ViewportBuilder::default()
            .with_inner_size(if review { [700.0, 620.0] } else { [740.0, 660.0] })
            .with_min_inner_size([500.0, 460.0]),
        ..Default::default()
    };
    eframe::run_native(
        "Defend Your Diff",
        options,
        Box::new(move |context| {
            let mode = ThemeMode::load();
            Palette::for_mode(mode).apply(&context.egui_ctx);
            if review {
                Ok(Box::new(review::Review::new(context.egui_ctx.clone(), mode)))
            } else {
                Ok(Box::new(setup::Setup::new(context.storage, mode)))
            }
        }),
    )
}
