//! Sketch canvas: fast vector sketching with single-key tools (tldraw-like), Paint-like immediacy.
use crate::canvas::{self, Camera, dist_to_segment};
use crate::config::{Config, KeyFrame};
use crate::theme;
use eframe::egui::{
    self, Align2, Color32, CursorIcon, Pos2, Rect, Sense, Stroke, Vec2, pos2, vec2,
};
use serde::{Deserialize, Serialize};

pub const PALETTE: [Color32; 9] = [
    Color32::from_rgb(236, 236, 236),
    Color32::from_rgb(142, 142, 147),
    Color32::from_rgb(255, 92, 92),
    Color32::from_rgb(255, 138, 61),
    Color32::from_rgb(255, 210, 63),
    Color32::from_rgb(76, 208, 125),
    Color32::from_rgb(76, 141, 255),
    Color32::from_rgb(169, 112, 255),
    Color32::from_rgb(255, 111, 181),
];
pub const COLOR_NAMES: [&str; 9] = [
    "white", "grey", "red", "orange", "yellow", "green", "blue", "violet", "pink",
];
pub const SIZES: [f32; 4] = [2.0, 4.0, 7.0, 12.0];
pub const TEXT_SIZES: [f32; 4] = [16.0, 22.0, 30.0, 44.0];
pub const SIZE_LABELS: [&str; 4] = ["S", "M", "L", "XL"];
pub const NOTE_SIZE: f32 = 200.0;
pub const NOTE_PAD: f32 = 16.0;

/// Sticky notes use a muted version of the palette colour so text stays readable.
pub fn note_fill(c: u8) -> Color32 {
    let p = PALETTE[c as usize % 9];
    let mix = |a: u8, b: u8| ((a as f32) * 0.62 + (b as f32) * 0.38) as u8;
    if c == 0 {
        return Color32::from_rgb(226, 222, 210);
    }
    Color32::from_rgb(mix(p.r(), 40), mix(p.g(), 40), mix(p.b(), 40))
}
pub fn note_text() -> Color32 {
    Color32::from_rgb(18, 18, 18)
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum Kind {
    Stroke,
    Rect,
    Ellipse,
    Line,
    Arrow,
    Text,
    Note,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Shape {
    pub id: u64,
    pub kind: Kind,
    /// Stroke: polyline. Others: [a, b] (two corners / endpoints; text & note: top-left + bottom-right).
    pub pts: Vec<[f32; 2]>,
    pub color: u8,
    pub size: u8,
    /// 0 none, 1 tint, 2 solid
    pub fill: u8,
    #[serde(default)]
    pub text: String,
}

impl Shape {
    pub fn a(&self) -> Pos2 {
        pos2(self.pts[0][0], self.pts[0][1])
    }
    pub fn b(&self) -> Pos2 {
        let p = self.pts.last().unwrap();
        pos2(p[0], p[1])
    }
    pub fn bounds(&self) -> Rect {
        let mut r = Rect::NOTHING;
        for p in &self.pts {
            r.extend_with(pos2(p[0], p[1]));
        }
        if self.kind == Kind::Stroke {
            r = r.expand(SIZES[self.size as usize] / 2.0);
        }
        r
    }
    pub fn color32(&self) -> Color32 {
        PALETTE[self.color as usize % 9]
    }
    pub fn width(&self) -> f32 {
        SIZES[self.size as usize % 4]
    }
    pub fn hit(&self, p: Pos2, tol: f32) -> bool {
        let w = self.width() / 2.0 + tol;
        match self.kind {
            Kind::Stroke => {
                if self.pts.len() == 1 {
                    return (p - self.a()).length() <= w;
                }
                self.pts.windows(2).any(|s| {
                    dist_to_segment(p, pos2(s[0][0], s[0][1]), pos2(s[1][0], s[1][1])) <= w
                })
            }
            Kind::Line | Kind::Arrow => dist_to_segment(p, self.a(), self.b()) <= w,
            Kind::Rect => {
                let r = self.bounds();
                if self.fill > 0 {
                    r.expand(w).contains(p)
                } else {
                    r.expand(w).contains(p) && !r.shrink(w).contains(p)
                }
            }
            Kind::Ellipse => {
                let r = self.bounds();
                let c = r.center();
                let (rx, ry) = (r.width() / 2.0 + 1e-3, r.height() / 2.0 + 1e-3);
                let d = (((p.x - c.x) / rx).powi(2) + ((p.y - c.y) / ry).powi(2)).sqrt();
                let edge_tol = w / rx.min(ry).max(1.0);
                if self.fill > 0 {
                    d <= 1.0 + edge_tol
                } else {
                    (d - 1.0).abs() <= edge_tol
                }
            }
            Kind::Text | Kind::Note => self.bounds().expand(tol).contains(p),
        }
    }
    pub fn translate(&mut self, d: Vec2) {
        for p in self.pts.iter_mut() {
            p[0] += d.x;
            p[1] += d.y;
        }
    }
    /// Scale geometry about an anchor. Text keeps its font size and only moves.
    pub fn scale(&mut self, anchor: Pos2, sx: f32, sy: f32) {
        match self.kind {
            Kind::Text => {
                let a = self.a();
                let na = pos2(
                    anchor.x + (a.x - anchor.x) * sx,
                    anchor.y + (a.y - anchor.y) * sy,
                );
                self.translate(na - a);
            }
            _ => {
                for p in self.pts.iter_mut() {
                    p[0] = anchor.x + (p[0] - anchor.x) * sx;
                    p[1] = anchor.y + (p[1] - anchor.y) * sy;
                }
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Tool {
    Select,
    Hand,
    Draw,
    Eraser,
    Rect,
    Block,
    Ellipse,
    Arrow,
    Line,
    Text,
    Note,
    Picker,
}

pub const TOOLBAR: [(Tool, &str, &str); 12] = [
    (Tool::Select, "tool.select", "Select"),
    (Tool::Hand, "tool.hand", "Hand"),
    (Tool::Draw, "tool.draw", "Sketch"),
    (Tool::Eraser, "tool.eraser", "Eraser"),
    (Tool::Rect, "tool.rect", "Rectangle"),
    (Tool::Block, "tool.block", "Block"),
    (Tool::Ellipse, "tool.ellipse", "Ellipse"),
    (Tool::Arrow, "tool.arrow", "Arrow"),
    (Tool::Line, "tool.line", "Line"),
    (Tool::Text, "tool.text", "Text"),
    (Tool::Note, "tool.note", "Sticky note"),
    (Tool::Picker, "tool.picker", "Colour picker"),
];

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SketchDoc {
    #[serde(default = "one")]
    pub v: u32,
    pub shapes: Vec<Shape>,
    pub next_id: u64,
    pub camera: Camera,
    pub color: u8,
    pub size: u8,
    pub fill: u8,
    pub tool: Tool,
}
fn one() -> u32 {
    1
}

impl Default for SketchDoc {
    fn default() -> Self {
        SketchDoc {
            v: 1,
            shapes: Vec::new(),
            next_id: 1,
            camera: Camera::default(),
            color: 0,
            size: 1,
            fill: 0,
            tool: Tool::Draw,
        }
    }
}

enum Drag {
    None,
    Create(u64),
    Move {
        last: Pos2,
    },
    Resize {
        anchor: Pos2,
        start_bounds: Rect,
        originals: Vec<Shape>,
    },
    Marquee {
        start: Pos2,
    },
    Pan,
    Erase,
}

pub struct Sketch {
    pub doc: SketchDoc,
    pub selection: Vec<u64>,
    undo: Vec<Vec<Shape>>,
    redo: Vec<Vec<Shape>>,
    drag: Drag,
    pub editing: Option<u64>,
    edit_buf: String,
    edit_focus_pending: bool,
    pub dirty: bool,
    pub cursor_world: Pos2,
    pub last_rect: Rect,
    first_frame: bool,
    space_down: bool,
    prev_tool: Tool,
    pub toast: Option<String>,
    /// The document as it was just before a clear; the app saves it to history.
    pub cleared: Option<SketchDoc>,
}

impl Sketch {
    pub fn new(doc: SketchDoc) -> Sketch {
        Sketch {
            doc,
            selection: Vec::new(),
            undo: Vec::new(),
            redo: Vec::new(),
            drag: Drag::None,
            editing: None,
            edit_buf: String::new(),
            edit_focus_pending: false,
            dirty: false,
            cursor_world: Pos2::ZERO,
            last_rect: Rect::NOTHING,
            first_frame: true,
            space_down: false,
            prev_tool: Tool::Draw,
            toast: None,
            cleared: None,
        }
    }

    pub fn checkpoint(&mut self) {
        self.undo.push(self.doc.shapes.clone());
        if self.undo.len() > 200 {
            self.undo.remove(0);
        }
        self.redo.clear();
        self.dirty = true;
    }
    pub fn undo(&mut self) {
        self.commit_edit();
        if let Some(prev) = self.undo.pop() {
            self.redo
                .push(std::mem::replace(&mut self.doc.shapes, prev));
            self.selection
                .retain(|id| self.doc.shapes.iter().any(|s| s.id == *id));
            self.dirty = true;
        }
    }
    pub fn redo(&mut self) {
        if let Some(next) = self.redo.pop() {
            self.undo
                .push(std::mem::replace(&mut self.doc.shapes, next));
            self.selection
                .retain(|id| self.doc.shapes.iter().any(|s| s.id == *id));
            self.dirty = true;
        }
    }
    fn new_id(&mut self) -> u64 {
        let id = self.doc.next_id;
        self.doc.next_id += 1;
        id
    }
    fn get(&mut self, id: u64) -> Option<&mut Shape> {
        self.doc.shapes.iter_mut().find(|s| s.id == id)
    }
    pub fn content_bounds(&self) -> Rect {
        self.doc
            .shapes
            .iter()
            .fold(Rect::NOTHING, |r, s| r.union(s.bounds()))
    }
    fn selection_bounds(&self) -> Rect {
        self.doc
            .shapes
            .iter()
            .filter(|s| self.selection.contains(&s.id))
            .fold(Rect::NOTHING, |r, s| r.union(s.bounds()))
    }
    pub fn set_tool(&mut self, t: Tool) {
        self.commit_edit();
        if t != Tool::Picker {
            self.prev_tool = t;
        } else if self.doc.tool != Tool::Picker {
            self.prev_tool = self.doc.tool;
        }
        if t != Tool::Select {
            self.selection.clear();
        }
        self.doc.tool = t;
        self.dirty = true;
    }

    fn apply_style(&mut self, f: impl Fn(&mut Shape)) {
        if self.selection.is_empty() {
            return;
        }
        self.checkpoint();
        let sel = self.selection.clone();
        for s in self.doc.shapes.iter_mut().filter(|s| sel.contains(&s.id)) {
            f(s);
        }
    }
    pub fn set_color(&mut self, c: u8) {
        self.doc.color = c;
        self.apply_style(|s| s.color = c);
        self.dirty = true;
    }
    pub fn set_size(&mut self, z: u8) {
        self.doc.size = z.min(3);
        let z = self.doc.size;
        self.apply_style(|s| s.size = z);
        self.dirty = true;
    }
    pub fn cycle_fill(&mut self) {
        self.doc.fill = (self.doc.fill + 1) % 3;
        let f = self.doc.fill;
        self.apply_style(|s| {
            if matches!(s.kind, Kind::Rect | Kind::Ellipse) {
                s.fill = f
            }
        });
        self.dirty = true;
    }
    pub fn delete_selection(&mut self) {
        if self.selection.is_empty() {
            return;
        }
        self.checkpoint();
        let sel = std::mem::take(&mut self.selection);
        self.doc.shapes.retain(|s| !sel.contains(&s.id));
    }
    pub fn duplicate_selection(&mut self) {
        if self.selection.is_empty() {
            return;
        }
        self.checkpoint();
        let copies: Vec<Shape> = self
            .doc
            .shapes
            .iter()
            .filter(|s| self.selection.contains(&s.id))
            .cloned()
            .collect();
        self.selection.clear();
        for mut c in copies {
            c.id = self.new_id();
            c.translate(vec2(24.0, 24.0));
            self.selection.push(c.id);
            self.doc.shapes.push(c);
        }
    }
    pub fn clear(&mut self) {
        if self.doc.shapes.is_empty() {
            return;
        }
        self.commit_edit();
        self.cleared = Some(self.doc.clone());
        self.checkpoint();
        self.doc.shapes.clear();
        self.selection.clear();
        self.toast =
            Some("Canvas cleared — Ctrl+Z, or “Restore previous sketch” after closing".into());
    }
    /// Replaces all shapes (undoable), e.g. when restoring a saved sketch from history.
    pub fn restore_shapes(&mut self, shapes: Vec<Shape>) {
        self.commit_edit();
        self.checkpoint();
        let max_id = shapes.iter().map(|s| s.id).max().unwrap_or(0);
        self.doc.next_id = self.doc.next_id.max(max_id + 1);
        self.doc.shapes = shapes;
        self.selection.clear();
    }
    pub fn fit(&mut self) {
        let b = self.content_bounds();
        if self.last_rect.is_positive() {
            if b.is_finite() {
                self.doc.camera.fit(self.last_rect, b, 60.0, 1.5);
            } else {
                self.doc.camera = Camera::default();
                self.doc.camera.center_on_origin(self.last_rect);
            }
            self.dirty = true;
        }
    }

    fn commit_edit(&mut self) {
        if let Some(id) = self.editing.take() {
            let text = std::mem::take(&mut self.edit_buf);
            let mut remove = false;
            if let Some(s) = self.get(id) {
                if s.text != text {
                    s.text = text.clone();
                }
                remove = s.kind == Kind::Text && text.trim().is_empty();
            }
            if remove {
                self.doc.shapes.retain(|s| s.id != id);
            }
            self.dirty = true;
        }
    }

    fn begin_edit(&mut self, id: u64) {
        self.commit_edit();
        if let Some(s) = self.doc.shapes.iter().find(|s| s.id == id) {
            self.edit_buf = s.text.clone();
            self.editing = Some(id);
            self.edit_focus_pending = true;
        }
    }

    // ------------------------------------------------------------- input

    pub fn handle_keys(&mut self, kf: &KeyFrame, cfg: &Config) {
        if self.editing.is_some() {
            return;
        }
        for (tool, action, _) in TOOLBAR {
            if kf.hit(cfg, action) {
                self.set_tool(tool);
            }
        }
        for i in 0..9u8 {
            if kf.hit(cfg, &format!("style.color{}", i + 1)) {
                self.set_color(i);
            }
        }
        if kf.hit(cfg, "style.size_up") {
            self.set_size((self.doc.size + 1).min(3));
        }
        if kf.hit(cfg, "style.size_down") {
            self.set_size(self.doc.size.saturating_sub(1));
        }
        if kf.hit(cfg, "style.fill") {
            self.cycle_fill();
        }
        if kf.hit(cfg, "edit.undo") {
            self.undo();
        }
        if kf.hit(cfg, "edit.redo") {
            self.redo();
        }
        if kf.hit(cfg, "edit.delete") {
            self.delete_selection();
        }
        if kf.hit(cfg, "edit.duplicate") {
            self.duplicate_selection();
        }
        if kf.hit(cfg, "edit.select_all") {
            self.doc.tool = Tool::Select;
            self.selection = self.doc.shapes.iter().map(|s| s.id).collect();
        }
        if kf.hit(cfg, "edit.clear") {
            self.clear();
        }
        if kf.hit(cfg, "view.fit") {
            self.fit();
        }
        if kf.hit(cfg, "view.reset") {
            let c = self.last_rect.center();
            let w = self.doc.camera.to_world(self.last_rect.min, c);
            self.doc.camera.zoom = 1.0;
            self.doc.camera.x = w.x - self.last_rect.width() / 2.0;
            self.doc.camera.y = w.y - self.last_rect.height() / 2.0;
        }
        if kf.hit(cfg, "view.zoom_in") {
            self.doc
                .camera
                .zoom_at(self.last_rect.min, self.last_rect.center(), 1.25);
        }
        if kf.hit(cfg, "view.zoom_out") {
            self.doc
                .camera
                .zoom_at(self.last_rect.min, self.last_rect.center(), 0.8);
        }
        // Nudge selection with arrows.
        if !self.selection.is_empty() && !kf.text_focus {
            let step = if kf.raw(egui::Key::ArrowLeft, egui::Modifiers::SHIFT)
                || kf.raw(egui::Key::ArrowRight, egui::Modifiers::SHIFT)
                || kf.raw(egui::Key::ArrowUp, egui::Modifiers::SHIFT)
                || kf.raw(egui::Key::ArrowDown, egui::Modifiers::SHIFT)
            {
                10.0
            } else {
                1.0
            };
            let mut d = Vec2::ZERO;
            for (k, v) in [
                (egui::Key::ArrowLeft, vec2(-1.0, 0.0)),
                (egui::Key::ArrowRight, vec2(1.0, 0.0)),
                (egui::Key::ArrowUp, vec2(0.0, -1.0)),
                (egui::Key::ArrowDown, vec2(0.0, 1.0)),
            ] {
                if kf.raw(k, egui::Modifiers::NONE) || kf.raw(k, egui::Modifiers::SHIFT) {
                    d += v * step;
                }
            }
            if d != Vec2::ZERO {
                self.checkpoint();
                let sel = self.selection.clone();
                for s in self.doc.shapes.iter_mut().filter(|s| sel.contains(&s.id)) {
                    s.translate(d);
                }
            }
        }
    }

    /// Esc while editing ends the edit; otherwise drops the selection. Returns true if consumed.
    pub fn escape(&mut self) -> bool {
        if self.editing.is_some() {
            self.commit_edit();
            return true;
        }
        if !self.selection.is_empty() {
            self.selection.clear();
            return true;
        }
        if self.doc.tool != Tool::Draw && self.doc.tool != Tool::Select {
            self.set_tool(Tool::Select);
            return true;
        }
        false
    }

    // ------------------------------------------------------------- ui

    pub fn ui(&mut self, ui: &mut egui::Ui, rect: Rect, cfg: &Config) {
        self.last_rect = rect;
        if self.first_frame {
            self.first_frame = false;
            if self.doc.shapes.is_empty() && self.doc.camera == Camera::default() {
                self.doc.camera.center_on_origin(rect);
            }
        }
        let resp = ui.interact(
            rect,
            ui.scope_id().with("sketch-canvas"),
            Sense::click_and_drag(),
        );
        let painter = ui.painter_at(rect);
        let cam = self.doc.camera;
        let origin = rect.min;

        if canvas::navigate(
            ui,
            rect,
            &mut self.doc.camera,
            resp.hovered() || resp.dragged(),
        ) {
            self.dirty = true;
        }
        let (ptr, space, middle_down, shift, double) = ui.input(|i| {
            (
                i.pointer.interact_pos(),
                i.key_down(egui::Key::Space) && !i.modifiers.any(),
                i.pointer.middle_down(),
                i.modifiers.shift,
                i.pointer
                    .button_double_clicked(egui::PointerButton::Primary),
            )
        });
        self.space_down = space && self.editing.is_none();
        if let Some(p) = ptr {
            self.cursor_world = cam.to_world(origin, p);
        }
        let tol = 6.0 / cam.zoom;
        let tool = self.doc.tool;
        let panning_mode = tool == Tool::Hand || self.space_down || middle_down;

        // ---- pointer handling
        if resp.drag_started() || (resp.clicked() && matches!(self.drag, Drag::None)) {
            // Start where the button went down, not where egui recognised the drag.
            let origin_ptr = if resp.drag_started() {
                ui.input(|i| i.pointer.press_origin()).or(ptr)
            } else {
                ptr
            };
            if let Some(p) = origin_ptr {
                let w = cam.to_world(origin, p);
                self.pointer_down(w, tol, shift, panning_mode, resp.clicked());
            }
        }
        if resp.dragged()
            && let Some(p) = ptr
        {
            let w = cam.to_world(origin, p);
            self.pointer_drag(w, tol, resp.drag_delta(), shift);
        }
        if resp.drag_stopped() || resp.clicked() {
            self.pointer_up();
        }
        if double
            && resp.hovered()
            && let Some(p) = ptr
        {
            let w = cam.to_world(origin, p);
            if let Some(id) = self
                .doc
                .shapes
                .iter()
                .rev()
                .find(|s| matches!(s.kind, Kind::Text | Kind::Note) && s.hit(w, tol))
                .map(|s| s.id)
            {
                self.begin_edit(id);
            }
        }

        // ---- render
        let cam = self.doc.camera;
        canvas::draw_grid(&painter, rect, &cam);
        for s in &self.doc.shapes {
            if self.editing == Some(s.id) && s.kind == Kind::Text {
                continue;
            }
            paint_shape(&painter, &cam, origin, s, self.editing == Some(s.id));
        }
        // selection chrome
        if !self.selection.is_empty() {
            let b = cam
                .rect_to_screen(origin, self.selection_bounds())
                .expand(6.0);
            painter.rect_stroke(
                b,
                2,
                Stroke::new(1.0, theme::ACCENT),
                egui::StrokeKind::Middle,
            );
            for c in [
                b.left_top(),
                b.right_top(),
                b.left_bottom(),
                b.right_bottom(),
            ] {
                let h = Rect::from_center_size(c, vec2(9.0, 9.0));
                painter.rect_filled(h, 2, theme::BG);
                painter.rect_stroke(
                    h,
                    2,
                    Stroke::new(1.5, theme::ACCENT),
                    egui::StrokeKind::Middle,
                );
            }
        }
        if let Drag::Marquee { start } = self.drag {
            let r = Rect::from_two_pos(cam.to_screen(origin, start), ptr.unwrap_or(origin));
            painter.rect_filled(r, 2, Color32::from_rgba_unmultiplied(255, 255, 255, 18));
            painter.rect_stroke(
                r,
                2,
                Stroke::new(1.0, theme::ACCENT),
                egui::StrokeKind::Middle,
            );
        }

        // ---- inline text editor
        if let Some(id) = self.editing {
            self.text_editor(ui, id, origin);
        }

        // ---- cursor
        if resp.hovered() {
            let icon = if panning_mode {
                if resp.dragged() {
                    CursorIcon::Grabbing
                } else {
                    CursorIcon::Grab
                }
            } else {
                match tool {
                    Tool::Select => {
                        if self.handle_at(ptr).is_some() {
                            CursorIcon::ResizeNwSe
                        } else {
                            CursorIcon::Default
                        }
                    }
                    Tool::Text => CursorIcon::Text,
                    Tool::Eraser | Tool::Picker => CursorIcon::PointingHand,
                    _ => CursorIcon::Crosshair,
                }
            };
            ui.ctx().set_cursor_icon(icon);
            // brush preview
            if let (Some(p), Tool::Draw | Tool::Eraser) = (ptr, tool)
                && !panning_mode
            {
                let r = if tool == Tool::Eraser {
                    8.0
                } else {
                    (SIZES[self.doc.size as usize] * cam.zoom / 2.0).max(1.5)
                };
                painter.circle_stroke(
                    p,
                    r,
                    Stroke::new(
                        1.0,
                        if tool == Tool::Eraser {
                            theme::MUTED
                        } else {
                            PALETTE[self.doc.color as usize]
                        },
                    ),
                );
            }
        }

        // ---- floating chrome
        self.toolbar(ui, rect, cfg);
        self.style_panel(ui, rect, cfg);
        canvas::zoom_badge(&painter, rect, &self.doc.camera);
        if self.doc.shapes.is_empty() {
            let c = rect.center() - vec2(0.0, 40.0);
            painter.text(
                c,
                Align2::CENTER_CENTER,
                "Sketch the idea",
                theme::display(26.0),
                theme::FAINT,
            );
            painter.text(
                c + vec2(0.0, 30.0),
                Align2::CENTER_CENTER,
                "D sketch · R box · B block · A arrow · T text · N note · 1–9 colour",
                theme::mono(12.0),
                theme::FAINT,
            );
        }
    }

    fn handle_at(&self, ptr: Option<Pos2>) -> Option<(Pos2, Pos2)> {
        let p = ptr?;
        if self.selection.is_empty() {
            return None;
        }
        let cam = self.doc.camera;
        let sb = self.selection_bounds();
        let b = cam.rect_to_screen(self.last_rect.min, sb).expand(6.0);
        let corners = [
            (b.left_top(), sb.right_bottom()),
            (b.right_top(), sb.left_bottom()),
            (b.left_bottom(), sb.right_top()),
            (b.right_bottom(), sb.left_top()),
        ];
        corners.into_iter().find(|(c, _)| (p - *c).length() < 9.0)
    }

    fn pointer_down(&mut self, w: Pos2, tol: f32, shift: bool, panning: bool, click: bool) {
        if self.editing.is_some() {
            let inside = self
                .editing
                .and_then(|id| self.doc.shapes.iter().find(|s| s.id == id))
                .map(|s| s.bounds().expand(tol).contains(w))
                .unwrap_or(false);
            if inside {
                return;
            }
            self.commit_edit();
        }
        if panning {
            self.drag = Drag::Pan;
            return;
        }
        let tool = self.doc.tool;
        let (color, size, fill) = (self.doc.color, self.doc.size, self.doc.fill);
        match tool {
            Tool::Hand => self.drag = Drag::Pan,
            Tool::Select => {
                let screen = self.doc.camera.to_screen(self.last_rect.min, w);
                if let Some((_, anchor)) = self.handle_at(Some(screen)) {
                    self.checkpoint();
                    let originals = self
                        .doc
                        .shapes
                        .iter()
                        .filter(|s| self.selection.contains(&s.id))
                        .cloned()
                        .collect();
                    self.drag = Drag::Resize {
                        anchor,
                        start_bounds: self.selection_bounds(),
                        originals,
                    };
                    return;
                }
                let hit = self
                    .doc
                    .shapes
                    .iter()
                    .rev()
                    .find(|s| s.hit(w, tol))
                    .map(|s| s.id);
                match hit {
                    Some(id) => {
                        if shift {
                            if let Some(i) = self.selection.iter().position(|x| *x == id) {
                                self.selection.remove(i);
                            } else {
                                self.selection.push(id);
                            }
                        } else if !self.selection.contains(&id) {
                            self.selection = vec![id];
                        }
                        if !click {
                            self.checkpoint();
                            self.drag = Drag::Move { last: w };
                        }
                    }
                    None => {
                        if !shift {
                            self.selection.clear();
                        }
                        if !click {
                            self.drag = Drag::Marquee { start: w };
                        }
                    }
                }
            }
            Tool::Eraser => {
                self.checkpoint();
                self.erase_at(w, tol);
                self.drag = Drag::Erase;
            }
            Tool::Picker => {
                if let Some(s) = self.doc.shapes.iter().rev().find(|s| s.hit(w, tol)) {
                    let (c, z) = (s.color, s.size);
                    self.doc.color = c;
                    self.doc.size = z;
                    self.toast = Some(format!("Picked {}", COLOR_NAMES[c as usize]));
                }
                let back = self.prev_tool;
                self.set_tool(back);
            }
            Tool::Text => {
                if let Some(id) = self
                    .doc
                    .shapes
                    .iter()
                    .rev()
                    .find(|s| s.kind == Kind::Text && s.hit(w, tol))
                    .map(|s| s.id)
                {
                    self.begin_edit(id);
                    return;
                }
                self.checkpoint();
                let id = self.new_id();
                let h = TEXT_SIZES[size as usize] * 1.3;
                self.doc.shapes.push(Shape {
                    id,
                    kind: Kind::Text,
                    pts: vec![[w.x, w.y], [w.x + 40.0, w.y + h]],
                    color,
                    size,
                    fill: 0,
                    text: String::new(),
                });
                self.begin_edit(id);
            }
            Tool::Note => {
                self.checkpoint();
                let id = self.new_id();
                let a = pos2(w.x - NOTE_SIZE / 2.0, w.y - NOTE_SIZE / 2.0);
                self.doc.shapes.push(Shape {
                    id,
                    kind: Kind::Note,
                    pts: vec![[a.x, a.y], [a.x + NOTE_SIZE, a.y + NOTE_SIZE]],
                    color,
                    size,
                    fill: 2,
                    text: String::new(),
                });
                self.begin_edit(id);
            }
            Tool::Draw | Tool::Rect | Tool::Block | Tool::Ellipse | Tool::Arrow | Tool::Line => {
                self.checkpoint();
                let id = self.new_id();
                let kind = match tool {
                    Tool::Draw => Kind::Stroke,
                    Tool::Rect | Tool::Block => Kind::Rect,
                    Tool::Ellipse => Kind::Ellipse,
                    Tool::Arrow => Kind::Arrow,
                    _ => Kind::Line,
                };
                let fill = if tool == Tool::Block {
                    2
                } else if matches!(kind, Kind::Rect | Kind::Ellipse) {
                    fill
                } else {
                    0
                };
                let pts = if kind == Kind::Stroke {
                    vec![[w.x, w.y]]
                } else {
                    vec![[w.x, w.y], [w.x, w.y]]
                };
                self.doc.shapes.push(Shape {
                    id,
                    kind,
                    pts,
                    color,
                    size,
                    fill,
                    text: String::new(),
                });
                self.drag = if click { Drag::None } else { Drag::Create(id) };
                if click {
                    // A click with a shape tool drops a sensible default size (a dot for sketch).
                    if let Some(s) = self.get(id)
                        && s.kind != Kind::Stroke
                    {
                        let d = match s.kind {
                            Kind::Line | Kind::Arrow => vec2(120.0, 0.0),
                            _ => vec2(160.0, 100.0),
                        };
                        s.pts[1] = [w.x + d.x, w.y + d.y];
                    }
                }
            }
        }
    }

    fn erase_at(&mut self, w: Pos2, tol: f32) {
        let before = self.doc.shapes.len();
        self.doc.shapes.retain(|s| !s.hit(w, tol * 1.5));
        if before != self.doc.shapes.len() {
            self.dirty = true;
        }
    }

    fn pointer_drag(&mut self, w: Pos2, tol: f32, screen_delta: Vec2, shift: bool) {
        let zoom = self.doc.camera.zoom;
        match &mut self.drag {
            Drag::Pan => {
                self.doc.camera.x -= screen_delta.x / zoom;
                self.doc.camera.y -= screen_delta.y / zoom;
                self.dirty = true;
            }
            Drag::Erase => self.erase_at(w, tol),
            Drag::Move { last } => {
                let d = w - *last;
                *last = w;
                let sel = self.selection.clone();
                for s in self.doc.shapes.iter_mut().filter(|s| sel.contains(&s.id)) {
                    s.translate(d);
                }
                self.dirty = true;
            }
            Drag::Resize {
                anchor,
                start_bounds,
                originals,
            } => {
                let (anchor, sb) = (*anchor, *start_bounds);
                // The dragged corner is the one opposite the anchor.
                let corner = pos2(
                    if (anchor.x - sb.min.x).abs() < 1e-3 {
                        sb.max.x
                    } else {
                        sb.min.x
                    },
                    if (anchor.y - sb.min.y).abs() < 1e-3 {
                        sb.max.y
                    } else {
                        sb.min.y
                    },
                );
                let safe = |v: f32| {
                    if v.abs() < 0.02 {
                        0.02f32.copysign(if v == 0.0 { 1.0 } else { v })
                    } else {
                        v
                    }
                };
                let dx = corner.x - anchor.x;
                let dy = corner.y - anchor.y;
                let mut sx = if dx.abs() < 1e-3 {
                    1.0
                } else {
                    safe((w.x - anchor.x) / dx)
                };
                let mut sy = if dy.abs() < 1e-3 {
                    1.0
                } else {
                    safe((w.y - anchor.y) / dy)
                };
                if shift {
                    let m = sx.abs().max(sy.abs());
                    sx = m * sx.signum();
                    sy = m * sy.signum();
                }
                let originals = originals.clone();
                for o in originals {
                    if let Some(s) = self.doc.shapes.iter_mut().find(|s| s.id == o.id) {
                        *s = o.clone();
                        s.scale(anchor, sx, sy);
                    }
                }
                self.dirty = true;
            }
            Drag::Marquee { .. } => {}
            Drag::Create(id) => {
                let id = *id;
                let min_step = 1.5 / zoom;
                if let Some(s) = self.get(id) {
                    match s.kind {
                        Kind::Stroke => {
                            let last = *s.pts.last().unwrap();
                            if (pos2(last[0], last[1]) - w).length() >= min_step {
                                s.pts.push([w.x, w.y]);
                            }
                        }
                        Kind::Line | Kind::Arrow => {
                            let mut e = w;
                            if shift {
                                // Snap to 45°.
                                let a = s.a();
                                let d = w - a;
                                let ang = (d.y.atan2(d.x) / (std::f32::consts::PI / 4.0)).round()
                                    * (std::f32::consts::PI / 4.0);
                                e = a + vec2(ang.cos(), ang.sin()) * d.length();
                            }
                            s.pts[1] = [e.x, e.y];
                        }
                        _ => {
                            let mut e = w;
                            if shift {
                                let a = s.a();
                                let d = w - a;
                                let m = d.x.abs().max(d.y.abs());
                                e = a + vec2(m * d.x.signum(), m * d.y.signum());
                            }
                            s.pts[1] = [e.x, e.y];
                        }
                    }
                }
                self.dirty = true;
            }
            Drag::None => {}
        }
    }

    fn pointer_up(&mut self) {
        match std::mem::replace(&mut self.drag, Drag::None) {
            Drag::Create(id) => {
                let mut tiny = false;
                if let Some(s) = self.get(id) {
                    match s.kind {
                        Kind::Stroke => {
                            s.pts = smooth(&s.pts);
                        }
                        _ => {
                            tiny = (s.b() - s.a()).length() < 3.0;
                            // Normalise rect corners so bounds are stable.
                            if matches!(s.kind, Kind::Rect | Kind::Ellipse) {
                                let r = Rect::from_two_pos(s.a(), s.b());
                                s.pts = vec![[r.min.x, r.min.y], [r.max.x, r.max.y]];
                            }
                        }
                    }
                }
                if tiny {
                    self.doc.shapes.retain(|s| s.id != id);
                    self.undo.pop();
                }
            }
            Drag::Marquee { start } => {
                let end = self.cursor_world;
                let r = Rect::from_two_pos(start, end);
                for s in &self.doc.shapes {
                    if r.contains_rect(s.bounds()) && !self.selection.contains(&s.id) {
                        self.selection.push(s.id);
                    }
                }
            }
            Drag::Resize { .. } => {
                for s in self
                    .doc
                    .shapes
                    .iter_mut()
                    .filter(|s| matches!(s.kind, Kind::Rect | Kind::Ellipse | Kind::Note))
                {
                    let r = Rect::from_two_pos(s.a(), s.b());
                    s.pts = vec![[r.min.x, r.min.y], [r.max.x, r.max.y]];
                }
            }
            _ => {}
        }
    }

    fn text_editor(&mut self, ui: &mut egui::Ui, id: u64, origin: Pos2) {
        let Some(shape) = self.doc.shapes.iter().find(|s| s.id == id).cloned() else {
            self.editing = None;
            return;
        };
        let cam = self.doc.camera;
        let zoom = cam.zoom;
        let fsize = TEXT_SIZES[shape.size as usize] * zoom;
        let (pos, width, color) = match shape.kind {
            Kind::Note => (
                cam.to_screen(origin, shape.a() + vec2(NOTE_PAD, NOTE_PAD)),
                (shape.bounds().width() - NOTE_PAD * 2.0) * zoom,
                note_text(),
            ),
            _ => (
                cam.to_screen(origin, shape.a()),
                600.0 * zoom,
                shape.color32(),
            ),
        };
        let note_font = (fsize * 0.8).max(6.0);
        let font = if shape.kind == Kind::Note {
            theme::display(note_font)
        } else {
            theme::display(fsize.max(6.0))
        };
        let edit_id = ui.scope_id().with(("sketch-text", id));
        let area = egui::Area::new(edit_id.with("area"))
            .fixed_pos(pos)
            .order(egui::Order::Foreground);
        let mut new_bounds = None;
        let buf = &mut self.edit_buf;
        let focus_pending = &mut self.edit_focus_pending;
        if *focus_pending {
            // Focus before the TextEdit runs, so keys typed right after the click aren't lost.
            ui.memory_mut(|m| m.request_focus(edit_id));
        }
        area.show(ui.ctx(), |ui| {
            let out = egui::TextEdit::multiline(buf)
                .id(edit_id)
                .font(font)
                .text_color(color)
                .frame(egui::Frame::NONE)
                .background_color(Color32::TRANSPARENT)
                .desired_width(width.max(40.0))
                .desired_rows(1)
                .hint_text(if shape.kind == Kind::Note {
                    "Note…"
                } else {
                    "Type…"
                })
                .show(ui);
            if *focus_pending {
                out.response.request_focus();
                *focus_pending = false;
            }
            let sz = out.galley.size();
            new_bounds = Some(sz);
        });
        if shape.kind == Kind::Text
            && let Some(sz) = new_bounds
            && let Some(s) = self.get(id)
        {
            let a = s.a();
            s.pts[1] = [
                a.x + (sz.x / zoom).max(20.0),
                a.y + (sz.y / zoom).max(TEXT_SIZES[s.size as usize] * 1.2),
            ];
        }
        // Ctrl+Enter commits.
        if ui.input(|i| i.key_pressed(egui::Key::Enter) && i.modifiers.ctrl) {
            self.commit_edit();
        }
    }

    // ------------------------------------------------------------- chrome

    fn toolbar(&mut self, ui: &mut egui::Ui, rect: Rect, cfg: &Config) {
        let bw = 38.0;
        let n = TOOLBAR.len() as f32;
        let w = n * bw + 12.0;
        let bar = Rect::from_min_size(
            pos2(rect.center().x - w / 2.0, rect.max.y - 58.0),
            vec2(w, 46.0),
        );
        let painter = ui.painter_at(rect);
        canvas::float_panel(&painter, bar);
        for (i, (tool, action, name)) in TOOLBAR.iter().enumerate() {
            let r = Rect::from_min_size(
                pos2(bar.min.x + 6.0 + i as f32 * bw, bar.min.y + 4.0),
                vec2(bw, 38.0),
            )
            .shrink(2.0);
            let resp = ui.interact(r, ui.scope_id().with(("tool", i)), Sense::click());
            let active = self.doc.tool == *tool;
            if active {
                painter.rect_filled(r, 8, theme::ACCENT);
            } else if resp.hovered() {
                painter.rect_filled(r, 8, theme::RAISED);
            }
            let fg = if active { theme::BG } else { theme::TEXT };
            draw_tool_icon(
                &painter,
                *tool,
                r.center(),
                fg,
                PALETTE[self.doc.color as usize],
            );
            let key = cfg.label(action);
            if key.len() == 1 {
                painter.text(
                    r.right_bottom() + vec2(-3.0, -2.0),
                    Align2::RIGHT_BOTTOM,
                    &key,
                    theme::mono(8.5),
                    if active {
                        Color32::from_black_alpha(160)
                    } else {
                        theme::FAINT
                    },
                );
            }
            if resp.clicked() {
                self.set_tool(*tool);
            }
            resp.on_hover_text(format!("{name}  ·  {key}"));
        }
    }

    fn style_panel(&mut self, ui: &mut egui::Ui, rect: Rect, cfg: &Config) {
        let pw = 168.0;
        let panel = Rect::from_min_size(
            pos2(rect.max.x - pw - 14.0, rect.min.y + 14.0),
            vec2(pw, 196.0),
        );
        let painter = ui.painter_at(rect);
        canvas::float_panel(&painter, panel);
        let cell = (pw - 16.0) / 3.0;
        for i in 0..9usize {
            let c = pos2(
                panel.min.x + 8.0 + cell * (i % 3) as f32 + cell / 2.0,
                panel.min.y + 8.0 + 30.0 * (i / 3) as f32 + 15.0,
            );
            let r = Rect::from_center_size(c, vec2(cell - 4.0, 28.0));
            let resp = ui.interact(r, ui.scope_id().with(("color", i)), Sense::click());
            if self.doc.color as usize == i {
                painter.rect_filled(r, 7, theme::RAISED);
            } else if resp.hovered() {
                painter.rect_filled(r, 7, theme::SURFACE2);
            }
            painter.circle_filled(c - vec2(7.0, 0.0), 7.5, PALETTE[i]);
            painter.text(
                c + vec2(10.0, 0.0),
                Align2::CENTER_CENTER,
                format!("{}", i + 1),
                theme::mono(10.0),
                theme::FAINT,
            );
            if resp.clicked() {
                self.set_color(i as u8);
            }
            resp.on_hover_text(format!(
                "{} · {}",
                COLOR_NAMES[i],
                cfg.label(&format!("style.color{}", i + 1))
            ));
        }
        // sizes
        let y = panel.min.y + 8.0 + 30.0 * 3.0 + 8.0;
        painter.hline(
            panel.x_range().shrink(8.0),
            y - 4.0,
            Stroke::new(1.0, theme::LINE),
        );
        let sw = (pw - 16.0) / 4.0;
        for (i, size_label) in SIZE_LABELS.iter().enumerate().take(4) {
            let r = Rect::from_min_size(
                pos2(panel.min.x + 8.0 + sw * i as f32, y + 2.0),
                vec2(sw - 2.0, 28.0),
            );
            let resp = ui.interact(r, ui.scope_id().with(("size", i)), Sense::click());
            if self.doc.size as usize == i {
                painter.rect_filled(r, 7, theme::RAISED);
            } else if resp.hovered() {
                painter.rect_filled(r, 7, theme::SURFACE2);
            }
            painter.text(
                r.center(),
                Align2::CENTER_CENTER,
                *size_label,
                theme::display(13.0),
                if self.doc.size as usize == i {
                    theme::TEXT
                } else {
                    theme::MUTED
                },
            );
            if resp.clicked() {
                self.set_size(i as u8);
            }
            resp.on_hover_text(format!(
                "Size {} · {} / {}",
                size_label,
                cfg.label("style.size_down"),
                cfg.label("style.size_up")
            ));
        }
        // fill
        let y2 = y + 36.0;
        let fw = (pw - 16.0) / 3.0;
        for i in 0..3usize {
            let r = Rect::from_min_size(
                pos2(panel.min.x + 8.0 + fw * i as f32, y2),
                vec2(fw - 2.0, 28.0),
            );
            let resp = ui.interact(r, ui.scope_id().with(("fill", i)), Sense::click());
            if self.doc.fill as usize == i {
                painter.rect_filled(r, 7, theme::RAISED);
            } else if resp.hovered() {
                painter.rect_filled(r, 7, theme::SURFACE2);
            }
            let sq = Rect::from_center_size(r.center(), vec2(14.0, 14.0));
            let col = PALETTE[self.doc.color as usize];
            match i {
                0 => {
                    painter.rect_stroke(sq, 3, Stroke::new(1.5, col), egui::StrokeKind::Middle);
                }
                1 => {
                    painter.rect_filled(sq, 3, col.gamma_multiply(0.3));
                    painter.rect_stroke(sq, 3, Stroke::new(1.5, col), egui::StrokeKind::Middle);
                }
                _ => {
                    painter.rect_filled(sq, 3, col);
                }
            }
            if resp.clicked() {
                self.doc.fill = (i as u8 + 2) % 3;
                self.cycle_fill();
            }
            resp.on_hover_text(format!(
                "{} fill · {}",
                ["No", "Tint", "Solid"][i],
                cfg.label("style.fill")
            ));
        }
        // undo / redo hint row
        let y3 = y2 + 34.0;
        painter.text(
            pos2(panel.min.x + 12.0, y3 + 8.0),
            Align2::LEFT_CENTER,
            format!("{} shapes", self.doc.shapes.len()),
            theme::mono(10.5),
            theme::FAINT,
        );
        painter.text(
            pos2(panel.max.x - 12.0, y3 + 8.0),
            Align2::RIGHT_CENTER,
            "Ctrl+Z undo",
            theme::mono(10.5),
            theme::FAINT,
        );
    }
}

/// Chaikin smoothing (2 passes) then drop near-collinear points.
pub fn smooth(pts: &[[f32; 2]]) -> Vec<[f32; 2]> {
    if pts.len() < 3 {
        return pts.to_vec();
    }
    let mut cur = pts.to_vec();
    for _ in 0..2 {
        let mut next = Vec::with_capacity(cur.len() * 2);
        next.push(cur[0]);
        for w in cur.windows(2) {
            let (a, b) = (w[0], w[1]);
            next.push([a[0] * 0.75 + b[0] * 0.25, a[1] * 0.75 + b[1] * 0.25]);
            next.push([a[0] * 0.25 + b[0] * 0.75, a[1] * 0.25 + b[1] * 0.75]);
        }
        next.push(*cur.last().unwrap());
        cur = next;
    }
    simplify(&cur, 0.35)
}

fn simplify(pts: &[[f32; 2]], eps: f32) -> Vec<[f32; 2]> {
    if pts.len() < 3 {
        return pts.to_vec();
    }
    let (a, b) = (
        pos2(pts[0][0], pts[0][1]),
        pos2(pts[pts.len() - 1][0], pts[pts.len() - 1][1]),
    );
    let (mut idx, mut dmax) = (0, 0.0);
    for (i, p) in pts.iter().enumerate().take(pts.len() - 1).skip(1) {
        let d = dist_to_segment(pos2(p[0], p[1]), a, b);
        if d > dmax {
            idx = i;
            dmax = d;
        }
    }
    if dmax > eps {
        let mut left = simplify(&pts[..=idx], eps);
        let right = simplify(&pts[idx..], eps);
        left.pop();
        left.extend(right);
        left
    } else {
        vec![pts[0], pts[pts.len() - 1]]
    }
}

pub fn arrow_head(a: Pos2, b: Pos2, width: f32) -> [Pos2; 3] {
    let d = (b - a).normalized();
    let d = if d.is_finite() { d } else { vec2(1.0, 0.0) };
    let len = (width * 3.2 + 8.0).min((b - a).length() * 0.6).max(6.0);
    let n = vec2(-d.y, d.x);
    let base = b - d * len;
    [
        b + d * (width * 0.3),
        base + n * len * 0.55,
        base - n * len * 0.55,
    ]
}

pub fn paint_shape(painter: &egui::Painter, cam: &Camera, origin: Pos2, s: &Shape, editing: bool) {
    let z = cam.zoom;
    let col = s.color32();
    let w = (s.width() * z).max(0.6);
    let to = |p: Pos2| cam.to_screen(origin, p);
    match s.kind {
        Kind::Stroke => {
            let pts: Vec<Pos2> = s.pts.iter().map(|p| to(pos2(p[0], p[1]))).collect();
            if pts.len() == 1 {
                painter.circle_filled(pts[0], w / 2.0, col);
            } else {
                painter.add(egui::Shape::line(pts.clone(), Stroke::new(w, col)));
                // Round caps and joins on sharp turns.
                painter.circle_filled(pts[0], w / 2.0, col);
                painter.circle_filled(*pts.last().unwrap(), w / 2.0, col);
                if w > 3.0 {
                    for t in pts.windows(3) {
                        let (d1, d2) = ((t[1] - t[0]).normalized(), (t[2] - t[1]).normalized());
                        if d1.dot(d2) < 0.7 {
                            painter.circle_filled(t[1], w / 2.0, col);
                        }
                    }
                }
            }
        }
        Kind::Rect => {
            let r = cam.rect_to_screen(origin, s.bounds());
            let radius = (4.0 * z).min(12.0) as u8;
            match s.fill {
                2 => {
                    painter.rect_filled(r, radius, col);
                }
                1 => {
                    painter.rect_filled(r, radius, col.gamma_multiply(0.22));
                    painter.rect_stroke(r, radius, Stroke::new(w, col), egui::StrokeKind::Middle);
                }
                _ => {
                    painter.rect_stroke(r, radius, Stroke::new(w, col), egui::StrokeKind::Middle);
                }
            }
        }
        Kind::Ellipse => {
            let r = cam.rect_to_screen(origin, s.bounds());
            let rad = r.size() / 2.0;
            if s.fill == 2 {
                painter.add(egui::Shape::ellipse_filled(r.center(), rad, col));
            } else {
                if s.fill == 1 {
                    painter.add(egui::Shape::ellipse_filled(
                        r.center(),
                        rad,
                        col.gamma_multiply(0.22),
                    ));
                }
                painter.add(egui::Shape::ellipse_stroke(
                    r.center(),
                    rad,
                    Stroke::new(w, col),
                ));
            }
        }
        Kind::Line => {
            painter.line_segment([to(s.a()), to(s.b())], Stroke::new(w, col));
            painter.circle_filled(to(s.a()), w / 2.0, col);
            painter.circle_filled(to(s.b()), w / 2.0, col);
        }
        Kind::Arrow => {
            let (a, b) = (to(s.a()), to(s.b()));
            let head = arrow_head(a, b, w);
            let base_mid = pos2((head[1].x + head[2].x) / 2.0, (head[1].y + head[2].y) / 2.0);
            painter.line_segment([a, base_mid], Stroke::new(w, col));
            painter.circle_filled(a, w / 2.0, col);
            painter.add(egui::Shape::convex_polygon(
                head.to_vec(),
                col,
                Stroke::NONE,
            ));
        }
        Kind::Text => {
            let galley = painter.layout(
                s.text.clone(),
                theme::display(TEXT_SIZES[s.size as usize] * z),
                col,
                600.0 * z,
            );
            painter.galley(to(s.a()), galley, col);
        }
        Kind::Note => {
            let r = cam.rect_to_screen(origin, s.bounds());
            painter.add(egui::epaint::RectShape::filled(
                r.translate(vec2(0.0, 3.0 * z)),
                (6.0 * z) as u8,
                Color32::from_black_alpha(120),
            ));
            painter.rect_filled(r, (6.0 * z).min(10.0) as u8, note_fill(s.color));
            if !editing {
                let galley = painter.layout(
                    s.text.clone(),
                    theme::display(TEXT_SIZES[s.size as usize] * 0.8 * z),
                    note_text(),
                    (s.bounds().width() - NOTE_PAD * 2.0) * z,
                );
                painter.galley(to(s.a() + vec2(NOTE_PAD, NOTE_PAD)), galley, note_text());
            }
        }
    }
}

pub fn draw_tool_icon(p: &egui::Painter, tool: Tool, c: Pos2, fg: Color32, swatch: Color32) {
    let st = Stroke::new(1.7, fg);
    match tool {
        Tool::Select => {
            let pts = vec![
                c + vec2(-5.0, -8.0),
                c + vec2(6.0, 2.0),
                c + vec2(1.0, 3.0),
                c + vec2(4.0, 9.0),
                c + vec2(1.5, 10.0),
                c + vec2(-1.5, 4.0),
                c + vec2(-5.0, 7.0),
            ];
            p.add(egui::Shape::closed_line(pts, st));
        }
        Tool::Hand => {
            for (i, h) in [7.0, 9.0, 8.5, 6.5].iter().enumerate() {
                let x = c.x - 4.5 + i as f32 * 3.0;
                p.line_segment([pos2(x, c.y + 2.0), pos2(x, c.y - h + 1.0)], st);
            }
            p.add(egui::Shape::line(
                vec![
                    c + vec2(-6.0, 0.0),
                    c + vec2(-6.0, 4.0),
                    c + vec2(-2.0, 9.0),
                    c + vec2(5.0, 9.0),
                    c + vec2(6.0, 2.0),
                ],
                st,
            ));
        }
        Tool::Draw => {
            let pts: Vec<Pos2> = (0..=16)
                .map(|i| {
                    let t = i as f32 / 16.0;
                    c + vec2(-8.0 + 16.0 * t, (t * 9.0).sin() * 4.0)
                })
                .collect();
            p.add(egui::Shape::line(pts, Stroke::new(2.2, fg)));
        }
        Tool::Eraser => {
            let pts = vec![
                c + vec2(-8.0, 3.0),
                c + vec2(0.0, -6.0),
                c + vec2(7.0, 1.0),
                c + vec2(-1.0, 9.0),
            ];
            p.add(egui::Shape::closed_line(pts, st));
            p.line_segment([c + vec2(-4.0, -1.5), c + vec2(3.0, 5.0)], st);
        }
        Tool::Rect => {
            p.rect_stroke(
                Rect::from_center_size(c, vec2(16.0, 12.0)),
                2,
                st,
                egui::StrokeKind::Middle,
            );
        }
        Tool::Block => {
            p.rect_filled(Rect::from_center_size(c, vec2(16.0, 12.0)), 2, swatch);
            p.rect_stroke(
                Rect::from_center_size(c, vec2(16.0, 12.0)),
                2,
                Stroke::new(1.2, fg),
                egui::StrokeKind::Middle,
            );
        }
        Tool::Ellipse => {
            p.circle_stroke(c, 7.5, st);
        }
        Tool::Arrow => {
            let (a, b) = (c + vec2(-7.0, 7.0), c + vec2(7.0, -7.0));
            p.line_segment([a, b], st);
            p.line_segment([b, b + vec2(-7.0, 0.0)], st);
            p.line_segment([b, b + vec2(0.0, 7.0)], st);
        }
        Tool::Line => {
            p.line_segment([c + vec2(-8.0, 6.0), c + vec2(8.0, -6.0)], st);
        }
        Tool::Text => {
            p.text(c, Align2::CENTER_CENTER, "T", theme::display(17.0), fg);
        }
        Tool::Note => {
            let r = Rect::from_center_size(c, vec2(15.0, 15.0));
            p.add(egui::Shape::closed_line(
                vec![
                    r.left_top(),
                    r.right_top(),
                    r.right_bottom() - vec2(0.0, 5.0),
                    r.right_bottom() - vec2(5.0, 0.0),
                    r.left_bottom(),
                ],
                st,
            ));
            p.add(egui::Shape::line(
                vec![
                    r.right_bottom() - vec2(0.0, 5.0),
                    r.right_bottom() - vec2(5.0, 5.0),
                    r.right_bottom() - vec2(5.0, 0.0),
                ],
                Stroke::new(1.2, fg),
            ));
        }
        Tool::Picker => {
            p.line_segment(
                [c + vec2(-7.0, 7.0), c + vec2(3.0, -3.0)],
                Stroke::new(2.2, fg),
            );
            p.circle_filled(c + vec2(4.5, -4.5), 3.5, fg);
            p.circle_filled(c + vec2(-7.0, 7.0), 2.2, swatch);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn shape(kind: Kind, pts: Vec<[f32; 2]>, fill: u8) -> Shape {
        Shape {
            id: 1,
            kind,
            pts,
            color: 0,
            size: 1,
            fill,
            text: String::new(),
        }
    }
    #[test]
    fn hit_testing() {
        let r = shape(Kind::Rect, vec![[0.0, 0.0], [100.0, 50.0]], 0);
        assert!(r.hit(pos2(0.0, 25.0), 2.0));
        assert!(!r.hit(pos2(50.0, 25.0), 2.0), "outline rect is hollow");
        let f = shape(Kind::Rect, vec![[0.0, 0.0], [100.0, 50.0]], 2);
        assert!(f.hit(pos2(50.0, 25.0), 2.0));
        let s = shape(Kind::Stroke, vec![[0.0, 0.0], [100.0, 0.0]], 0);
        assert!(s.hit(pos2(50.0, 3.0), 2.0));
        assert!(!s.hit(pos2(50.0, 20.0), 2.0));
        let e = shape(Kind::Ellipse, vec![[0.0, 0.0], [100.0, 100.0]], 0);
        assert!(e.hit(pos2(100.0, 50.0), 2.0));
        assert!(!e.hit(pos2(50.0, 50.0), 2.0));
    }
    #[test]
    fn smoothing_keeps_endpoints_and_reduces_noise() {
        let pts: Vec<[f32; 2]> = (0..200)
            .map(|i| [i as f32, if i % 2 == 0 { 0.2 } else { -0.2 }])
            .collect();
        let s = smooth(&pts);
        assert_eq!(s[0], pts[0]);
        assert_eq!(*s.last().unwrap(), *pts.last().unwrap());
        assert!(s.len() < 20, "{}", s.len());
    }
    #[test]
    fn undo_redo_and_clear() {
        let mut sk = Sketch::new(SketchDoc::default());
        sk.checkpoint();
        sk.doc
            .shapes
            .push(shape(Kind::Rect, vec![[0.0, 0.0], [10.0, 10.0]], 0));
        sk.clear();
        assert!(sk.doc.shapes.is_empty());
        sk.undo();
        assert_eq!(sk.doc.shapes.len(), 1);
        sk.undo();
        assert!(sk.doc.shapes.is_empty());
        sk.redo();
        assert_eq!(sk.doc.shapes.len(), 1);
    }
    #[test]
    fn scale_about_anchor() {
        let mut s = shape(Kind::Rect, vec![[10.0, 10.0], [20.0, 20.0]], 0);
        s.scale(pos2(10.0, 10.0), 2.0, 3.0);
        assert_eq!(s.pts[1], [30.0, 40.0]);
    }
}
