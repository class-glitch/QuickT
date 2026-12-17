//! The QuickT shell: one black window, four modes, keyboard-first.
use crate::board::{Board, BoardDoc};
use crate::config::{ACTIONS, Config, KeyFrame};
use crate::embed::Embedder;
use crate::import::{self, Document, Status};
use crate::kb::{Hit, Kb, KbUser, Origin};
use crate::prompt::{PromptDoc, View};
use crate::prompt_ui::{Prompt, PromptAction};
use crate::sketch::{Sketch, SketchDoc};
use crate::testkit::Runner;
use crate::util::{self, Loaded, Paths};
use crate::{clip, theme, updates};
use eframe::egui::{
    self, Align2, Color32, CursorIcon, Key, Modifiers, Rect, Sense, Stroke, pos2, vec2,
};
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Receiver;
use std::time::Instant;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Mode {
    Lookup,
    Sketch,
    Board,
    #[serde(alias = "Brief")]
    Prompt,
}
pub const MODES: [(Mode, &str, &str); 4] = [
    (Mode::Lookup, "Lookup", "mode.lookup"),
    (Mode::Sketch, "Sketch", "mode.sketch"),
    (Mode::Board, "Board", "mode.board"),
    (Mode::Prompt, "Prompt", "mode.brief"),
];

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct UiState {
    #[serde(default = "one")]
    pub v: u32,
    pub mode: Mode,
    #[serde(default)]
    pub window: Option<[f32; 2]>,
}
fn one() -> u32 {
    1
}
impl Default for UiState {
    fn default() -> Self {
        UiState {
            v: 1,
            mode: Mode::Lookup,
            window: None,
        }
    }
}

pub enum AppCmd {
    /// Another launch asked us to close (toggle-off or hand-off).
    Close,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Row {
    Entry(usize),
    Command(usize),
    AddTerm,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Cmd {
    Sketch,
    Board,
    Brief,
    Updates,
    CheckNow,
    AddTerm,
    Settings,
    CopyBrief,
    CopySketch,
    ExportBrief,
    NewBrief,
    RestoreSketch,
    RestoreBrief,
    PromptDrafts,
    CritiquePrompt,
    SortFreeform,
    UndoSort,
    SaveTemplate,
    CopyReview,
    AttachAllRefs,
    Help,
    CopyTerm,
    CopyDef,
    Pin,
    OpenSource,
    DeleteTerm,
    FitView,
    ClearSketch,
    Undo,
    Redo,
    Tidy,
    ToggleRef,
    DeleteRef,
    CopyRef,
    Paste,
}

const COMMANDS: &[(Cmd, &str, &str)] = &[
    (Cmd::Sketch, "Open sketch canvas", "mode.sketch"),
    (Cmd::Board, "Open reference board", "mode.board"),
    (Cmd::Brief, "Open Prompt Architect", "mode.brief"),
    (Cmd::NewBrief, "New prompt from a template", "prompt.new"),
    (Cmd::PromptDrafts, "Open prompt drafts", "prompt.drafts"),
    (Cmd::CritiquePrompt, "Critique my prompt", "prompt.critique"),
    (
        Cmd::SortFreeform,
        "Sort freeform notes into prompt sections",
        "prompt.sort",
    ),
    (Cmd::SaveTemplate, "Save prompt layout as a template", ""),
    (
        Cmd::AttachAllRefs,
        "Attach all board references to the prompt",
        "",
    ),
    (
        Cmd::CopyReview,
        "Copy an AI review request for my own agent",
        "prompt.review",
    ),
    (Cmd::Updates, "Review knowledge updates", "kb.updates"),
    (Cmd::CheckNow, "Check for knowledge updates now", ""),
    (Cmd::AddTerm, "Add a term to my dictionary", "kb.add"),
    (Cmd::CopyBrief, "Copy prompt as Markdown", "brief.copy"),
    (Cmd::CopySketch, "Copy sketch as PNG", "brief.copy_sketch"),
    (
        Cmd::ExportBrief,
        "Export prompt folder for an agent",
        "brief.export",
    ),
    (
        Cmd::RestoreSketch,
        "Restore previous sketch (before the last clear)",
        "",
    ),
    (Cmd::RestoreBrief, "Restore deleted prompt draft", ""),
    (Cmd::Settings, "Edit settings & shortcuts (config.toml)", ""),
    (Cmd::Help, "Keyboard shortcuts", "app.help"),
];

fn cmd_label(c: Cmd) -> &'static str {
    match c {
        Cmd::CopyTerm => "Copy term",
        Cmd::CopyDef => "Copy term with definition",
        Cmd::Pin => "Pin / unpin to prompt",
        Cmd::UndoSort => "Undo sorting into sections",
        Cmd::OpenSource => "Open source",
        Cmd::DeleteTerm => "Delete my term",
        Cmd::FitView => "Zoom to fit",
        Cmd::ClearSketch => "Clear canvas",
        Cmd::Undo => "Undo",
        Cmd::Redo => "Redo",
        Cmd::Tidy => "Tidy references",
        Cmd::ToggleRef => "Attach / detach to prompt",
        Cmd::DeleteRef => "Remove reference",
        Cmd::CopyRef => "Copy reference image",
        Cmd::Paste => "Paste image or link",
        other => COMMANDS
            .iter()
            .find(|c| c.0 == other)
            .map(|c| c.1)
            .unwrap_or("?"),
    }
}
fn cmd_key(c: Cmd) -> &'static str {
    match c {
        Cmd::CopyTerm => "",
        Cmd::CopyDef => "kb.copy_def",
        Cmd::Pin => "kb.pin",
        Cmd::OpenSource => "kb.open_source",
        Cmd::FitView => "view.fit",
        Cmd::ClearSketch => "edit.clear",
        Cmd::Undo => "edit.undo",
        Cmd::Redo => "edit.redo",
        Cmd::Tidy => "board.tidy",
        Cmd::ToggleRef => "board.toggle_brief",
        Cmd::DeleteRef => "edit.delete",
        Cmd::CopyRef => "board.copy",
        other => COMMANDS
            .iter()
            .find(|c| c.0 == other)
            .map(|c| c.2)
            .unwrap_or(""),
    }
}

type ImportResult = Result<Option<Document>, String>;

enum ImportState {
    Loading(Receiver<ImportResult>),
    Preview(Document),
    Error(String),
}

enum Overlay {
    Import(ImportState),
    None,
    Actions {
        sel: usize,
    },
    Updates {
        sel: usize,
    },
    AddTerm {
        name: String,
        def: String,
        example: String,
        aliases: String,
        category: String,
        focus: bool,
    },
    Help,
}

type EmbedResult = Result<(Arc<Embedder>, Vec<Vec<f32>>), String>;

enum EmbedState {
    Loading(Receiver<EmbedResult>),
    Ready(Arc<Embedder>),
    Failed(String),
}

pub struct App {
    pub paths: Paths,
    pub cfg: Config,
    cfg_mtime: Option<std::time::SystemTime>,
    cfg_checked: f64,
    pub mode: Mode,
    pub kb: Kb,
    kb_dirty: bool,
    embed: EmbedState,
    pub query: String,
    last_query: String,
    pub rows: Vec<Row>,
    hits: Vec<Hit>,
    pub sel: usize,
    scroll_to_sel: bool,
    focus_search: bool,
    overlay: Overlay,
    pub sketch: Sketch,
    pub board: Board,
    pub prompt: Prompt,
    update_job: Option<updates::Job>,
    pub update_note: String,
    toasts: Vec<(String, f64)>,
    ipc: Receiver<AppCmd>,
    focused: Arc<AtomicBool>,
    last_change: f64,
    ui_state: UiState,
    pub runner: Option<Runner>,
    pub frame_ms: Vec<f32>,
    pub frame_cpu_ms: Vec<f32>,
    pub started: Instant,
    pub first_frame_ms: Option<f64>,
    closing: bool,
    pub last_search_us: u128,
    pending_cmd: Option<Cmd>,
    pub last_export: String,
    /// egui drops text focus on Esc before our code runs, so remember last frame's state.
    was_typing: bool,
    last_mode: Option<Mode>,
}

fn load<T: serde::de::DeserializeOwned + Default>(
    paths: &Paths,
    name: &str,
    notes: &mut Vec<String>,
) -> T {
    match util::load_json::<T>(&paths.file(name)) {
        Loaded::Ok(v) => v,
        Loaded::Missing => T::default(),
        Loaded::Recovered(v, q) => {
            notes.push(format!(
                "{name} was damaged; restored the previous save (damaged copy kept as {})",
                q.display()
            ));
            v
        }
        Loaded::Failed(q) => {
            notes.push(format!(
                "{name} could not be read; started fresh (damaged copy kept as {})",
                q.display()
            ));
            T::default()
        }
    }
}

impl App {
    pub fn new(
        cc: &eframe::CreationContext,
        paths: Paths,
        ipc: Receiver<AppCmd>,
        focused: Arc<AtomicBool>,
        runner: Option<Runner>,
        started: Instant,
    ) -> App {
        theme::install(&cc.egui_ctx);
        cc.egui_ctx.options_mut(|o| o.zoom_with_keyboard = false);
        let _ = paths.ensure();
        let cfg = Config::load_or_create(&paths.config_file());
        let cfg_mtime = std::fs::metadata(paths.config_file())
            .and_then(|m| m.modified())
            .ok();
        let mut notes = cfg.warnings.clone();
        let user: KbUser = load(&paths, "kb.json", &mut notes);
        let kb = Kb::build(user);
        let sketch_doc: SketchDoc = load(&paths, "sketch.json", &mut notes);
        let board_doc: BoardDoc = load(&paths, "board.json", &mut notes);
        let mut migrated = false;
        let prompt_doc: PromptDoc = match util::load_json::<PromptDoc>(&paths.file("prompt.json")) {
            Loaded::Ok(v) => v,
            Loaded::Recovered(v, q) => {
                notes.push(format!(
                    "prompt.json was damaged; restored the previous save (damaged copy kept as {})",
                    q.display()
                ));
                v
            }
            Loaded::Failed(q) => {
                notes.push(format!(
                    "prompt.json could not be read; started fresh (damaged copy kept as {})",
                    q.display()
                ));
                PromptDoc::default()
            }
            Loaded::Missing => {
                // First run with Prompt Architect: carry the old brief over (brief.json stays as it was).
                let legacy: crate::brief_legacy::BriefDoc = load(&paths, "brief.json", &mut notes);
                let refs = board_doc
                    .items
                    .iter()
                    .filter(|i| i.in_brief)
                    .map(|i| i.id)
                    .collect();
                let doc = crate::prompt::from_legacy_brief(&legacy, refs, util::now_secs());
                migrated = !doc.drafts.is_empty();
                doc
            }
        };
        let ui_state: UiState = load(&paths, "state.json", &mut notes);
        let board = Board::new(board_doc, paths.clone(), cc.egui_ctx.clone());
        board.collect_garbage();

        // Load the semantic model off the UI thread; keyword search works meanwhile.
        let (tx, rx) = std::sync::mpsc::channel();
        let texts: Vec<String> = kb
            .entries
            .iter()
            .map(crate::kb::Index::embed_text)
            .collect();
        let data_dir = paths.data.clone();
        let ctx = cc.egui_ctx.clone();
        std::thread::Builder::new()
            .name("quickt-embed".into())
            .spawn(move || {
                let r = Embedder::load(&data_dir).map(|e| {
                    let vecs = e.encode_many(&texts);
                    (Arc::new(e), vecs)
                });
                let _ = tx.send(r);
                ctx.request_repaint();
            })
            .expect("embed thread");

        let now = 0.0;
        let mut app = App {
            paths,
            cfg,
            cfg_mtime,
            cfg_checked: now,
            mode: ui_state.mode,
            kb,
            kb_dirty: false,
            embed: EmbedState::Loading(rx),
            query: String::new(),
            last_query: "\u{0}".into(),
            rows: Vec::new(),
            hits: Vec::new(),
            sel: 0,
            scroll_to_sel: false,
            focus_search: true,
            overlay: Overlay::None,
            sketch: Sketch::new(sketch_doc),
            board,
            prompt: Prompt::new(prompt_doc),
            update_job: None,
            update_note: String::new(),
            toasts: Vec::new(),
            ipc,
            focused,
            last_change: 0.0,
            ui_state,
            runner,
            frame_ms: Vec::new(),
            frame_cpu_ms: Vec::new(),
            started,
            first_frame_ms: None,
            closing: false,
            last_search_us: 0,
            pending_cmd: None,
            last_export: String::new(),
            was_typing: false,
            last_mode: None,
        };
        if migrated {
            app.prompt.dirty = true;
            notes.push("Your brief is now a draft in Prompt Architect (Ctrl+4)".into());
        }
        for n in notes {
            app.toast(n);
        }
        app
    }

    pub fn toast(&mut self, msg: impl Into<String>) {
        let msg = msg.into();
        eprintln!("quickt: {msg}");
        self.toasts.push((msg, f64::NAN));
    }

    // ------------------------------------------------------------ persistence

    fn any_dirty(&self) -> bool {
        self.kb_dirty || self.sketch.dirty || self.board.dirty || self.prompt.dirty
    }

    /// Swaps the current sketch with the newest one in history, so restoring twice undoes it.
    fn restore_sketch(&mut self) {
        let Some(path) = util::snapshots(&self.paths, "sketch").into_iter().next() else {
            self.toast("No earlier sketch saved yet");
            return;
        };
        let doc: SketchDoc = match util::load_json(&path) {
            Loaded::Ok(d) | Loaded::Recovered(d, _) => d,
            _ => {
                self.toast("That saved sketch could not be read");
                return;
            }
        };
        if !self.sketch.doc.shapes.is_empty() {
            let _ = util::snapshot_json(&self.paths, "sketch", &self.sketch.doc);
        }
        let _ = std::fs::remove_file(&path);
        let n = doc.shapes.len();
        self.sketch.restore_shapes(doc.shapes);
        self.mode = Mode::Sketch;
        self.sketch.fit();
        self.toast(format!(
            "Restored a sketch with {n} shapes — Ctrl+Z undoes this"
        ));
    }

    fn restore_draft(&mut self) {
        let Some(path) = util::snapshots(&self.paths, "draft").into_iter().next() else {
            self.toast("No deleted prompt drafts to restore");
            return;
        };
        let d: crate::prompt::Draft = match util::load_json(&path) {
            Loaded::Ok(d) | Loaded::Recovered(d, _) => d,
            _ => {
                self.toast("That saved draft could not be read");
                return;
            }
        };
        let _ = std::fs::remove_file(&path);
        let name = d.display_title();
        self.prompt.restore_draft(d);
        self.mode = Mode::Prompt;
        self.toast(format!("Restored “{name}”"));
    }

    pub fn save_all(&mut self) {
        let mut errs = Vec::new();
        let p = &self.paths;
        if self.kb_dirty {
            match util::save_json(&p.file("kb.json"), &self.kb.user) {
                Ok(_) => self.kb_dirty = false,
                Err(e) => errs.push(format!("kb: {e}")),
            }
        }
        if self.sketch.dirty {
            match util::save_json(&p.file("sketch.json"), &self.sketch.doc) {
                Ok(_) => self.sketch.dirty = false,
                Err(e) => errs.push(format!("sketch: {e}")),
            }
        }
        if self.board.dirty {
            match util::save_json(&p.file("board.json"), &self.board.doc) {
                Ok(_) => self.board.dirty = false,
                Err(e) => errs.push(format!("board: {e}")),
            }
        }
        if self.prompt.dirty {
            match util::save_json(&p.file("prompt.json"), &self.prompt.doc) {
                Ok(_) => self.prompt.dirty = false,
                Err(e) => errs.push(format!("brief: {e}")),
            }
        }
        self.ui_state.mode = self.mode;
        let _ = util::save_json(&p.file("state.json"), &self.ui_state);
        for e in errs {
            self.toast(format!("Save failed — {e}"));
        }
    }

    // ------------------------------------------------------------ knowledge

    fn poll_embed(&mut self) {
        if let EmbedState::Loading(rx) = &self.embed
            && let Ok(r) = rx.try_recv()
        {
            match r {
                Ok((e, vecs)) => {
                    if vecs.len() == self.kb.entries.len() {
                        self.kb.index.vectors = Some(vecs);
                    }
                    self.embed = EmbedState::Ready(e);
                    self.last_query = "\u{0}".into();
                }
                Err(err) => {
                    self.embed = EmbedState::Failed(err);
                }
            }
        }
        // Index rebuilt (user entry added/removed): re-embed synchronously; it's ~1 ms.
        if let EmbedState::Ready(e) = &self.embed
            && self.kb.index.vectors.is_none()
        {
            let texts: Vec<String> = self
                .kb
                .entries
                .iter()
                .map(crate::kb::Index::embed_text)
                .collect();
            self.kb.index.vectors = Some(e.encode_many(&texts));
        }
    }

    pub fn semantic_ready(&self) -> bool {
        matches!(self.embed, EmbedState::Ready(_)) && self.kb.index.vectors.is_some()
    }

    pub fn run_search(&mut self) {
        let t = Instant::now();
        let qvec = match &self.embed {
            EmbedState::Ready(e) if !self.query.trim().is_empty() => {
                Some(e.encode(self.query.trim()))
            }
            _ => None,
        };
        self.hits = self.kb.index.search(&self.query, qvec.as_deref(), 40);
        self.last_search_us = t.elapsed().as_micros();
        self.rows.clear();
        let q = self.query.trim().to_lowercase();
        if q.is_empty() {
            let recent: Vec<usize> = self
                .kb
                .user
                .recent
                .iter()
                .filter_map(|id| self.kb.find(id))
                .collect();
            self.rows.extend(recent.iter().map(|&i| Row::Entry(i)));
            for i in 0..self.kb.entries.len() {
                if !recent.contains(&i) {
                    self.rows.push(Row::Entry(i));
                }
            }
        } else {
            let exact = self.kb.duplicate_of(&self.query).is_some();
            let mut commands = Vec::new();
            let mut strong_commands = Vec::new();
            for (i, (_, label, _)) in COMMANDS.iter().enumerate() {
                let l = label.to_lowercase();
                let all_words = q.split_whitespace().all(|w| l.contains(w));
                if q.len() >= 2 && (l.contains(&q) || all_words) {
                    // A multi-word query that names a command ("restore previous sketch") is a command intent.
                    let names_command = all_words && q.split_whitespace().count() >= 2;
                    if names_command {
                        strong_commands.push(Row::Command(i))
                    } else {
                        commands.push(Row::Command(i))
                    }
                }
            }
            self.rows.extend(strong_commands);
            self.rows
                .extend(self.hits.iter().map(|h| Row::Entry(h.idx)));
            self.rows.extend(commands);
            if !exact && q.len() >= 2 && q.split_whitespace().count() <= 4 {
                self.rows.push(Row::AddTerm);
            }
        }
        self.sel = 0;
        self.scroll_to_sel = true;
    }

    fn selected_entry(&self) -> Option<usize> {
        match self.rows.get(self.sel) {
            Some(Row::Entry(i)) => Some(*i),
            _ => None,
        }
    }

    fn maybe_start_updates(&mut self, ctx: &egui::Context, force: bool) {
        if self.update_job.is_some()
            || (!self.cfg.updates_enabled && !force)
            || self.runner.as_ref().is_some_and(|r| !r.allow_network)
        {
            return;
        }
        let interval = (self.cfg.update_interval_days.max(0.01) * 86400.0) as u64;
        let now = util::now_secs();
        let mut titles: Vec<String> = Vec::new();
        for e in &self.kb.entries {
            if let Some(t) = &e.wiki {
                let due = force
                    || self
                        .kb
                        .user
                        .checked
                        .get(t)
                        .is_none_or(|c| now.saturating_sub(*c) >= interval);
                if due && !titles.contains(t) {
                    titles.push(t.clone());
                }
            }
        }
        if titles.is_empty() {
            if force {
                self.toast("Knowledge is up to date");
            }
            return;
        }
        if !force && now.saturating_sub(self.kb.user.last_run) < 600 {
            return; // don't retry more than every 10 minutes after an interrupted run
        }
        self.kb.user.last_run = now;
        self.kb_dirty = true;
        self.update_note = format!("Checking {} sources…", titles.len());
        self.update_job = Some(updates::spawn(titles, ctx.clone()));
    }

    fn poll_updates(&mut self) {
        let Some(job) = &mut self.update_job else {
            return;
        };
        let mut finished = None;
        let mut found = Vec::new();
        let mut checked = Vec::new();
        while let Ok(m) = job.rx.try_recv() {
            match m {
                updates::Msg::Progress { done, total } => {
                    job.done = done;
                    job.total = total;
                }
                updates::Msg::Found { title, extract } => found.push((title, extract)),
                updates::Msg::Checked { title } => checked.push(title),
                updates::Msg::Finished {
                    fetched,
                    errors,
                    note,
                } => finished = Some((fetched, errors, note)),
            }
        }
        let progress = format!("Checking sources… {}/{}", job.done, job.total);
        let now = util::now_secs();
        for t in checked {
            self.kb.user.checked.insert(t, now);
            self.kb_dirty = true;
        }
        let mut proposed = 0;
        for (title, extract) in found {
            let ids: Vec<String> = self
                .kb
                .entries
                .iter()
                .filter(|e| e.wiki.as_deref() == Some(title.as_str()))
                .map(|e| e.id.clone())
                .collect();
            for id in ids {
                if self.kb.propose(&id, extract.clone(), self.cfg.auto_accept) {
                    proposed += 1;
                }
            }
            self.kb_dirty = true;
        }
        let _ = proposed;
        self.update_note = progress;
        if let Some((fetched, errors, note)) = finished {
            self.update_job = None;
            let pending = self.kb.user.pending.len();
            let _ = pending;
            self.update_note = if note.is_empty() {
                if errors > 0 {
                    format!("{fetched} sources fetched, {errors} skipped")
                } else {
                    String::new()
                }
            } else {
                note
            };
        }
    }

    // ------------------------------------------------------------ commands

    pub fn run_cmd(&mut self, c: Cmd, ctx: &egui::Context) {
        match c {
            Cmd::Sketch => self.mode = Mode::Sketch,
            Cmd::Board => self.mode = Mode::Board,
            Cmd::Brief => self.mode = Mode::Prompt,
            Cmd::Updates => self.overlay = Overlay::Updates { sel: 0 },
            Cmd::CheckNow => {
                self.kb.user.last_run = 0;
                self.maybe_start_updates(ctx, true);
            }
            Cmd::AddTerm => {
                let name = if self.kb.duplicate_of(&self.query).is_none()
                    && self.query.split_whitespace().count() <= 4
                {
                    self.query.trim().to_string()
                } else {
                    String::new()
                };
                self.overlay = Overlay::AddTerm {
                    name,
                    def: String::new(),
                    example: String::new(),
                    aliases: String::new(),
                    category: String::new(),
                    focus: true,
                };
            }
            Cmd::Settings => {
                let p = self.paths.config_file();
                if !p.exists() {
                    let _ = util::atomic_write(&p, crate::config::default_file().as_bytes());
                }
                util::open_external(&p.to_string_lossy());
                self.toast(format!("Opened {} — changes apply on save", p.display()));
            }
            Cmd::CopyBrief | Cmd::CopyReview => {
                let md =
                    self.prompt
                        .clipboard_markdown(&self.kb, &self.sketch.doc.shapes, &self.board);
                if md.is_empty() {
                    self.toast(format!(
                        "No prompt yet — {} starts one",
                        self.cfg.label("mode.brief")
                    ));
                    return;
                }
                let sketch_separate = self.prompt.draft().is_some_and(|d| d.include_sketch)
                    && !self.sketch.doc.shapes.is_empty();
                let (text, done) = if c == Cmd::CopyReview {
                    (
                        crate::critique::review_request(&md),
                        "Review request copied — paste it into your agent; it coaches, it doesn't rewrite".to_string(),
                    )
                } else if sketch_separate {
                    (
                        md,
                        format!(
                            "Prompt copied — paste the sketch separately ({})",
                            self.cfg.label("brief.copy_sketch")
                        ),
                    )
                } else {
                    (md, "Prompt copied — paste it into your agent".to_string())
                };
                match clip::copy_text(&text) {
                    Ok(_) => self.toast(done),
                    Err(e) => self.toast(format!("Copy failed: {e}")),
                }
            }
            Cmd::CopySketch => match crate::export::render_png(&self.sketch.doc.shapes, 2.0) {
                Some((png, w, h)) => match clip::copy_png(&png) {
                    Ok(_) => self.toast(format!("Sketch copied as PNG ({w}×{h})")),
                    Err(e) => self.toast(format!("Copy failed: {e}")),
                },
                None => self.toast("The sketch is empty"),
            },
            Cmd::ExportBrief => {
                self.mode = Mode::Prompt;
                self.prompt.begin_export(&self.cfg.export_dir);
            }
            Cmd::NewBrief => {
                self.mode = Mode::Prompt;
                self.prompt.start_new();
            }
            Cmd::PromptDrafts => {
                self.mode = Mode::Prompt;
                self.prompt.open_drafts();
            }
            Cmd::CritiquePrompt => {
                self.mode = Mode::Prompt;
                if self.prompt.draft().is_some() {
                    self.prompt.set_view(View::Critique);
                }
            }
            Cmd::SortFreeform => {
                self.mode = Mode::Prompt;
                self.prompt.sort_freeform();
            }
            Cmd::UndoSort => self.prompt.undo_sort(),
            Cmd::AttachAllRefs => {
                let ids: Vec<u64> = self.board.doc.items.iter().map(|i| i.id).collect();
                if ids.is_empty() {
                    self.toast("The board is empty — paste or drop images there first");
                    return;
                }
                self.prompt.ensure_draft();
                if let Some(d) = self.prompt.doc.current_mut() {
                    for id in &ids {
                        if !d.refs.contains(id) {
                            d.refs.push(*id);
                        }
                    }
                }
                self.prompt.touch();
                self.toast(format!("Attached {} references to the prompt", ids.len()));
            }
            Cmd::SaveTemplate => {
                self.mode = Mode::Prompt;
                self.prompt.open_save_template();
            }
            Cmd::RestoreSketch => self.restore_sketch(),
            Cmd::RestoreBrief => self.restore_draft(),
            Cmd::Help => self.overlay = Overlay::Help,
            Cmd::CopyTerm => self.copy_selected(false),
            Cmd::CopyDef => self.copy_selected(true),
            Cmd::Pin => {
                if let Some(i) = self.selected_entry() {
                    let (id, name) = (
                        self.kb.entries[i].id.clone(),
                        self.kb.entries[i].name.clone(),
                    );
                    let pinned = self.prompt.pin(&id);
                    let draft = self
                        .prompt
                        .draft()
                        .map(|d| d.display_title())
                        .unwrap_or_default();
                    self.toast(if pinned {
                        format!("Pinned “{name}” to “{draft}”")
                    } else {
                        format!("Unpinned “{name}”")
                    });
                }
            }
            Cmd::OpenSource => match self.mode {
                Mode::Board => self.board.open_source(),
                _ => {
                    if let Some(i) = self.selected_entry() {
                        let id = self.kb.entries[i].id.clone();
                        if let Some(url) =
                            self.kb.reference(&id).and_then(|x| x.citation.url.clone())
                        {
                            util::open_external(&url);
                        } else {
                            self.toast("No web source for this term yet");
                        }
                    }
                }
            },
            Cmd::DeleteTerm => {
                if let Some(i) = self.selected_entry() {
                    let (id, name) = (
                        self.kb.entries[i].id.clone(),
                        self.kb.entries[i].name.clone(),
                    );
                    if self.kb.remove_user_entry(&id) {
                        self.kb_dirty = true;
                        self.last_query = "\u{0}".into();
                        self.toast(format!("Deleted “{name}”"));
                    } else {
                        self.toast("Only your own terms can be deleted");
                    }
                }
            }
            Cmd::FitView => match self.mode {
                Mode::Board => self.board.fit(),
                _ => self.sketch.fit(),
            },
            Cmd::ClearSketch => self.sketch.clear(),
            Cmd::Undo => match self.mode {
                Mode::Board => self.board.undo(),
                _ => self.sketch.undo(),
            },
            Cmd::Redo => match self.mode {
                Mode::Board => self.board.redo(),
                _ => self.sketch.redo(),
            },
            Cmd::Tidy => self.board.tidy(),
            Cmd::ToggleRef => self.board.toggle_brief(),
            Cmd::DeleteRef => self.board.delete_selected(),
            Cmd::CopyRef => self.board.copy_selected_image(ctx),
            Cmd::Paste => ctx.send_viewport_cmd(egui::ViewportCommand::RequestPaste),
        }
    }

    fn copy_selected(&mut self, with_def: bool) {
        match self.rows.get(self.sel).copied() {
            Some(Row::Entry(i)) => {
                let e = &self.kb.entries[i];
                let text = if e.is_prompt() {
                    e.def.clone()
                } else if with_def {
                    format!("{} — {}", e.name, e.def)
                } else {
                    e.name.clone()
                };
                let (id, name) = (e.id.clone(), e.name.clone());
                match clip::copy_text(&text) {
                    Ok(_) => self.toast(if with_def {
                        format!("Copied “{name}” with definition")
                    } else {
                        format!("Copied “{name}”")
                    }),
                    Err(e) => self.toast(format!("Copy failed: {e}")),
                }
                self.kb.touch_recent(&id);
                self.kb_dirty = true;
            }
            Some(Row::Command(c)) => {
                let cmd = COMMANDS[c].0;
                self.pending_cmd = Some(cmd);
            }
            Some(Row::AddTerm) => self.pending_cmd = Some(Cmd::AddTerm),
            None => {}
        }
    }

    fn actions_for_mode(&self) -> Vec<Cmd> {
        let mut v = match self.mode {
            Mode::Lookup => {
                let mut v = vec![
                    Cmd::CopyTerm,
                    Cmd::CopyDef,
                    Cmd::Pin,
                    Cmd::OpenSource,
                    Cmd::AddTerm,
                ];
                if self
                    .selected_entry()
                    .is_some_and(|i| self.kb.entries[i].origin == Origin::User)
                {
                    v.push(Cmd::DeleteTerm);
                }
                v.extend([Cmd::Updates, Cmd::CheckNow]);
                v
            }
            Mode::Sketch => vec![
                Cmd::CopySketch,
                Cmd::FitView,
                Cmd::Undo,
                Cmd::Redo,
                Cmd::ClearSketch,
                Cmd::RestoreSketch,
            ],
            Mode::Board => {
                let mut actions = vec![
                    Cmd::Paste,
                    Cmd::CopyRef,
                    Cmd::ToggleRef,
                    Cmd::OpenSource,
                    Cmd::DeleteRef,
                    Cmd::Undo,
                ];
                if self.board.is_canvas() {
                    actions.extend([Cmd::Tidy, Cmd::FitView]);
                }
                actions
            }
            Mode::Prompt => {
                let mut v = vec![
                    Cmd::CopyBrief,
                    Cmd::CopySketch,
                    Cmd::ExportBrief,
                    Cmd::NewBrief,
                    Cmd::PromptDrafts,
                    Cmd::SortFreeform,
                ];
                if self.prompt.can_undo_sort() {
                    v.push(Cmd::UndoSort);
                }
                v.extend([
                    Cmd::AttachAllRefs,
                    Cmd::SaveTemplate,
                    Cmd::CopyReview,
                    Cmd::RestoreBrief,
                ]);
                v
            }
        };
        v.extend([Cmd::Settings, Cmd::Help]);
        v
    }
}

// pending command slot (set during row activation, executed after UI pass)
impl App {
    #[allow(clippy::needless_pass_by_ref_mut)]
    fn take_pending(&mut self) -> Option<Cmd> {
        self.pending_cmd.take()
    }
}

const TOP_H: f32 = 46.0;
const FOOT_H: f32 = 40.0;
const WIN_R: u8 = 14;

impl App {
    fn global_keys(&mut self, ctx: &egui::Context, kf: &KeyFrame) {
        let cfg = self.cfg.clone();
        for (m, _, action) in MODES {
            if kf.hit_global(&cfg, action) {
                self.overlay = Overlay::None;
                self.mode = m;
                if m == Mode::Lookup {
                    self.focus_search = true;
                }
            }
        }
        if kf.hit_global(&cfg, "mode.next") {
            let i = MODES.iter().position(|m| m.0 == self.mode).unwrap_or(0);
            self.mode = MODES[(i + 1) % 4].0;
            self.overlay = Overlay::None;
        }
        if kf.hit_global(&cfg, "app.help") {
            self.overlay = if matches!(self.overlay, Overlay::Help) {
                Overlay::None
            } else {
                Overlay::Help
            };
        }
        if kf.hit_global(&cfg, "app.actions") {
            self.overlay = if matches!(self.overlay, Overlay::Actions { .. }) {
                Overlay::None
            } else {
                Overlay::Actions { sel: 0 }
            };
        }
        if kf.hit_global(&cfg, "kb.updates") {
            self.overlay = if matches!(self.overlay, Overlay::Updates { .. }) {
                Overlay::None
            } else {
                Overlay::Updates { sel: 0 }
            };
        }
        if kf.hit_global(&cfg, "kb.add")
            && !matches!(self.overlay, Overlay::AddTerm { .. })
            && self.mode == Mode::Lookup
        {
            self.run_cmd(Cmd::AddTerm, ctx);
        }
        if kf.hit_global(&cfg, "brief.copy") {
            self.run_cmd(Cmd::CopyBrief, ctx);
        }
        if kf.hit_global(&cfg, "brief.copy_sketch") {
            self.run_cmd(Cmd::CopySketch, ctx);
        }
        if kf.hit_global(&cfg, "brief.export") {
            self.run_cmd(Cmd::ExportBrief, ctx);
        }
        if kf.hit_global(&cfg, "app.dismiss") {
            self.escape(ctx);
        }
    }

    /// Esc peels one layer: overlay → editing/selection → back to Lookup → hide QuickT.
    fn escape(&mut self, ctx: &egui::Context) {
        if !matches!(self.overlay, Overlay::None) {
            self.overlay = Overlay::None;
            self.focus_search = true;
            return;
        }
        // Prompt Architect's own pickers close before anything else.
        if self.mode == Mode::Prompt && self.prompt.has_overlay() && self.prompt.escape() {
            return;
        }
        if self.mode == Mode::Board && egui::Popup::is_any_open(ctx) {
            return;
        }
        // A focused text field (notes, prompt fields) just loses focus first.
        let typing = self.was_typing
            || if self.mode == Mode::Board {
                ctx.text_edit_focused()
            } else {
                ctx.egui_wants_keyboard_input()
            };
        if typing
            && self.mode != Mode::Lookup
            && !(self.mode == Mode::Sketch && self.sketch.editing.is_some())
        {
            ctx.memory_mut(|m| m.stop_text_input());
            return;
        }
        let consumed = match self.mode {
            Mode::Sketch => self.sketch.escape(),
            Mode::Board => self.board.escape(),
            Mode::Prompt => self.prompt.escape(),
            Mode::Lookup => {
                if !self.query.is_empty() {
                    self.query.clear();
                    self.focus_search = true;
                    true
                } else {
                    false
                }
            }
        };
        if consumed {
            return;
        }
        if self.mode != Mode::Lookup {
            self.mode = Mode::Lookup;
            self.focus_search = true;
            return;
        }
        self.close(ctx);
    }

    pub fn close(&mut self, ctx: &egui::Context) {
        if !self.closing {
            self.closing = true;
            self.save_all();
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }

    fn window_chrome(&mut self, ui: &mut egui::Ui, full: Rect) {
        let ctx = ui.ctx().clone();
        // Edge resize zones for the borderless window.
        let m = 6.0;
        let zones = [
            (
                Rect::from_min_max(full.min, pos2(full.max.x, full.min.y + m)),
                egui::ResizeDirection::North,
                CursorIcon::ResizeVertical,
            ),
            (
                Rect::from_min_max(pos2(full.min.x, full.max.y - m), full.max),
                egui::ResizeDirection::South,
                CursorIcon::ResizeVertical,
            ),
            (
                Rect::from_min_max(full.min, pos2(full.min.x + m, full.max.y)),
                egui::ResizeDirection::West,
                CursorIcon::ResizeHorizontal,
            ),
            (
                Rect::from_min_max(pos2(full.max.x - m, full.min.y), full.max),
                egui::ResizeDirection::East,
                CursorIcon::ResizeHorizontal,
            ),
            (
                Rect::from_min_max(full.max - vec2(14.0, 14.0), full.max),
                egui::ResizeDirection::SouthEast,
                CursorIcon::ResizeNwSe,
            ),
        ];
        for (i, (r, dir, icon)) in zones.into_iter().enumerate() {
            let resp = ui.interact(r, ui.scope_id().with(("edge", i)), Sense::drag());
            if resp.hovered() {
                ctx.set_cursor_icon(icon);
            }
            if resp.drag_started() {
                ctx.send_viewport_cmd(egui::ViewportCommand::BeginResize(dir));
            }
        }
    }

    fn top_bar(&mut self, ui: &mut egui::Ui, r: Rect) {
        let ctx = ui.ctx().clone();
        let drag = ui.interact(r, ui.scope_id().with("titlebar"), Sense::click_and_drag());
        if drag.drag_started() {
            ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
        }
        let p = ui.painter_at(r);
        p.hline(r.x_range(), r.max.y - 0.5, Stroke::new(1.0, theme::LINE));
        let mut x = r.min.x + 18.0;
        if theme::pip(ui, pos2(x + 13., r.center().y)) {
            self.toast("Pip here. I collect words and crumbs.");
        }
        x += 38.;
        let w = p
            .text(
                pos2(x, r.center().y),
                Align2::LEFT_CENTER,
                "QuickT",
                theme::display(16.0),
                theme::TEXT,
            )
            .width();
        x += w + 26.0;
        for (m, label, action) in MODES {
            let active = self.mode == m;
            let g = p.layout_no_wrap(
                label.to_string(),
                if active {
                    theme::display(14.0)
                } else {
                    theme::body(14.)
                },
                if active { theme::TEXT } else { theme::MUTED },
            );
            let tw = g.size().x + 24.;
            let tr = Rect::from_min_size(pos2(x, r.min.y + 8.0), vec2(tw, r.height() - 16.0));
            let resp = ui.interact(tr, ui.scope_id().with(("tab", label)), Sense::click());
            if resp.hovered() {
                p.rect_filled(tr, 6, theme::SURFACE2);
            }
            p.galley(
                pos2(tr.left() + 12., tr.center().y - g.size().y / 2.),
                g,
                if active { theme::TEXT } else { theme::MUTED },
            );
            let resp = resp.on_hover_text(self.cfg.label(action));
            if resp.clicked() {
                self.mode = m;
                self.overlay = Overlay::None;
                if m == Mode::Lookup {
                    self.focus_search = true;
                }
            }
            x += tw + 4.0;
        }
        // Right side: knowledge status.
        let pending = self.kb.user.pending.len();
        let mut rx = r.max.x - 16.0;
        let help = Rect::from_center_size(pos2(rx - 12.0, r.center().y), vec2(24.0, 24.0));
        let hr = ui.interact(help, ui.scope_id().with("help"), Sense::click());
        if hr.hovered() {
            p.circle_filled(help.center(), 12., theme::RAISED);
        }
        p.text(
            help.center(),
            Align2::CENTER_CENTER,
            "?",
            theme::display(12.0),
            theme::MUTED,
        );
        if hr.clicked() {
            self.overlay = Overlay::Help;
        }
        rx -= 36.;
        if matches!(self.overlay, Overlay::None) && rx - x >= 190. {
            let import = Rect::from_center_size(pos2(rx - 35., r.center().y), vec2(70., 30.));
            if ui
                .put(import, egui::Button::new("Import").frame(false))
                .on_hover_text("Import a Markdown or PDF glossary")
                .clicked()
            {
                self.mode = Mode::Lookup;
                self.start_import(&ctx, None);
            }
            let note = import.translate(vec2(-91., 0.)).expand2(vec2(19., 0.));
            if ui.put(note, egui::Button::new("+ New note")).clicked() {
                self.mode = Mode::Lookup;
                self.run_cmd(Cmd::AddTerm, &ctx);
            }
            rx -= 200.;
        }
        if (pending > 0 || self.update_job.is_some()) && rx - x > 186. {
            let label = if self.update_job.is_some() {
                "updating…".to_string()
            } else {
                format!(
                    "{pending} update{} to review",
                    if pending == 1 { "" } else { "s" }
                )
            };
            let g = p.layout_no_wrap(label, theme::mono(11.0), theme::BG);
            let br = Rect::from_min_size(
                pos2(rx - g.size().x - 16.0, r.center().y - 11.0),
                vec2(g.size().x + 16.0, 22.0),
            );
            let resp = ui.interact(br, ui.scope_id().with("upd-badge"), Sense::click());
            p.rect_filled(
                br,
                11,
                if self.update_job.is_some() {
                    theme::RAISED
                } else {
                    theme::ACCENT
                },
            );
            let col = if self.update_job.is_some() {
                theme::MUTED
            } else {
                theme::BG
            };
            p.galley(
                pos2(br.min.x + 8.0, br.center().y - g.size().y / 2.0),
                g,
                col,
            );
            if resp.clicked() {
                self.overlay = Overlay::Updates { sel: 0 };
            }
        }
    }

    fn footer(&mut self, ui: &mut egui::Ui, r: Rect) {
        let p = ui.painter_at(r);
        p.hline(r.x_range(), r.min.y + 0.5, Stroke::new(1.0, theme::LINE));
        let status = match self.mode {
            Mode::Lookup => {
                let sem = match &self.embed {
                    EmbedState::Ready(_) => "semantic search on",
                    EmbedState::Loading(_) => "loading semantic model…",
                    EmbedState::Failed(e) => {
                        if e.contains("not found") {
                            "keyword search (model missing)"
                        } else {
                            "keyword search (model error)"
                        }
                    }
                };
                let pending = self.kb.user.pending.len();
                let mut upd = if self.update_job.is_some() || !self.update_note.is_empty() {
                    self.update_note.clone()
                } else {
                    format!(
                        "references checked {}",
                        util::ago(self.kb.user.checked.values().copied().max().unwrap_or(0))
                    )
                };
                if pending > 0 && self.update_job.is_none() {
                    upd.push_str(&format!(" · {pending} to review"));
                }
                format!("{} terms · {sem} · {upd}", self.kb.entries.len())
            }
            Mode::Sketch => {
                let c = self.sketch.cursor_world;
                format!(
                    "{:.0}, {:.0} · {} shapes · {} selected · saved automatically",
                    c.x,
                    c.y,
                    self.sketch.doc.shapes.len(),
                    self.sketch.selection.len()
                )
            }
            Mode::Board => format!(
                "{} references · paste, drop or link images · saved automatically",
                self.board.doc.items.len()
            ),
            Mode::Prompt => match self.prompt.draft() {
                Some(d) => format!(
                    "{} words · {} terms · {} references · sketch {} · saved automatically",
                    d.words(),
                    d.pinned.len(),
                    d.refs.len(),
                    if d.include_sketch && !self.sketch.doc.shapes.is_empty() {
                        "attached"
                    } else {
                        "not attached"
                    }
                ),
                None => "Prompt Architect · pick a template or just write".into(),
            },
        };
        // Right: primary + actions, Raycast-style.
        let mut x = r.max.x - 14.0;
        let pairs: Vec<(String, String)> = {
            let mut v = vec![("Actions".to_string(), self.cfg.label("app.actions"))];
            match self.mode {
                Mode::Lookup => {
                    let primary = match self.rows.get(self.sel) {
                        Some(Row::Entry(i)) if self.kb.entries[*i].is_prompt() => "Copy prompt",
                        Some(Row::Entry(_)) => "Copy term",
                        Some(Row::Command(_)) => "Run",
                        Some(Row::AddTerm) => "Add term",
                        None => "",
                    };
                    v.push(("Pin".into(), self.cfg.label("kb.pin")));
                    if !primary.is_empty() {
                        v.push((primary.into(), "Enter".into()));
                    }
                }
                Mode::Sketch => v.push(("Copy PNG".into(), self.cfg.label("brief.copy_sketch"))),
                Mode::Board => v.push(("Paste".into(), "Ctrl+V".into())),
                Mode::Prompt => match (self.prompt.draft().is_some(), self.prompt.doc.view) {
                    (false, _) => v.push(("Start".into(), "Enter".into())),
                    (true, View::Write) => {
                        v.push(("Structure it".into(), self.cfg.label("prompt.sort")))
                    }
                    (true, View::Critique) => v.push(("Go to section".into(), "Enter".into())),
                    (true, _) => v.push(("Copy prompt".into(), self.cfg.label("brief.copy"))),
                },
            }
            v
        };
        for (i, (label, key)) in pairs.iter().enumerate() {
            if self.mode == Mode::Lookup && i > 0 {
                let primary = key == "Enter";
                let w = if primary { 148. } else { 106. };
                let rect = Rect::from_center_size(pos2(x - w / 2., r.center().y), vec2(w, 30.));
                let text = egui::RichText::new(format!("{label}   {key}"))
                    .font(theme::display(12.5))
                    .color(if primary { theme::BG } else { theme::TEXT });
                if ui
                    .put(
                        rect,
                        egui::Button::new(text).fill(if primary {
                            theme::TEXT
                        } else {
                            theme::SURFACE2
                        }),
                    )
                    .clicked()
                    && matches!(self.overlay, Overlay::None)
                {
                    if primary {
                        self.copy_selected(false);
                    } else {
                        self.pending_cmd = Some(Cmd::Pin);
                    }
                }
                x -= w + 8.;
                continue;
            }
            let kw = theme::keycap(&p, pos2(x, r.center().y), key);
            x -= kw + 7.0;
            let lw = p
                .text(
                    pos2(x, r.center().y),
                    Align2::RIGHT_CENTER,
                    label,
                    theme::display(12.5),
                    if i == pairs.len() - 1 {
                        theme::TEXT
                    } else {
                        theme::MUTED
                    },
                )
                .width();
            x -= lw + 18.0;
        }
        // Left: the newest toast replaces the status line (Raycast-style), so it never covers content.
        let left = r.min.x + 10.0;
        let room = (x + 4.0 - left).max(80.0);
        match self.toasts.last() {
            Some((msg, until)) => {
                let alpha = ((until - ui.ctx().input(|i| i.time)) / 0.3).clamp(0.0, 1.0) as f32;
                let mut job = egui::text::LayoutJob::simple_singleline(
                    msg.clone(),
                    theme::display(13.0),
                    theme::TEXT.gamma_multiply(alpha),
                );
                job.wrap = egui::text::TextWrapping {
                    max_width: room - 34.0,
                    max_rows: 1,
                    break_anywhere: true,
                    overflow_character: Some('…'),
                };
                let g = p.layout_job(job);
                let pill = Rect::from_min_size(
                    pos2(left, r.center().y - 14.0),
                    vec2(g.size().x + 34.0, 28.0),
                );
                p.rect_filled(pill, 14, theme::RAISED.gamma_multiply(alpha));
                p.rect_stroke(
                    pill,
                    14,
                    Stroke::new(1.0, theme::LINE_STRONG.gamma_multiply(alpha)),
                    egui::StrokeKind::Inside,
                );
                p.circle_filled(
                    pos2(pill.min.x + 14.0, pill.center().y),
                    3.0,
                    theme::ACCENT.gamma_multiply(alpha),
                );
                p.galley(
                    pos2(pill.min.x + 24.0, pill.center().y - g.size().y / 2.0),
                    g,
                    theme::TEXT,
                );
            }
            None => {
                let mut job = egui::text::LayoutJob::simple_singleline(
                    status,
                    theme::body(12.0),
                    theme::FAINT,
                );
                job.wrap = egui::text::TextWrapping {
                    max_width: room - 8.0,
                    max_rows: 1,
                    break_anywhere: true,
                    overflow_character: Some('…'),
                };
                let g = p.layout_job(job);
                p.galley(
                    pos2(left + 8.0, r.center().y - g.size().y / 2.0),
                    g,
                    theme::FAINT,
                );
            }
        }
    }

    // ------------------------------------------------------------ lookup

    fn start_import(&mut self, ctx: &egui::Context, path: Option<std::path::PathBuf>) {
        ctx.memory_mut(|m| m.stop_text_input());
        let (tx, rx) = std::sync::mpsc::channel();
        let ctx = ctx.clone();
        let worker = std::thread::Builder::new()
            .name("quickt-import".into())
            .spawn(move || {
                let result = match path {
                    Some(path) => import::read_file(&path).map(Some),
                    None => import::pick_file()
                        .and_then(|path| path.as_deref().map(import::read_file).transpose()),
                };
                let _ = tx.send(result);
                ctx.request_repaint();
            });
        self.overlay = Overlay::Import(match worker {
            Ok(_) => ImportState::Loading(rx),
            Err(e) => ImportState::Error(format!("Couldn't start import: {e}")),
        });
    }

    fn lookup(&mut self, ui: &mut egui::Ui, rect: Rect) {
        let ctx = ui.ctx().clone();
        let overlay_open = !matches!(self.overlay, Overlay::None);
        if !overlay_open {
            let dropped = ctx.input(|i| {
                i.raw
                    .dropped_files
                    .first()
                    .map(|file| (file.path().to_path_buf(), i.raw.dropped_files.len()))
            });
            match dropped {
                Some((path, 1)) => self.start_import(&ctx, Some(path)),
                Some(_) => self.toast("Drop one Markdown or PDF file at a time"),
                None => {}
            }
        }
        let overlay_open = !matches!(self.overlay, Overlay::None);
        // List navigation before the text field sees the keys.
        if !overlay_open {
            let (down, up, pgdn, pgup) = ctx.input_mut(|i| {
                (
                    i.consume_key(Modifiers::NONE, Key::ArrowDown),
                    i.consume_key(Modifiers::NONE, Key::ArrowUp),
                    i.consume_key(Modifiers::NONE, Key::PageDown),
                    i.consume_key(Modifiers::NONE, Key::PageUp),
                )
            });
            let n = self.rows.len();
            if n > 0 {
                if down {
                    self.sel = (self.sel + 1).min(n - 1);
                    self.scroll_to_sel = true;
                }
                if up {
                    self.sel = self.sel.saturating_sub(1);
                    self.scroll_to_sel = true;
                }
                if pgdn {
                    self.sel = (self.sel + 8).min(n - 1);
                    self.scroll_to_sel = true;
                }
                if pgup {
                    self.sel = self.sel.saturating_sub(8);
                    self.scroll_to_sel = true;
                }
            }
        }

        let p = ui.painter_at(rect);
        // Search field.
        let bar = Rect::from_min_size(rect.min, vec2(rect.width(), 62.0));
        p.hline(bar.x_range(), bar.max.y, Stroke::new(1.0, theme::LINE));
        let ic = pos2(bar.min.x + 30.0, bar.center().y);
        p.circle_stroke(ic - vec2(2.0, 2.0), 7.0, Stroke::new(2.0, theme::MUTED));
        p.line_segment(
            [ic + vec2(3.0, 3.0), ic + vec2(8.0, 8.0)],
            Stroke::new(2.2, theme::MUTED),
        );
        let field = Rect::from_min_max(
            pos2(bar.min.x + 50.0, bar.min.y + 12.0),
            pos2(bar.max.x - 24.0, bar.max.y - 12.0),
        );
        let mut child = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(field)
                .layout(egui::Layout::left_to_right(egui::Align::Center)),
        );
        let search_id = egui::Id::unique("quickt-search");
        let wants_focus = !overlay_open
            && (self.focus_search
                || (!ctx.memory(|m| m.has_focus(search_id)) && !ctx.egui_wants_keyboard_input()));
        if wants_focus {
            // Before the TextEdit runs: keys typed in this same frame must land in the field.
            ctx.memory_mut(|m| m.request_focus(search_id));
            self.focus_search = false;
        }
        let te = child.add(
            egui::TextEdit::singleline(&mut self.query)
                .id(search_id)
                .hint_text(
                    egui::RichText::new("Describe what you mean, or type a term…")
                        .color(theme::FAINT),
                )
                .font(theme::body(20.0))
                .frame(egui::Frame::NONE)
                .desired_width(field.width())
                .return_key(None),
        );
        if wants_focus && !te.has_focus() {
            te.request_focus();
        }
        if self.query != self.last_query {
            self.last_query = self.query.clone();
            self.run_search();
        }

        // Activation.
        let enter = !overlay_open && ctx.input(|i| i.key_pressed(Key::Enter) && !i.modifiers.any());
        if enter {
            self.copy_selected(false);
        }

        let body = Rect::from_min_max(pos2(rect.min.x, bar.max.y), rect.max);
        let list_w = (body.width() * 0.32).clamp(232.0, 420.0);
        let list = Rect::from_min_max(body.min, pos2(body.min.x + list_w, body.max.y));
        let detail = Rect::from_min_max(pos2(list.max.x, body.min.y), body.max);
        p.vline(list.max.x, body.y_range(), Stroke::new(1.0, theme::LINE));
        self.results(ui, list);
        self.detail(ui, detail.shrink2(vec2(36.0, 28.0)));
    }

    fn row_section(&self, i: usize) -> &'static str {
        match self.rows[i] {
            Row::Command(_) => "Commands",
            Row::AddTerm => "Not found?",
            Row::Entry(e) => {
                if self.query.trim().is_empty() {
                    let entry = &self.kb.entries[e];
                    if self.kb.user.recent.contains(&entry.id) {
                        "Recent"
                    } else if entry.is_prompt() {
                        "Prompt templates"
                    } else if entry.origin == Origin::User {
                        "My terms"
                    } else {
                        "Notebook"
                    }
                } else {
                    "Relevant concepts"
                }
            }
        }
    }

    fn results(&mut self, ui: &mut egui::Ui, rect: Rect) {
        let mut child = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(rect)
                .layout(egui::Layout::top_down(egui::Align::Min)),
        );
        let mut clicked = None;
        let mut copy_clicked = None;
        egui::ScrollArea::vertical()
            .id_salt("results")
            .auto_shrink([false, false])
            .show(&mut child, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                if self.rows.is_empty() {
                    ui.add_space(30.0);
                    ui.vertical_centered(|ui| {
                        ui.label(
                            egui::RichText::new("No matching concepts")
                                .font(theme::display(15.0))
                                .color(theme::MUTED),
                        );
                        ui.label(
                            egui::RichText::new(
                                "Try describing the effect or feeling in plain words",
                            )
                            .font(theme::body(13.0))
                            .color(theme::FAINT),
                        );
                    });
                }
                let mut last_section = "";
                for i in 0..self.rows.len() {
                    let section = self.row_section(i);
                    if section != last_section {
                        last_section = section;
                        let (r, _) = ui
                            .allocate_exact_size(vec2(ui.available_width(), 32.0), Sense::hover());
                        ui.painter().text(
                            pos2(r.min.x + 20.0, r.max.y - 8.0),
                            Align2::LEFT_BOTTOM,
                            section,
                            theme::body(12.0),
                            theme::FAINT,
                        );
                    }
                    let (r, resp) =
                        ui.allocate_exact_size(vec2(ui.available_width(), 45.0), Sense::click());
                    let selected = i == self.sel;
                    if !ui.is_rect_visible(r) && !(selected && self.scroll_to_sel) {
                        continue;
                    }
                    let pr = ui.painter();
                    let inner = r.shrink2(vec2(8.0, 2.0));
                    if selected {
                        pr.rect_filled(
                            inner,
                            6,
                            if matches!(self.rows[i], Row::Entry(_)) {
                                theme::TEXT
                            } else {
                                theme::RAISED
                            },
                        );
                    } else if resp.hovered() {
                        pr.rect_filled(inner, 9, theme::SURFACE2);
                    }
                    let tx = inner.min.x + 12.0;
                    match self.rows[i] {
                        Row::Entry(e) => {
                            let entry = &self.kb.entries[e];
                            let pinned = self
                                .prompt
                                .draft()
                                .is_some_and(|d| d.pinned.contains(&entry.id));
                            let mut job = egui::text::LayoutJob::simple_singleline(
                                entry.name.clone(),
                                if selected {
                                    theme::display(15.)
                                } else {
                                    theme::body(15.)
                                },
                                if selected { theme::BG } else { theme::TEXT },
                            );
                            job.wrap.max_width = inner.width() - 68.;
                            job.wrap.max_rows = 1;
                            job.wrap.break_anywhere = true;
                            let g = pr.layout_job(job);
                            pr.galley(pos2(tx, inner.center().y - g.size().y / 2.), g, theme::TEXT);
                            // Copy affordance (as in the concept-search reference).
                            let cr = Rect::from_center_size(
                                pos2(inner.max.x - 22.0, inner.min.y + 18.0),
                                vec2(24.0, 24.0),
                            );
                            let cresp =
                                ui.interact(cr, ui.scope_id().with(("copy", i)), Sense::click());
                            if selected || resp.hovered() || cresp.hovered() {
                                let col = if selected {
                                    theme::BG
                                } else if cresp.hovered() {
                                    theme::TEXT
                                } else {
                                    theme::FAINT
                                };
                                pr.rect_stroke(
                                    Rect::from_center_size(
                                        cr.center() + vec2(2.0, -2.0),
                                        vec2(10.0, 10.0),
                                    ),
                                    2,
                                    Stroke::new(1.3, col),
                                    egui::StrokeKind::Middle,
                                );
                                pr.rect_filled(
                                    Rect::from_center_size(
                                        cr.center() + vec2(-2.0, 2.0),
                                        vec2(10.0, 10.0),
                                    ),
                                    2,
                                    if selected {
                                        theme::TEXT
                                    } else {
                                        theme::SURFACE2
                                    },
                                );
                                pr.rect_stroke(
                                    Rect::from_center_size(
                                        cr.center() + vec2(-2.0, 2.0),
                                        vec2(10.0, 10.0),
                                    ),
                                    2,
                                    Stroke::new(1.3, col),
                                    egui::StrokeKind::Middle,
                                );
                            }
                            if cresp.clicked() {
                                copy_clicked = Some(i);
                            }
                            cresp.on_hover_text("Copy term");
                            if pinned {
                                pr.circle_filled(
                                    pos2(inner.max.x - 46.0, inner.min.y + 18.0),
                                    3.5,
                                    if selected { theme::BG } else { theme::ACCENT },
                                );
                            }
                        }
                        Row::Command(c) => {
                            let (_, label, key) = COMMANDS[c];
                            pr.text(
                                pos2(tx, inner.center().y),
                                Align2::LEFT_CENTER,
                                format!("→  {label}"),
                                theme::display(14.5),
                                theme::TEXT,
                            );
                            if !key.is_empty() {
                                theme::keycap(
                                    pr,
                                    pos2(inner.max.x - 12.0, inner.center().y),
                                    &self.cfg.label(key),
                                );
                            }
                        }
                        Row::AddTerm => {
                            pr.text(
                                pos2(tx, inner.center().y),
                                Align2::LEFT_CENTER,
                                "+  Create a new note",
                                theme::display(14.5),
                                theme::ACCENT,
                            );
                        }
                    }
                    if selected && std::mem::take(&mut self.scroll_to_sel) {
                        ui.scroll_to_rect(r, None);
                    }
                    if resp.clicked() {
                        clicked = Some(i);
                    }
                }
                ui.add_space(12.0);
            });
        if let Some(i) = copy_clicked {
            self.sel = i;
            self.copy_selected(false);
        } else if let Some(i) = clicked {
            if self.sel == i {
                self.copy_selected(false);
            }
            self.sel = i;
        }
    }

    fn detail(&mut self, ui: &mut egui::Ui, rect: Rect) {
        let Some(i) = self.selected_entry() else {
            let p = ui.painter_at(rect);
            let c = rect.center() - vec2(0.0, 40.0);
            p.text(
                c,
                Align2::CENTER_CENTER,
                "Name what you see.",
                theme::display(24.0),
                theme::FAINT,
            );
            p.text(
                c + vec2(0.0, 30.0),
                Align2::CENTER_CENTER,
                "Describe a feeling — get the words an agent understands.",
                theme::body(14.0),
                theme::FAINT,
            );
            return;
        };
        let e = self.kb.entries[i].clone();
        let related: Vec<(usize, String)> = self
            .kb
            .index
            .related(i, 6)
            .into_iter()
            .map(|j| (j, self.kb.entries[j].name.clone()))
            .collect();
        let accepted = self.kb.reference(&e.id).cloned();
        let rejected = self.kb.user.rejected.contains_key(&e.id);
        let pending = self.kb.user.pending.iter().any(|p| p.entry_id == e.id);
        let pinned = self
            .prompt
            .draft()
            .is_some_and(|d| d.pinned.contains(&e.id));
        let mut child = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(rect)
                .layout(egui::Layout::top_down(egui::Align::Min)),
        );
        let mut jump = None;
        let mut open_url = None;
        egui::ScrollArea::vertical().id_salt(("detail", i)).auto_shrink([false, false]).show(&mut child, |ui| {
            ui.spacing_mut().item_spacing.y = 6.0;
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new(format!("{}   /   {}", e.origin.label(),e.category)).font(theme::body(13.)).color(theme::MUTED));
                if pinned {ui.label("· Pinned");}
            });
            ui.add_space(4.0);
            ui.add(egui::Label::new(egui::RichText::new(&e.name).font(theme::display(37.0)).color(theme::TEXT)).wrap());
            if e.is_prompt() {
                ui.add_space(4.0);
                egui::Frame::new().fill(theme::SURFACE).stroke(Stroke::new(1.0, theme::LINE)).corner_radius(10).inner_margin(14).show(ui, |ui| {
                    ui.add(egui::Label::new(egui::RichText::new(&e.def).font(theme::mono(12.5)).color(theme::TEXT)).wrap());
                });
                ui.label(egui::RichText::new("Enter copies this prompt").font(theme::mono(11.0)).color(theme::FAINT));
            } else {
                ui.add(egui::Label::new(egui::RichText::new(&e.def).font(theme::body(18.0)).color(theme::TEXT)).wrap());
            }
            if !e.say.is_empty() {
                ui.add_space(10.0);
                ui.label(egui::RichText::new("Prompt example").font(theme::display(15.)));
                ui.add(egui::Label::new(egui::RichText::new(&e.say).font(theme::body(16.)).color(theme::MUTED)).wrap());
            }
            if !e.aliases.is_empty() {
                ui.add_space(6.0);
                ui.add(egui::Label::new(egui::RichText::new(format!("Also called {}", e.aliases.join(", "))).font(theme::body(13.5)).color(theme::FAINT)).wrap());
            }
            ui.add_space(12.0);
            if accepted.is_some() || e.wiki.is_some() || pending {
            ui.label(egui::RichText::new("Reference").font(theme::display(15.)));
            match &accepted {
                Some(x) => {
                    ui.add(egui::Label::new(egui::RichText::new(updates::clamp_text(&x.text)).font(theme::body(13.5)).color(theme::MUTED)).wrap());
                    let link = ui.add(egui::Label::new(egui::RichText::new(format!("↗ {}", x.citation.short())).font(theme::mono(11.0)).color(theme::ACCENT)).sense(Sense::click()));
                    if link.clicked() {
                        open_url = x.citation.url.clone();
                    }
                }
                None => {
                    let msg = if pending {
                        format!("A cited reference is waiting for your review — {}", self.cfg.label("kb.updates"))
                    } else if e.wiki.is_some() && rejected {
                        format!("You rejected the cited text; a newer Wikipedia revision will be offered for review ({}).", self.cfg.label("kb.updates"))
                    } else if e.wiki.is_some() {
                        "Cited reference text arrives with the next knowledge update.".to_string()
                    } else {
                        "No external reference — the definition above is the source.".to_string()
                    };
                    ui.label(egui::RichText::new(msg).font(theme::body(13.0)).color(theme::FAINT));
                }
            }
            }
            if !related.is_empty() {
                ui.add_space(12.0);
                ui.label(egui::RichText::new("Related terms").font(theme::display(15.)));
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x=16.;
                    for (j, name) in &related {
                        if ui.add(egui::Button::new(egui::RichText::new(name).font(theme::body(14.0)).underline()).frame(false)).clicked() {
                            jump = Some(*j);
                        }
                    }
                });
            }
            ui.add_space(12.0);
            ui.label(egui::RichText::new("Sources").font(theme::display(15.)));
            for c in &e.citations {
                ui.label(egui::RichText::new(c.short()).font(theme::body(13.0)).color(theme::MUTED));
            }
            ui.add_space(20.0);
        });
        if let Some(j) = jump {
            self.query = self.kb.entries[j].name.clone();
            self.focus_search = true;
        }
        if let Some(u) = open_url {
            util::open_external(&u);
        }
    }

    // ------------------------------------------------------------ overlays

    fn overlay_ui(&mut self, ui: &mut egui::Ui, content: Rect) {
        let ctx = ui.ctx().clone();
        if matches!(self.overlay, Overlay::None) {
            return;
        }
        let p = ui.painter_at(content);
        // Dim + swallow clicks behind.
        let blocker = ui.interact(content, ui.scope_id().with("overlay-block"), Sense::click());
        p.rect_filled(content, 0, Color32::from_black_alpha(150));
        let mut close = blocker.clicked();
        let mut run = None;
        let acts = self.actions_for_mode();
        match &mut self.overlay {
            Overlay::None => {}
            Overlay::Actions { sel } => {
                let n = acts.len();
                let (down, up, enter) = ctx.input_mut(|i| {
                    (
                        i.consume_key(Modifiers::NONE, Key::ArrowDown),
                        i.consume_key(Modifiers::NONE, Key::ArrowUp),
                        i.consume_key(Modifiers::NONE, Key::Enter),
                    )
                });
                if down {
                    *sel = (*sel + 1) % n;
                }
                if up {
                    *sel = (*sel + n - 1) % n;
                }
                let h = 44.0 + n as f32 * 34.0;
                let r = Rect::from_min_size(
                    pos2(content.max.x - 360.0, content.max.y - h - 12.0),
                    vec2(346.0, h),
                );
                crate::canvas::float_panel(&p, r);
                p.text(
                    r.min + vec2(16.0, 14.0),
                    Align2::LEFT_TOP,
                    "ACTIONS",
                    theme::mono(10.5),
                    theme::FAINT,
                );
                for (i, c) in acts.iter().enumerate() {
                    let rr = Rect::from_min_size(
                        pos2(r.min.x + 6.0, r.min.y + 36.0 + i as f32 * 34.0),
                        vec2(r.width() - 12.0, 32.0),
                    );
                    let resp = ui.interact(rr, ui.scope_id().with(("act", i)), Sense::click());
                    if resp.hovered() && ctx.input(|i| i.pointer.delta() != egui::Vec2::ZERO) {
                        *sel = i;
                    }
                    if i == *sel {
                        p.rect_filled(rr, 7, theme::RAISED);
                    }
                    p.text(
                        rr.left_center() + vec2(10.0, 0.0),
                        Align2::LEFT_CENTER,
                        cmd_label(*c),
                        theme::display(13.5),
                        theme::TEXT,
                    );
                    let k = cmd_key(*c);
                    let label = if *c == Cmd::CopyTerm {
                        "Enter".to_string()
                    } else if k.is_empty() {
                        String::new()
                    } else {
                        self.cfg.label(k)
                    };
                    if !label.is_empty() {
                        theme::keycap(&p, pos2(rr.max.x - 8.0, rr.center().y), &label);
                    }
                    if resp.clicked() {
                        run = Some(*c);
                    }
                }
                if enter {
                    run = Some(acts[*sel]);
                }
                if run.is_some() {
                    close = true;
                }
                if blocker.clicked() {
                    close = true;
                }
            }
            Overlay::Help => {
                let r = content.shrink2(vec2(42.0, 22.0));
                crate::canvas::float_panel(&p, r);
                let mut help = ui.new_child(
                    egui::UiBuilder::new()
                        .id_salt("keyboard-help")
                        .max_rect(r.shrink(18.0)),
                );
                help.set_clip_rect(r.shrink(12.0));
                help.label(egui::RichText::new("Keyboard").font(theme::display(22.0)));
                help.add(
                    egui::Label::new(
                        egui::RichText::new(format!(
                            "Rebind in {}",
                            self.paths.config_file().display()
                        ))
                        .font(theme::mono(11.0))
                        .color(theme::MUTED),
                    )
                    .truncate(),
                );
                help.separator();
                egui::ScrollArea::vertical().auto_shrink([false; 2]).show(&mut help, |ui| {
                    let cols = if ui.available_width() >= 910.0 { 3 } else { 2 };
                    let per = ACTIONS.len().div_ceil(cols);
                    ui.columns(cols, |columns| {
                        for (col, chunk) in columns.iter_mut().zip(ACTIONS.chunks(per)) {
                            for (id, _, desc) in chunk {
                                col.horizontal_wrapped(|ui| {
                                    for binding in self.cfg.bindings(id) {
                                        ui.label(egui::RichText::new(binding.label()).font(theme::mono(11.0)));
                                    }
                                    ui.label(egui::RichText::new(*desc).font(theme::body(12.5)).color(theme::MUTED));
                                });
                            }
                        }
                    });
                    ui.separator();
                    ui.label(egui::RichText::new("Super+Space summons QuickT (set by install.sh). On canvases, Space-drag or wheel pans, Ctrl+wheel zooms, and Shift constrains.").font(theme::body(12.0)).color(theme::MUTED));
                });
            }
            Overlay::Import(state) => {
                close = false;
                if let ImportState::Loading(rx) = state {
                    match rx.try_recv() {
                        Ok(Ok(Some(doc))) => *state = ImportState::Preview(doc),
                        Ok(Ok(None)) => close = true,
                        Ok(Err(e)) => *state = ImportState::Error(e),
                        Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                            *state = ImportState::Error("Import stopped unexpectedly.".into());
                        }
                        Err(std::sync::mpsc::TryRecvError::Empty) => {}
                    }
                }
                let r = Rect::from_center_size(
                    content.center(),
                    vec2(
                        content.width().min(980.0) - 32.0,
                        content.height().min(620.0) - 32.0,
                    ),
                );
                crate::canvas::float_panel(&p, r);
                let mut c = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(r.shrink(20.0))
                        .layout(egui::Layout::top_down(egui::Align::Min)),
                );
                c.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new("Review imported terms").font(theme::display(20.0)),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        close |= ui.button("Close").clicked();
                    });
                });
                match state {
                    ImportState::Loading(_) => {
                        c.label("Waiting for a file or reading the document…");
                    }
                    ImportState::Error(e) => {
                        c.colored_label(theme::BAD, e.as_str());
                    }
                    ImportState::Preview(doc) => {
                        c.add(
                            egui::Label::new(egui::RichText::new(&doc.name).color(theme::MUTED))
                                .truncate(),
                        );
                        let preview = doc.preview(&self.kb);
                        c.label(preview.summary("ready"));
                        if doc.terms.is_empty() {
                            c.label("No term–definition pairs found. QuickT reads Markdown tables, definition lists, headings, bullet lists and explicit Term: Definition lines, plus text-based PDFs. Scans and some layouts cannot be extracted.");
                        }
                        let confirm_key =
                            ctx.input_mut(|i| i.consume_key(Modifiers::CTRL, Key::Enter));
                        let label = if preview.ready == 0 {
                            "Finish review".to_string()
                        } else {
                            format!("Import {}  ·  Ctrl+Enter", preview.ready)
                        };
                        let confirm = c
                            .add(
                                egui::Button::new(
                                    egui::RichText::new(label)
                                        .font(theme::display(13.0))
                                        .color(theme::BG),
                                )
                                .fill(theme::ACCENT),
                            )
                            .clicked()
                            || confirm_key;
                        c.separator();
                        egui::ScrollArea::vertical()
                            .id_salt("import-rows")
                            .max_height(c.available_height())
                            .auto_shrink([false, false])
                            .show(&mut c, |ui| {
                                for (index, term) in doc.terms.iter_mut().enumerate() {
                                    ui.push_id(index, |ui| {
                                        let status = match preview.rows[index] {
                                            Status::Duplicate => "Duplicate · skipped",
                                            Status::Ambiguous => "Conflicting definition",
                                            Status::Review => "Needs review",
                                            Status::Unrecognized => "Missing text",
                                            Status::Excluded => "Skipped",
                                            Status::Ready => "Ready",
                                        };
                                        ui.horizontal(|ui| {
                                            ui.checkbox(&mut term.include, "")
                                                .on_hover_text("Include this term");
                                            let width = ui.available_width();
                                            ui.add(
                                                egui::TextEdit::singleline(&mut term.name)
                                                    .hint_text("Term")
                                                    .desired_width(width * 0.25),
                                            );
                                            ui.add(
                                                egui::TextEdit::singleline(&mut term.def)
                                                    .hint_text("Definition")
                                                    .desired_width(width * 0.75 - 184.),
                                            )
                                            .on_hover_text(&term.def);
                                            ui.label(
                                                egui::RichText::new(status)
                                                    .font(theme::body(13.))
                                                    .color(
                                                        if preview.rows[index] == Status::Ready {
                                                            theme::TEXT
                                                        } else {
                                                            theme::MUTED
                                                        },
                                                    ),
                                            );
                                        });
                                        ui.collapsing(
                                            format!("{} · Example and category", term.locator),
                                            |ui| {
                                                ui.add(
                                                    egui::TextEdit::multiline(&mut term.def)
                                                        .hint_text("Full definition")
                                                        .desired_rows(2)
                                                        .desired_width(f32::INFINITY),
                                                );
                                                ui.add(
                                                    egui::TextEdit::singleline(&mut term.example)
                                                        .hint_text("Prompt example")
                                                        .desired_width(f32::INFINITY),
                                                );
                                                ui.add(
                                                    egui::TextEdit::singleline(&mut term.category)
                                                        .hint_text("Category"),
                                                );
                                            },
                                        );
                                        ui.separator();
                                    });
                                }
                            });
                        if confirm && !close {
                            let (result, first) = doc.import(&mut self.kb);
                            if let Some(name) = first {
                                self.kb_dirty = true;
                                self.query = name;
                                self.last_query = "\u{0}".into();
                            }
                            self.toasts.push((result.summary("imported"), f64::NAN));
                            close = true;
                        }
                    }
                }
            }
            Overlay::AddTerm {
                name,
                def,
                aliases,
                example,
                category,
                focus,
            } => {
                let r = Rect::from_center_size(content.center(), vec2(580.0, 422.0));
                crate::canvas::float_panel(&p, r);
                let mut c = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(r.shrink(22.0))
                        .layout(egui::Layout::top_down(egui::Align::Min)),
                );
                c.label(egui::RichText::new("New note").font(theme::display(20.0)));
                c.add_space(6.0);
                c.label(
                    egui::RichText::new("Term")
                        .font(theme::body(13.))
                        .color(theme::MUTED),
                );
                let name_id = c.make_persistent_id("note-name");
                if std::mem::take(focus) {
                    c.memory_mut(|m| m.request_focus(name_id));
                }
                c.add(
                    egui::TextEdit::singleline(name)
                        .id(name_id)
                        .font(theme::body(15.0))
                        .desired_width(f32::INFINITY)
                        .margin(vec2(8.0, 6.0)),
                );
                let dup = self.kb.duplicate_of(name);
                if dup.is_some() {
                    c.label(
                        egui::RichText::new(
                            "That term or alias already exists. Choose another name.",
                        )
                        .font(theme::body(12.0))
                        .color(theme::BAD),
                    );
                }
                c.label(
                    egui::RichText::new("Definition")
                        .font(theme::body(13.))
                        .color(theme::MUTED),
                );
                c.add(
                    egui::TextEdit::multiline(def)
                        .font(theme::body(14.0))
                        .desired_rows(3)
                        .desired_width(f32::INFINITY)
                        .margin(vec2(8.0, 6.0)),
                );
                c.horizontal(|ui| {
                    ui.allocate_ui(vec2(300., 16.), |ui| {
                        ui.set_width(300.);
                        ui.label(
                            egui::RichText::new("Aliases (comma separated)")
                                .font(theme::body(13.))
                                .color(theme::MUTED),
                        );
                    });
                    ui.label(
                        egui::RichText::new("Category")
                            .font(theme::body(13.))
                            .color(theme::MUTED),
                    );
                });
                c.horizontal(|ui| {
                    ui.add(
                        egui::TextEdit::singleline(aliases)
                            .font(theme::body(14.0))
                            .desired_width(300.0)
                            .margin(vec2(8.0, 6.0)),
                    );
                    ui.add(
                        egui::TextEdit::singleline(category)
                            .hint_text("Mine")
                            .font(theme::body(14.0))
                            .desired_width(f32::INFINITY)
                            .margin(vec2(8.0, 6.0)),
                    );
                });
                c.label(
                    egui::RichText::new("Prompt example (optional)")
                        .font(theme::body(13.))
                        .color(theme::MUTED),
                );
                c.add(
                    egui::TextEdit::singleline(example)
                        .hint_text("How would you use this term?")
                        .desired_width(f32::INFINITY)
                        .margin(vec2(8., 6.)),
                );
                c.add_space(8.0);
                let save_key = ctx.input(|i| i.key_pressed(Key::Enter) && i.modifiers.ctrl);
                let save_btn = c.horizontal(|ui| {
                    let b = ui.add(
                        egui::Button::new(
                            egui::RichText::new("Save note   Ctrl+Enter")
                                .font(theme::display(13.0))
                                .color(theme::BG),
                        )
                        .fill(theme::ACCENT),
                    );
                    ui.label(
                        egui::RichText::new("Esc cancels · Wikipedia lookup on the next update")
                            .font(theme::body(11.5))
                            .color(theme::FAINT),
                    );
                    b.clicked()
                });
                if (save_key || save_btn.inner) && dup.is_none() {
                    let al: Vec<String> = aliases
                        .split(',')
                        .map(|s| s.trim().to_string())
                        .filter(|s| !s.is_empty())
                        .collect();
                    let (nm, df, ct) = (name.clone(), def.clone(), category.clone());
                    match self.kb.add_user_entry(&nm, &df, &ct, al, example) {
                        Ok(id) => {
                            self.kb_dirty = true;
                            self.query = nm.clone();
                            self.last_query = "\u{0}".into();
                            self.kb.touch_recent(&id);
                            self.toasts.push((format!("Added “{nm}”"), f64::NAN));
                            close = true;
                        }
                        Err(e) => self.toasts.push((e, f64::NAN)),
                    }
                }
            }
            Overlay::Updates { sel } => {
                let pending = self.kb.user.pending.clone();
                let n = pending.len();
                let (down, up, a, x, shift_a, r_key) = ctx.input_mut(|i| {
                    // Shift+A first: egui's matching ignores extra Shift, so plain A would swallow it.
                    let shift_a = i.consume_key(Modifiers::SHIFT, Key::A);
                    (
                        i.consume_key(Modifiers::NONE, Key::ArrowDown),
                        i.consume_key(Modifiers::NONE, Key::ArrowUp),
                        !shift_a && i.consume_key(Modifiers::NONE, Key::A),
                        i.consume_key(Modifiers::NONE, Key::X)
                            || i.consume_key(Modifiers::NONE, Key::Delete),
                        shift_a,
                        i.consume_key(Modifiers::CTRL, Key::R),
                    )
                });
                if n > 0 {
                    if down {
                        *sel = (*sel + 1).min(n - 1);
                    }
                    if up {
                        *sel = sel.saturating_sub(1);
                    }
                    *sel = (*sel).min(n - 1);
                }
                let r = content.shrink2(vec2(48.0, 26.0));
                crate::canvas::float_panel(&p, r);
                p.text(
                    r.min + vec2(22.0, 18.0),
                    Align2::LEFT_TOP,
                    "Knowledge updates",
                    theme::display(22.0),
                    theme::TEXT,
                );
                let interval = if self.cfg.updates_enabled {
                    format!("every {} days", self.cfg.update_interval_days)
                } else {
                    "automatic updates off".into()
                };
                let status = if self.update_job.is_some() {
                    self.update_note.clone()
                } else {
                    format!(
                        "Source: en.wikipedia.org (CC BY-SA 4.0) · {interval} · last check {}",
                        util::ago(self.kb.user.checked.values().copied().max().unwrap_or(0))
                    )
                };
                p.text(
                    r.min + vec2(22.0, 50.0),
                    Align2::LEFT_TOP,
                    status,
                    theme::body(12.0),
                    theme::FAINT,
                );
                p.text(
                    r.right_top() + vec2(-22.0, 24.0),
                    Align2::RIGHT_TOP,
                    "A accept · X reject · Shift+A accept all · Ctrl+R check now · Esc close",
                    theme::mono(11.0),
                    theme::MUTED,
                );
                let body = Rect::from_min_max(r.min + vec2(14.0, 80.0), r.max - vec2(14.0, 14.0));
                if n == 0 {
                    p.text(
                        body.center() - vec2(0.0, 20.0),
                        Align2::CENTER_CENTER,
                        "Nothing to review",
                        theme::display(18.0),
                        theme::MUTED,
                    );
                    p.text(
                        body.center() + vec2(0.0, 10.0),
                        Align2::CENTER_CENTER,
                        "New or changed reference text appears here before QuickT uses it.",
                        theme::body(13.0),
                        theme::FAINT,
                    );
                } else {
                    let lw = 260.0;
                    let mut lc = ui.new_child(
                        egui::UiBuilder::new()
                            .max_rect(Rect::from_min_max(
                                body.min,
                                pos2(body.min.x + lw, body.max.y),
                            ))
                            .layout(egui::Layout::top_down(egui::Align::Min)),
                    );
                    egui::ScrollArea::vertical()
                        .id_salt("upd-list")
                        .auto_shrink([false, false])
                        .show(&mut lc, |ui| {
                            for (i, pd) in pending.iter().enumerate() {
                                let (rr, resp) =
                                    ui.allocate_exact_size(vec2(lw - 8.0, 44.0), Sense::click());
                                if i == *sel {
                                    ui.painter().rect_filled(rr, 8, theme::RAISED);
                                }
                                ui.painter().text(
                                    rr.min + vec2(10.0, 7.0),
                                    Align2::LEFT_TOP,
                                    &pd.entry_name,
                                    theme::display(14.0),
                                    theme::TEXT,
                                );
                                ui.painter().text(
                                    rr.min + vec2(10.0, 26.0),
                                    Align2::LEFT_TOP,
                                    if pd.previous.is_some() {
                                        "changed"
                                    } else {
                                        "new reference"
                                    },
                                    theme::mono(10.5),
                                    if pd.previous.is_some() {
                                        theme::ACCENT
                                    } else {
                                        theme::GOOD
                                    },
                                );
                                if resp.clicked() {
                                    *sel = i;
                                }
                            }
                        });
                    let pd = &pending[*sel];
                    let dr = Rect::from_min_max(pos2(body.min.x + lw + 14.0, body.min.y), body.max);
                    let mut dc = ui.new_child(
                        egui::UiBuilder::new()
                            .max_rect(dr)
                            .layout(egui::Layout::top_down(egui::Align::Min)),
                    );
                    let mut acc = false;
                    let mut rej = false;
                    egui::ScrollArea::vertical()
                        .id_salt(("upd-detail", *sel))
                        .auto_shrink([false, false])
                        .show(&mut dc, |ui| {
                            ui.label(
                                egui::RichText::new(&pd.entry_name).font(theme::display(20.0)),
                            );
                            ui.label(
                                egui::RichText::new("PROPOSED")
                                    .font(theme::mono(10.5))
                                    .color(theme::GOOD),
                            );
                            ui.add(
                                egui::Label::new(
                                    egui::RichText::new(&pd.extract.text).font(theme::body(14.0)),
                                )
                                .wrap(),
                            );
                            ui.label(
                                egui::RichText::new(format!(
                                    "↗ {} · revision {}",
                                    pd.extract.citation.short(),
                                    pd.extract.revision
                                ))
                                .font(theme::mono(11.0))
                                .color(theme::ACCENT),
                            );
                            if let Some(prev) = &pd.previous {
                                ui.add_space(8.0);
                                ui.label(
                                    egui::RichText::new("CURRENT")
                                        .font(theme::mono(10.5))
                                        .color(theme::FAINT),
                                );
                                ui.add(
                                    egui::Label::new(
                                        egui::RichText::new(prev)
                                            .font(theme::body(13.0))
                                            .color(theme::MUTED),
                                    )
                                    .wrap(),
                                );
                            }
                            ui.add_space(10.0);
                            ui.horizontal(|ui| {
                                acc = ui
                                    .add(
                                        egui::Button::new(
                                            egui::RichText::new("Accept  A")
                                                .font(theme::display(13.0))
                                                .color(theme::BG),
                                        )
                                        .fill(theme::ACCENT),
                                    )
                                    .clicked();
                                rej = ui
                                    .add(egui::Button::new(
                                        egui::RichText::new("Reject  X").font(theme::display(13.0)),
                                    ))
                                    .clicked();
                            });
                        });
                    if acc || a {
                        self.kb.accept(*sel);
                        self.kb_dirty = true;
                    } else if rej || x {
                        self.kb.reject(*sel);
                        self.kb_dirty = true;
                    }
                    if shift_a {
                        let k = self.kb.user.pending.len();
                        for _ in 0..k {
                            self.kb.accept(0);
                        }
                        self.kb_dirty = true;
                        self.toasts
                            .push((format!("Accepted {k} updates"), f64::NAN));
                    }
                }
                if r_key {
                    run = Some(Cmd::CheckNow);
                }
                if blocker.clicked() {
                    close = true;
                }
            }
        }
        if close {
            self.overlay = Overlay::None;
            self.focus_search = true;
        }
        if let Some(c) = run {
            self.run_cmd(c, &ctx);
        }
    }

    fn tick_toasts(&mut self, ctx: &egui::Context, now: f64) {
        for t in self.toasts.iter_mut() {
            if t.1.is_nan() {
                t.1 = now + 3.2;
            }
        }
        self.toasts.retain(|t| t.1 > now);
        // Only the newest toast is shown; it replaces older ones instead of stacking.
        if self.toasts.len() > 1 {
            self.toasts.drain(..self.toasts.len() - 1);
        }
        if !self.toasts.is_empty() {
            ctx.request_repaint_after(std::time::Duration::from_millis(60));
        }
    }

    fn reload_config_if_changed(&mut self, now: f64) {
        if now - self.cfg_checked < 1.0 {
            return;
        }
        self.cfg_checked = now;
        let m = std::fs::metadata(self.paths.config_file())
            .and_then(|m| m.modified())
            .ok();
        if m != self.cfg_mtime {
            self.cfg_mtime = m;
            let cfg = Config::load_or_create(&self.paths.config_file());
            let warns = cfg.warnings.clone();
            self.cfg = cfg;
            self.toast(if warns.is_empty() {
                "Settings reloaded".to_string()
            } else {
                format!(
                    "Settings reloaded with {} problem(s): {}",
                    warns.len(),
                    warns[0]
                )
            });
        }
    }

    /// Small state query used by scripted tests.
    pub fn probe(&self, key: &str) -> String {
        match key {
            "mode" => format!("{:?}", self.mode),
            "window_size" => self
                .ui_state
                .window
                .map_or_else(String::new, |[w, h]| format!("{w}x{h}")),
            "top" => self
                .rows
                .first()
                .map(|r| self.row_name(*r))
                .unwrap_or_default(),
            "all" => self
                .rows
                .iter()
                .map(|r| self.row_name(*r))
                .collect::<Vec<_>>()
                .join(", "),
            "top5" => self
                .rows
                .iter()
                .take(5)
                .map(|r| self.row_name(*r))
                .collect::<Vec<_>>()
                .join(", "),
            "reference" => self
                .selected_entry()
                .and_then(|i| self.kb.reference(&self.kb.entries[i].id))
                .map(|x| x.citation.title.clone())
                .unwrap_or_else(|| "none".into()),
            "selected" => self
                .rows
                .get(self.sel)
                .map(|r| self.row_name(*r))
                .unwrap_or_default(),
            "rows" => self.rows.len().to_string(),
            "shapes" => self.sketch.doc.shapes.len().to_string(),
            "shape_kinds" => self
                .sketch
                .doc
                .shapes
                .iter()
                .map(|s| format!("{:?}", s.kind))
                .collect::<Vec<_>>()
                .join(","),
            "tool" => format!("{:?}", self.sketch.doc.tool),
            "color" => self.sketch.doc.color.to_string(),
            "refs" => self.board.doc.items.len().to_string(),
            key if key.starts_with("board_") => self.board.probe(key),
            "pinned" => self
                .prompt
                .draft()
                .map(|d| d.pinned.join(","))
                .unwrap_or_default(),
            "prompt_view" => format!("{:?}", self.prompt.doc.view),
            "drafts" => self.prompt.doc.drafts.len().to_string(),
            "template" => self
                .prompt
                .draft()
                .map(|d| d.template.clone())
                .unwrap_or_default(),
            "sections" => self.prompt.probe_sections(),
            "freeform" => self
                .prompt
                .draft()
                .map(|d| d.freeform.clone())
                .unwrap_or_default(),
            "findings" => self.prompt.probe_findings(&self.board),
            "compiled" => {
                self.prompt
                    .clipboard_markdown(&self.kb, &self.sketch.doc.shapes, &self.board)
            }
            "prompt_refs" => self
                .prompt
                .draft()
                .map(|d| d.refs.len().to_string())
                .unwrap_or_default(),
            "prompt_overlay" => format!("{:?}", self.prompt.overlay),
            "active_section" => self
                .prompt
                .active
                .and_then(|u| {
                    self.prompt
                        .draft()?
                        .sections
                        .iter()
                        .find(|s| s.uid == u)
                        .map(|s| s.title.clone())
                })
                .unwrap_or_default(),
            "term_query" => self.prompt.term_query.clone(),
            "custom_templates" => self
                .prompt
                .doc
                .custom_templates
                .iter()
                .map(|t| t.name.clone())
                .collect::<Vec<_>>()
                .join(","),
            "pending" => self.kb.user.pending.len().to_string(),
            "overlay" => match self.overlay {
                Overlay::None => "none",
                Overlay::Actions { .. } => "actions",
                Overlay::Updates { .. } => "updates",
                Overlay::AddTerm { .. } => "addterm",
                Overlay::Help => "help",
                Overlay::Import(_) => "import",
            }
            .into(),
            "import_preview" => match &self.overlay {
                Overlay::Import(ImportState::Preview(doc)) => doc.terms.len().to_string(),
                _ => String::new(),
            },
            "import_error" => match &self.overlay {
                Overlay::Import(ImportState::Error(e)) => e.clone(),
                _ => String::new(),
            },
            "import_summary" => match &self.overlay {
                Overlay::Import(ImportState::Preview(doc)) => {
                    doc.preview(&self.kb).summary("ready")
                }
                _ => String::new(),
            },
            "term_source" | "term_definition" | "term_example" | "term_category" => self
                .selected_entry()
                .map(|i| {
                    let entry = &self.kb.entries[i];
                    match key {
                        "term_source" => entry
                            .citations
                            .iter()
                            .map(|c| c.short())
                            .collect::<Vec<_>>()
                            .join(", "),
                        "term_definition" => entry.def.clone(),
                        "term_example" => entry.say.clone(),
                        _ => entry.category.clone(),
                    }
                })
                .unwrap_or_default(),
            "semantic" => self.semantic_ready().to_string(),
            "entries" => self.kb.entries.len().to_string(),
            "brief_title" => self
                .prompt
                .draft()
                .map(|d| d.title.clone())
                .unwrap_or_default(),
            "toast" => self.toasts.last().map(|t| t.0.clone()).unwrap_or_default(),
            "query" => self.query.clone(),
            "text" => self
                .sketch
                .doc
                .shapes
                .iter()
                .map(|s| s.text.clone())
                .collect::<Vec<_>>()
                .join("|"),
            "search_us" => self.last_search_us.to_string(),
            "last_export" => self.last_export.clone(),
            "update_note" => self.update_note.clone(),
            "updating" => self.update_job.is_some().to_string(),
            "accepted" => self.kb.user.accepted.len().to_string(),
            "busy" => self.board.busy.to_string(),
            "selected_ref" => self
                .board
                .selected_item()
                .map(|r| {
                    format!(
                        "{}|{}|{}|{}",
                        r.title,
                        r.borrow,
                        r.avoid,
                        self.board.is_attached(r.id)
                    )
                })
                .unwrap_or_default(),
            "user_terms" => self
                .kb
                .user
                .entries
                .iter()
                .map(|e| e.name.clone())
                .collect::<Vec<_>>()
                .join(","),
            "keys_draw" => self.cfg.label("tool.draw"),
            "sel_count" => self.sketch.selection.len().to_string(),
            "bounds" => {
                let b = self
                    .sketch
                    .doc
                    .shapes
                    .iter()
                    .fold(egui::Rect::NOTHING, |r, s| r.union(s.bounds()));
                format!(
                    "{:.0},{:.0},{:.0},{:.0}",
                    b.min.x, b.min.y, b.max.x, b.max.y
                )
            }
            "rect_size" => self
                .sketch
                .doc
                .shapes
                .iter()
                .find(|s| s.kind == crate::sketch::Kind::Rect)
                .map(|s| {
                    let b = s.bounds();
                    format!("{:.0}x{:.0}", b.width(), b.height())
                })
                .unwrap_or_default(),
            "first_shape" => self
                .sketch
                .doc
                .shapes
                .first()
                .map(|s| {
                    format!(
                        "{:?} c{} s{} f{} {:.0},{:.0}",
                        s.kind, s.color, s.size, s.fill, s.pts[0][0], s.pts[0][1]
                    )
                })
                .unwrap_or_default(),
            _ => format!("?{key}"),
        }
    }

    fn row_name(&self, r: Row) -> String {
        match r {
            Row::Entry(i) => self.kb.entries[i].name.clone(),
            Row::Command(c) => COMMANDS[c].1.to_string(),
            Row::AddTerm => "+add".into(),
        }
    }
}

impl eframe::App for App {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        [0.0, 0.0, 0.0, 0.0]
    }

    fn raw_input_hook(&mut self, _ctx: &egui::Context, raw: &mut egui::RawInput) {
        if let Some(r) = &mut self.runner {
            r.inject(raw);
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        let t0 = Instant::now();
        // Full CPU cost of the previous frame (ui + tessellation + paint submission).
        if let Some(cpu) = frame.info().cpu_usage {
            self.frame_cpu_ms.push(cpu * 1000.0);
        }
        let ctx = ui.ctx().clone();
        let now = ctx.input(|i| i.time);
        if self.first_frame_ms.is_none() {
            self.first_frame_ms = Some(self.started.elapsed().as_secs_f64() * 1000.0);
            self.maybe_start_updates(&ctx, false);
        }
        while let Ok(cmd) = self.ipc.try_recv() {
            match cmd {
                AppCmd::Close => self.close(&ctx),
            }
        }
        self.focused.store(
            ctx.input(|i| i.viewport().focused.unwrap_or(i.focused)),
            Ordering::Relaxed,
        );
        self.poll_embed();
        self.poll_updates();
        self.reload_config_if_changed(now);

        let full = ui.max_rect();
        let painter = ui.painter();
        painter.rect_filled(full, WIN_R, theme::BG);
        let top = Rect::from_min_size(full.min, vec2(full.width(), TOP_H));
        let foot = Rect::from_min_max(pos2(full.min.x, full.max.y - FOOT_H), full.max);
        let content = Rect::from_min_max(pos2(full.min.x, top.max.y), pos2(full.max.x, foot.min.y));

        let kf = KeyFrame::capture(&ctx);
        self.global_keys(&ctx, &kf);
        let overlay_open = !matches!(self.overlay, Overlay::None);
        if !overlay_open {
            let cfg = self.cfg.clone();
            match self.mode {
                Mode::Lookup => {
                    if kf.hit_global(&cfg, "kb.copy_def") {
                        self.copy_selected(true);
                    }
                    if kf.hit_global(&cfg, "kb.pin") {
                        self.run_cmd(Cmd::Pin, &ctx);
                    }
                    if kf.hit_global(&cfg, "kb.open_source") {
                        self.run_cmd(Cmd::OpenSource, &ctx);
                    }
                }
                Mode::Sketch => self.sketch.handle_keys(&kf, &cfg),
                Mode::Board => {
                    let mut kf = kf;
                    kf.text_focus = ctx.text_edit_focused();
                    if !kf.text_focus && !egui::Popup::is_any_open(&ctx) {
                        // Winit delivers the standard clipboard chord as Copy, not a key press.
                        let native_copy = cfg.bindings("board.copy").iter().any(|binding| {
                            binding.key == Key::C && binding.ctrl && !binding.alt && !binding.shift
                        }) && ctx
                            .input(|i| i.events.contains(&egui::Event::Copy));
                        if native_copy || crate::config::take(&ctx, &cfg, "board.copy") {
                            self.run_cmd(Cmd::CopyRef, &ctx);
                        }
                    }
                    self.board.handle_keys(&ctx, &kf, &cfg);
                }
                Mode::Prompt => {
                    if !self.prompt.has_overlay()
                        && crate::config::take(&ctx, &cfg, "prompt.review")
                    {
                        self.run_cmd(Cmd::CopyReview, &ctx);
                    }
                    self.prompt.handle_keys(&ctx, &cfg);
                }
            }
        }

        self.board.attached = self
            .prompt
            .draft()
            .map(|d| d.refs.clone())
            .unwrap_or_default();
        if self.mode == Mode::Prompt && self.last_mode != Some(Mode::Prompt) {
            self.prompt.on_enter();
        }
        self.last_mode = Some(self.mode);
        self.top_bar(ui, top);
        let mut content_ui = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(content)
                .layout(egui::Layout::top_down(egui::Align::Min)),
        );
        content_ui.set_clip_rect(content);
        let cfg = self.cfg.clone();
        match self.mode {
            Mode::Lookup => self.lookup(&mut content_ui, content),
            Mode::Sketch => self.sketch.ui(&mut content_ui, content, &cfg),
            Mode::Board => self.board.ui(&mut content_ui, content, &cfg),
            Mode::Prompt => {
                let kb = &self.kb;
                let embed = &self.embed;
                let search = |q: &str, n: usize| -> Vec<usize> {
                    let v = match embed {
                        EmbedState::Ready(e) if !q.trim().is_empty() => Some(e.encode(q.trim())),
                        _ => None,
                    };
                    kb.index
                        .search(q, v.as_deref(), n)
                        .into_iter()
                        .map(|h| h.idx)
                        .collect()
                };
                let act = self.prompt.ui(
                    &mut content_ui,
                    content,
                    kb,
                    &self.sketch,
                    &mut self.board,
                    &cfg,
                    &search,
                );
                match act {
                    PromptAction::None => {}
                    PromptAction::CopyMd => self.run_cmd(Cmd::CopyBrief, &ctx),
                    PromptAction::CopySketch => self.run_cmd(Cmd::CopySketch, &ctx),
                    PromptAction::CopyReview => self.run_cmd(Cmd::CopyReview, &ctx),
                    PromptAction::Export(dir) => {
                        match self.prompt.export(
                            &dir,
                            &self.kb,
                            &self.sketch.doc.shapes,
                            &self.board,
                        ) {
                            Ok(out) => {
                                self.last_export = out.to_string_lossy().to_string();
                                let line = format!(
                                    "Read the prompt at {}/prompt.md and look at the images next to it (sketch.png, refs/) before you start.",
                                    out.display()
                                );
                                let _ = clip::copy_text(&line);
                                self.toast(format!(
                                    "Exported to {} — agent instruction copied",
                                    out.display()
                                ));
                            }
                            Err(e) => self.toast(format!("Export failed: {e}")),
                        }
                    }
                }
            }
        }
        if let Some(id) = self.board.attach_toggled.take() {
            self.prompt.toggle_ref(id);
        }
        // New references join the prompt you're working on (like pinning a term); detach with Ctrl+B.
        for id in std::mem::take(&mut self.board.imported) {
            if let Some(d) = self.prompt.doc.current_mut()
                && !d.refs.contains(&id)
            {
                d.refs.push(id);
                self.prompt.touch();
            }
        }
        for d in std::mem::take(&mut self.prompt.deleted) {
            if let Err(e) = util::snapshot_json(&self.paths, "draft", &d) {
                self.toast(format!("Could not keep a copy of the deleted draft: {e}"));
            }
        }
        if let Some(before) = self.sketch.cleared.take()
            && let Err(e) = util::snapshot_json(&self.paths, "sketch", &before)
        {
            self.toast(format!("Could not keep a copy of the cleared sketch: {e}"));
        }
        for t in [
            self.sketch.toast.take(),
            self.board.toast.take(),
            self.prompt.toast.take(),
        ]
        .into_iter()
        .flatten()
        {
            self.toast(t);
        }
        self.overlay_ui(&mut content_ui, content);
        if let Some(c) = self.take_pending() {
            self.run_cmd(c, &ctx);
        }
        self.tick_toasts(&ctx, now);
        self.footer(ui, foot);
        self.window_chrome(ui, full);
        ui.painter().rect_stroke(
            full,
            WIN_R,
            Stroke::new(1.0, theme::LINE_STRONG),
            egui::StrokeKind::Inside,
        );

        // Autosave shortly after changes settle (not mid-drag).
        if self.any_dirty() {
            if self.last_change == 0.0 {
                self.last_change = now;
            }
            let dragging = ctx.input(|i| i.pointer.any_down());
            if now - self.last_change > 0.6 && !dragging {
                self.save_all();
                self.last_change = 0.0;
            } else {
                ctx.request_repaint_after(std::time::Duration::from_millis(300));
            }
        }
        if let Some(size) = ctx.input(|i| i.viewport().inner_rect.map(|r| r.size())) {
            let s = [size.x.round(), size.y.round()];
            if self.ui_state.window != Some(s) && s[0] > 200.0 {
                self.ui_state.window = Some(s);
            }
        }
        self.was_typing = if self.mode == Mode::Board {
            ctx.text_edit_focused()
        } else {
            ctx.egui_wants_keyboard_input()
        };
        self.frame_ms.push(t0.elapsed().as_secs_f32() * 1000.0);
        if self.runner.is_some() {
            let mut r = self.runner.take().unwrap();
            r.after_frame(self, &ctx);
            self.runner = Some(r);
        }
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.save_all();
        if let Some(job) = &self.update_job {
            job.cancel.store(true, Ordering::Relaxed);
        }
    }
}
