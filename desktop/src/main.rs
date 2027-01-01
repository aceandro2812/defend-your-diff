#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

mod preferences;
mod review;
mod setup;
mod voice;

use eframe::egui::{self, Color32, RichText, ViewportBuilder};

const ACCENT: Color32 = Color32::from_rgb(106, 232, 172);

fn heading(ui: &mut egui::Ui, title: &str) {
    ui.label(RichText::new(title).size(29.0).strong());
}

fn main() -> eframe::Result {
    let review = std::env::args().nth(1).as_deref() == Some("--review");
    let options = eframe::NativeOptions {
        viewport: ViewportBuilder::default()
            .with_inner_size([640.0, if review { 540.0 } else { 580.0 }])
            .with_min_inner_size([470.0, 440.0]),
        ..Default::default()
    };
    eframe::run_native(
        "Defend Your Diff",
        options,
        Box::new(move |context| {
            let mut visuals = egui::Visuals::dark();
            visuals.panel_fill = Color32::from_rgb(23, 28, 31);
            visuals.selection.bg_fill = Color32::from_rgb(39, 91, 66);
            context.egui_ctx.set_visuals(visuals);
            context.egui_ctx.style_mut(|style| {
                style.spacing.item_spacing = egui::vec2(10.0, 9.0);
                style.spacing.button_padding = egui::vec2(13.0, 7.0);
            });
            if review {
                Ok(Box::new(review::Review::new(context.egui_ctx.clone())))
            } else {
                Ok(Box::new(setup::Setup::new(context.storage)))
            }
        }),
    )
}
