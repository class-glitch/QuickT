//! Prompt Architect UI: Write · Structure · Critique · Compile, with a context rail that brings
//! the dictionary, sketch and reference board to wherever you are typing.
use crate::board::{Board, RefItem};
use crate::canvas::{self, Camera};
use crate::config::{self, Config};
use crate::critique::{self, Finding, Severity};
use crate::kb::{Entry, Kb};
use crate::prompt::{self, CompileInput, Draft, PromptDoc, Template, VIEWS, View};
use crate::sketch::{self, Kind, Shape};
use crate::{theme, util};
use eframe::egui::{self, Align2, Color32, Id, Key, Modifiers, Rect, Sense, Stroke, pos2, vec2};
use std::collections::HashSet;
use std::path::{Path, PathBuf};

const HEADER_H: f32 = 64.0;
const RAIL_W: f32 = 300.0;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Target {
    Free,
    Section(u64),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Overlay {
    None,
    Templates { new_draft: bool },
    Drafts,
    SaveTemplate,
    AddSection,
}

pub enum PromptAction {
    None,
    CopyMd,
    CopySketch,
    CopyReview,
    Export(PathBuf),
}

pub struct Prompt {
    pub doc: PromptDoc,
    pub dirty: bool,
    pub toast: Option<String>,
    pub overlay: Overlay,
    pub ov_sel: usize,
    tpl_name: String,
    tpl_name_focus: bool,
    builtins: Vec<Template>,
    pub exporting: bool,
    pub export_path: String,
    export_focus: bool,
    pub term_query: String,
    term_focus: bool,
    pub term_sel: usize,
    term_hits: Vec<usize>,
    term_hits_for: String,
    suggestions: Vec<usize>,
    suggest_for: String,
    last_editor: Option<Target>,
    focus_req: Option<Target>,
    pub active: Option<u64>,
    hints: HashSet<u64>,
    findings: Vec<Finding>,
    findings_rev: u64,
    rev: u64,
    pub crit_sel: usize,
    undo_sort: Option<Draft>,
    /// Deleted drafts waiting for the app to save them to history.
    pub deleted: Vec<Draft>,
    focus_title_of: Option<u64>,
    inline_templates: bool,
}

fn pid(salt: impl std::hash::Hash + std::fmt::Debug) -> Id {
    Id::NULL.with(salt)
}
fn sec_id(uid: u64) -> Id {
    pid(("pa-sec", uid))
}
fn free_id(draft: u64) -> Id {
    pid(("pa-free", draft))
}
fn title_id(draft: u64) -> Id {
    pid(("pa-title", draft))
}
fn term_id() -> Id {
    pid("pa-term")
}

fn section_label(ui: &mut egui::Ui, text: impl Into<String>, color: Color32) {
    ui.label(
        egui::RichText::new(text.into())
            .font(theme::display(12.5))
            .color(color),
    );
}

/// Inserts `text` at the stored cursor of the TextEdit `id` (end if unknown) and moves the cursor after it.
pub fn insert_at_cursor(ctx: &egui::Context, id: Id, buf: &mut String, text: &str) {
    let chars = buf.chars().count();
    let mut state = egui::TextEdit::load_state(ctx, id).unwrap_or_default();
    let at = state
        .cursor
        .char_range()
        .map(|r| r.primary.index.0)
        .unwrap_or(chars)
        .min(chars);
    let byte = buf
        .char_indices()
        .nth(at)
        .map(|(b, _)| b)
        .unwrap_or(buf.len());
    let prev = buf[..byte].chars().last();
    let next = buf[byte..].chars().next();
    let mut ins = String::new();
    if prev.is_some_and(|c| !c.is_whitespace() && c != '(' && c != '"') {
        ins.push(' ');
    }
    ins.push_str(text);
    if next.is_some_and(|c| c.is_alphanumeric()) {
        ins.push(' ');
    }
    buf.insert_str(byte, &ins);
    let end = at + ins.chars().count();
    state
        .cursor
        .set_char_range(Some(egui::text::CCursorRange::one(
            egui::text::CCursor::new(end),
        )));
    state.store(ctx, id);
}

/// Rounded action button in the style of the brief/compile panel.
fn action_button(ui: &mut egui::Ui, label: &str, key: &str, primary: bool) -> bool {
    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 30.0), Sense::click());
    let bg = if primary {
        theme::ACCENT
    } else if resp.hovered() {
        theme::RAISED
    } else {
        theme::SURFACE2
    };
    ui.painter().rect_filled(r, 8, bg);
    let fg = if primary { theme::BG } else { theme::TEXT };
    ui.painter().text(
        r.left_center() + vec2(12.0, 0.0),
        Align2::LEFT_CENTER,
        label,
        theme::display(13.5),
        fg,
    );
    ui.painter().text(
        r.right_center() - vec2(12.0, 0.0),
        Align2::RIGHT_CENTER,
        key,
        theme::mono(11.0),
        if primary {
            Color32::from_black_alpha(170)
        } else {
            theme::FAINT
        },
    );
    resp.clicked()
}

fn small_button(ui: &mut egui::Ui, text: &str, tip: &str) -> bool {
    let b = ui.add(
        egui::Button::new(
            egui::RichText::new(text)
                .font(theme::mono(11.0))
                .color(theme::MUTED),
        )
        .frame(false)
        .min_size(vec2(22.0, 20.0)),
    );
    let clicked = b.clicked();
    b.on_hover_text(tip);
    clicked
}

impl Prompt {
    pub fn new(doc: PromptDoc) -> Prompt {
        Prompt {
            doc,
            dirty: false,
            toast: None,
            overlay: Overlay::None,
            ov_sel: 0,
            tpl_name: String::new(),
            tpl_name_focus: false,
            builtins: prompt::builtin_templates(),
            exporting: false,
            export_path: String::new(),
            export_focus: false,
            term_query: String::new(),
            term_focus: false,
            term_sel: 0,
            term_hits: Vec::new(),
            term_hits_for: "\u{0}".into(),
            suggestions: Vec::new(),
            suggest_for: "\u{0}".into(),
            last_editor: None,
            focus_req: None,
            active: None,
            hints: HashSet::new(),
            findings: Vec::new(),
            findings_rev: u64::MAX,
            rev: 0,
            crit_sel: 0,
            undo_sort: None,
            deleted: Vec::new(),
            focus_title_of: None,
            inline_templates: false,
        }
    }

    pub fn touch(&mut self) {
        self.dirty = true;
        self.rev += 1;
        let now = util::now_secs();
        if let Some(d) = self.doc.current_mut() {
            d.updated = now;
        }
    }

    pub fn templates(&self) -> Vec<Template> {
        let mut v = self.doc.custom_templates.clone();
        v.extend(self.builtins.iter().cloned());
        v
    }

    pub fn draft(&self) -> Option<&Draft> {
        self.doc.current()
    }

    /// Called when the Prompt tab is entered: put the cursor where writing continues.
    pub fn on_enter(&mut self) {
        if self.draft().is_none() || self.focus_req.is_some() {
            return;
        }
        match self.doc.view {
            View::Write => self.focus_req = Some(Target::Free),
            View::Structure => {
                let target = self.active.or_else(|| {
                    self.draft().and_then(|d| {
                        d.sections
                            .iter()
                            .find(|s| !s.skipped && !s.collapsed && !s.filled())
                            .or_else(|| d.sections.iter().find(|s| !s.skipped && !s.collapsed))
                            .map(|s| s.uid)
                    })
                });
                self.focus_req = target.map(Target::Section);
            }
            _ => {}
        }
    }

    pub fn has_overlay(&self) -> bool {
        self.overlay != Overlay::None
    }

    pub fn set_view(&mut self, v: View) {
        if self.doc.view != v {
            self.doc.view = v;
            self.dirty = true;
        }
        if v == View::Write {
            if self.draft().is_some() {
                self.focus_req = Some(Target::Free);
            }
        } else if v == View::Structure && self.focus_req.is_none() {
            let target = self.active.or_else(|| {
                self.draft().and_then(|d| {
                    d.sections
                        .iter()
                        .find(|s| !s.skipped && !s.collapsed)
                        .map(|s| s.uid)
                })
            });
            self.focus_req = target.map(Target::Section);
        }
    }

    /// Ensures there is a draft (used by "pin" from Lookup); returns true if one was created.
    pub fn ensure_draft(&mut self) -> bool {
        if self.doc.current().is_some() {
            return false;
        }
        if let Some(first) = self.doc.drafts.first().map(|d| d.id) {
            self.doc.current = first;
            return false;
        }
        let t = self.builtins[0].clone();
        self.doc.new_draft(&t, util::now_secs());
        self.touch();
        true
    }

    pub fn pin(&mut self, id: &str) -> bool {
        self.ensure_draft();
        let Some(d) = self.doc.current_mut() else {
            return false;
        };
        let pinned = if d.pinned.iter().any(|p| p == id) {
            d.pinned.retain(|p| p != id);
            false
        } else {
            d.pinned.push(id.to_string());
            true
        };
        self.touch();
        pinned
    }

    pub fn start_new(&mut self) {
        self.overlay = Overlay::Templates { new_draft: true };
        self.ov_sel = 0;
    }

    pub fn open_drafts(&mut self) {
        self.overlay = Overlay::Drafts;
        self.ov_sel = 0;
    }

    pub fn open_save_template(&mut self) {
        if self.draft().is_some_and(|d| !d.sections.is_empty()) {
            self.overlay = Overlay::SaveTemplate;
            self.tpl_name = self.draft().map(|d| d.template.clone()).unwrap_or_default();
            if self
                .doc
                .custom_templates
                .iter()
                .all(|t| t.name != self.tpl_name)
            {
                self.tpl_name = format!("My {}", self.tpl_name.to_lowercase());
            }
            self.tpl_name_focus = true;
        } else {
            self.toast = Some("Add sections first — a template saves your section layout".into());
        }
    }

    pub fn create_from_template(&mut self, idx: usize) {
        let all = self.templates();
        if let Some(t) = all.get(idx) {
            self.doc.new_draft(t, util::now_secs());
            self.overlay = Overlay::None;
            self.active = None;
            self.touch();
            if t.sections.is_empty() {
                self.focus_req = Some(Target::Free);
            } else {
                let first = self.draft().and_then(|d| d.sections.first().map(|s| s.uid));
                self.focus_req = first.map(Target::Section);
            }
        }
    }

    pub fn apply_template(&mut self, idx: usize) {
        let all = self.templates();
        if let Some(t) = all.get(idx) {
            let n = self.doc.apply_template(t);
            self.overlay = Overlay::None;
            self.doc.view = View::Structure;
            self.touch();
            self.toast = Some(if n == 0 {
                format!("This draft already has every section of “{}”", t.name)
            } else {
                format!(
                    "Added {n} sections from “{}” — your text is untouched",
                    t.name
                )
            });
        }
    }

    pub fn sort_freeform(&mut self) {
        let Some(d) = self.draft() else { return };
        if d.freeform.trim().is_empty() {
            self.toast = Some("Write something first — then it can be sorted into sections".into());
            return;
        }
        self.undo_sort = Some(d.clone());
        let n = prompt::structure_freeform(&mut self.doc);
        self.doc.view = View::Structure;
        self.touch();
        self.toast = Some(format!(
            "Sorted {n} parts into sections — check them; Ctrl+K → Undo sorting"
        ));
    }

    pub fn can_undo_sort(&self) -> bool {
        self.undo_sort
            .as_ref()
            .is_some_and(|u| u.id == self.doc.current)
    }

    pub fn undo_sort(&mut self) {
        if let Some(prev) = self.undo_sort.take()
            && let Some(d) = self.doc.current_mut()
            && d.id == prev.id
        {
            *d = prev;
            self.doc.view = View::Write;
            self.touch();
            self.toast = Some("Sorting undone — back to your freeform text".into());
        }
    }

    pub fn delete_current(&mut self) {
        let cur = self.doc.current;
        if let Some(i) = self.doc.drafts.iter().position(|d| d.id == cur) {
            let d = self.doc.drafts.remove(i);
            let name = d.display_title();
            if !d.is_blank() {
                self.deleted.push(d);
            }
            self.doc.current = self.doc.drafts.first().map(|d| d.id).unwrap_or(0);
            self.touch();
            self.toast = Some(format!(
                "Deleted “{name}” — Lookup → “restore deleted prompt” brings it back"
            ));
        }
    }

    pub fn restore_draft(&mut self, d: Draft) {
        let mut d = d;
        if self.doc.drafts.iter().any(|x| x.id == d.id) {
            d.id = self.doc.new_id();
        }
        self.doc.next_id = self.doc.next_id.max(d.id + 1);
        for s in &d.sections {
            self.doc.next_id = self.doc.next_id.max(s.uid + 1);
        }
        self.doc.current = d.id;
        self.doc.drafts.insert(0, d);
        self.touch();
    }

    pub fn begin_export(&mut self, default_dir: &str) {
        if self.draft().is_none() {
            self.toast = Some("Nothing to export yet — start a prompt first".into());
            return;
        }
        self.doc.view = View::Compile;
        self.exporting = true;
        self.export_focus = true;
        if self.export_path.is_empty() {
            self.export_path = self
                .doc
                .recent_dirs
                .first()
                .cloned()
                .filter(|d| !d.is_empty())
                .unwrap_or_else(|| {
                    if !default_dir.is_empty() {
                        default_dir.to_string()
                    } else {
                        crate::util::home_dir()
                            .map(|h| {
                                let sep = std::path::MAIN_SEPARATOR;
                                format!("{}{sep}Projects{sep}", h.display())
                            })
                            .unwrap_or_default()
                    }
                });
        }
    }

    /// Esc inside the prompt module: overlay, then export field. Returns true if consumed.
    pub fn escape(&mut self) -> bool {
        if self.inline_templates && self.draft().is_none() {
            return false; // the start screen isn't a layer; Esc goes back to Lookup
        }
        if self.overlay != Overlay::None {
            self.overlay = Overlay::None;
            return true;
        }
        if self.exporting {
            self.exporting = false;
            return true;
        }
        false
    }

    pub fn terms<'a>(&self, kb: &'a Kb) -> Vec<&'a Entry> {
        self.draft()
            .map(|d| {
                d.pinned
                    .iter()
                    .filter_map(|id| kb.find(id).map(|i| &kb.entries[i]))
                    .collect()
            })
            .unwrap_or_default()
    }

    fn attached<'a>(&self, board: &'a Board) -> Vec<&'a RefItem> {
        let ids = self.draft().map(|d| d.refs.clone()).unwrap_or_default();
        ids.iter()
            .filter_map(|id| board.doc.items.iter().find(|r| r.id == *id))
            .collect()
    }

    fn sketch_notes(shapes: &[Shape]) -> Vec<String> {
        shapes
            .iter()
            .filter(|s| matches!(s.kind, Kind::Note | Kind::Text) && !s.text.trim().is_empty())
            .map(|s| s.text.trim().to_string())
            .collect()
    }

    pub fn clipboard_markdown(&self, kb: &Kb, shapes: &[Shape], board: &Board) -> String {
        let Some(d) = self.draft() else {
            return String::new();
        };
        let has_sketch = d.include_sketch && !shapes.is_empty();
        prompt::compile(&CompileInput {
            draft: d,
            terms: self.terms(kb),
            refs: self
                .attached(board)
                .into_iter()
                .map(|r| (r, None))
                .collect(),
            sketch: has_sketch.then(|| {
                "A sketch belongs to this prompt; I'm pasting it separately as an image."
                    .to_string()
            }),
            sketch_notes: if has_sketch {
                Self::sketch_notes(shapes)
            } else {
                vec![]
            },
            date: util::date_string(util::now_secs()),
        })
    }

    pub fn findings(&mut self, board: &Board) -> &[Finding] {
        let key = self.rev ^ (self.doc.current << 32);
        if self.findings_rev != key {
            let refs = self.attached(board);
            let ctx = critique::Context {
                refs_attached: refs.len(),
                refs_without_notes: refs
                    .iter()
                    .filter(|r| r.borrow.trim().is_empty() && r.avoid.trim().is_empty())
                    .count(),
            };
            self.findings = self
                .draft()
                .map(|d| critique::critique(d, &ctx))
                .unwrap_or_default();
            self.findings_rev = key;
            self.crit_sel = self.crit_sel.min(self.findings.len().saturating_sub(1));
        }
        &self.findings
    }

    /// Write `<dir>/quickt-prompts/<stamp>-<slug>/{prompt.md, sketch.png, refs/*}`.
    pub fn export(
        &mut self,
        dir: &Path,
        kb: &Kb,
        shapes: &[Shape],
        board: &Board,
    ) -> Result<PathBuf, String> {
        if !dir.is_dir() {
            return Err(format!("{} is not a folder", dir.display()));
        }
        let Some(d) = self.draft().cloned() else {
            return Err("no prompt to export".into());
        };
        let now = util::now_secs();
        let out = dir.join("quickt-prompts").join(format!(
            "{}-{}",
            util::stamp_string(now),
            util::slug(&d.display_title())
        ));
        std::fs::create_dir_all(out.join("refs"))
            .map_err(|e| format!("cannot create {}: {e}", out.display()))?;
        let mut sketch_line = None;
        if d.include_sketch
            && let Some((png, w, h)) = crate::export::render_png(shapes, 2.0)
        {
            std::fs::write(out.join("sketch.png"), png).map_err(|e| e.to_string())?;
            sketch_line = Some(format!(
                "![Sketch](sketch.png)\n\n_{w}×{h} px. Shapes show rough intent, not final styling._"
            ));
        }
        let mut refs = Vec::new();
        for (i, r) in self.attached(board).into_iter().enumerate() {
            let ext = Path::new(&r.file)
                .extension()
                .map(|e| e.to_string_lossy().to_string())
                .unwrap_or_else(|| "png".into());
            let fname = format!("refs/{:02}-{}.{ext}", i + 1, util::slug(&r.title));
            let copied = std::fs::copy(board.file_path(r), out.join(&fname)).is_ok();
            refs.push((r, copied.then_some(fname)));
        }
        let has_sketch = sketch_line.is_some();
        let md = prompt::compile(&CompileInput {
            draft: &d,
            terms: self.terms(kb),
            refs,
            sketch: sketch_line,
            sketch_notes: if has_sketch {
                Self::sketch_notes(shapes)
            } else {
                vec![]
            },
            date: util::date_string(now),
        });
        std::fs::write(out.join("prompt.md"), md).map_err(|e| e.to_string())?;
        let _ = std::fs::remove_dir(out.join("refs")); // only succeeds when empty
        let dir_s = dir.to_string_lossy().to_string();
        self.doc.recent_dirs.retain(|x| *x != dir_s);
        self.doc.recent_dirs.insert(0, dir_s);
        self.doc.recent_dirs.truncate(6);
        self.dirty = true;
        Ok(out)
    }

    // ------------------------------------------------------------ keys

    /// Prompt-mode shortcuts. Consumes the events so focused text fields don't also act on them.
    pub fn handle_keys(&mut self, ctx: &egui::Context, cfg: &Config) {
        if self.overlay != Overlay::None {
            self.overlay_keys(ctx);
            return;
        }
        for (v, _, action) in VIEWS {
            if config::take(ctx, cfg, action) && self.draft().is_some() {
                self.set_view(v);
            }
        }
        if config::take(ctx, cfg, "prompt.new") {
            self.start_new();
        }
        if config::take(ctx, cfg, "prompt.drafts") {
            self.open_drafts();
        }
        if self.draft().is_none() {
            return;
        }
        if config::take(ctx, cfg, "prompt.template") {
            self.overlay = Overlay::Templates { new_draft: false };
            self.ov_sel = 0;
        }
        if config::take(ctx, cfg, "prompt.sort") {
            self.sort_freeform();
        }
        if config::take(ctx, cfg, "prompt.terms") {
            self.term_focus = true;
        }
        let view = self.doc.view;
        if view == View::Structure {
            // Longer chords first: Alt+Shift+Down must not be read as Alt+Down.
            if config::take(ctx, cfg, "prompt.move_down") {
                self.move_active(1);
            }
            if config::take(ctx, cfg, "prompt.move_up") {
                self.move_active(-1);
            }
            if config::take(ctx, cfg, "prompt.next_section") {
                self.step_section(1);
            }
            if config::take(ctx, cfg, "prompt.prev_section") {
                self.step_section(-1);
            }
            if config::take(ctx, cfg, "prompt.skip")
                && let Some(uid) = self.active
            {
                self.toggle_skip(uid);
            }
            if config::take(ctx, cfg, "prompt.hint")
                && let Some(uid) = self.active
                && !self.hints.remove(&uid)
            {
                self.hints.insert(uid);
            }
        }
        if view == View::Critique && !ctx.egui_wants_keyboard_input() {
            let n = self.findings.len();
            let (down, up, enter) = ctx.input_mut(|i| {
                (
                    i.consume_key(Modifiers::NONE, Key::ArrowDown)
                        || i.consume_key(Modifiers::NONE, Key::J),
                    i.consume_key(Modifiers::NONE, Key::ArrowUp)
                        || i.consume_key(Modifiers::NONE, Key::K),
                    i.consume_key(Modifiers::NONE, Key::Enter),
                )
            });
            if n > 0 {
                if down {
                    self.crit_sel = (self.crit_sel + 1).min(n - 1);
                }
                if up {
                    self.crit_sel = self.crit_sel.saturating_sub(1);
                }
                if enter {
                    self.jump_to_finding(self.crit_sel);
                }
            }
        }
    }

    fn overlay_keys(&mut self, ctx: &egui::Context) {
        let n = match self.overlay {
            Overlay::Templates { .. } => self.templates().len(),
            Overlay::Drafts => self.doc.drafts.len(),
            Overlay::AddSection => self.addable().len(),
            _ => 0,
        };
        let cols = if matches!(self.overlay, Overlay::Templates { .. }) {
            3
        } else {
            1
        };
        let (down, up, left, right, enter, del) = ctx.input_mut(|i| {
            (
                i.consume_key(Modifiers::NONE, Key::ArrowDown),
                i.consume_key(Modifiers::NONE, Key::ArrowUp),
                cols > 1 && i.consume_key(Modifiers::NONE, Key::ArrowLeft),
                cols > 1 && i.consume_key(Modifiers::NONE, Key::ArrowRight),
                i.consume_key(Modifiers::NONE, Key::Enter),
                self.overlay != Overlay::SaveTemplate
                    && (i.consume_key(Modifiers::NONE, Key::Delete)
                        || i.consume_key(Modifiers::CTRL, Key::Backspace)),
            )
        });
        if n > 0 {
            if down {
                self.ov_sel = (self.ov_sel + cols).min(n - 1);
            }
            if up {
                self.ov_sel = self.ov_sel.saturating_sub(cols);
            }
            if right {
                self.ov_sel = (self.ov_sel + 1).min(n - 1);
            }
            if left {
                self.ov_sel = self.ov_sel.saturating_sub(1);
            }
        }
        match self.overlay {
            Overlay::Templates { new_draft } => {
                if enter && n > 0 {
                    if new_draft {
                        self.create_from_template(self.ov_sel)
                    } else {
                        self.apply_template(self.ov_sel)
                    }
                }
                if del {
                    self.delete_custom_template(self.ov_sel);
                }
            }
            Overlay::Drafts => {
                if enter && let Some(d) = self.doc.drafts.get(self.ov_sel) {
                    self.doc.current = d.id;
                    self.overlay = Overlay::None;
                    self.active = None;
                    self.dirty = true;
                    self.rev += 1;
                }
                if del && let Some(d) = self.doc.drafts.get(self.ov_sel) {
                    self.doc.current = d.id;
                    self.delete_current();
                    self.ov_sel = self.ov_sel.min(self.doc.drafts.len().saturating_sub(1));
                    if self.doc.drafts.is_empty() {
                        self.overlay = Overlay::None;
                    }
                }
            }
            Overlay::AddSection => {
                if enter {
                    self.add_section(self.ov_sel);
                }
            }
            Overlay::SaveTemplate => {
                if enter {
                    self.save_template();
                }
            }
            Overlay::None => {}
        }
    }

    fn delete_custom_template(&mut self, idx: usize) {
        let all = self.templates();
        if let Some(t) = all.get(idx).filter(|t| t.custom) {
            let name = t.name.clone();
            self.doc.custom_templates.retain(|x| x.id != t.id);
            self.ov_sel = self.ov_sel.saturating_sub(1);
            self.dirty = true;
            self.toast = Some(format!("Deleted template “{name}”"));
        }
    }

    fn save_template(&mut self) {
        let name = self.tpl_name.trim().to_string();
        if name.is_empty() {
            return;
        }
        let Some(d) = self.draft().cloned() else {
            return;
        };
        let existing = self
            .doc
            .custom_templates
            .iter()
            .position(|t| t.name.eq_ignore_ascii_case(&name));
        let id = existing
            .map(|i| self.doc.custom_templates[i].id.clone())
            .unwrap_or_else(|| format!("custom-{}", self.doc.new_id()));
        let t = prompt::template_from_draft(&d, &name, id);
        match existing {
            Some(i) => self.doc.custom_templates[i] = t,
            None => self.doc.custom_templates.insert(0, t),
        }
        self.overlay = Overlay::None;
        self.dirty = true;
        self.toast = Some(format!(
            "Saved template “{name}” ({} sections) — find it first in Ctrl+N",
            d.sections.len()
        ));
    }

    /// Catalogue keys (framework first) not yet in the draft, then "custom".
    fn addable(&self) -> Vec<&'static str> {
        let have: Vec<String> = self
            .draft()
            .map(|d| d.sections.iter().map(|s| s.key.clone()).collect())
            .unwrap_or_default();
        let mut v: Vec<&'static str> = prompt::FRAMEWORK
            .iter()
            .copied()
            .filter(|k| !have.iter().any(|h| h == k))
            .collect();
        for k in ["observation", "intent", "change"] {
            if !have.iter().any(|h| h == k) {
                v.push(k);
            }
        }
        v.push("custom");
        v
    }

    fn add_section(&mut self, idx: usize) {
        let keys = self.addable();
        let Some(key) = keys.get(idx).copied() else {
            return;
        };
        let s = if key == "custom" {
            self.doc.section("custom", "", "")
        } else {
            self.doc.section_from_spec(key)
        };
        let uid = s.uid;
        let active = self.active;
        if let Some(d) = self.doc.current_mut() {
            let at = active
                .and_then(|a| d.sections.iter().position(|x| x.uid == a))
                .map(|i| i + 1)
                .unwrap_or(d.sections.len());
            d.sections.insert(at, s);
        }
        self.overlay = Overlay::None;
        self.doc.view = View::Structure;
        self.focus_req = Some(Target::Section(uid));
        if key == "custom" {
            self.focus_title_of = Some(uid);
        }
        self.touch();
    }

    fn move_active(&mut self, dir: i32) {
        let Some(uid) = self.active else { return };
        if let Some(d) = self.doc.current_mut()
            && let Some(i) = d.sections.iter().position(|s| s.uid == uid)
        {
            let j = i as i32 + dir;
            if j >= 0 && (j as usize) < d.sections.len() {
                d.sections.swap(i, j as usize);
                self.focus_req = Some(Target::Section(uid));
                self.touch();
            }
        }
    }

    fn step_section(&mut self, dir: i32) {
        let Some(d) = self.draft() else { return };
        let order: Vec<u64> = d
            .sections
            .iter()
            .filter(|s| !s.skipped && !s.collapsed)
            .map(|s| s.uid)
            .collect();
        if order.is_empty() {
            return;
        }
        let cur = self.active.and_then(|a| order.iter().position(|u| *u == a));
        let next = match cur {
            Some(i) => (i as i32 + dir).clamp(0, order.len() as i32 - 1) as usize,
            None => 0,
        };
        self.focus_req = Some(Target::Section(order[next]));
    }

    fn toggle_skip(&mut self, uid: u64) {
        if let Some(d) = self.doc.current_mut()
            && let Some(s) = d.section_mut(uid)
        {
            s.skipped = !s.skipped;
            let msg = if s.skipped {
                format!("Skipped “{}” — it won't be in the prompt", s.title)
            } else {
                format!("“{}” is back in the prompt", s.title)
            };
            self.toast = Some(msg);
            self.touch();
        }
    }

    fn jump_to_finding(&mut self, i: usize) {
        let Some(f) = self.findings.get(i) else {
            return;
        };
        if let Some(uid) = f.section {
            if let Some(d) = self.doc.current_mut()
                && let Some(s) = d.section_mut(uid)
            {
                s.skipped = false;
                s.collapsed = false;
            }
            self.doc.view = View::Structure;
            self.focus_req = Some(Target::Section(uid));
            self.hints.insert(uid);
        } else if f.category == "Creative direction" && f.title.contains("reference") {
            self.toast = Some(
                "Open the board (Ctrl+3), select the reference and press Enter to add notes".into(),
            );
        } else {
            let has_sections = self.draft().is_some_and(|d| !d.sections.is_empty());
            self.set_view(if has_sections {
                View::Structure
            } else {
                View::Write
            });
        }
    }

    // ------------------------------------------------------------ term insertion

    fn editor_target(&self) -> Option<Target> {
        let d = self.draft()?;
        match self.last_editor {
            Some(Target::Section(u)) if d.sections.iter().any(|s| s.uid == u && !s.skipped) => {
                Some(Target::Section(u))
            }
            Some(Target::Free) => Some(Target::Free),
            _ if self.doc.view == View::Write || d.sections.is_empty() => Some(Target::Free),
            _ => d
                .sections
                .iter()
                .find(|s| !s.skipped)
                .map(|s| Target::Section(s.uid)),
        }
    }

    /// Inserts the term's name where the user was typing and pins it so its definition travels too.
    pub fn insert_term(&mut self, ctx: &egui::Context, kb: &Kb, idx: usize) {
        let Some(e) = kb.entries.get(idx) else { return };
        let (name, id) = (e.name.clone(), e.id.clone());
        self.ensure_draft();
        let target = self.editor_target();
        let draft_id = self.doc.current;
        if let Some(d) = self.doc.current_mut() {
            match target {
                Some(Target::Free) => {
                    insert_at_cursor(ctx, free_id(draft_id), &mut d.freeform, &name)
                }
                Some(Target::Section(uid)) => {
                    if let Some(s) = d.section_mut(uid) {
                        s.skipped = false;
                        s.collapsed = false;
                        insert_at_cursor(ctx, sec_id(uid), &mut s.body, &name);
                    }
                }
                None => {}
            }
            if !d.pinned.contains(&id) {
                d.pinned.push(id);
            }
        }
        self.focus_req = target;
        self.touch();
        self.toast = Some(format!(
            "Inserted “{name}” — its definition goes into the Vocabulary"
        ));
    }

    // ------------------------------------------------------------ UI

    #[allow(clippy::too_many_arguments)]
    pub fn ui(
        &mut self,
        ui: &mut egui::Ui,
        rect: Rect,
        kb: &Kb,
        sk: &sketch::Sketch,
        board: &mut Board,
        cfg: &Config,
        search: &dyn Fn(&str, usize) -> Vec<usize>,
    ) -> PromptAction {
        let mut action = PromptAction::None;
        ui.painter().rect_filled(rect, 0, theme::BG);
        if self.doc.current().is_none()
            && let Some(first) = self.doc.drafts.first().map(|d| d.id)
        {
            self.doc.current = first;
        }
        if self.draft().is_none() {
            self.start_screen(ui, rect);
            self.overlays(ui, rect, cfg);
            return action;
        }
        let header = Rect::from_min_size(rect.min, vec2(rect.width(), HEADER_H));
        self.header(ui, header, cfg, board);
        let body = Rect::from_min_max(pos2(rect.min.x, header.max.y), rect.max);
        match self.doc.view {
            View::Compile => {
                action = self.compile_view(ui, body, kb, sk, board, cfg);
            }
            view => {
                let rail = Rect::from_min_max(pos2(body.max.x - RAIL_W, body.min.y), body.max);
                let main = Rect::from_min_max(body.min, pos2(rail.min.x, body.max.y));
                match view {
                    View::Write => self.write_view(ui, main, cfg),
                    View::Structure => self.structure_view(ui, main, cfg),
                    _ => {
                        if let Some(a) = self.critique_view(ui, main, kb, board, cfg, search) {
                            action = a;
                        }
                    }
                }
                self.rail(ui, rail, kb, sk, board, cfg, search);
            }
        }
        self.overlays(ui, rect, cfg);
        action
    }

    fn header(&mut self, ui: &mut egui::Ui, r: Rect, cfg: &Config, board: &Board) {
        let p = ui.painter_at(r);
        p.hline(r.x_range(), r.max.y - 0.5, Stroke::new(1.0, theme::LINE));
        let important = {
            let key = self.rev ^ (self.doc.current << 32);
            if self.findings_rev != key {
                let _ = self.findings(board);
            }
            self.findings
                .iter()
                .filter(|f| f.severity == Severity::Important)
                .count()
        };
        // View switcher (right).
        let pill_w = 104.0;
        let total = pill_w * 4.0 + 6.0;
        let seg = Rect::from_min_size(
            pos2(r.max.x - 24.0 - total, r.min.y + 16.0),
            vec2(total, 32.0),
        );
        p.rect_filled(seg, 9, theme::SURFACE);

        for (i, (v, label, action)) in VIEWS.iter().enumerate() {
            let pr = Rect::from_min_size(
                pos2(seg.min.x + 3.0 + i as f32 * pill_w, seg.min.y + 3.0),
                vec2(pill_w, 26.0),
            );
            let resp = ui.interact(pr, pid(("pa-view", i)), Sense::click());
            let on = self.doc.view == *v;
            if on {
                p.rect_filled(pr, 7, theme::RAISED);
            } else if resp.hovered() {
                p.rect_filled(pr, 7, theme::SURFACE2);
            }
            let g = p.layout_no_wrap(
                label.to_string(),
                theme::display(13.0),
                if on { theme::TEXT } else { theme::MUTED },
            );
            let num = format!("{}", i + 1);
            let badge = if *v == View::Critique && important > 0 {
                16.0
            } else {
                0.0
            };
            let x0 = pr.center().x - (g.size().x + 12.0 + badge) / 2.0;
            p.galley(
                pos2(x0, pr.center().y - g.size().y / 2.0),
                g.clone(),
                theme::TEXT,
            );
            p.text(
                pos2(x0 + g.size().x + 4.0, pr.center().y - 3.0),
                Align2::LEFT_CENTER,
                num,
                theme::mono(9.5),
                theme::FAINT,
            );
            if *v == View::Critique && important > 0 {
                let c = pos2(x0 + g.size().x + 22.0, pr.center().y);
                p.circle_filled(c, 7.0, theme::ACCENT);
                p.text(
                    c,
                    Align2::CENTER_CENTER,
                    important.min(9).to_string(),
                    theme::mono(9.5),
                    theme::BG,
                );
            }
            if resp.clicked() {
                self.set_view(*v);
            }
            resp.on_hover_text(format!("{label} · {}", cfg.label(action)));
        }
        // Title + meta (left).
        let draft_id = self.doc.current;
        let title_w = (seg.min.x - r.min.x - 60.0).max(160.0);
        let tr = Rect::from_min_size(pos2(r.min.x + 28.0, r.min.y + 9.0), vec2(title_w, 30.0));
        let mut tui = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(tr)
                .layout(egui::Layout::left_to_right(egui::Align::Center)),
        );
        let mut changed = false;
        if let Some(d) = self.doc.current_mut() {
            let resp = tui.add(
                egui::TextEdit::singleline(&mut d.title)
                    .id(title_id(draft_id))
                    .hint_text(egui::RichText::new("Untitled prompt").color(theme::FAINT))
                    .font(theme::display(22.0))
                    .frame(egui::Frame::NONE)
                    .desired_width(title_w),
            );
            changed = resp.changed();
        }
        if changed {
            self.touch();
        }
        let Some(d) = self.draft() else { return };
        let filled = d.sections.iter().filter(|s| s.used()).count();
        let meta = format!(
            "{}{} words{} · {} · {}",
            if d.template.is_empty() {
                String::new()
            } else {
                format!("{} · ", d.template)
            },
            d.words(),
            if d.sections.is_empty() {
                String::new()
            } else {
                format!(" · {filled}/{} sections", d.sections.len())
            },
            match self.doc.drafts.len() {
                1 => "1 draft".to_string(),
                n => format!("{n} drafts"),
            },
            cfg.label("prompt.drafts"),
        );
        p.text(
            pos2(r.min.x + 28.0, r.min.y + 49.0),
            Align2::LEFT_CENTER,
            meta,
            theme::mono(10.5),
            theme::FAINT,
        );
    }

    fn write_view(&mut self, ui: &mut egui::Ui, main: Rect, cfg: &Config) {
        let draft_id = self.doc.current;
        let col_w = (main.width() - 96.0).min(720.0);
        let col = Rect::from_min_max(
            pos2(main.center().x - col_w / 2.0, main.min.y + 22.0),
            pos2(main.center().x + col_w / 2.0, main.max.y - 56.0),
        );
        let (structured, has_sections) = self
            .draft()
            .map(|d| {
                (
                    !d.include_freeform && !d.freeform.trim().is_empty(),
                    !d.sections.is_empty(),
                )
            })
            .unwrap_or((false, false));
        let mut c = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(col)
                .layout(egui::Layout::top_down(egui::Align::Min)),
        );
        if structured {
            c.horizontal(|ui| {
                ui.label(egui::RichText::new("Already sorted into sections — this text is kept as a scratchpad, not in the prompt.").font(theme::body(12.5)).color(theme::MUTED));
            });
            c.add_space(6.0);
        } else {
            section_label(
                &mut c,
                "Write freely. QuickT saves your draft locally.",
                theme::FAINT,
            );
            c.add_space(8.0);
        }
        let focus = self.focus_req == Some(Target::Free);
        if focus {
            c.memory_mut(|m| m.request_focus(free_id(draft_id)));
            self.focus_req = None;
        }
        let rows = ((col.height() - 40.0) / 24.0).max(4.0) as usize;
        let mut changed = false;
        let mut focused = false;
        if let Some(d) = self.doc.current_mut() {
            egui::ScrollArea::vertical().id_salt(("pa-write", draft_id)).auto_shrink([false, false]).show(&mut c, |ui| {
                let resp = ui.add(
                    egui::TextEdit::multiline(&mut d.freeform)
                        .id(free_id(draft_id))
                        .hint_text(egui::RichText::new(
                            "Say it the way you'd explain it to a friend.\n\nWhat are you making? What bugs you about it now? How should it feel? What must it never do?\n\nWhen it's out of your head, sort it into sections and refine.",
                        ).color(theme::FAINT))
                        .font(theme::body(16.5))
                        .frame(egui::Frame::NONE)
                        .desired_rows(rows)
                        .desired_width(f32::INFINITY),
                );
                changed = resp.changed();
                focused = resp.has_focus();
            });
        }
        if focused {
            self.last_editor = Some(Target::Free);
        }
        if changed {
            self.touch();
        }
        // Bottom bar.
        let bar = Rect::from_min_max(
            pos2(col.min.x, main.max.y - 50.0),
            pos2(col.max.x, main.max.y - 12.0),
        );
        let p = ui.painter_at(main);
        let words = self
            .draft()
            .map(|d| d.freeform.split_whitespace().count())
            .unwrap_or(0);
        p.text(
            bar.left_center(),
            Align2::LEFT_CENTER,
            format!("{words} words"),
            theme::mono(11.0),
            theme::FAINT,
        );
        let label = if has_sections {
            "Sort into sections"
        } else {
            "Structure it"
        };
        let key = cfg.label("prompt.sort");
        let g = p.layout_no_wrap(label.to_string(), theme::display(13.5), theme::TEXT);
        let kw = p
            .layout_no_wrap(key.clone(), theme::mono(11.0), theme::FAINT)
            .size()
            .x;
        let br = Rect::from_min_size(
            pos2(bar.max.x - g.size().x - kw - 46.0, bar.center().y - 15.0),
            vec2(g.size().x + kw + 46.0, 30.0),
        );
        let resp = ui.interact(br, pid("pa-sort"), Sense::click());
        let ready = words > 0;
        p.rect_filled(
            br,
            8,
            if ready {
                theme::ACCENT
            } else if resp.hovered() {
                theme::RAISED
            } else {
                theme::SURFACE2
            },
        );
        p.galley(
            pos2(br.min.x + 12.0, br.center().y - g.size().y / 2.0),
            g,
            if ready { theme::BG } else { theme::MUTED },
        );
        p.text(
            br.right_center() - vec2(12.0, 0.0),
            Align2::RIGHT_CENTER,
            key,
            theme::mono(11.0),
            if ready {
                Color32::from_black_alpha(170)
            } else {
                theme::FAINT
            },
        );
        if resp.clicked() {
            self.sort_freeform();
        }
    }

    fn structure_view(&mut self, ui: &mut egui::Ui, main: Rect, cfg: &Config) {
        let area = main.shrink2(vec2(28.0, 0.0));
        let mut c = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(area)
                .layout(egui::Layout::top_down(egui::Align::Min)),
        );
        let mut ops: Vec<(usize, &'static str)> = Vec::new();
        let mut changed = false;
        let mut open_add = false;
        let mut open_tpl = false;
        let focus_req = self.focus_req;
        let mut focus_done = false;
        let mut new_active = None;
        let hints = self.hints.clone();
        let active = self.active;
        let focus_title_of = self.focus_title_of.take();
        let Some(d) = self.doc.current_mut() else {
            return;
        };
        let total = d.sections.len();
        let filled = d.sections.iter().filter(|s| s.used()).count();
        let skipped = d.sections.iter().filter(|s| s.skipped).count();
        egui::ScrollArea::vertical().id_salt(("pa-structure", d.id)).auto_shrink([false, false]).show(&mut c, |ui| {
            ui.add_space(16.0);
            ui.horizontal(|ui| {
                let msg = if total == 0 {
                    "No sections yet.".to_string()
                } else {
                    format!("{filled} of {total} sections written{}", if skipped > 0 { format!(" · {skipped} skipped") } else { String::new() })
                };
                ui.label(egui::RichText::new(msg).font(theme::mono(11.0)).color(theme::FAINT));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if small_button(ui, &format!("+ template sections  {}", cfg.label("prompt.template")), "Add the sections of another template; your text stays") {
                        open_tpl = true;
                    }
                });
            });
            ui.add_space(10.0);
            for (i, s) in d.sections.iter_mut().enumerate() {
                let uid = s.uid;
                let is_active = active == Some(uid);
                let spec = s.spec();
                let top = ui.cursor().min.y;
                ui.horizontal(|ui| {
                    let (dot, _) = ui.allocate_exact_size(vec2(12.0, 22.0), Sense::hover());
                    let c = dot.center();
                    if s.skipped {
                        ui.painter().hline(c.x - 4.0..=c.x + 4.0, c.y, Stroke::new(1.5, theme::FAINT));
                    } else if s.filled() {
                        ui.painter().circle_filled(c, 4.0, theme::ACCENT);
                    } else {
                        ui.painter().circle_stroke(c, 4.0, Stroke::new(1.2, theme::LINE_STRONG));
                    }
                    let tcol = if s.skipped { theme::FAINT } else { theme::TEXT };
                    let title_resp = ui.add(
                        egui::TextEdit::singleline(&mut s.title)
                            .id(pid(("pa-sec-title", uid)))
                            .font(theme::display(16.0))
                            .text_color(tcol)
                            .hint_text(egui::RichText::new("Name this section").color(theme::FAINT))
                            .frame(egui::Frame::NONE)
                            .desired_width(260.0),
                    );
                    if focus_title_of == Some(uid) {
                        title_resp.request_focus();
                    }
                    changed |= title_resp.changed();
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if s.body.trim().is_empty() && small_button(ui, "×", "Remove this empty section") {
                            ops.push((i, "remove"));
                        }
                        if small_button(ui, if s.collapsed { "+" } else { "–" }, if s.collapsed { "Expand" } else { "Collapse" }) {
                            ops.push((i, "collapse"));
                        }
                        if small_button(ui, if s.skipped { "use" } else { "skip" }, &format!("Skip: leave it out of the prompt · {}", cfg.label("prompt.skip"))) {
                            ops.push((i, "skip"));
                        }
                        if small_button(ui, "↓", &format!("Move down · {}", cfg.label("prompt.move_down"))) {
                            ops.push((i, "down"));
                        }
                        if small_button(ui, "↑", &format!("Move up · {}", cfg.label("prompt.move_up"))) {
                            ops.push((i, "up"));
                        }
                        if small_button(ui, "?", &format!("Explain and show an example · {}", cfg.label("prompt.hint"))) {
                            ops.push((i, "hint"));
                        }
                    });
                });
                let question = if !s.question.is_empty() { s.question.clone() } else { spec.map(|x| x.question.to_string()).unwrap_or_default() };
                if !question.is_empty() {
                    ui.horizontal(|ui| {
                        ui.add_space(20.0);
                        ui.label(egui::RichText::new(question).font(theme::body(13.0)).color(if s.skipped { theme::FAINT } else { theme::MUTED }));
                    });
                }
                if hints.contains(&uid) && !s.skipped {
                    ui.add_space(4.0);
                    egui::Frame::new().fill(theme::SURFACE).stroke(Stroke::new(1.0, theme::LINE)).corner_radius(8).inner_margin(egui::Margin::symmetric(12, 10)).outer_margin(egui::Margin { left: 20, ..Default::default() }).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        match spec {
                            Some(sp) => {
                                ui.label(egui::RichText::new(sp.explain).font(theme::body(13.0)).color(theme::MUTED));
                                ui.add_space(6.0);
                                section_label(ui, "EXAMPLE", theme::FAINT);
                                ui.label(egui::RichText::new(sp.example).font(theme::body(13.0)).color(theme::FAINT).italics());
                                if s.body.trim().is_empty() && ui.add(egui::Button::new(egui::RichText::new("Start from this example").font(theme::body(12.0))).corner_radius(6)).clicked() {
                                    s.body = sp.example.to_string();
                                    changed = true;
                                }
                            }
                            None => {
                                ui.label(egui::RichText::new("Your own section. Give it a name, ask yourself one question, answer it here.").font(theme::body(13.0)).color(theme::MUTED));
                            }
                        }
                    });
                }
                if s.collapsed || s.skipped {
                    let preview: String = s.body.trim().lines().next().unwrap_or("").chars().take(90).collect();
                    if !preview.is_empty() {
                        ui.horizontal(|ui| {
                            ui.add_space(20.0);
                            ui.add(egui::Label::new(egui::RichText::new(preview).font(theme::body(12.5)).color(theme::FAINT)).truncate());
                        });
                    }
                } else {
                    let id = sec_id(uid);
                    let wants_focus = focus_req == Some(Target::Section(uid));
                    if wants_focus {
                        ui.memory_mut(|m| m.request_focus(id));
                    }
                    let placeholder = spec.map(|x| x.placeholder).unwrap_or("Write…");
                    let resp = ui
                        .horizontal(|ui| {
                            ui.add_space(20.0);
                            ui.add(
                                egui::TextEdit::multiline(&mut s.body)
                                    .id(id)
                                    .hint_text(egui::RichText::new(placeholder).color(theme::FAINT))
                                    .font(theme::body(14.5))
                                    .desired_rows(2)
                                    .desired_width(f32::INFINITY)
                                    .margin(vec2(10.0, 8.0)),
                            )
                        })
                        .inner;
                    if wants_focus {
                        resp.scroll_to_me(Some(egui::Align::Center));
                        focus_done = true;
                    }
                    changed |= resp.changed();
                    if resp.has_focus() {
                        new_active = Some(uid);
                    }
                }
                let bottom = ui.cursor().min.y;
                if is_active {
                    let x = area.min.x - 14.0;
                    ui.painter().vline(x, top + 2.0..=bottom - 4.0, Stroke::new(2.0, theme::ACCENT));
                }
                ui.add_space(16.0);
            }
            ui.horizontal(|ui| {
                ui.add_space(20.0);
                if ui.add(egui::Button::new(egui::RichText::new("+ Add section").font(theme::display(13.0)).color(theme::MUTED)).corner_radius(8).min_size(vec2(130.0, 30.0))).clicked() {
                    open_add = true;
                }
            });
            ui.add_space(40.0);
        });
        let draft_sections: Vec<u64> = d.sections.iter().map(|s| s.uid).collect();
        // Apply deferred section operations.
        let mut structural = false;
        for (i, op) in ops {
            match op {
                "up" if i > 0 => {
                    d.sections.swap(i, i - 1);
                    structural = true;
                }
                "down" if i + 1 < d.sections.len() => {
                    d.sections.swap(i, i + 1);
                    structural = true;
                }
                "skip" => {
                    d.sections[i].skipped = !d.sections[i].skipped;
                    structural = true;
                }
                "collapse" => {
                    d.sections[i].collapsed = !d.sections[i].collapsed;
                    structural = true;
                }
                "remove" if d.sections[i].body.trim().is_empty() => {
                    d.sections.remove(i);
                    structural = true;
                }
                "hint" => {
                    let uid = d.sections[i].uid;
                    if !self.hints.remove(&uid) {
                        self.hints.insert(uid);
                    }
                }
                _ => {}
            }
        }
        if focus_done
            || focus_req
                .is_some_and(|t| matches!(t, Target::Section(u) if !draft_sections.contains(&u)))
        {
            self.focus_req = None;
        }
        if let Some(a) = new_active {
            self.active = Some(a);
            self.last_editor = Some(Target::Section(a));
        }
        if changed || structural {
            self.touch();
        }
        if open_add {
            self.overlay = Overlay::AddSection;
            self.ov_sel = 0;
        }
        if open_tpl {
            self.overlay = Overlay::Templates { new_draft: false };
            self.ov_sel = 0;
        }
    }

    fn critique_view(
        &mut self,
        ui: &mut egui::Ui,
        main: Rect,
        kb: &Kb,
        board: &Board,
        cfg: &Config,
        search: &dyn Fn(&str, usize) -> Vec<usize>,
    ) -> Option<PromptAction> {
        let t = std::time::Instant::now();
        let findings = self.findings(board).to_vec();
        let took = t.elapsed().as_secs_f64() * 1000.0;
        let important = findings
            .iter()
            .filter(|f| f.severity == Severity::Important)
            .count();
        let suggestions = findings.len() - important;
        let area = main.shrink2(vec2(28.0, 0.0));
        let foot_h = 86.0;
        let list = Rect::from_min_max(area.min, pos2(area.max.x, area.max.y - foot_h));
        let mut c = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(list)
                .layout(egui::Layout::top_down(egui::Align::Min)),
        );
        let mut jump = None;
        let mut pin = None;
        let sel = self.crit_sel;
        let section_title = |uid: Option<u64>| -> Option<String> {
            uid.and_then(|u| {
                self.draft()?.sections.iter().find(|s| s.uid == u).map(|s| {
                    if s.title.is_empty() {
                        "untitled section".into()
                    } else {
                        s.title.clone()
                    }
                })
            })
        };
        let titles: Vec<Option<String>> =
            findings.iter().map(|f| section_title(f.section)).collect();
        let pinned: Vec<String> = self.draft().map(|d| d.pinned.clone()).unwrap_or_default();
        egui::ScrollArea::vertical().id_salt("pa-critique").auto_shrink([false, false]).show(&mut c, |ui| {
            ui.add_space(16.0);
            section_label(ui, format!("LOCAL CHECKS · rule-based, offline, {took:.1} ms · they check structure and wording, not whether the idea is right"), theme::FAINT);
            ui.add_space(6.0);
            let headline = if findings.is_empty() {
                "Nothing flagged — this reads clearly.".to_string()
            } else {
                format!("{important} important · {suggestions} suggestion{}", if suggestions == 1 { "" } else { "s" })
            };
            ui.label(egui::RichText::new(headline).font(theme::display(19.0)).color(if important > 0 { theme::TEXT } else { theme::GOOD }));
            ui.add_space(10.0);
            for (i, f) in findings.iter().enumerate() {
                let selected = i == sel;
                let frame = egui::Frame::new()
                    .fill(if selected { theme::SURFACE2 } else { theme::SURFACE })

                    .corner_radius(10)
                    .inner_margin(egui::Margin::symmetric(16, 12));
                let resp = frame
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            let (tag, col) = match f.severity {
                                Severity::Important => ("Important", theme::ACCENT),
                                Severity::Suggestion => ("Suggestion", theme::MUTED),
                            };
                            ui.label(egui::RichText::new(tag).font(theme::mono(10.5)).color(col));
                            ui.label(egui::RichText::new(format!("· {}", f.category.to_uppercase())).font(theme::mono(10.5)).color(theme::FAINT));
                            if let Some(t) = &titles[i] {
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    ui.label(egui::RichText::new(format!("in {t}")).font(theme::mono(10.5)).color(theme::FAINT));
                                });
                            }
                        });
                        ui.label(egui::RichText::new(&f.title).font(theme::display(15.0)).color(theme::TEXT));
                        if !f.excerpt.is_empty() {
                            ui.add(egui::Label::new(egui::RichText::new(f.excerpt.clone()).font(theme::mono(11.5)).color(theme::FAINT)).wrap());
                        }
                        ui.add_space(4.0);
                        ui.add(egui::Label::new(egui::RichText::new(format!("Why it matters — {}", f.why)).font(theme::body(13.0)).color(theme::MUTED)).wrap());
                        ui.add(egui::Label::new(egui::RichText::new(format!("Try — {}", f.how)).font(theme::body(13.0)).color(theme::TEXT)).wrap());
                        if let Some(q) = &f.terms {
                            let hits = search(q, 3);
                            if !hits.is_empty() {
                                ui.horizontal_wrapped(|ui| {
                                    ui.label(egui::RichText::new("Precise words:").font(theme::body(12.5)).color(theme::FAINT));
                                    for h in hits {
                                        let e = &kb.entries[h];
                                        let on = pinned.contains(&e.id);
                                        let b = ui.add(egui::Button::new(egui::RichText::new(if on { format!("{} ✓", e.name) } else { e.name.clone() }).font(theme::body(12.5))).corner_radius(12));
                                        if b.clicked() {
                                            pin = Some(e.id.clone());
                                        }
                                        b.on_hover_text(format!("{}\nClick to pin: the definition goes into the prompt's Vocabulary.", e.def));
                                    }
                                });
                            }
                        }
                        if selected && f.section.is_some() {
                            ui.label(egui::RichText::new("Enter — go to the section").font(theme::mono(10.5)).color(theme::FAINT));
                        }
                    })
                    .response;
                let resp = ui.interact(resp.rect, pid(("pa-finding", i)), Sense::click());
                if resp.clicked() {
                    jump = Some(i);
                }
                if selected {
                    ui.painter().vline(resp.rect.min.x + 1.0, resp.rect.y_range().shrink(10.0), Stroke::new(2.0, theme::ACCENT));
                }
                ui.add_space(8.0);
            }
            ui.add_space(20.0);
        });
        if let Some(id) = pin {
            let on = self.pin(&id);
            let name = kb
                .find(&id)
                .map(|i| kb.entries[i].name.clone())
                .unwrap_or_default();
            self.toast = Some(if on {
                format!("Pinned “{name}” — its definition goes into the Vocabulary")
            } else {
                format!("Unpinned “{name}”")
            });
        }
        if let Some(i) = jump {
            self.crit_sel = i;
            self.jump_to_finding(i);
        }
        // Optional deeper review via the user's own agent.
        let foot = Rect::from_min_max(
            pos2(area.min.x, area.max.y - foot_h + 8.0),
            pos2(area.max.x, area.max.y - 12.0),
        );
        let p = ui.painter_at(main);
        p.rect_filled(foot, 10, theme::SURFACE);

        p.text(
            foot.min + vec2(16.0, 18.0),
            Align2::LEFT_CENTER,
            "DEEPER REVIEW · OPTIONAL · USES YOUR OWN AGENT",
            theme::mono(10.5),
            theme::FAINT,
        );
        p.text(
            foot.min + vec2(16.0, 42.0),
            Align2::LEFT_CENTER,
            "Copies a coaching request + your prompt. QuickT never calls an AI itself.",
            theme::body(12.5),
            theme::MUTED,
        );
        let label = "Copy review request";
        let key = cfg.label("prompt.review");
        let br = Rect::from_min_size(
            pos2(foot.max.x - 280.0, foot.center().y - 15.0),
            vec2(264.0, 30.0),
        );
        let resp = ui.interact(br, pid("pa-review"), Sense::click());
        p.rect_filled(
            br,
            8,
            if resp.hovered() {
                theme::RAISED
            } else {
                theme::SURFACE2
            },
        );
        p.text(
            br.left_center() + vec2(12.0, 0.0),
            Align2::LEFT_CENTER,
            label,
            theme::display(13.0),
            theme::TEXT,
        );
        p.text(
            br.right_center() - vec2(12.0, 0.0),
            Align2::RIGHT_CENTER,
            key,
            theme::mono(11.0),
            theme::FAINT,
        );
        resp.clicked().then_some(PromptAction::CopyReview)
    }

    #[allow(clippy::too_many_arguments)]
    fn rail(
        &mut self,
        ui: &mut egui::Ui,
        rail: Rect,
        kb: &Kb,
        sk: &sketch::Sketch,
        board: &mut Board,
        cfg: &Config,
        search: &dyn Fn(&str, usize) -> Vec<usize>,
    ) {
        let p = ui.painter_at(rail);
        p.rect_filled(rail, 0, theme::SURFACE);
        p.vline(
            rail.min.x + 0.5,
            rail.y_range(),
            Stroke::new(1.0, theme::LINE),
        );
        let inner = rail.shrink2(vec2(16.0, 14.0));
        let mut c = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(inner)
                .layout(egui::Layout::top_down(egui::Align::Min)),
        );
        // Term search keys (before the TextEdit sees them).
        let term_focused = c.memory(|m| m.has_focus(term_id()));
        let n_hits = if self.term_query.trim().is_empty() {
            self.suggestions.len()
        } else {
            self.term_hits.len()
        };
        let mut insert = None;
        let mut pin_only = None;
        if term_focused {
            let (down, up, enter, ctrl_enter) = c.input_mut(|i| {
                (
                    i.consume_key(Modifiers::NONE, Key::ArrowDown),
                    i.consume_key(Modifiers::NONE, Key::ArrowUp),
                    i.consume_key(Modifiers::NONE, Key::Enter),
                    i.consume_key(Modifiers::CTRL, Key::Enter),
                )
            });
            if n_hits > 0 {
                if down {
                    self.term_sel = (self.term_sel + 1).min(n_hits - 1);
                }
                if up {
                    self.term_sel = self.term_sel.saturating_sub(1);
                }
                let list = if self.term_query.trim().is_empty() {
                    &self.suggestions
                } else {
                    &self.term_hits
                };
                if enter {
                    insert = list.get(self.term_sel).copied();
                }
                if ctrl_enter {
                    pin_only = list.get(self.term_sel).copied();
                }
            }
        }
        c.horizontal(|ui| {
            section_label(ui, "Terms", theme::ACCENT);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(
                    egui::RichText::new(format!("{} · Enter inserts", cfg.label("prompt.terms")))
                        .font(theme::mono(10.0))
                        .color(theme::FAINT),
                );
            });
        });
        c.add_space(4.0);
        let resp = c.add(
            egui::TextEdit::singleline(&mut self.term_query)
                .id(term_id())
                .hint_text(egui::RichText::new("Describe it: “feels cramped”").color(theme::FAINT))
                .font(theme::body(13.5))
                .desired_width(f32::INFINITY)
                .margin(vec2(8.0, 6.0)),
        );
        if std::mem::take(&mut self.term_focus) {
            resp.request_focus();
        }
        if self.term_query != self.term_hits_for {
            self.term_hits = if self.term_query.trim().is_empty() {
                vec![]
            } else {
                search(&self.term_query, 6)
            };
            self.term_hits_for = self.term_query.clone();
            self.term_sel = 0;
        }
        // Suggestions follow the text you are writing.
        let source = match self.editor_target() {
            Some(Target::Free) => self.draft().map(|d| d.freeform.clone()),
            Some(Target::Section(u)) => self.draft().and_then(|d| {
                d.sections
                    .iter()
                    .find(|s| s.uid == u)
                    .map(|s| s.body.clone())
            }),
            None => None,
        }
        .unwrap_or_default();
        let tail: String = {
            let chars: Vec<char> = source.chars().collect();
            chars[chars.len().saturating_sub(320)..].iter().collect()
        };
        if tail != self.suggest_for && !c.input(|i| i.pointer.any_down()) {
            self.suggestions = if tail.split_whitespace().count() >= 3 {
                search(&tail, 5)
            } else {
                vec![]
            };
            self.suggest_for = tail.clone();
        }
        c.add_space(6.0);
        let showing_suggestions = self.term_query.trim().is_empty();
        let list: Vec<usize> = if showing_suggestions {
            self.suggestions.clone()
        } else {
            self.term_hits.clone()
        };
        let pinned: Vec<String> = self.draft().map(|d| d.pinned.clone()).unwrap_or_default();
        if showing_suggestions {
            if list.is_empty() {
                c.label(egui::RichText::new("Suggestions appear as you write. Or describe a fuzzy idea above to find its precise term.").font(theme::body(12.5)).color(theme::FAINT));
            } else {
                section_label(&mut c, "SUGGESTED FOR WHAT YOU'RE WRITING", theme::FAINT);
            }
        } else if list.is_empty() {
            c.label(
                egui::RichText::new("No match. Try plainer words, or add it in Lookup.")
                    .font(theme::body(12.5))
                    .color(theme::FAINT),
            );
        }
        for (i, idx) in list.iter().enumerate() {
            let e = &kb.entries[*idx];
            let (r, resp) = c.allocate_exact_size(vec2(c.available_width(), 42.0), Sense::click());
            let sel = term_focused && i == self.term_sel;
            if sel {
                c.painter().rect_filled(r, 7, theme::RAISED);
            } else if resp.hovered() {
                c.painter().rect_filled(r, 7, theme::SURFACE2);
            }
            let on = pinned.contains(&e.id);
            c.painter().text(
                r.min + vec2(8.0, 12.0),
                Align2::LEFT_CENTER,
                &e.name,
                theme::display(13.5),
                theme::TEXT,
            );
            if on {
                c.painter()
                    .circle_filled(pos2(r.max.x - 12.0, r.min.y + 12.0), 3.0, theme::ACCENT);
            }
            let mut job = egui::text::LayoutJob::simple_singleline(
                e.def.clone(),
                theme::body(12.0),
                theme::MUTED,
            );
            job.wrap = egui::text::TextWrapping {
                max_width: r.width() - 16.0,
                max_rows: 1,
                break_anywhere: true,
                overflow_character: Some('…'),
            };
            let g = c.painter().layout_job(job);
            c.painter().galley(
                pos2(r.min.x + 8.0, r.min.y + 29.0 - g.size().y / 2.0),
                g,
                theme::MUTED,
            );
            if resp.clicked() {
                insert = Some(*idx);
            }
            resp.on_hover_text(format!("{}\n\nClick or Enter: insert where you were typing (and pin). Ctrl+Enter: pin only.", e.def));
        }
        c.add_space(10.0);
        // Pinned vocabulary.
        let terms: Vec<(String, String)> = self
            .terms(kb)
            .iter()
            .map(|e| (e.id.clone(), e.name.clone()))
            .collect();
        section_label(
            &mut c,
            format!("In this prompt · {}", terms.len()),
            theme::ACCENT,
        );
        c.add_space(2.0);
        if terms.is_empty() {
            c.label(
                egui::RichText::new("Inserted or pinned terms travel with their definitions.")
                    .font(theme::body(12.0))
                    .color(theme::FAINT),
            );
        } else {
            let mut unpin = None;
            c.horizontal_wrapped(|ui| {
                for (id, name) in &terms {
                    let b = ui.add(
                        egui::Button::new(
                            egui::RichText::new(format!("{name}  ×")).font(theme::body(12.0)),
                        )
                        .corner_radius(12),
                    );
                    if b.clicked() {
                        unpin = Some(id.clone());
                    }
                    b.on_hover_text("Remove from this prompt's vocabulary");
                }
            });
            if let Some(id) = unpin {
                self.pin(&id);
            }
        }
        c.add_space(12.0);
        self.attachments(&mut c, sk, board, cfg, 268.0);
        if let Some(i) = insert {
            let ctx = ui.ctx().clone();
            self.insert_term(&ctx, kb, i);
            self.term_query.clear();
        }
        if let Some(i) = pin_only
            && let Some(e) = kb.entries.get(i)
        {
            let id = e.id.clone();
            let name = e.name.clone();
            let on = self.pin(&id);
            self.toast = Some(if on {
                format!("Pinned “{name}”")
            } else {
                format!("Unpinned “{name}”")
            });
        }
    }

    /// Sketch + reference pickers (rail and compile view).
    fn attachments(
        &mut self,
        c: &mut egui::Ui,
        sk: &sketch::Sketch,
        board: &mut Board,
        cfg: &Config,
        width: f32,
    ) {
        let include_sketch = self.draft().is_some_and(|d| d.include_sketch);
        let has_sketch = !sk.doc.shapes.is_empty();
        c.horizontal(|ui| {
            section_label(
                ui,
                if has_sketch && include_sketch {
                    "Sketch · Attached"
                } else {
                    "Sketch"
                },
                theme::ACCENT,
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(
                    egui::RichText::new(format!("edit {}", cfg.label("mode.sketch")))
                        .font(theme::mono(10.0))
                        .color(theme::FAINT),
                );
            });
        });
        c.add_space(2.0);
        if has_sketch {
            let (r, resp) =
                c.allocate_exact_size(vec2(width.min(c.available_width()), 104.0), Sense::click());
            sketch_thumbnail(c.painter(), r, &sk.doc.shapes, include_sketch);
            if resp.clicked() {
                if let Some(d) = self.doc.current_mut() {
                    d.include_sketch = !d.include_sketch;
                }
                self.touch();
            }
            resp.on_hover_text(if include_sketch {
                "Attached — click to leave it out"
            } else {
                "Click to attach"
            });
        } else {
            c.label(
                egui::RichText::new("Empty — sketch the idea, it attaches automatically.")
                    .font(theme::body(12.0))
                    .color(theme::FAINT),
            );
        }
        c.add_space(12.0);
        let attached: Vec<u64> = self.draft().map(|d| d.refs.clone()).unwrap_or_default();
        c.horizontal(|ui| {
            section_label(
                ui,
                format!(
                    "References · {} of {}",
                    attached.len(),
                    board.doc.items.len()
                ),
                theme::ACCENT,
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(
                    egui::RichText::new(format!("board {}", cfg.label("mode.board")))
                        .font(theme::mono(10.0))
                        .color(theme::FAINT),
                );
            });
        });
        c.add_space(2.0);
        if board.doc.items.is_empty() {
            c.label(
                egui::RichText::new("The board is empty — paste or drop images there.")
                    .font(theme::body(12.0))
                    .color(theme::FAINT),
            );
            return;
        }
        let cols = 3usize;
        let gap = 6.0;
        let cell =
            ((width.min(c.available_width()) - gap * (cols as f32 - 1.0)) / cols as f32).floor();
        let items: Vec<(u64, String, [u32; 2], bool)> = board
            .doc
            .items
            .iter()
            .map(|it| {
                (
                    it.id,
                    it.title.clone(),
                    it.px,
                    it.borrow.trim().is_empty() && it.avoid.trim().is_empty(),
                )
            })
            .collect();
        let ctx = c.ctx().clone();
        let mut toggle = None;
        for row in items.chunks(cols) {
            c.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                for (id, title, px, no_notes) in row {
                    let (r, resp) = ui.allocate_exact_size(vec2(cell, cell * 0.72), Sense::click());
                    let on = attached.contains(id);
                    ui.painter().rect_filled(r, 6, theme::SURFACE2);
                    if let Some(tex) = board.thumb(&ctx, *id) {
                        // Cover-crop to the cell.
                        let aspect = px[0].max(1) as f32 / px[1].max(1) as f32;
                        let cell_aspect = r.width() / r.height();
                        let uv = if aspect > cell_aspect {
                            let w = cell_aspect / aspect;
                            Rect::from_min_max(
                                pos2((1.0 - w) / 2.0, 0.0),
                                pos2((1.0 + w) / 2.0, 1.0),
                            )
                        } else {
                            let h = aspect / cell_aspect;
                            Rect::from_min_max(
                                pos2(0.0, (1.0 - h) / 2.0),
                                pos2(1.0, (1.0 + h) / 2.0),
                            )
                        };
                        ui.painter()
                            .with_clip_rect(r)
                            .image(tex, r, uv, Color32::WHITE);
                    }
                    if !on {
                        ui.painter()
                            .rect_filled(r, 6, Color32::from_black_alpha(150));
                    } else {
                        ui.painter().rect_stroke(
                            r,
                            6,
                            Stroke::new(2.0, theme::ACCENT),
                            egui::StrokeKind::Inside,
                        );
                        let b = Rect::from_min_size(r.min + vec2(5.0, 5.0), vec2(16.0, 16.0));
                        ui.painter().rect_filled(b, 4, theme::ACCENT);
                        ui.painter().text(
                            b.center(),
                            Align2::CENTER_CENTER,
                            "✓",
                            theme::mono(11.0),
                            theme::BG,
                        );
                    }
                    if resp.hovered() {
                        ui.painter().rect_stroke(
                            r,
                            6,
                            Stroke::new(1.0, theme::LINE_STRONG),
                            egui::StrokeKind::Outside,
                        );
                    }
                    if resp.clicked() {
                        toggle = Some(*id);
                    }
                    resp.on_hover_text(format!(
                        "{title}{}\n{}",
                        if *no_notes {
                            "\nNo borrow/avoid notes yet"
                        } else {
                            ""
                        },
                        if on {
                            "Attached — click to detach"
                        } else {
                            "Click to attach to this prompt"
                        }
                    ));
                }
            });
            c.add_space(gap - 4.0);
        }
        if let Some(id) = toggle {
            self.toggle_ref(id);
        }
    }

    pub fn toggle_ref(&mut self, id: u64) -> bool {
        self.ensure_draft();
        let Some(d) = self.doc.current_mut() else {
            return false;
        };
        let on = if d.refs.contains(&id) {
            d.refs.retain(|r| *r != id);
            false
        } else {
            d.refs.push(id);
            true
        };
        self.touch();
        on
    }

    fn compile_view(
        &mut self,
        ui: &mut egui::Ui,
        body: Rect,
        kb: &Kb,
        sk: &sketch::Sketch,
        board: &mut Board,
        cfg: &Config,
    ) -> PromptAction {
        let mut action = PromptAction::None;
        let left = Rect::from_min_max(
            body.min + vec2(28.0, 16.0),
            pos2(body.min.x + body.width() * 0.44, body.max.y - 12.0),
        );
        let right = Rect::from_min_max(
            pos2(left.max.x + 20.0, body.min.y + 16.0),
            body.max - vec2(24.0, 12.0),
        );
        let mut l = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(left)
                .layout(egui::Layout::top_down(egui::Align::Min)),
        );
        let mut changed = false;
        let terms: Vec<(String, String)> = self
            .terms(kb)
            .iter()
            .map(|e| (e.id.clone(), e.name.clone()))
            .collect();
        egui::ScrollArea::vertical().id_salt("pa-compile").auto_shrink([false, false]).show(&mut l, |ui| {
            ui.spacing_mut().item_spacing.y = 4.0;
            section_label(ui, "WHAT GOES IN · only what you wrote or attached", theme::FAINT);
            ui.add_space(6.0);
            if let Some(d) = self.doc.current_mut() {
                let mut empty = Vec::new();
                for s in d.sections.iter_mut() {
                    if !s.filled() {
                        empty.push(if s.title.is_empty() { "untitled".to_string() } else { s.title.clone() });
                        continue;
                    }
                    let mut inc = !s.skipped;
                    let words = s.body.split_whitespace().count();
                    if ui.checkbox(&mut inc, egui::RichText::new(format!("{}  ·  {words} words", s.title)).font(theme::body(13.5))).changed() {
                        s.skipped = !inc;
                        changed = true;
                    }
                }
                if !d.freeform.trim().is_empty() {
                    let words = d.freeform.split_whitespace().count();
                    changed |= ui.checkbox(&mut d.include_freeform, egui::RichText::new(format!("Freeform notes  ·  {words} words")).font(theme::body(13.5))).changed();
                }
                if !empty.is_empty() {
                    ui.label(egui::RichText::new(format!("Left out (empty): {}", empty.join(", "))).font(theme::body(12.0)).color(theme::FAINT));
                }
            }
            ui.add_space(14.0);
            section_label(ui, format!("VOCABULARY · {}", terms.len()), theme::ACCENT);
            if terms.is_empty() {
                ui.label(egui::RichText::new(format!("None — insert terms from the rail ({}) or pin them in Lookup ({}).", cfg.label("prompt.terms"), cfg.label("kb.pin"))).font(theme::body(12.0)).color(theme::FAINT));
            } else {
                let mut unpin = None;
                ui.horizontal_wrapped(|ui| {
                    for (id, name) in &terms {
                        if ui.add(egui::Button::new(egui::RichText::new(format!("{name}  ×")).font(theme::body(12.0))).corner_radius(12)).clicked() {
                            unpin = Some(id.clone());
                        }
                    }
                });
                if let Some(id) = unpin {
                    self.pin(&id);
                }
            }
            ui.add_space(14.0);
            let w = ui.available_width().min(420.0);
            self.attachments(ui, sk, board, cfg, w);
            let missing_notes = self.attached(board).iter().filter(|r| r.borrow.trim().is_empty() && r.avoid.trim().is_empty()).count();
            if missing_notes > 0 {
                ui.label(egui::RichText::new(format!("{missing_notes} attached reference(s) have no borrow/avoid notes — the agent will guess what to take.")).font(theme::body(12.0)).color(theme::MUTED));
            }
            ui.add_space(20.0);
        });
        if changed {
            self.touch();
        }

        // Preview + actions.
        let painter = ui.painter_at(body);
        painter.rect_filled(right, 12, theme::SURFACE);
        painter.rect_stroke(
            right,
            12,
            Stroke::new(1.0, theme::LINE),
            egui::StrokeKind::Inside,
        );
        let md = self.clipboard_markdown(kb, &sk.doc.shapes, board);
        let head = Rect::from_min_size(right.min, vec2(right.width(), 36.0));
        painter.text(
            head.left_center() + vec2(14.0, 0.0),
            Align2::LEFT_CENTER,
            "PROMPT.MD",
            theme::mono(10.5),
            theme::FAINT,
        );
        let words = md.split_whitespace().count();
        painter.text(
            head.right_center() - vec2(14.0, 0.0),
            Align2::RIGHT_CENTER,
            format!(
                "{words} words · ~{} tokens",
                (md.len() as f32 / 4.0).round() as usize
            ),
            theme::mono(10.5),
            theme::FAINT,
        );
        painter.hline(right.x_range(), head.max.y, Stroke::new(1.0, theme::LINE));
        let actions_h = if self.exporting { 150.0 } else { 120.0 };
        let preview = Rect::from_min_max(
            pos2(right.min.x + 14.0, head.max.y + 10.0),
            pos2(right.max.x - 10.0, right.max.y - actions_h),
        );
        let mut pv = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(preview)
                .layout(egui::Layout::top_down(egui::Align::Min)),
        );
        egui::ScrollArea::vertical()
            .id_salt("pa-preview")
            .auto_shrink([false, false])
            .show(&mut pv, |ui| {
                ui.add(
                    egui::Label::new(
                        egui::RichText::new(&md)
                            .font(theme::mono(11.5))
                            .color(theme::MUTED),
                    )
                    .wrap(),
                );
            });
        let act = Rect::from_min_max(
            pos2(right.min.x + 14.0, right.max.y - actions_h + 8.0),
            right.max - vec2(14.0, 12.0),
        );
        let mut a = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(act)
                .layout(egui::Layout::top_down(egui::Align::Min)),
        );
        a.spacing_mut().item_spacing.y = 6.0;
        if self.exporting {
            a.label(egui::RichText::new("EXPORT INTO PROJECT FOLDER  ·  Tab completes  ·  Enter exports  ·  Esc cancels").font(theme::mono(10.0)).color(theme::ACCENT));
            let te = a.add(
                egui::TextEdit::singleline(&mut self.export_path)
                    .font(theme::mono(13.0))
                    .desired_width(f32::INFINITY)
                    .margin(vec2(8.0, 7.0))
                    .lock_focus(true),
            );
            if std::mem::take(&mut self.export_focus) {
                te.request_focus();
                if let Some(mut st) = egui::TextEdit::load_state(a.ctx(), te.id) {
                    let end = egui::text::CCursor::new(self.export_path.chars().count());
                    st.cursor
                        .set_char_range(Some(egui::text::CCursorRange::one(end)));
                    st.store(a.ctx(), te.id);
                }
            }
            let (tab, enter) = a.input(|i| (i.key_pressed(Key::Tab), i.key_pressed(Key::Enter)));
            if te.has_focus()
                && tab
                && let Some(done) = complete_dir(&self.export_path)
            {
                self.export_path = done;
                self.export_focus = true;
            }
            let valid = Path::new(self.export_path.trim()).is_dir();
            let hint = if valid {
                format!(
                    "→ {}/quickt-prompts/…",
                    self.export_path.trim().trim_end_matches(is_sep)
                )
            } else {
                "Folder does not exist".to_string()
            };
            a.label(
                egui::RichText::new(hint)
                    .font(theme::mono(10.5))
                    .color(if valid { theme::MUTED } else { theme::BAD }),
            );
            if (te.lost_focus() || te.has_focus()) && enter && valid {
                action = PromptAction::Export(PathBuf::from(self.export_path.trim()));
                self.exporting = false;
            }
        } else {
            if action_button(
                &mut a,
                "Copy prompt (Markdown)",
                &cfg.label("brief.copy"),
                true,
            ) {
                action = PromptAction::CopyMd;
            }
            if action_button(
                &mut a,
                "Copy sketch (PNG)",
                &cfg.label("brief.copy_sketch"),
                false,
            ) {
                action = PromptAction::CopySketch;
            }
            if action_button(
                &mut a,
                "Export folder for agent…",
                &cfg.label("brief.export"),
                false,
            ) {
                self.begin_export(&cfg.export_dir);
            }
        }
        action
    }

    // ------------------------------------------------------------ start screen + overlays

    fn start_screen(&mut self, ui: &mut egui::Ui, rect: Rect) {
        let w = 820.0f32.min(rect.width() - 80.0);
        let area = Rect::from_min_max(
            pos2(rect.center().x - w / 2.0, rect.min.y + 36.0),
            pos2(rect.center().x + w / 2.0, rect.max.y - 16.0),
        );
        let p = ui.painter_at(rect);
        p.text(
            area.min,
            Align2::LEFT_TOP,
            "What are you prompting?",
            theme::display(26.0),
            theme::TEXT,
        );
        p.text(
            area.min + vec2(0.0, 40.0),
            Align2::LEFT_TOP,
            "Pick the closest task — each template only asks what matters for it. Or just write.",
            theme::body(14.0),
            theme::MUTED,
        );
        if self.overlay == Overlay::None {
            self.overlay = Overlay::Templates { new_draft: true };
            self.inline_templates = true;
        }
        let grid = Rect::from_min_max(area.min + vec2(0.0, 84.0), area.max);
        if let Some(i) = self.template_grid(ui, grid) {
            self.create_from_template(i);
        }
    }

    fn template_grid(&mut self, ui: &mut egui::Ui, grid: Rect) -> Option<usize> {
        let all = self.templates();
        let cols = 3usize;
        let gap = 10.0;
        let cw = (grid.width() - gap * 2.0) / 3.0;
        let ch = 88.0;
        let mut picked = None;
        let mut c = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(grid)
                .layout(egui::Layout::top_down(egui::Align::Min)),
        );
        egui::ScrollArea::vertical()
            .id_salt("pa-templates")
            .auto_shrink([false, false])
            .show(&mut c, |ui| {
                for (row_i, row) in all.chunks(cols).enumerate() {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = gap;
                        for (col_i, t) in row.iter().enumerate() {
                            let i = row_i * cols + col_i;
                            let (r, resp) = ui.allocate_exact_size(vec2(cw, ch), Sense::click());
                            let sel = i == self.ov_sel;
                            let p = ui.painter();
                            p.rect_filled(
                                r,
                                10,
                                if sel {
                                    theme::RAISED
                                } else if resp.hovered() {
                                    theme::SURFACE2
                                } else {
                                    theme::SURFACE
                                },
                            );
                            if sel {
                                p.rect_filled(
                                    Rect::from_min_size(
                                        r.left_center() - vec2(0., 12.),
                                        vec2(3., 24.),
                                    ),
                                    1,
                                    theme::ACCENT,
                                );
                            }
                            p.text(
                                r.min + vec2(14.0, 14.0),
                                Align2::LEFT_TOP,
                                &t.name,
                                theme::display(14.5),
                                theme::TEXT,
                            );
                            let about = ui.painter().layout(
                                t.about.clone(),
                                theme::body(12.0),
                                theme::MUTED,
                                cw - 28.0,
                            );
                            let clip = ui.painter().with_clip_rect(Rect::from_min_max(
                                r.min + vec2(0.0, 34.0),
                                pos2(r.max.x, r.max.y - 20.0),
                            ));
                            clip.galley(r.min + vec2(14.0, 36.0), about, theme::MUTED);
                            let meta = if t.sections.is_empty() {
                                "no sections".to_string()
                            } else {
                                format!("{} sections", t.sections.len())
                            };
                            let meta = if t.custom {
                                format!("yours · {meta}")
                            } else {
                                meta
                            };
                            ui.painter().text(
                                pos2(r.min.x + 14.0, r.max.y - 12.0),
                                Align2::LEFT_CENTER,
                                meta,
                                theme::mono(10.0),
                                if t.custom {
                                    theme::ACCENT
                                } else {
                                    theme::FAINT
                                },
                            );
                            if resp.hovered() && ui.input(|i| i.pointer.delta() != egui::Vec2::ZERO)
                            {
                                self.ov_sel = i;
                            }
                            if resp.clicked() {
                                picked = Some(i);
                            }
                            if sel
                                && ui.input(|i| {
                                    i.key_down(Key::ArrowDown) || i.key_down(Key::ArrowUp)
                                })
                            {
                                resp.scroll_to_me(None);
                            }
                        }
                    });
                    ui.add_space(gap - 4.0);
                }
                ui.add_space(6.0);
                let sel = all.get(self.ov_sel);
                if let Some(t) = sel.filter(|t| !t.sections.is_empty()) {
                    let names: Vec<&str> = t.sections.iter().map(|s| s.title.as_str()).collect();
                    ui.label(
                        egui::RichText::new(format!("{}: {}", t.name, names.join(" · ")))
                            .font(theme::mono(11.0))
                            .color(theme::FAINT),
                    );
                }
                ui.label(
                    egui::RichText::new(format!(
                        "Arrows choose · Enter starts{}",
                        if sel.is_some_and(|t| t.custom) {
                            " · Delete removes your template"
                        } else {
                            ""
                        }
                    ))
                    .font(theme::mono(10.5))
                    .color(theme::FAINT),
                );
            });
        picked
    }

    fn overlays(&mut self, ui: &mut egui::Ui, rect: Rect, cfg: &Config) {
        if self.inline_templates {
            if self.draft().is_none()
                && matches!(self.overlay, Overlay::Templates { new_draft: true })
            {
                return; // the start screen draws the grid itself
            }
            self.inline_templates = false;
        }
        if self.overlay == Overlay::None {
            return;
        }
        let p = ui.painter_at(rect);
        p.rect_filled(rect, 0, Color32::from_black_alpha(170));
        match self.overlay {
            Overlay::Templates { new_draft } => {
                let w = 860.0f32.min(rect.width() - 60.0);
                let panel = Rect::from_center_size(
                    rect.center(),
                    vec2(w, (rect.height() - 40.0).min(560.0)),
                );
                canvas::float_panel(&p, panel);
                let title = if new_draft {
                    "New prompt — pick a template"
                } else {
                    "Add a template's sections — your text stays"
                };
                p.text(
                    panel.min + vec2(20.0, 22.0),
                    Align2::LEFT_CENTER,
                    title,
                    theme::display(16.0),
                    theme::TEXT,
                );
                p.text(
                    panel.right_top() + vec2(-20.0, 22.0),
                    Align2::RIGHT_CENTER,
                    "Esc closes",
                    theme::mono(10.5),
                    theme::FAINT,
                );
                let grid =
                    Rect::from_min_max(panel.min + vec2(20.0, 46.0), panel.max - vec2(20.0, 14.0));
                if let Some(i) = self.template_grid(ui, grid) {
                    if new_draft {
                        self.create_from_template(i)
                    } else {
                        self.apply_template(i)
                    }
                }
            }
            Overlay::Drafts => {
                let n = self.doc.drafts.len();
                let h = (90.0 + n as f32 * 52.0).min(rect.height() - 40.0);
                let panel = Rect::from_center_size(rect.center(), vec2(600.0, h));
                canvas::float_panel(&p, panel);
                p.text(
                    panel.min + vec2(20.0, 22.0),
                    Align2::LEFT_CENTER,
                    "Drafts",
                    theme::display(16.0),
                    theme::TEXT,
                );
                p.text(
                    panel.right_top() + vec2(-20.0, 22.0),
                    Align2::RIGHT_CENTER,
                    format!(
                        "Enter opens · Delete removes · {} new",
                        cfg.label("prompt.new")
                    ),
                    theme::mono(10.5),
                    theme::FAINT,
                );
                let list =
                    Rect::from_min_max(panel.min + vec2(10.0, 44.0), panel.max - vec2(10.0, 10.0));
                let mut c = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(list)
                        .layout(egui::Layout::top_down(egui::Align::Min)),
                );
                let mut open = None;
                let rows: Vec<(u64, String, String, usize, u64)> = self
                    .doc
                    .drafts
                    .iter()
                    .map(|d| {
                        (
                            d.id,
                            d.display_title(),
                            d.template.clone(),
                            d.words(),
                            d.updated,
                        )
                    })
                    .collect();
                egui::ScrollArea::vertical()
                    .id_salt("pa-drafts")
                    .auto_shrink([false, false])
                    .show(&mut c, |ui| {
                        for (i, (id, title, template, words, updated)) in rows.iter().enumerate() {
                            let (r, resp) = ui.allocate_exact_size(
                                vec2(ui.available_width(), 48.0),
                                Sense::click(),
                            );
                            let sel = i == self.ov_sel;
                            if sel {
                                ui.painter().rect_filled(r, 8, theme::RAISED);
                            } else if resp.hovered() {
                                ui.painter().rect_filled(r, 8, theme::SURFACE2);
                            }
                            if *id == self.doc.current {
                                ui.painter().circle_filled(
                                    pos2(r.min.x + 10.0, r.center().y),
                                    3.0,
                                    theme::ACCENT,
                                );
                            }
                            ui.painter().text(
                                r.min + vec2(22.0, 15.0),
                                Align2::LEFT_CENTER,
                                title,
                                theme::display(14.0),
                                theme::TEXT,
                            );
                            let meta = format!(
                                "{}{words} words · edited {}",
                                if template.is_empty() {
                                    String::new()
                                } else {
                                    format!("{template} · ")
                                },
                                util::ago(*updated)
                            );
                            ui.painter().text(
                                r.min + vec2(22.0, 33.0),
                                Align2::LEFT_CENTER,
                                meta,
                                theme::mono(10.5),
                                theme::FAINT,
                            );
                            if resp.clicked() {
                                open = Some(*id);
                            }
                            if sel {
                                resp.scroll_to_me(None);
                            }
                        }
                    });
                if let Some(id) = open {
                    self.doc.current = id;
                    self.overlay = Overlay::None;
                    self.active = None;
                    self.rev += 1;
                    self.dirty = true;
                }
            }
            Overlay::AddSection => {
                let keys = self.addable();
                let h = 70.0 + keys.len() as f32 * 40.0;
                let panel =
                    Rect::from_center_size(rect.center(), vec2(520.0, h.min(rect.height() - 40.0)));
                canvas::float_panel(&p, panel);
                p.text(
                    panel.min + vec2(20.0, 22.0),
                    Align2::LEFT_CENTER,
                    "Add section",
                    theme::display(16.0),
                    theme::TEXT,
                );
                let list =
                    Rect::from_min_max(panel.min + vec2(10.0, 44.0), panel.max - vec2(10.0, 10.0));
                let mut c = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(list)
                        .layout(egui::Layout::top_down(egui::Align::Min)),
                );
                let mut add = None;
                egui::ScrollArea::vertical()
                    .id_salt("pa-add")
                    .auto_shrink([false, false])
                    .show(&mut c, |ui| {
                        for (i, k) in keys.iter().enumerate() {
                            let (r, resp) = ui.allocate_exact_size(
                                vec2(ui.available_width(), 36.0),
                                Sense::click(),
                            );
                            if i == self.ov_sel {
                                ui.painter().rect_filled(r, 7, theme::RAISED);
                            } else if resp.hovered() {
                                ui.painter().rect_filled(r, 7, theme::SURFACE2);
                            }
                            let (t, q) = match prompt::spec_for(k) {
                                Some(s) => (s.title, s.question),
                                None => ("Custom section", "Name it yourself"),
                            };
                            ui.painter().text(
                                r.left_center() + vec2(12.0, 0.0),
                                Align2::LEFT_CENTER,
                                t,
                                theme::display(13.5),
                                theme::TEXT,
                            );
                            ui.painter().text(
                                r.left_center() + vec2(170.0, 0.0),
                                Align2::LEFT_CENTER,
                                q,
                                theme::body(12.0),
                                theme::MUTED,
                            );
                            if resp.clicked() {
                                add = Some(i);
                            }
                        }
                    });
                if let Some(i) = add {
                    self.add_section(i);
                }
            }
            Overlay::SaveTemplate => {
                let panel = Rect::from_center_size(rect.center(), vec2(480.0, 150.0));
                canvas::float_panel(&p, panel);
                p.text(
                    panel.min + vec2(20.0, 24.0),
                    Align2::LEFT_CENTER,
                    "Save this layout as a template",
                    theme::display(16.0),
                    theme::TEXT,
                );
                let n = self.draft().map(|d| d.sections.len()).unwrap_or(0);
                p.text(
                    panel.min + vec2(20.0, 48.0),
                    Align2::LEFT_CENTER,
                    format!("{n} sections, their names, questions and order — not your text."),
                    theme::body(12.5),
                    theme::MUTED,
                );
                let field = Rect::from_min_max(
                    panel.min + vec2(20.0, 66.0),
                    pos2(panel.max.x - 20.0, panel.min.y + 102.0),
                );
                let mut c = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(field)
                        .layout(egui::Layout::top_down(egui::Align::Min)),
                );
                let te = c.add(
                    egui::TextEdit::singleline(&mut self.tpl_name)
                        .font(theme::body(14.0))
                        .desired_width(f32::INFINITY)
                        .margin(vec2(8.0, 7.0))
                        .hint_text("Template name"),
                );
                if std::mem::take(&mut self.tpl_name_focus) {
                    te.request_focus();
                    // Preselect the suggestion so typing replaces it.
                    let mut st = egui::TextEdit::load_state(c.ctx(), te.id).unwrap_or_default();
                    st.cursor.set_char_range(Some(egui::text::CCursorRange::two(
                        egui::text::CCursor::new(0),
                        egui::text::CCursor::new(self.tpl_name.chars().count()),
                    )));
                    st.store(c.ctx(), te.id);
                }
                p.text(
                    pos2(panel.min.x + 20.0, panel.max.y - 20.0),
                    Align2::LEFT_CENTER,
                    "Enter saves · same name replaces · Esc cancels",
                    theme::mono(10.5),
                    theme::FAINT,
                );
            }
            Overlay::None => {}
        }
    }

    /// Section titles with a "*" when written and "-" when skipped (used by tests).
    pub fn probe_sections(&self) -> String {
        self.draft()
            .map(|d| {
                d.sections
                    .iter()
                    .map(|s| {
                        format!(
                            "{}{}",
                            s.title,
                            if s.skipped {
                                "-"
                            } else if s.filled() {
                                "*"
                            } else {
                                ""
                            }
                        )
                    })
                    .collect::<Vec<_>>()
                    .join(",")
            })
            .unwrap_or_default()
    }

    pub fn probe_findings(&self, board: &Board) -> String {
        let refs = self.attached(board);
        let ctx = critique::Context {
            refs_attached: refs.len(),
            refs_without_notes: refs
                .iter()
                .filter(|r| r.borrow.trim().is_empty() && r.avoid.trim().is_empty())
                .count(),
        };
        self.draft()
            .map(|d| critique::critique(d, &ctx))
            .unwrap_or_default()
            .iter()
            .map(|f| f.title.clone())
            .collect::<Vec<_>>()
            .join("|")
    }
}

/// Complete the last path component against existing directories (shell-like Tab).
/// Path separators accepted in typed paths: `/`, plus `\\` on Windows.
fn is_sep(c: char) -> bool {
    c == '/' || (cfg!(windows) && c == '\\')
}

pub fn complete_dir(input: &str) -> Option<String> {
    let home_rest = input
        .strip_prefix('~')
        .filter(|rest| rest.starts_with(is_sep));
    let expanded = if let Some(rest) = home_rest {
        format!("{}{rest}", crate::util::home_dir()?.display())
    } else {
        input.to_string()
    };
    let i = expanded.rfind(is_sep)?;
    let (parent, prefix) = (&expanded[..=i], &expanded[i + 1..]);
    let mut names: Vec<String> = std::fs::read_dir(parent)
        .ok()?
        .flatten()
        .filter(|e| e.path().is_dir())
        .map(|e| e.file_name().to_string_lossy().to_string())
        .filter(|n| n.starts_with(prefix) && (!n.starts_with('.') || prefix.starts_with('.')))
        .collect();
    names.sort();
    match names.len() {
        0 => None,
        1 => Some(format!("{parent}{}{}", names[0], &expanded[i..=i])),
        _ => {
            let mut common = names[0].clone();
            for n in &names[1..] {
                while !n.starts_with(&common) {
                    common.pop();
                }
            }
            (common.len() > prefix.len()).then(|| format!("{parent}{common}"))
        }
    }
}

/// Paint the sketch scaled to fit `r` (used for previews).
pub fn sketch_thumbnail(p: &egui::Painter, r: Rect, shapes: &[Shape], active: bool) {
    p.rect_filled(r, 10, crate::export::BG);
    p.rect_stroke(
        r,
        10,
        Stroke::new(
            if active { 1.5 } else { 1.0 },
            if active { theme::ACCENT } else { theme::LINE },
        ),
        egui::StrokeKind::Inside,
    );
    let b = shapes
        .iter()
        .fold(Rect::NOTHING, |a, s| a.union(s.bounds()));
    if !b.is_finite() {
        return;
    }
    let mut cam = Camera::default();
    let local = Rect::from_min_size(egui::Pos2::ZERO, r.size());
    cam.fit(local, b, 12.0, 1.0);
    let clip = p.with_clip_rect(r.shrink(1.0));
    for s in shapes {
        sketch::paint_shape(&clip, &cam, r.min, s, false);
    }
    if !active {
        p.rect_filled(r, 10, Color32::from_black_alpha(170));
        p.text(
            r.center(),
            Align2::CENTER_CENTER,
            "not attached · click to attach",
            theme::mono(11.0),
            theme::MUTED,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn insert_at_cursor_spaces_words() {
        let ctx = egui::Context::default();
        let id = pid("t");
        let mut s = String::from("make the price clearer");
        let mut st = egui::text_edit::TextEditState::default();
        st.cursor.set_char_range(Some(egui::text::CCursorRange::one(
            egui::text::CCursor::new(14),
        )));
        st.store(&ctx, id);
        insert_at_cursor(&ctx, id, &mut s, "visual hierarchy");
        assert_eq!(s, "make the price visual hierarchy clearer");
        let mut e = String::new();
        insert_at_cursor(&ctx, pid("u"), &mut e, "Affordance");
        assert_eq!(e, "Affordance");
    }

    #[test]
    fn dir_completion() {
        let base = std::env::temp_dir().join(format!("quickt-comp-{}", std::process::id()));
        std::fs::create_dir_all(base.join("alpha-one")).unwrap();
        std::fs::create_dir_all(base.join("alpha-two")).unwrap();
        std::fs::create_dir_all(base.join("beta")).unwrap();
        let b = base.to_string_lossy();
        assert_eq!(
            complete_dir(&format!("{b}/be")).unwrap(),
            format!("{b}/beta/")
        );
        assert_eq!(
            complete_dir(&format!("{b}/al")).unwrap(),
            format!("{b}/alpha-")
        );
        assert!(complete_dir(&format!("{b}/zz")).is_none());
        let _ = std::fs::remove_dir_all(&base);
    }

    #[cfg(windows)]
    #[test]
    fn dir_completion_backslashes() {
        let base = std::env::temp_dir().join(format!("quickt-compw-{}", std::process::id()));
        std::fs::create_dir_all(base.join("beta")).unwrap();
        let b = base.to_string_lossy();
        assert_eq!(
            complete_dir(&format!("{b}\\be")).unwrap(),
            format!("{b}\\beta\\")
        );
        let _ = std::fs::remove_dir_all(&base);
    }
}
