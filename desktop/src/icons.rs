use eframe::egui::{self, Color32, Pos2, Rect, Stroke, Vec2, pos2, vec2};

/// Crisp custom vector icons drawn with egui::Painter.
/// Stroke weight tracks adjacent text weight (1.5px - 1.8px) and recolors cleanly per state.
fn icon_rect(ui: &mut egui::Ui, size: f32) -> (Rect, egui::Response) {
    let (rect, response) = ui.allocate_exact_size(vec2(size, size), egui::Sense::hover());
    (rect, response)
}

pub fn shield_check(ui: &mut egui::Ui, size: f32, color: Color32) {
    let (rect, _) = icon_rect(ui, size);
    let p = ui.painter();
    let s = Stroke::new(1.6_f32, color);
    let cx = rect.center().x;
    let top = rect.top() + size * 0.1;
    let mid_y = rect.top() + size * 0.52;
    let bot = rect.bottom() - size * 0.08;
    let w = size * 0.36;
    let pts = vec![
        pos2(cx, top),
        pos2(cx + w, top + size * 0.14),
        pos2(cx + w, mid_y),
        pos2(cx, bot),
        pos2(cx - w, mid_y),
        pos2(cx - w, top + size * 0.14),
    ];
    p.add(egui::Shape::closed_line(pts, s));
    p.line_segment(
        [pos2(cx - size * 0.15, size * 0.5 + rect.top()), pos2(cx - size * 0.03, size * 0.62 + rect.top())],
        s,
    );
    p.line_segment(
        [pos2(cx - size * 0.03, size * 0.62 + rect.top()), pos2(cx + size * 0.17, size * 0.39 + rect.top())],
        s,
    );
}

pub fn mic(ui: &mut egui::Ui, size: f32, color: Color32) {
    let (rect, _) = icon_rect(ui, size);
    let p = ui.painter();
    let s = Stroke::new(1.5_f32, color);
    let cx = rect.center().x;
    let cap = Rect::from_center_size(pos2(cx, rect.top() + size * 0.36), vec2(size * 0.34, size * 0.46));
    p.rect_stroke(cap, size * 0.17, s, egui::StrokeKind::Middle);
    // U-cradle arc approximated cleanly with 7 segments
    let r = size * 0.28;
    let ay = rect.top() + size * 0.48;
    let mut arc = Vec::new();
    for i in 0..=8 {
        let a = std::f32::consts::PI * (i as f32 / 8.0);
        arc.push(pos2(cx + r * a.cos(), ay + r * a.sin()));
    }
    p.add(egui::Shape::line(arc, s));
    p.line_segment([pos2(cx, ay + r), pos2(cx, rect.bottom() - size * 0.1)], s);
    p.line_segment(
        [pos2(cx - size * 0.16, rect.bottom() - size * 0.1), pos2(cx + size * 0.16, rect.bottom() - size * 0.1)],
        s,
    );
}

pub fn check_circle(ui: &mut egui::Ui, size: f32, color: Color32, filled: bool) {
    let (rect, _) = icon_rect(ui, size);
    let p = ui.painter();
    let c = rect.center();
    let r = size * 0.42;
    if filled {
        p.circle_filled(c, r, color);
        let check = Stroke::new((size * 0.09).max(1.6_f32), Color32::WHITE);
        p.line_segment([pos2(c.x - r * 0.4, c.y + r * 0.02), pos2(c.x - r * 0.1, c.y + r * 0.34)], check);
        p.line_segment([pos2(c.x - r * 0.1, c.y + r * 0.34), pos2(c.x + r * 0.42, c.y - r * 0.26)], check);
    } else {
        let s = Stroke::new(1.5_f32, color);
        p.circle_stroke(c, r, s);
        p.line_segment([pos2(c.x - r * 0.38, c.y + r * 0.02), pos2(c.x - r * 0.08, c.y + r * 0.32)], s);
        p.line_segment([pos2(c.x - r * 0.08, c.y + r * 0.32), pos2(c.x + r * 0.4, c.y - r * 0.26)], s);
    }
}

pub fn info_circle(ui: &mut egui::Ui, size: f32, color: Color32) {
    let (rect, _) = icon_rect(ui, size);
    let p = ui.painter();
    let c = rect.center();
    let r = size * 0.42;
    let s = Stroke::new(1.5_f32, color);
    p.circle_stroke(c, r, s);
    p.circle_filled(pos2(c.x, c.y - r * 0.38), (size * 0.06).max(1.0_f32), color);
    p.line_segment([pos2(c.x, c.y - r * 0.06), pos2(c.x, c.y + r * 0.46)], s);
}

pub fn alert_triangle(ui: &mut egui::Ui, size: f32, color: Color32) {
    let (rect, _) = icon_rect(ui, size);
    let p = ui.painter();
    let s = Stroke::new(1.6_f32, color);
    let cx = rect.center().x;
    let top = pos2(cx, rect.top() + size * 0.12);
    let right = pos2(rect.right() - size * 0.1, rect.bottom() - size * 0.14);
    let left = pos2(rect.left() + size * 0.1, rect.bottom() - size * 0.14);
    p.add(egui::Shape::closed_line(vec![top, right, left], s));
    p.line_segment([pos2(cx, rect.top() + size * 0.38), pos2(cx, rect.top() + size * 0.62)], s);
    p.circle_filled(pos2(cx, rect.bottom() - size * 0.25), (size * 0.055).max(1.0_f32), color);
}

pub fn x_circle(ui: &mut egui::Ui, size: f32, color: Color32) {
    let (rect, _) = icon_rect(ui, size);
    let p = ui.painter();
    let c = rect.center();
    let r = size * 0.42;
    let s = Stroke::new(1.6_f32, color);
    p.circle_stroke(c, r, s);
    let d = r * 0.38;
    p.line_segment([pos2(c.x - d, c.y - d), pos2(c.x + d, c.y + d)], s);
    p.line_segment([pos2(c.x + d, c.y - d), pos2(c.x - d, c.y + d)], s);
}

pub fn file_text(ui: &mut egui::Ui, size: f32, color: Color32) {
    let (rect, _) = icon_rect(ui, size);
    let p = ui.painter();
    let s = Stroke::new(1.4_f32, color);
    let l = rect.left() + size * 0.2;
    let r = rect.right() - size * 0.2;
    let t = rect.top() + size * 0.1;
    let b = rect.bottom() - size * 0.1;
    let fold = size * 0.22;
    p.add(egui::Shape::closed_line(
        vec![pos2(l, t), pos2(r - fold, t), pos2(r, t + fold), pos2(r, b), pos2(l, b)],
        s,
    ));
    p.line_segment([pos2(l + size * 0.14, t + size * 0.38), pos2(r - size * 0.14, t + size * 0.38)], s);
    p.line_segment([pos2(l + size * 0.14, t + size * 0.56), pos2(r - size * 0.14, t + size * 0.56)], s);
}

pub fn sun(p: &egui::Painter, c: Pos2, size: f32, color: Color32) {
    let s = Stroke::new(1.5_f32, color);
    let r = size * 0.21;
    p.circle_stroke(c, r, s);
    let inner = size * 0.33;
    let outer = size * 0.44;
    for i in 0..8 {
        let a = i as f32 * std::f32::consts::FRAC_PI_4;
        let dir = Vec2::angled(a);
        p.line_segment([c + dir * inner, c + dir * outer], s);
    }
}

pub fn moon(p: &egui::Painter, c: Pos2, size: f32, color: Color32) {
    // Clean crescent: outer arc centered at c, inner arc shifted upper-right.
    let s = Stroke::new(1.5_f32, color);
    let r = size * 0.36;
    let start = -0.32 * std::f32::consts::PI;
    let end = 1.28 * std::f32::consts::PI;
    let mut pts = Vec::new();
    for i in 0..=16 {
        let a = start + (end - start) * (i as f32 / 16.0);
        pts.push(c + Vec2::angled(a) * r);
    }
    let tip_end = *pts.last().unwrap();
    let tip_start = *pts.first().unwrap();
    let mid = pos2(c.x + r * 0.12, c.y - r * 0.14);
    for i in 1..10 {
        let t = i as f32 / 10.0;
        let mt = 1.0 - t;
        // Quadratic bezier connecting end tip smoothly back to start tip
        pts.push(pos2(
            mt * mt * tip_end.x + 2.0 * mt * t * mid.x + t * t * tip_start.x,
            mt * mt * tip_end.y + 2.0 * mt * t * mid.y + t * t * tip_start.y,
        ));
    }
    p.add(egui::Shape::closed_line(pts, s));
}

/// Compact icon button that toggles light / dark theme cleanly.
pub fn theme_toggle_button(
    ui: &mut egui::Ui,
    is_dark: bool,
    fg: Color32,
    hover_bg: Color32,
    border: Color32,
) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(vec2(30.0, 30.0), egui::Sense::click());
    let bg = if response.hovered() { hover_bg } else { Color32::TRANSPARENT };
    ui.painter().rect(
        rect,
        6.0_f32,
        bg,
        Stroke::new(1.0_f32, if response.hovered() { border } else { Color32::TRANSPARENT }),
        egui::StrokeKind::Middle,
    );
    if is_dark {
        sun(ui.painter(), rect.center(), 18.0, fg);
    } else {
        moon(ui.painter(), rect.center(), 18.0, fg);
    }
    response.on_hover_text(if is_dark {
        "Switch to light mode"
    } else {
        "Switch to dark mode"
    })
}
