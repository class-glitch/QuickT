//! Shared infinite-canvas plumbing: camera, navigation, grid, floating chrome.
use crate::theme;
use eframe::egui::{self, Color32, Pos2, Rect, Stroke, Vec2, pos2, vec2};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq)]
pub struct Camera {
    pub x: f32,
    pub y: f32,
    pub zoom: f32,
}

impl Default for Camera {
    fn default() -> Self {
        Camera {
            x: 0.0,
            y: 0.0,
            zoom: 1.0,
        }
    }
}

pub const MIN_ZOOM: f32 = 0.1;
pub const MAX_ZOOM: f32 = 8.0;

impl Camera {
    /// World → screen, relative to the canvas rect's top-left.
    pub fn to_screen(self, origin: Pos2, w: Pos2) -> Pos2 {
        pos2(
            origin.x + (w.x - self.x) * self.zoom,
            origin.y + (w.y - self.y) * self.zoom,
        )
    }
    pub fn to_world(self, origin: Pos2, s: Pos2) -> Pos2 {
        pos2(
            (s.x - origin.x) / self.zoom + self.x,
            (s.y - origin.y) / self.zoom + self.y,
        )
    }
    pub fn rect_to_screen(&self, origin: Pos2, r: Rect) -> Rect {
        Rect::from_min_max(self.to_screen(origin, r.min), self.to_screen(origin, r.max))
    }
    pub fn zoom_at(&mut self, origin: Pos2, screen: Pos2, factor: f32) {
        let before = self.to_world(origin, screen);
        self.zoom = (self.zoom * factor).clamp(MIN_ZOOM, MAX_ZOOM);
        let after = self.to_world(origin, screen);
        self.x += before.x - after.x;
        self.y += before.y - after.y;
    }
    pub fn fit(&mut self, view: Rect, content: Rect, pad: f32, max_zoom: f32) {
        if !content.is_finite() || content.width() <= 0.0 && content.height() <= 0.0 {
            *self = Camera {
                x: content.center().x - view.width() / 2.0,
                y: content.center().y - view.height() / 2.0,
                zoom: 1.0,
            };
            if !content.is_finite() {
                *self = Camera::default();
            }
            return;
        }
        let zx = (view.width() - pad * 2.0) / content.width().max(1.0);
        let zy = (view.height() - pad * 2.0) / content.height().max(1.0);
        self.zoom = zx.min(zy).clamp(MIN_ZOOM, max_zoom);
        let c = content.center();
        self.x = c.x - view.width() / 2.0 / self.zoom;
        self.y = c.y - view.height() / 2.0 / self.zoom;
    }
    pub fn center_on_origin(&mut self, view: Rect) {
        self.x = -view.width() / 2.0 / self.zoom;
        self.y = -view.height() / 2.0 / self.zoom;
    }
}

/// Wheel pans, Ctrl+wheel / pinch zooms at the cursor (tldraw-style). Returns true if the view moved.
pub fn navigate(ui: &egui::Ui, rect: Rect, cam: &mut Camera, hovered: bool) -> bool {
    if !hovered {
        return false;
    }
    let (zoom, scroll, ptr) =
        ui.input(|i| (i.zoom_delta(), i.smooth_scroll_delta, i.pointer.hover_pos()));
    let mut moved = false;
    if (zoom - 1.0).abs() > 1e-4
        && let Some(p) = ptr
    {
        cam.zoom_at(rect.min, p, zoom);
        moved = true;
    }
    if scroll != Vec2::ZERO && (zoom - 1.0).abs() <= 1e-4 {
        cam.x -= scroll.x / cam.zoom;
        cam.y -= scroll.y / cam.zoom;
        moved = true;
    }
    moved
}

pub fn draw_grid(painter: &egui::Painter, rect: Rect, cam: &Camera) {
    painter.rect_filled(rect, 0, theme::BG);
    let mut step = 24.0;
    while step * cam.zoom < 14.0 {
        step *= 2.0;
    }
    let s = step * cam.zoom;
    let start = cam.to_world(rect.min, rect.min);
    let fx = (start.x / step).floor() * step;
    let fy = (start.y / step).floor() * step;
    let col = Color32::from_rgb(30, 30, 33);
    let r = (1.1 * cam.zoom.sqrt()).clamp(0.7, 1.4);
    let mut y = cam.to_screen(rect.min, pos2(fx, fy)).y;
    while y < rect.max.y {
        let mut x = cam.to_screen(rect.min, pos2(fx, fy)).x;
        while x < rect.max.x {
            if y >= rect.min.y && x >= rect.min.x {
                painter.circle_filled(pos2(x, y), r, col);
            }
            x += s;
        }
        y += s;
    }
}

/// Floating rounded panel (toolbar, style panel). Returns the rect.
pub fn float_panel(painter: &egui::Painter, rect: Rect) {
    painter.add(egui::epaint::RectShape::filled(
        rect.expand(1.0).translate(vec2(0.0, 3.0)),
        12,
        Color32::from_black_alpha(140),
    ));
    painter.rect_filled(rect, 12, theme::SURFACE);
    painter.rect_stroke(
        rect,
        12,
        Stroke::new(1.0, theme::LINE),
        egui::StrokeKind::Inside,
    );
}

pub fn zoom_badge(painter: &egui::Painter, rect: Rect, cam: &Camera) {
    let r = Rect::from_min_size(pos2(rect.min.x + 14.0, rect.max.y - 44.0), vec2(64.0, 30.0));
    float_panel(painter, r);
    painter.text(
        r.center(),
        egui::Align2::CENTER_CENTER,
        format!("{:.0}%", cam.zoom * 100.0),
        theme::mono(12.0),
        theme::MUTED,
    );
}

pub fn dist_to_segment(p: Pos2, a: Pos2, b: Pos2) -> f32 {
    let ab = b - a;
    let len2 = ab.length_sq();
    if len2 < 1e-6 {
        return (p - a).length();
    }
    let t = ((p - a).dot(ab) / len2).clamp(0.0, 1.0);
    (p - (a + ab * t)).length()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn camera_round_trip_and_zoom_anchor() {
        let mut c = Camera {
            x: 10.0,
            y: -5.0,
            zoom: 1.5,
        };
        let o = pos2(100.0, 50.0);
        let w = pos2(33.0, 44.0);
        let s = c.to_screen(o, w);
        assert!((c.to_world(o, s) - w).length() < 1e-3);
        let anchor = pos2(300.0, 200.0);
        let before = c.to_world(o, anchor);
        c.zoom_at(o, anchor, 2.0);
        assert!((c.to_world(o, anchor) - before).length() < 1e-3);
        assert!((c.zoom - 3.0).abs() < 1e-6);
    }
    #[test]
    fn fit_contains_content() {
        let mut c = Camera::default();
        let view = Rect::from_min_size(Pos2::ZERO, vec2(800.0, 600.0));
        let content = Rect::from_min_max(pos2(-500.0, 100.0), pos2(1500.0, 900.0));
        c.fit(view, content, 20.0, 1.0);
        let tl = c.to_screen(Pos2::ZERO, content.min);
        let br = c.to_screen(Pos2::ZERO, content.max);
        assert!(tl.x >= 19.0 && br.x <= 781.0 && tl.y >= 0.0 && br.y <= 600.0);
    }
}
