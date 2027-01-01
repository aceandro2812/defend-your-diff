#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

mod preferences;
mod review;
mod setup;
mod voice;

use eframe::egui::{self, Color32, CornerRadius, Margin, RichText, Stroke, ViewportBuilder};

pub const BG_CANVAS: Color32 = Color32::from_rgb(18, 22, 25);
pub const BG_CARD: Color32 = Color32::from_rgb(26, 32, 36);
pub const BG_SUNKEN: Color32 = Color32::from_rgb(16, 20, 23);
pub const BORDER: Color32 = Color32::from_rgb(44, 53, 59);
pub const TEXT_PRIMARY: Color32 = Color32::from_rgb(236, 239, 241);
pub const TEXT_MUTED: Color32 = Color32::from_rgb(150, 164, 174);

pub const ACCENT: Color32 = Color32::from_rgb(106, 232, 172);
pub const ACCENT_BG: Color32 = Color32::from_rgb(22, 48, 37);
pub const ACCENT_BORDER: Color32 = Color32::from_rgb(59, 128, 95);

pub const RECORD_FG: Color32 = Color32::from_rgb(248, 113, 113);
pub const RECORD_BG: Color32 = Color32::from_rgb(51, 27, 29);
pub const RECORD_BORDER: Color32 = Color32::from_rgb(143, 55, 59);

pub const INFO_FG: Color32 = Color32::from_rgb(96, 197, 248);
pub const INFO_BG: Color32 = Color32::from_rgb(22, 38, 48);
pub const INFO_BORDER: Color32 = Color32::from_rgb(47, 99, 128);

pub const WARN_FG: Color32 = Color32::from_rgb(251, 191, 36);
pub const WARN_BG: Color32 = Color32::from_rgb(46, 37, 20);
pub const WARN_BORDER: Color32 = Color32::from_rgb(122, 92, 31);

pub fn heading(ui: &mut egui::Ui, title: &str) {
    ui.label(RichText::new(title).size(24.0).strong().color(TEXT_PRIMARY));
}

pub fn section_label(ui: &mut egui::Ui, title: &str) {
    ui.label(RichText::new(title).size(12.0).strong().color(TEXT_MUTED));
}

pub fn card<R>(
    ui: &mut egui::Ui,
    fill: Color32,
    border: Color32,
    padding: i8,
    add_contents: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    egui::Frame::new()
        .fill(fill)
        .stroke(Stroke::new(1.0_f32, border))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::same(padding))
        .show(ui, add_contents)
        .inner
}

pub fn pill(ui: &mut egui::Ui, text: &str, fg: Color32, bg: Color32, border: Color32) {
    egui::Frame::new()
        .fill(bg)
        .stroke(Stroke::new(1.0_f32, border))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::symmetric(8, 2))
        .show(ui, |ui| {
            ui.label(RichText::new(text).size(11.0).strong().color(fg));
        });
}

pub fn primary_button(ui: &mut egui::Ui, text: &str, enabled: bool) -> egui::Response {
    let button = egui::Button::new(RichText::new(text).strong().color(if enabled {
        TEXT_PRIMARY
    } else {
        TEXT_MUTED
    }))
    .fill(if enabled { ACCENT_BG } else { BG_CARD })
    .stroke(Stroke::new(
        1.0_f32,
        if enabled { ACCENT_BORDER } else { BORDER },
    ))
    .corner_radius(CornerRadius::same(6));
    ui.add_enabled(enabled, button)
}

pub fn action_button(
    ui: &mut egui::Ui,
    text: &str,
    fg: Color32,
    bg: Color32,
    border: Color32,
) -> egui::Response {
    ui.add(
        egui::Button::new(RichText::new(text).strong().color(fg))
            .fill(bg)
            .stroke(Stroke::new(1.0_f32, border))
            .corner_radius(CornerRadius::same(6)),
    )
}

fn main() -> eframe::Result {
    let review = std::env::args().nth(1).as_deref() == Some("--review");
    let options = eframe::NativeOptions {
        viewport: ViewportBuilder::default()
            .with_inner_size(if review {
                [700.0, 620.0]
            } else {
                [740.0, 660.0]
            })
            .with_min_inner_size([500.0, 460.0]),
        ..Default::default()
    };
    eframe::run_native(
        "Defend Your Diff",
        options,
        Box::new(move |context| {
            let mut visuals = egui::Visuals::dark();
            visuals.panel_fill = BG_CANVAS;
            visuals.window_fill = BG_CARD;
            visuals.extreme_bg_color = BG_SUNKEN;
            visuals.override_text_color = Some(TEXT_PRIMARY);
            visuals.selection.bg_fill = ACCENT_BG;
            visuals.selection.stroke = Stroke::new(1.0_f32, ACCENT);
            visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, BORDER);
            visuals.widgets.inactive.bg_fill = Color32::from_rgb(33, 40, 46);
            visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, BORDER);
            visuals.widgets.inactive.corner_radius = CornerRadius::same(6);
            visuals.widgets.hovered.bg_fill = Color32::from_rgb(42, 51, 58);
            visuals.widgets.hovered.bg_stroke =
                Stroke::new(1.0_f32, Color32::from_rgb(76, 91, 102));
            visuals.widgets.hovered.corner_radius = CornerRadius::same(6);
            visuals.widgets.active.bg_fill = Color32::from_rgb(48, 59, 67);
            visuals.widgets.active.corner_radius = CornerRadius::same(6);
            context.egui_ctx.set_visuals(visuals);
            context.egui_ctx.style_mut(|style| {
                style.spacing.item_spacing = egui::vec2(8.0, 7.0);
                style.spacing.button_padding = egui::vec2(12.0, 6.0);
                style.spacing.interact_size.y = 26.0;
            });
            if review {
                Ok(Box::new(review::Review::new(context.egui_ctx.clone())))
            } else {
                Ok(Box::new(setup::Setup::new(context.storage)))
            }
        }),
    )
}
