use eframe::egui::{self, Color32, CornerRadius, Margin, Shadow, Stroke, Visuals};
use std::{env, fs, io, path::PathBuf};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ThemeMode {
    Light,
    #[default]
    Dark,
}

impl ThemeMode {
    pub fn toggle(self) -> Self {
        match self {
            Self::Light => Self::Dark,
            Self::Dark => Self::Light,
        }
    }

    fn parse(value: &str) -> Self {
        match value.trim() {
            "light" => Self::Light,
            _ => Self::Dark,
        }
    }

    fn value(self) -> &'static str {
        match self {
            Self::Light => "light",
            Self::Dark => "dark",
        }
    }

    fn path() -> io::Result<PathBuf> {
        env::var_os("LOCALAPPDATA")
            .map(|root| PathBuf::from(root).join("DefendYourDiff").join("theme"))
            .ok_or_else(|| io::Error::other("The Windows user settings folder is unavailable."))
    }

    pub fn load() -> Self {
        Self::path()
            .and_then(fs::read_to_string)
            .map(|mode| Self::parse(&mode))
            .unwrap_or_default()
    }

    pub fn save(self) -> io::Result<()> {
        let path = Self::path()?;
        fs::create_dir_all(
            path.parent()
                .ok_or_else(|| io::Error::other("Invalid settings path."))?,
        )?;
        let temporary = path.with_extension(format!("{}.tmp", std::process::id()));
        fs::write(&temporary, self.value())?;
        let result = fs::rename(&temporary, path);
        if result.is_err() {
            let _ = fs::remove_file(temporary);
        }
        result
    }
}

/// Design tokens following concentric radii and shadow-for-elevation / border-for-structure.
#[derive(Clone, Copy)]
pub struct Palette {
    pub mode: ThemeMode,
    pub canvas: Color32,
    pub surface: Color32,
    pub surface_hover: Color32,
    pub sunken: Color32,
    pub divider: Color32,
    pub input_border: Color32,
    pub ink: Color32,
    pub ink_secondary: Color32,
    pub ink_muted: Color32,
    pub on_accent: Color32,

    pub accent: Color32,
    pub accent_hover: Color32,
    pub accent_soft: Color32,

    pub danger: Color32,
    pub danger_soft: Color32,

    pub info: Color32,
    pub info_soft: Color32,

    pub warn: Color32,
    pub warn_soft: Color32,

    pub diff_add_fg: Color32,
    pub diff_add_bg: Color32,
    pub diff_del_fg: Color32,
    pub diff_del_bg: Color32,

    pub shadow_card: Shadow,
    pub shadow_subtle: Shadow,
}

impl Palette {
    pub fn for_mode(mode: ThemeMode) -> Self {
        match mode {
            ThemeMode::Light => Self {
                mode,
                canvas: Color32::from_rgb(244, 245, 247),
                surface: Color32::from_rgb(255, 255, 255),
                surface_hover: Color32::from_rgb(248, 249, 251),
                sunken: Color32::from_rgb(241, 243, 246),
                divider: Color32::from_rgb(226, 230, 235),
                input_border: Color32::from_rgb(192, 199, 209),
                ink: Color32::from_rgb(17, 24, 39),
                ink_secondary: Color32::from_rgb(55, 65, 81),
                ink_muted: Color32::from_rgb(107, 114, 128),
                on_accent: Color32::WHITE,

                accent: Color32::from_rgb(5, 150, 105),
                accent_hover: Color32::from_rgb(4, 120, 87),
                accent_soft: Color32::from_rgb(236, 253, 245),

                danger: Color32::from_rgb(220, 38, 38),
                danger_soft: Color32::from_rgb(254, 242, 242),

                info: Color32::from_rgb(2, 132, 199),
                info_soft: Color32::from_rgb(240, 249, 255),

                warn: Color32::from_rgb(180, 83, 9),
                warn_soft: Color32::from_rgb(255, 251, 235),

                diff_add_fg: Color32::from_rgb(6, 95, 70),
                diff_add_bg: Color32::from_rgb(220, 252, 231),
                diff_del_fg: Color32::from_rgb(153, 27, 27),
                diff_del_bg: Color32::from_rgb(254, 226, 226),

                shadow_card: Shadow {
                    offset: [0, 1],
                    blur: 4,
                    spread: 0,
                    color: Color32::from_rgba_unmultiplied(15, 23, 42, 16),
                },
                shadow_subtle: Shadow {
                    offset: [0, 1],
                    blur: 2,
                    spread: 0,
                    color: Color32::from_rgba_unmultiplied(15, 23, 42, 10),
                },
            },
            ThemeMode::Dark => Self {
                mode,
                canvas: Color32::from_rgb(15, 17, 21),
                surface: Color32::from_rgb(23, 26, 32),
                surface_hover: Color32::from_rgb(30, 34, 42),
                sunken: Color32::from_rgb(12, 14, 18),
                divider: Color32::from_rgb(39, 44, 53),
                input_border: Color32::from_rgb(63, 71, 84),
                ink: Color32::from_rgb(240, 242, 245),
                ink_secondary: Color32::from_rgb(180, 187, 198),
                ink_muted: Color32::from_rgb(126, 134, 147),
                on_accent: Color32::WHITE,

                accent: Color32::from_rgb(16, 185, 129),
                accent_hover: Color32::from_rgb(5, 150, 105),
                accent_soft: Color32::from_rgb(16, 40, 33),

                danger: Color32::from_rgb(248, 113, 113),
                danger_soft: Color32::from_rgb(44, 22, 24),

                info: Color32::from_rgb(56, 189, 248),
                info_soft: Color32::from_rgb(17, 34, 46),

                warn: Color32::from_rgb(251, 191, 36),
                warn_soft: Color32::from_rgb(44, 34, 16),

                diff_add_fg: Color32::from_rgb(134, 239, 172),
                diff_add_bg: Color32::from_rgba_unmultiplied(16, 185, 129, 34),
                diff_del_fg: Color32::from_rgb(252, 165, 165),
                diff_del_bg: Color32::from_rgba_unmultiplied(239, 68, 68, 34),

                shadow_card: Shadow {
                    offset: [0, 2],
                    blur: 8,
                    spread: 0,
                    color: Color32::from_rgba_unmultiplied(0, 0, 0, 85),
                },
                shadow_subtle: Shadow {
                    offset: [0, 1],
                    blur: 3,
                    spread: 0,
                    color: Color32::from_rgba_unmultiplied(0, 0, 0, 55),
                },
            },
        }
    }

    pub fn apply(&self, ctx: &egui::Context) {
        let mut visuals = match self.mode {
            ThemeMode::Light => Visuals::light(),
            ThemeMode::Dark => Visuals::dark(),
        };
        visuals.panel_fill = self.canvas;
        visuals.window_fill = self.surface;
        visuals.extreme_bg_color = self.sunken;
        visuals.override_text_color = Some(self.ink);
        visuals.faint_bg_color = self.sunken;
        visuals.selection.bg_fill = self.accent_soft;
        visuals.selection.stroke = Stroke::new(1.0_f32, self.accent);

        visuals.widgets.noninteractive.bg_fill = self.surface;
        visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, self.divider);
        visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, self.ink_secondary);
        visuals.widgets.noninteractive.corner_radius = CornerRadius::same(6);

        visuals.widgets.inactive.bg_fill = self.surface;
        visuals.widgets.inactive.weak_bg_fill = self.surface;
        visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, self.input_border);
        visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, self.ink);
        visuals.widgets.inactive.corner_radius = CornerRadius::same(6);

        visuals.widgets.hovered.bg_fill = self.surface_hover;
        visuals.widgets.hovered.weak_bg_fill = self.surface_hover;
        visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, self.ink_muted);
        visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, self.ink);
        visuals.widgets.hovered.corner_radius = CornerRadius::same(6);

        visuals.widgets.active.bg_fill = self.sunken;
        visuals.widgets.active.weak_bg_fill = self.sunken;
        visuals.widgets.active.bg_stroke = Stroke::new(1.0_f32, self.accent);
        visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, self.ink);
        visuals.widgets.active.corner_radius = CornerRadius::same(6);

        ctx.set_visuals(visuals);
        ctx.style_mut(|style| {
            style.spacing.item_spacing = egui::vec2(8.0, 8.0);
            style.spacing.button_padding = egui::vec2(12.0, 6.0);
            style.spacing.interact_size.y = 28.0;
        });
    }
}

/// Elevated surface card: uses soft shadow for depth and subtle hairline border for crisp structure.
/// Concentric radius: outer = 12, padding = 12..14, inner controls/wells = 6.
pub fn surface_card<R>(
    ui: &mut egui::Ui,
    palette: &Palette,
    padding: i8,
    add_contents: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    let width = ui.available_width();
    egui::Frame::new()
        .fill(palette.surface)
        .stroke(Stroke::new(1.0_f32, palette.divider))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::same(padding))
        .shadow(palette.shadow_card)
        .show(ui, |ui| {
            ui.set_width((width - 2.0 * padding as f32 - 2.0).max(120.0));
            add_contents(ui)
        })
        .inner
}

/// Sunken well for code/diff evidence (concentric inner radius = 6).
pub fn sunken_well<R>(
    ui: &mut egui::Ui,
    palette: &Palette,
    padding: i8,
    add_contents: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    let width = ui.available_width();
    egui::Frame::new()
        .fill(palette.sunken)
        .stroke(Stroke::new(1.0_f32, palette.divider))
        .corner_radius(CornerRadius::same(6))
        .inner_margin(Margin::same(padding))
        .show(ui, |ui| {
            ui.set_width((width - 2.0 * padding as f32 - 2.0).max(120.0));
            add_contents(ui)
        })
        .inner
}

/// Callout banner with a clean 3px left accent stripe (no heavy surrounding colored box).
pub fn callout<R>(
    ui: &mut egui::Ui,
    accent: Color32,
    soft_bg: Color32,
    add_contents: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    let width = ui.available_width();
    let response = egui::Frame::new()
        .fill(soft_bg)
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin {
            left: 14,
            right: 12,
            top: 10,
            bottom: 10,
        })
        .show(ui, |ui| {
            ui.set_width((width - 26.0).max(120.0));
            add_contents(ui)
        });
    let rect = response.response.rect;
    let bar = egui::Rect::from_min_max(
        rect.left_top(),
        egui::pos2(rect.left() + 3.0, rect.bottom()),
    );
    ui.painter()
        .rect_filled(bar, CornerRadius { nw: 8, sw: 8, ne: 0, se: 0 }, accent);
    response.inner
}

#[cfg(test)]
mod tests {
    use super::ThemeMode;

    #[test]
    fn theme_mode_round_trips_and_toggles() {
        assert_eq!(ThemeMode::parse("light"), ThemeMode::Light);
        assert_eq!(ThemeMode::parse("dark"), ThemeMode::Dark);
        assert_eq!(ThemeMode::parse("unknown"), ThemeMode::Dark);
        assert_eq!(ThemeMode::Dark.toggle(), ThemeMode::Light);
        assert_eq!(ThemeMode::Light.toggle(), ThemeMode::Dark);
    }
}
