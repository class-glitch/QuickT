//! Reference board: free-form, PureRef-like. Paste / drop / link images; every item keeps its
//! source for attribution and carries "borrow / avoid" notes for the brief.
use crate::canvas::{self, Camera};
use crate::config::{Config, KeyFrame};
use crate::theme;
use crate::util::{self, Paths};
use eframe::egui::{
    self, Align2, Color32, ColorImage, CursorIcon, Pos2, Rect, Sense, Stroke, TextureHandle, pos2,
    vec2,
};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};

mod library;

pub const MAX_BYTES: u64 = 40 * 1024 * 1024;
pub const THUMB: u32 = 1024;

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum SourceKind {
    File,
    Url,
    Clipboard,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct RefItem {
    pub id: u64,
    pub file: String,
    pub pos: [f32; 2],
    pub w: f32,
    pub h: f32,
    pub px: [u32; 2],
    pub kind: SourceKind,
    pub source: String,
    pub title: String,
    pub added: u64,
    #[serde(default)]
    pub borrow: String,
    #[serde(default)]
    pub avoid: String,
    #[serde(default = "yes")]
    pub in_brief: bool,
    #[serde(default)]
    pub folder_id: Option<u64>,
    #[serde(default)]
    pub pinned: bool,
    #[serde(default)]
    pub tags: Vec<String>,
}
fn yes() -> bool {
    true
}

impl RefItem {
    pub fn rect(&self) -> Rect {
        Rect::from_min_size(pos2(self.pos[0], self.pos[1]), vec2(self.w, self.h))
    }
    pub fn attribution(&self) -> String {
        match self.kind {
            SourceKind::Url => self.source.clone(),
            SourceKind::File => format!("file: {}", self.source),
            SourceKind::Clipboard => {
                format!("pasted from clipboard {}", util::date_string(self.added))
            }
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub enum BoardView {
    Grid,
    Carousel,
    #[default]
    Canvas,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
enum BoardSort {
    Newest,
    Name,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct Folder {
    id: u64,
    parent: Option<u64>,
    name: String,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Scope {
    #[default]
    All,
    Pinned,
    Recent,
    Unfiled,
    Folder(u64),
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct BoardDoc {
    #[serde(default = "one")]
    pub v: u32,
    pub items: Vec<RefItem>,
    pub next_id: u64,
    pub camera: Camera,
    #[serde(default)]
    pub view: BoardView,
    #[serde(default)]
    folders: Vec<Folder>,
    #[serde(default)]
    sort: Option<BoardSort>,
    #[serde(default)]
    recent_sort: Option<BoardSort>,
    #[serde(default)]
    recent: Vec<u64>,
}
fn one() -> u32 {
    1
}
impl Default for BoardDoc {
    fn default() -> Self {
        BoardDoc {
            v: 1,
            items: Vec::new(),
            next_id: 1,
            camera: Camera::default(),
            view: BoardView::Grid,
            folders: Vec::new(),
            sort: None,
            recent_sort: None,
            recent: Vec::new(),
        }
    }
}

impl BoardDoc {
    fn folder_path(&self, mut id: u64) -> Option<Vec<&str>> {
        let mut names = Vec::new();
        for _ in 0..self.folders.len() {
            let folder = self.folders.iter().find(|f| f.id == id)?;
            names.push(folder.name.as_str());
            match folder.parent {
                Some(parent) => id = parent,
                None => {
                    names.reverse();
                    return Some(names);
                }
            }
        }
        None
    }

    fn validate_folder_name(
        &self,
        parent: Option<u64>,
        except: Option<u64>,
        name: &str,
    ) -> Result<(), &'static str> {
        if name.is_empty() {
            return Err("Enter a folder name");
        }
        let key = name.to_lowercase();
        if self
            .folders
            .iter()
            .any(|f| f.parent == parent && Some(f.id) != except && f.name.to_lowercase() == key)
        {
            return Err("A folder with that name already exists here");
        }
        Ok(())
    }

    fn create_folder(&mut self, parent: Option<u64>, name: &str) -> Result<u64, &'static str> {
        if parent.is_some_and(|id| self.folder_path(id).is_none()) {
            return Err("Folder not found");
        }
        let name = name.trim();
        self.validate_folder_name(parent, None, name)?;
        let id = self
            .folders
            .iter()
            .map(|f| f.id)
            .max()
            .unwrap_or(0)
            .checked_add(1)
            .ok_or("No more folder IDs available")?;
        self.folders.push(Folder {
            id,
            parent,
            name: name.into(),
        });
        Ok(id)
    }

    fn rename_folder(&mut self, id: u64, name: &str) -> Result<(), &'static str> {
        let idx = self
            .folders
            .iter()
            .position(|f| f.id == id)
            .ok_or("Folder not found")?;
        let name = name.trim();
        self.validate_folder_name(self.folders[idx].parent, Some(id), name)?;
        self.folders[idx].name = name.into();
        Ok(())
    }

    fn move_reference(&mut self, id: u64, folder: Option<u64>) -> Result<(), &'static str> {
        if folder.is_some_and(|id| self.folder_path(id).is_none()) {
            return Err("Folder not found");
        }
        let item = self
            .items
            .iter_mut()
            .find(|i| i.id == id)
            .ok_or("Reference not found")?;
        item.folder_id = folder;
        Ok(())
    }

    fn record_recent(&mut self, id: u64) -> bool {
        if !self.items.iter().any(|i| i.id == id) {
            return false;
        }
        let mut recent = vec![id];
        for &other in &self.recent {
            if recent.len() == 20 {
                break;
            }
            if !recent.contains(&other) && self.items.iter().any(|i| i.id == other) {
                recent.push(other);
            }
        }
        if recent == self.recent {
            return false;
        }
        self.recent = recent;
        true
    }

    fn sort_for(&self, scope: Scope) -> Option<BoardSort> {
        if scope == Scope::Recent {
            self.recent_sort
        } else {
            self.sort
        }
    }

    fn results(&self, scope: Scope, query: &str) -> Vec<u64> {
        let query = query.trim().to_lowercase();
        let mut items: Vec<_> = self
            .items
            .iter()
            .filter(|item| {
                let path = || item.folder_id.and_then(|id| self.folder_path(id));
                let in_scope = match scope {
                    Scope::All => true,
                    Scope::Pinned => item.pinned,
                    Scope::Recent => self.recent.contains(&item.id),
                    Scope::Unfiled => path().is_none(),
                    Scope::Folder(id) => item.folder_id == Some(id) && path().is_some(),
                };
                in_scope
                    && (query.is_empty()
                        || item.title.to_lowercase().contains(&query)
                        || item.file.to_lowercase().contains(&query)
                        || (item.kind == SourceKind::File
                            && Path::new(&item.source).file_name().is_some_and(|name| {
                                name.to_string_lossy().to_lowercase().contains(&query)
                            }))
                        || item
                            .tags
                            .iter()
                            .any(|tag| tag.to_lowercase().contains(&query))
                        || path().is_some_and(|path| {
                            path.iter().any(|name| name.to_lowercase().contains(&query))
                        }))
            })
            .collect();
        match self.sort_for(scope) {
            Some(BoardSort::Name) => {
                items.sort_by_cached_key(|item| (item.title.to_lowercase(), item.id))
            }
            None if scope == Scope::Recent => {
                items.sort_by_key(|item| self.recent.iter().position(|&id| id == item.id))
            }
            _ => items.sort_by_key(|item| (std::cmp::Reverse(item.added), item.id)),
        }
        items.into_iter().map(|item| item.id).collect()
    }
}

enum Tex {
    Loading,
    Ready(TextureHandle),
    Failed,
}

enum Job {
    Thumb {
        id: u64,
        src: PathBuf,
        cache: PathBuf,
    },
}
enum Done {
    Thumb {
        id: u64,
        img: Option<ColorImage>,
    },
    Imported {
        result: Result<Imported, String>,
        placement: ImportPlacement,
    },
    Copied(Result<(), String>),
}

#[derive(Clone, Copy)]
struct ImportPlacement {
    at: Pos2,
    folder: Option<u64>,
    canvas: bool,
}

pub struct Imported {
    pub file: String,
    pub px: [u32; 2],
    pub kind: SourceKind,
    pub source: String,
    pub title: String,
}

enum Drag {
    None,
    Move { last: Pos2 },
    Resize { anchor: Pos2, aspect: f32 },
    Pan,
}

pub struct Board {
    pub doc: BoardDoc,
    paths: Paths,
    tex: HashMap<u64, Tex>,
    jobs: Sender<Job>,
    done_tx: Sender<Done>,
    done_rx: Receiver<Done>,
    pub selected: Option<u64>,
    library: library::Library,
    undo: Vec<Vec<RefItem>>,
    redo: Vec<Vec<RefItem>>,
    drag: Drag,
    pub dirty: bool,
    pub toast: Option<String>,
    pub busy: usize,
    copy_pending: bool,
    import_serial: u64,
    pub last_rect: Rect,
    paste_offset: f32,
    pub focus_notes: bool,
    /// Reference ids attached to the current prompt (owned by the prompt draft, mirrored here).
    pub attached: Vec<u64>,
    /// Set when the user toggled attachment on the board; the app writes it back to the draft.
    pub attach_toggled: Option<u64>,
    /// Newly imported reference ids (the app attaches them to the current prompt).
    pub imported: Vec<u64>,
}

impl Board {
    pub fn new(doc: BoardDoc, paths: Paths, ctx: egui::Context) -> Board {
        let (jobs, job_rx) = channel::<Job>();
        let (done_tx, done_rx) = channel::<Done>();
        let tx = done_tx.clone();
        std::thread::Builder::new()
            .name("quickt-thumbs".into())
            .spawn(move || {
                while let Ok(job) = job_rx.recv() {
                    match job {
                        Job::Thumb { id, src, cache } => {
                            let img = load_thumb(&src, &cache);
                            let _ = tx.send(Done::Thumb { id, img });
                            util::release_memory();
                            ctx.request_repaint();
                        }
                    }
                }
            })
            .expect("thumb thread");
        Board {
            doc,
            paths,
            tex: HashMap::new(),
            jobs,
            done_tx,
            done_rx,
            selected: None,
            library: library::Library::default(),
            undo: Vec::new(),
            redo: Vec::new(),
            drag: Drag::None,
            dirty: false,
            toast: None,
            busy: 0,
            copy_pending: false,
            import_serial: 0,
            last_rect: Rect::NOTHING,
            paste_offset: 0.0,
            focus_notes: false,
            attached: Vec::new(),
            attach_toggled: None,
            imported: Vec::new(),
        }
    }

    pub fn checkpoint(&mut self) {
        self.undo.push(self.doc.items.clone());
        if self.undo.len() > 100 {
            self.undo.remove(0);
        }
        self.redo.clear();
        self.dirty = true;
    }
    pub fn undo(&mut self) {
        if let Some(prev) = self.undo.pop() {
            self.clear_item_edit();
            self.redo.push(std::mem::replace(&mut self.doc.items, prev));
            self.dirty = true;
        }
    }
    pub fn redo(&mut self) {
        if let Some(next) = self.redo.pop() {
            self.clear_item_edit();
            self.undo.push(std::mem::replace(&mut self.doc.items, next));
            self.dirty = true;
        }
    }

    pub fn probe(&self, key: &str) -> String {
        let ids = |list: &[u64]| {
            list.iter()
                .map(u64::to_string)
                .collect::<Vec<_>>()
                .join(",")
        };
        match key {
            "board_view" => format!("{:?}", self.doc.view),
            "board_preview" => self
                .library
                .preview
                .map_or_else(String::new, |id| id.to_string()),
            "board_order" => ids(&self.library_results()),
            "board_focus" => self
                .selected_item()
                .map_or_else(String::new, |it| it.id.to_string()),
            "board_scope" => match self.library.scope {
                Scope::Folder(id) => self.doc.folder_path(id).unwrap_or_default().join(" / "),
                scope => format!("{scope:?}"),
            },
            "board_query" => self.library.query.clone(),
            "board_recent" => ids(&self.doc.recent),
            "board_pinned" => ids(&self
                .doc
                .items
                .iter()
                .filter(|it| it.pinned)
                .map(|it| it.id)
                .collect::<Vec<_>>()),
            "board_camera" => {
                let c = self.doc.camera;
                format!("{},{},{}", c.x, c.y, c.zoom)
            }
            _ => format!("?{key}"),
        }
    }

    pub fn selected_item(&self) -> Option<&RefItem> {
        self.selected
            .and_then(|id| self.doc.items.iter().find(|i| i.id == id))
    }

    fn actionable_selection(&self) -> Option<u64> {
        let id = self.selected?;
        let visible = if self.is_canvas() {
            self.selected_item().is_some()
        } else {
            self.library_results().contains(&id)
        };
        visible.then_some(id)
    }

    fn drop_point(&self, ptr: Option<Pos2>) -> Pos2 {
        let cam = self.doc.camera;
        match ptr {
            Some(p) if self.last_rect.contains(p) => cam.to_world(self.last_rect.min, p),
            _ => cam.to_world(self.last_rect.min, self.last_rect.center()),
        }
    }

    fn import_placement(&self, at: Pos2) -> ImportPlacement {
        let canvas = self.is_canvas();
        let folder = match self.library.scope {
            Scope::Folder(id) if !canvas => Some(id),
            _ => None,
        };
        ImportPlacement { at, folder, canvas }
    }

    fn import_serial(&mut self) -> u64 {
        self.import_serial += 1;
        self.doc.next_id + self.import_serial + 1000
    }

    fn add_item(&mut self, imp: Imported, placement: ImportPlacement) {
        let at = placement.at;
        self.checkpoint();
        let id = self.doc.next_id;
        self.doc.next_id += 1;
        self.imported.push(id);
        let longest = 360.0;
        let (pw, ph) = (imp.px[0].max(1) as f32, imp.px[1].max(1) as f32);
        let s = longest / pw.max(ph);
        let (w, h) = (pw * s, ph * s);
        let off = self.paste_offset;
        self.paste_offset = (self.paste_offset + 28.0) % 140.0;
        self.doc.items.push(RefItem {
            id,
            file: imp.file,
            pos: [at.x - w / 2.0 + off, at.y - h / 2.0 + off],
            w,
            h,
            px: imp.px,
            kind: imp.kind,
            source: imp.source,
            title: imp.title,
            added: util::now_secs(),
            borrow: String::new(),
            avoid: String::new(),
            in_brief: true,
            folder_id: placement.folder,
            pinned: false,
            tags: Vec::new(),
        });
        self.toast = Some("Reference added".into());
        if placement.canvas && self.is_canvas() {
            self.selected = Some(id);
            self.reveal(id);
        } else if !self.is_canvas() && self.library_results().contains(&id) {
            self.selected = Some(id);
            self.library.reveal = true;
        }
    }

    /// Pan so the item sits fully in view, clear of the inspector panel.
    fn reveal(&mut self, id: u64) {
        let Some(it) = self.doc.items.iter().find(|i| i.id == id) else {
            return;
        };
        if !self.last_rect.is_positive() {
            return;
        }
        let usable = Rect::from_min_max(
            self.last_rect.min + vec2(20.0, 20.0),
            pos2(self.last_rect.max.x - 340.0, self.last_rect.max.y - 70.0),
        );
        let r = self
            .doc
            .camera
            .rect_to_screen(self.last_rect.min, it.rect());
        if usable.contains_rect(r) {
            return;
        }
        let world_r = it.rect();
        let mut cam = self.doc.camera;
        if r.width() > usable.width() || r.height() > usable.height() {
            let local = Rect::from_min_size(egui::Pos2::ZERO, usable.size());
            cam.fit(local, world_r, 10.0, cam.zoom);
        }
        // Pan just enough to bring it fully into view, so earlier items stay put.
        let r = cam.rect_to_screen(self.last_rect.min, world_r);
        let dx = if r.min.x < usable.min.x {
            r.min.x - usable.min.x
        } else if r.max.x > usable.max.x {
            r.max.x - usable.max.x
        } else {
            0.0
        };
        let dy = if r.min.y < usable.min.y {
            r.min.y - usable.min.y
        } else if r.max.y > usable.max.y {
            r.max.y - usable.max.y
        } else {
            0.0
        };
        cam.x += dx / cam.zoom;
        cam.y += dy / cam.zoom;
        self.doc.camera = cam;
        self.dirty = true;
    }

    pub fn import_path(&mut self, path: &Path, at: Pos2) {
        let refs = self.paths.refs_dir();
        let id = self.import_serial();
        let placement = self.import_placement(at);
        let tx = self.done_tx.clone();
        let path = path.to_path_buf();
        self.busy += 1;
        std::thread::spawn(move || {
            let result = copy_in(&path, &refs, id);
            let _ = tx.send(Done::Imported { result, placement });
            util::release_memory();
        });
    }

    pub fn import_image(&mut self, img: &ColorImage, at: Pos2) {
        let refs = self.paths.refs_dir();
        let name = format!(
            "{}-{}-clipboard.png",
            util::stamp_string(util::now_secs()),
            self.import_serial()
        );
        let placement = self.import_placement(at);
        let [w, h] = img.resolution();
        let mut rgba = Vec::with_capacity(w * h * 4);
        for p in img.pixels() {
            rgba.extend_from_slice(&p.to_srgba_unmultiplied());
        }
        let tx = self.done_tx.clone();
        self.busy += 1;
        std::thread::spawn(move || {
            let dest = refs.join(&name);
            let result =
                image::save_buffer(&dest, &rgba, w as u32, h as u32, image::ColorType::Rgba8)
                    .map(|_| Imported {
                        file: name.clone(),
                        px: [w as u32, h as u32],
                        kind: SourceKind::Clipboard,
                        source: "clipboard".into(),
                        title: "Pasted image".into(),
                    })
                    .map_err(|e| format!("could not save pasted image: {e}"));
            drop(rgba);
            let _ = tx.send(Done::Imported { result, placement });
            util::release_memory();
        });
    }

    pub fn import_url(&mut self, url: &str, at: Pos2) {
        let refs = self.paths.refs_dir();
        let url = url.trim().to_string();
        let tx = self.done_tx.clone();
        let id = self.import_serial();
        let placement = self.import_placement(at);
        self.busy += 1;
        self.toast = Some("Downloading image…".into());
        std::thread::spawn(move || {
            let result = download(&url, &refs, id);
            let _ = tx.send(Done::Imported { result, placement });
        });
    }

    /// Handle pasted text: image URL, file path(s) or file:// URIs.
    pub fn paste_text(&mut self, text: &str, at: Pos2) {
        let t = text.trim();
        if t.starts_with("http://") || t.starts_with("https://") {
            self.import_url(t.lines().next().unwrap_or(t), at);
            return;
        }
        let mut any = false;
        for line in t.lines() {
            let l = line.trim();
            let p = l
                .strip_prefix("file://")
                .map(percent_decode)
                .unwrap_or_else(|| l.to_string());
            let pb = PathBuf::from(&p);
            if pb.is_absolute() && pb.is_file() {
                self.import_path(&pb, at);
                any = true;
            }
        }
        if !any {
            self.toast = Some("Clipboard has no image, image link or file".into());
        }
    }

    pub fn delete_selected(&mut self) {
        if let Some(id) = self.actionable_selection() {
            self.selected = None;
            self.checkpoint();
            self.doc.items.retain(|i| i.id != id);
            self.toast = Some("Reference removed — Ctrl+Z restores it".into());
        }
    }

    pub fn tidy(&mut self) {
        if self.doc.view != BoardView::Canvas {
            return;
        }
        if self.doc.items.is_empty() {
            return;
        }
        self.checkpoint();
        // Shelf packing in reading order of current positions, normalised row height.
        let mut order: Vec<usize> = (0..self.doc.items.len()).collect();
        order.sort_by(|&a, &b| {
            let (ia, ib) = (&self.doc.items[a], &self.doc.items[b]);
            ((ia.pos[1] / 200.0).floor(), ia.pos[0])
                .partial_cmp(&((ib.pos[1] / 200.0).floor(), ib.pos[0]))
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        let row_h = 240.0;
        let gap = 16.0;
        let total_w: f32 = order
            .iter()
            .map(|&i| row_h * self.doc.items[i].w / self.doc.items[i].h.max(1.0) + gap)
            .sum();
        let target_w = (total_w * row_h * 1.6).sqrt().max(row_h * 2.0);
        let (mut x, mut y) = (0.0, 0.0);
        for &i in &order {
            let it = &mut self.doc.items[i];
            let w = row_h * it.w / it.h.max(1.0);
            if x > 0.0 && x + w > target_w {
                x = 0.0;
                y += row_h + gap;
            }
            it.pos = [x, y];
            it.w = w;
            it.h = row_h;
            x += w + gap;
        }
        self.fit();
    }

    pub fn fit(&mut self) {
        if self.doc.view != BoardView::Canvas {
            return;
        }
        let b = self
            .doc
            .items
            .iter()
            .fold(Rect::NOTHING, |r, i| r.union(i.rect()));
        if self.last_rect.is_positive() {
            if b.is_finite() {
                self.doc.camera.fit(self.last_rect, b, 50.0, 2.0);
            } else {
                self.doc.camera = Camera::default();
                self.doc.camera.center_on_origin(self.last_rect);
            }
            self.dirty = true;
        }
    }

    pub fn is_attached(&self, id: u64) -> bool {
        self.attached.contains(&id)
    }

    pub fn toggle_brief(&mut self) {
        if let Some(id) = self.actionable_selection() {
            let on = !self.is_attached(id);
            if on {
                self.attached.push(id);
            } else {
                self.attached.retain(|a| *a != id);
            }
            self.attach_toggled = Some(id);
            self.toast = Some(
                if on {
                    "Attached to the current prompt"
                } else {
                    "Detached from the current prompt"
                }
                .into(),
            );
        }
    }

    /// Thumbnail texture for a reference, loading it in the background if needed.
    pub fn thumb(&mut self, ctx: &egui::Context, id: u64) -> Option<egui::TextureId> {
        self.poll(ctx);
        match self.tex.get(&id) {
            Some(Tex::Ready(t)) => Some(t.id()),
            Some(_) => None,
            None => {
                let it = self.doc.items.iter().find(|i| i.id == id)?.clone();
                let src = self.file_path(&it);
                let cache = self
                    .paths
                    .refs_dir()
                    .join(".thumbs")
                    .join(format!("{}.png", it.file));
                self.tex.insert(id, Tex::Loading);
                let _ = self.jobs.send(Job::Thumb { id, src, cache });
                None
            }
        }
    }

    pub fn open_source(&self) {
        if self.actionable_selection().is_some()
            && let Some(it) = self.selected_item()
        {
            match it.kind {
                SourceKind::Url => util::open_external(&it.source),
                _ => util::open_external(&self.paths.refs_dir().join(&it.file).to_string_lossy()),
            }
        }
    }

    pub fn file_path(&self, it: &RefItem) -> PathBuf {
        self.paths.refs_dir().join(&it.file)
    }

    fn poll(&mut self, ctx: &egui::Context) {
        while let Ok(d) = self.done_rx.try_recv() {
            match d {
                Done::Thumb { id, img } => {
                    let t = match img {
                        Some(img) => Tex::Ready(ctx.load_texture(
                            format!("ref-{id}"),
                            img,
                            egui::TextureOptions::LINEAR,
                        )),
                        None => Tex::Failed,
                    };
                    self.tex.insert(id, t);
                }
                Done::Copied(result) => {
                    self.copy_pending = false;
                    self.toast = Some(match result {
                        Ok(()) => "Reference image copied".into(),
                        Err(err) => format!("Could not copy reference: {err}"),
                    });
                }
                Done::Imported { result, placement } => {
                    self.busy = self.busy.saturating_sub(1);
                    match result {
                        Ok(imp) => self.add_item(imp, placement),
                        Err(e) => self.toast = Some(e),
                    }
                }
            }
        }
    }

    pub fn is_canvas(&self) -> bool {
        self.doc.view == BoardView::Canvas
    }

    pub fn copy_selected_image(&mut self, ctx: &egui::Context) {
        if self.copy_pending {
            return;
        }
        let Some(item) = self
            .selected_item()
            .filter(|_| self.actionable_selection().is_some())
        else {
            self.toast = Some("Select a visible reference to copy".into());
            return;
        };
        let path = self.file_path(item);
        let tx = self.done_tx.clone();
        let ctx = ctx.clone();
        self.copy_pending = true;
        std::thread::spawn(move || {
            let result = copy_image(&path);
            let _ = tx.send(Done::Copied(result));
            util::release_memory();
            ctx.request_repaint();
        });
    }

    pub fn handle_keys(&mut self, ctx: &egui::Context, kf: &KeyFrame, cfg: &Config) {
        if egui::Popup::is_any_open(ctx) {
            return;
        }
        if !ctx.text_edit_focused() && crate::config::take(ctx, cfg, "board.search") {
            if self.is_canvas() {
                self.set_view(BoardView::Grid);
            }
            self.library.focus_search = true;
            return;
        }
        if !self.is_canvas() && ctx.text_edit_focused() {
            return;
        }
        if kf.hit(cfg, "edit.undo") {
            self.undo();
        }
        if kf.hit(cfg, "edit.redo") {
            self.redo();
        }
        if kf.hit(cfg, "edit.delete") {
            self.delete_selected();
        }
        if kf.hit(cfg, "board.tidy") {
            self.tidy();
        }
        if kf.hit(cfg, "view.fit") {
            self.fit();
        }
        if kf.hit_global(cfg, "board.toggle_brief") {
            self.toggle_brief();
        }
        if kf.hit_global(cfg, "kb.open_source") {
            self.open_source();
        }
        if !self.is_canvas() {
            self.library_keys(ctx, cfg);
            return;
        }
        if kf.hit(cfg, "board.note") && self.selected.is_some() {
            self.focus_notes = true;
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
    }

    pub fn escape(&mut self) -> bool {
        if !self.is_canvas() && self.escape_library() {
            return true;
        }
        if self.selected.is_some() {
            self.selected = None;
            return true;
        }
        false
    }

    pub fn ui(&mut self, ui: &mut egui::Ui, rect: Rect, cfg: &Config) {
        let toolbar = Rect::from_min_max(rect.min, pos2(rect.right(), rect.top() + 43.0));
        self.board_toolbar(ui, toolbar);
        let rect = Rect::from_min_max(pos2(rect.left(), toolbar.bottom()), rect.max);
        self.last_rect = rect;
        let ctx = ui.ctx().clone();
        self.poll(&ctx);
        if self.busy > 0 {
            ctx.request_repaint_after(std::time::Duration::from_millis(80));
        }

        // Paste / drop input.
        let (pastes, dropped, hovering_files, ptr) = ui.input(|i| {
            let mut pastes = Vec::new();
            for e in &i.events {
                match e {
                    egui::Event::PasteImage(img) => pastes.push(Err(img.clone())),
                    egui::Event::Paste(t) => pastes.push(Ok(t.clone())),
                    _ => {}
                }
            }
            (
                pastes,
                i.raw
                    .dropped_files
                    .iter()
                    .map(|f| f.path().to_path_buf())
                    .collect::<Vec<_>>(),
                !i.raw.hovered_files.is_empty(),
                i.pointer.hover_pos(),
            )
        });
        let text_focus = ctx.text_edit_focused();
        let at = self.drop_point(ptr);
        if !text_focus {
            for p in pastes {
                match p {
                    Err(img) => self.import_image(&img, at),
                    Ok(t) => self.paste_text(&t, at),
                }
            }
        }
        for f in dropped {
            self.import_path(&f, at);
        }

        if self.doc.view == BoardView::Canvas {
            self.canvas_ui(ui, rect, cfg, ptr, text_focus);
        } else {
            self.library_ui(ui, rect, cfg);
            if hovering_files {
                ui.painter().rect_stroke(
                    rect.shrink(4.0),
                    6,
                    Stroke::new(2.0, theme::ACCENT),
                    egui::StrokeKind::Inside,
                );
            }
            if self.busy > 0 {
                ui.painter().text(
                    rect.right_bottom() - vec2(16.0, 12.0),
                    Align2::RIGHT_BOTTOM,
                    format!("Importing {}…", self.busy),
                    theme::mono(12.0),
                    theme::ACCENT,
                );
            }
        }
    }

    fn canvas_ui(
        &mut self,
        ui: &mut egui::Ui,
        rect: Rect,
        cfg: &Config,
        ptr: Option<Pos2>,
        text_focus: bool,
    ) {
        let ctx = ui.ctx().clone();
        let resp = ui.interact(rect, ui.scope_id().with("board"), Sense::click_and_drag());
        if canvas::navigate(
            ui,
            rect,
            &mut self.doc.camera,
            resp.hovered() || resp.dragged(),
        ) {
            self.dirty = true;
        }
        let cam = self.doc.camera;
        let origin = rect.min;
        let painter = ui.painter_at(rect);
        canvas::draw_grid(&painter, rect, &cam);

        let handle = self
            .selected_item()
            .map(|it| cam.rect_to_screen(origin, it.rect()).right_bottom());
        let middle =
            ui.input(|i| i.pointer.middle_down() || (i.key_down(egui::Key::Space) && !text_focus));
        if resp.drag_started() || resp.clicked() {
            let origin_ptr = if resp.drag_started() {
                ui.input(|i| i.pointer.press_origin()).or(ptr)
            } else {
                ptr
            };
            if let Some(p) = origin_ptr {
                let w = cam.to_world(origin, p);
                if middle {
                    self.drag = Drag::Pan;
                } else if handle.is_some_and(|h| (h - p).length() < 10.0) {
                    self.checkpoint();
                    let it = self.selected_item().unwrap();
                    self.drag = Drag::Resize {
                        anchor: it.rect().min,
                        aspect: it.w / it.h.max(1.0),
                    };
                } else if let Some(idx) = self.doc.items.iter().rposition(|i| i.rect().contains(w))
                {
                    // Bring to front.
                    let item = self.doc.items.remove(idx);
                    let id = item.id;
                    self.doc.items.push(item);
                    self.select_reference(id);
                    if resp.drag_started() {
                        self.checkpoint();
                        self.drag = Drag::Move { last: w };
                    }
                } else {
                    self.selected = None;
                    if resp.drag_started() {
                        self.drag = Drag::Pan;
                    }
                }
            }
        }
        if resp.dragged()
            && let Some(p) = ptr
        {
            let w = cam.to_world(origin, p);
            let sel = self.selected;
            match &mut self.drag {
                Drag::Move { last } => {
                    let d = w - *last;
                    *last = w;
                    if let Some(it) = self.doc.items.iter_mut().find(|i| Some(i.id) == sel) {
                        it.pos[0] += d.x;
                        it.pos[1] += d.y;
                    }
                    self.dirty = true;
                }
                Drag::Resize { anchor, aspect } => {
                    let (anchor, aspect) = (*anchor, *aspect);
                    if let Some(it) = self.doc.items.iter_mut().find(|i| Some(i.id) == sel) {
                        let nw = (w.x - anchor.x).max(40.0).max((w.y - anchor.y) * aspect);
                        it.w = nw;
                        it.h = nw / aspect;
                    }
                    self.dirty = true;
                }
                Drag::Pan => {
                    let d = resp.drag_delta();
                    self.doc.camera.x -= d.x / cam.zoom;
                    self.doc.camera.y -= d.y / cam.zoom;
                    self.dirty = true;
                }
                Drag::None => {}
            }
        }
        if resp.drag_stopped() {
            self.drag = Drag::None;
        }
        if resp.double_clicked()
            && let Some(it) = self.selected_item()
        {
            let r = it.rect();
            self.doc.camera.fit(rect, r, 40.0, 4.0);
        }

        // Render items (request textures lazily for visible ones only).
        let view_world = Rect::from_min_max(
            cam.to_world(origin, rect.min),
            cam.to_world(origin, rect.max),
        );
        let mut requests = Vec::new();
        for it in &self.doc.items {
            if !view_world.intersects(it.rect()) {
                continue;
            }
            let r = cam.rect_to_screen(origin, it.rect());
            match self.tex.get(&it.id) {
                Some(Tex::Ready(t)) => {
                    painter.image(
                        t.id(),
                        r,
                        Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
                        Color32::WHITE,
                    );
                }
                Some(Tex::Failed) => {
                    painter.rect_filled(r, 0, theme::SURFACE2);
                    painter.text(
                        r.center(),
                        Align2::CENTER_CENTER,
                        "missing image",
                        theme::mono(11.0),
                        theme::BAD,
                    );
                }
                _ => {
                    painter.rect_filled(r, 0, theme::SURFACE);
                    if !self.tex.contains_key(&it.id) {
                        requests.push(it.clone());
                    }
                }
            }
            if self.attached.contains(&it.id) {
                // The board is a library: attached items get a mark, nothing else is dimmed.
                let c = pos2(r.max.x - 13.0, r.min.y + 13.0);
                painter.circle_filled(c, 9.0, theme::ACCENT);
                painter.text(c, Align2::CENTER_CENTER, "✓", theme::mono(11.0), theme::BG);
            }
            if !it.borrow.is_empty() || !it.avoid.is_empty() {
                let b = Rect::from_min_size(r.min + vec2(6.0, 6.0), vec2(18.0, 18.0));
                painter.rect_filled(b, 4, theme::ACCENT);
                painter.text(
                    b.center(),
                    Align2::CENTER_CENTER,
                    "N",
                    theme::mono(10.0),
                    theme::BG,
                );
            }
            if Some(it.id) == self.selected {
                painter.rect_stroke(
                    r.expand(2.0),
                    2,
                    Stroke::new(2.0, theme::ACCENT),
                    egui::StrokeKind::Middle,
                );
                let h = Rect::from_center_size(r.right_bottom(), vec2(11.0, 11.0));
                painter.rect_filled(h, 3, theme::ACCENT);
            }
        }
        for it in requests {
            let src = self.file_path(&it);
            let cache = self
                .paths
                .refs_dir()
                .join(".thumbs")
                .join(format!("{}.png", it.file));
            self.tex.insert(it.id, Tex::Loading);
            let _ = self.jobs.send(Job::Thumb {
                id: it.id,
                src,
                cache,
            });
        }

        if resp.hovered() {
            let over_handle = ptr
                .zip(handle)
                .is_some_and(|(p, h)| (h - p).length() < 10.0);
            let icon = if over_handle {
                CursorIcon::ResizeNwSe
            } else if matches!(self.drag, Drag::Pan) || middle {
                CursorIcon::Grabbing
            } else if matches!(self.drag, Drag::Move { .. }) {
                CursorIcon::Move
            } else {
                CursorIcon::Default
            };
            ctx.set_cursor_icon(icon);
        }

        canvas::zoom_badge(&painter, rect, &self.doc.camera);
        if self.doc.items.is_empty() {
            let c = rect.center() - vec2(0.0, 30.0);
            painter.text(
                c,
                Align2::CENTER_CENTER,
                "Collect references",
                theme::display(26.0),
                theme::FAINT,
            );
            painter.text(c + vec2(0.0, 32.0), Align2::CENTER_CENTER, "Ctrl+V an image or image link  ·  drop files  ·  annotate what to borrow and avoid", theme::mono(12.0), theme::FAINT);
        }
        if self.busy > 0 {
            painter.text(
                rect.left_top() + vec2(16.0, 16.0),
                Align2::LEFT_TOP,
                format!("Importing {}…", self.busy),
                theme::mono(12.0),
                theme::ACCENT,
            );
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
        }
        if ui.input(|i| !i.raw.hovered_files.is_empty()) {
            painter.rect_filled(
                rect.shrink(10.0),
                14,
                Color32::from_rgba_unmultiplied(255, 255, 255, 20),
            );
            painter.rect_stroke(
                rect.shrink(10.0),
                14,
                Stroke::new(2.0, theme::ACCENT),
                egui::StrokeKind::Inside,
            );
            painter.text(
                rect.center(),
                Align2::CENTER_CENTER,
                "Drop to add references",
                theme::display(24.0),
                theme::ACCENT,
            );
        }

        self.inspector(ui, rect, cfg);
        let count = self.doc.items.len();
        let in_brief = self
            .doc
            .items
            .iter()
            .filter(|i| self.attached.contains(&i.id))
            .count();
        let info = Rect::from_min_size(
            pos2(rect.min.x + 86.0, rect.max.y - 44.0),
            vec2(220.0, 30.0),
        );
        if count > 0 {
            canvas::float_panel(&painter, info);
            painter.text(
                info.center(),
                Align2::CENTER_CENTER,
                format!("{count} refs · {in_brief} in prompt · G tidy"),
                theme::mono(11.0),
                theme::MUTED,
            );
        }
    }

    fn inspector(&mut self, ui: &mut egui::Ui, rect: Rect, cfg: &Config) {
        let Some(id) = self.selected else { return };
        if self.selected_item().is_none() {
            self.selected = None;
            return;
        }
        let pw = 300.0;
        let panel = Rect::from_min_size(
            pos2(rect.max.x - pw - 14.0, rect.min.y + 14.0),
            vec2(pw, (rect.height() - 28.0).min(460.0)),
        );
        let painter = ui.painter_at(rect);
        let bg_shadow = painter.add(egui::Shape::Noop);
        let bg = painter.add(egui::Shape::Noop);
        let bg_line = painter.add(egui::Shape::Noop);
        let mut child = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(panel.shrink(14.0))
                .layout(egui::Layout::top_down(egui::Align::Min)),
        );
        child.label(
            egui::RichText::new("REFERENCE")
                .font(theme::mono(10.5))
                .color(theme::FAINT),
        );
        if let Some(item) = self.selected_item() {
            child.add(
                egui::Label::new(egui::RichText::new(&item.title).font(theme::display(17.0)))
                    .truncate(),
            );
        }
        self.reference_notes(&mut child, id, cfg);
        if child
            .button("Copy reference image")
            .on_hover_text(cfg.label("board.copy"))
            .clicked()
        {
            self.copy_selected_image(child.ctx());
        }
        let used = Rect::from_min_max(
            panel.min,
            pos2(
                panel.max.x,
                (child.min_rect().max.y + 14.0).min(panel.max.y),
            ),
        );
        painter.set(
            bg_shadow,
            egui::epaint::RectShape::filled(
                used.expand(1.0).translate(vec2(0.0, 3.0)),
                12,
                Color32::from_black_alpha(140),
            ),
        );
        painter.set(
            bg,
            egui::epaint::RectShape::filled(used, 12, theme::SURFACE),
        );
        painter.set(
            bg_line,
            egui::epaint::RectShape::stroke(
                used,
                12,
                Stroke::new(1.0, theme::LINE),
                egui::StrokeKind::Inside,
            ),
        );
    }

    fn reference_notes(&mut self, child: &mut egui::Ui, id: u64, cfg: &Config) {
        let Some(it) = self.doc.items.iter().find(|it| it.id == id) else {
            return;
        };
        let mut borrow = it.borrow.clone();
        let mut avoid = it.avoid.clone();
        let focus_notes = std::mem::take(&mut self.focus_notes);
        let mut changed = false;
        let mut open = false;
        let mut toggle = false;
        child.add(egui::Label::new(
            egui::RichText::new(format!(
                "{} × {} px · added {}",
                it.px[0],
                it.px[1],
                util::date_string(it.added)
            ))
            .font(theme::mono(10.5))
            .color(theme::MUTED),
        ));
        let src = child.add(
            egui::Label::new(
                egui::RichText::new(format!("Source: {}", it.attribution()))
                    .font(theme::body(12.0))
                    .color(theme::ACCENT),
            )
            .truncate()
            .sense(Sense::click()),
        );
        if src.clicked() {
            open = true;
        }
        src.on_hover_text(format!(
            "{}  ·  {}",
            it.attribution(),
            cfg.label("kb.open_source")
        ));
        child.add_space(4.0);
        child.label(
            egui::RichText::new("BORROW")
                .font(theme::mono(10.5))
                .color(theme::GOOD),
        );
        let notes_id = child.make_persistent_id(("reference-notes", id));
        if focus_notes {
            child.memory_mut(|m| m.request_focus(notes_id));
        }
        let b = child.add(
            egui::TextEdit::multiline(&mut borrow)
                .id(notes_id)
                .hint_text("layout, hierarchy, spacing, type, colour, behaviour…")
                .desired_rows(3)
                .desired_width(f32::INFINITY)
                .font(theme::body(13.0)),
        );
        changed |= b.changed();
        child.label(
            egui::RichText::new("AVOID")
                .font(theme::mono(10.5))
                .color(theme::BAD),
        );
        changed |= child
            .add(
                egui::TextEdit::multiline(&mut avoid)
                    .hint_text("what does not belong in my project?")
                    .desired_rows(2)
                    .desired_width(f32::INFINITY)
                    .font(theme::body(13.0)),
            )
            .changed();
        child.add_space(4.0);
        let mut inb = self.attached.contains(&id);
        if child
            .checkbox(
                &mut inb,
                egui::RichText::new(format!(
                    "Attach to prompt   {}",
                    cfg.label("board.toggle_brief")
                ))
                .font(theme::body(12.5)),
            )
            .changed()
        {
            toggle = true;
        }
        if changed {
            self.checkpoint();
            if let Some(it) = self.doc.items.iter_mut().find(|it| it.id == id) {
                it.borrow = borrow;
                it.avoid = avoid;
            }
        }
        if toggle {
            self.toggle_brief();
        }
        if open {
            self.open_source();
        }
    }

    /// Move unreferenced files to refs/.trash and purge trash older than 30 days.
    pub fn collect_garbage(&self) {
        let refs = self.paths.refs_dir();
        let trash = refs.join(".trash");
        let used: std::collections::HashSet<&str> =
            self.doc.items.iter().map(|i| i.file.as_str()).collect();
        if let Ok(rd) = std::fs::read_dir(&refs) {
            for e in rd.flatten() {
                let name = e.file_name().to_string_lossy().to_string();
                if name.starts_with('.') || !e.path().is_file() || used.contains(name.as_str()) {
                    continue;
                }
                let _ = std::fs::create_dir_all(&trash);
                let _ = std::fs::rename(e.path(), trash.join(&name));
            }
        }
        let cutoff = std::time::SystemTime::now() - std::time::Duration::from_secs(30 * 86400);
        if let Ok(rd) = std::fs::read_dir(&trash) {
            for e in rd.flatten() {
                if e.metadata()
                    .and_then(|m| m.modified())
                    .is_ok_and(|t| t < cutoff)
                {
                    let _ = std::fs::remove_file(e.path());
                }
            }
        }
    }
}

fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%'
            && i + 2 < b.len()
            && let Some(v) = std::str::from_utf8(&b[i + 1..i + 3])
                .ok()
                .and_then(|h| u8::from_str_radix(h, 16).ok())
        {
            out.push(v);
            i += 3;
            continue;
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).to_string()
}

fn sanitize(name: &str) -> String {
    let n: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '.' || c == '-' || c == '_' {
                c
            } else {
                '-'
            }
        })
        .collect();
    n.chars()
        .rev()
        .take(60)
        .collect::<String>()
        .chars()
        .rev()
        .collect()
}

/// Copy a local image into the library after validating it really decodes.
pub fn copy_in(src: &Path, refs: &Path, id: u64) -> Result<Imported, String> {
    let meta = std::fs::metadata(src).map_err(|e| format!("cannot read {}: {e}", src.display()))?;
    if meta.len() > MAX_BYTES {
        return Err("image is larger than 40 MB".into());
    }
    let reader = image::ImageReader::open(src)
        .and_then(|r| r.with_guessed_format())
        .map_err(|e| e.to_string())?;
    if reader.format().is_none() {
        return Err(format!(
            "{} is not a supported image",
            src.file_name().unwrap_or_default().to_string_lossy()
        ));
    }
    let (w, h) = reader
        .into_dimensions()
        .map_err(|e| format!("not a readable image: {e}"))?;
    let base = src
        .file_name()
        .map(|n| sanitize(&n.to_string_lossy()))
        .unwrap_or_else(|| "image".into());
    let name = format!("{}-{id}-{base}", util::stamp_string(util::now_secs()));
    std::fs::copy(src, refs.join(&name)).map_err(|e| e.to_string())?;
    Ok(Imported {
        file: name,
        px: [w, h],
        kind: SourceKind::File,
        source: src.to_string_lossy().to_string(),
        title: src
            .file_stem()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| "Image".into()),
    })
}

fn download(url: &str, refs: &Path, id: u64) -> Result<Imported, String> {
    if !(url.starts_with("https://") || url.starts_with("http://")) {
        return Err("only http(s) links can be imported".into());
    }
    let tmp = refs.join(format!(".download-{id}-{}", util::now_secs()));
    let out = std::process::Command::new("curl")
        .args([
            "-sSL",
            "--fail",
            "--max-time",
            "30",
            "--max-filesize",
            &MAX_BYTES.to_string(),
            "--proto",
            "=http,https",
            "-A",
            "QuickT/1.0",
            "-o",
        ])
        .arg(&tmp)
        .arg(url)
        .output()
        .map_err(|e| format!("curl unavailable: {e}"))?;
    if !out.status.success() {
        let _ = std::fs::remove_file(&tmp);
        return Err(format!(
            "download failed: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    let r = (|| {
        let reader = image::ImageReader::open(&tmp)
            .and_then(|r| r.with_guessed_format())
            .map_err(|e| e.to_string())?;
        let fmt = reader
            .format()
            .ok_or("link is not an image (copy the image itself, or its direct image address)")?;
        let (w, h) = reader
            .into_dimensions()
            .map_err(|e| format!("not a readable image: {e}"))?;
        let ext = fmt.extensions_str().first().copied().unwrap_or("img");
        let tail = url
            .split(['?', '#'])
            .next()
            .unwrap_or(url)
            .rsplit('/')
            .next()
            .unwrap_or("image");
        let stem = sanitize(tail.rsplit_once('.').map(|x| x.0).unwrap_or(tail));
        let name = format!("{}-{id}-{stem}.{ext}", util::stamp_string(util::now_secs()));
        std::fs::rename(&tmp, refs.join(&name)).map_err(|e| e.to_string())?;
        let host = url
            .split("://")
            .nth(1)
            .and_then(|r| r.split('/').next())
            .unwrap_or("web")
            .to_string();
        Ok(Imported {
            file: name,
            px: [w, h],
            kind: SourceKind::Url,
            source: url.to_string(),
            title: format!("{stem} ({host})"),
        })
    })();
    if r.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    r
}

fn copy_image(path: &Path) -> Result<(), String> {
    use std::io::{Cursor, Read};
    let mut bytes = Vec::new();
    std::fs::File::open(path)
        .and_then(|f| f.take(MAX_BYTES + 1).read_to_end(&mut bytes))
        .map_err(|err| format!("cannot read image: {err}"))?;
    if bytes.len() as u64 > MAX_BYTES {
        return Err("image is larger than 40 MB".into());
    }
    let reader = || {
        let mut reader = image::ImageReader::new(Cursor::new(&bytes))
            .with_guessed_format()
            .map_err(|err| err.to_string())?;
        let mut limits = image::Limits::default();
        limits.max_image_width = Some(8192);
        limits.max_image_height = Some(8192);
        limits.max_alloc = Some(256 * 1024 * 1024);
        reader.limits(limits);
        Ok::<_, String>(reader)
    };
    let (w, h) = reader()?
        .into_dimensions()
        .map_err(|err| format!("unreadable image: {err}"))?;
    if w > 8192 || h > 8192 || u64::from(w) * u64::from(h) > 32_000_000 {
        return Err("image exceeds the clipboard size limit".into());
    }
    let reader = reader()?;
    let png = reader.format() == Some(image::ImageFormat::Png);
    let image = reader
        .decode()
        .map_err(|err| format!("unreadable image: {err}"))?;
    if png {
        crate::clip::copy_png(&bytes)
    } else {
        let mut encoded = Cursor::new(Vec::new());
        image::DynamicImage::ImageRgba8(image.into_rgba8())
            .write_to(&mut encoded, image::ImageFormat::Png)
            .map_err(|err| err.to_string())?;
        crate::clip::copy_png(encoded.get_ref())
    }
}

fn load_thumb(src: &Path, cache: &Path) -> Option<ColorImage> {
    let decode = |p: &Path| {
        image::ImageReader::open(p)
            .ok()?
            .with_guessed_format()
            .ok()?
            .decode()
            .ok()
    };
    let fresh = |c: &Path| {
        let (cm, sm) = (
            std::fs::metadata(c).ok()?.modified().ok()?,
            std::fs::metadata(src).ok()?.modified().ok()?,
        );
        Some(cm >= sm)
    };
    let img = if fresh(cache) == Some(true) {
        decode(cache)
    } else {
        None
    };
    let img = match img {
        Some(i) => i,
        None => {
            let full = decode(src)?;
            let t = if full.width() > THUMB || full.height() > THUMB {
                full.thumbnail(THUMB, THUMB)
            } else {
                full
            };
            if let Some(dir) = cache.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            let _ = t.save_with_format(cache, image::ImageFormat::Png);
            t
        }
    };
    let rgba = img.to_rgba8();
    let size = [rgba.width() as usize, rgba.height() as usize];
    Some(ColorImage::from_rgba_unmultiplied(size, rgba.as_raw()))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn import_validates_images() {
        let dir = std::env::temp_dir().join(format!("quickt-board-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let png = dir.join("shot one.png");
        image::save_buffer(&png, &[255u8; 4 * 6 * 4], 6, 4, image::ColorType::Rgba8).unwrap();
        let imp = copy_in(&png, &dir, 7).unwrap();
        assert_eq!(imp.px, [6, 4]);
        assert!(dir.join(&imp.file).exists());
        assert!(imp.file.ends_with("shot-one.png"));
        let txt = dir.join("notes.txt");
        std::fs::write(&txt, "hello").unwrap();
        assert!(copy_in(&txt, &dir, 8).is_err());
        let thumb = load_thumb(&dir.join(&imp.file), &dir.join(".thumbs/x.png")).unwrap();
        assert_eq!(thumb.resolution(), [6, 4]);
        let _ = std::fs::remove_dir_all(&dir);
    }
    #[test]
    fn decodes_file_uris() {
        assert_eq!(percent_decode("/home/a%20b/c.png"), "/home/a b/c.png");
        assert_eq!(percent_decode("100%"), "100%");
    }
}

#[cfg(test)]
mod library_defaults {
    use super::*;

    #[test]
    fn legacy_v1_retains_geometry_and_gets_library_defaults() {
        let doc: BoardDoc =
            serde_json::from_str(include_str!("../tests/fixtures/board-library/board.json"))
                .unwrap();
        assert_eq!(doc.next_id, 73);
        assert_eq!(doc.items[0].id, 42);
        assert_eq!(doc.items[0].pos, [115.0, 140.0]);
        assert_eq!(doc.camera.zoom, 0.9);
        let saved = serde_json::to_value(doc).unwrap();
        assert_eq!(saved["view"], "Canvas");
        assert_eq!(saved["folders"], serde_json::json!([]));
        assert_eq!(saved["items"][0]["pinned"], false);
        assert_eq!(saved["items"][0]["tags"], serde_json::json!([]));
    }

    #[test]
    fn fresh_board_opens_in_grid() {
        assert_eq!(
            serde_json::to_value(BoardDoc::default()).unwrap()["view"],
            "Grid"
        );
    }

    fn legacy() -> BoardDoc {
        serde_json::from_str(include_str!("../tests/fixtures/board-library/board.json")).unwrap()
    }

    #[test]
    fn folders_validate_siblings_and_search_within_scope() {
        let mut doc = legacy();
        let games = doc.create_folder(None, "  Games ").unwrap();
        assert!(doc.create_folder(None, "games").is_err());
        assert!(doc.create_folder(Some(500), "Missing").is_err());
        assert!(doc.create_folder(Some(games), " ").is_err());
        let ui = doc.create_folder(Some(games), "UI").unwrap();
        let other = doc.create_folder(Some(games), "Other").unwrap();
        assert!(doc.rename_folder(other, "ui").is_err());
        doc.rename_folder(ui, "UI kit").unwrap();
        assert_eq!(doc.folder_path(ui).unwrap(), ["Games", "UI kit"]);
        doc.move_reference(42, Some(ui)).unwrap();
        assert!(doc.move_reference(42, Some(500)).is_err());
        doc.items[0].tags = vec!["Primary".into()];
        for query in ["ORIGINAL BUTTON.PNG", "primary", "GaMes", "legacy button"] {
            assert_eq!(doc.results(Scope::All, query), [42]);
            assert!(doc.results(Scope::Folder(games), query).is_empty());
        }
        assert_eq!(doc.results(Scope::Folder(ui), "games"), [42]);
        assert_eq!(doc.next_id, 73);
    }

    #[test]
    fn invalid_membership_remains_visible_as_unfiled() {
        let mut doc = legacy();
        let folder = doc.create_folder(None, "Loop").unwrap();
        doc.folders[0].parent = Some(folder);
        for membership in [Some(folder), Some(folder + 1), None] {
            doc.items[0].folder_id = membership;
            assert_eq!(doc.results(Scope::Unfiled, ""), [42]);
            assert_eq!(doc.results(Scope::All, ""), [42]);
        }
        assert!(doc.folder_path(folder).is_none());
    }

    #[test]
    fn sort_does_not_change_canvas_stacking() {
        let mut doc = legacy();
        let mut copy = doc.items[0].clone();
        copy.id = 8;
        doc.items.push(copy);
        assert_eq!(doc.results(Scope::All, ""), [8, 42]);
        doc.sort = Some(BoardSort::Name);
        assert_eq!(doc.results(Scope::All, ""), [8, 42]);
        doc.items[0].title = "A".into();
        assert_eq!(doc.results(Scope::All, ""), [42, 8]);
        assert_eq!(doc.items.iter().map(|i| i.id).collect::<Vec<_>>(), [42, 8]);
    }

    #[test]
    fn recent_is_unique_bounded_and_ignores_stale_ids() {
        let mut doc = legacy();
        let item = doc.items[0].clone();
        for id in 1..=25 {
            doc.items.push(RefItem { id, ..item.clone() });
            doc.record_recent(id);
        }
        doc.record_recent(8);
        doc.record_recent(900);
        assert_eq!(doc.recent.len(), 20);
        assert_eq!(doc.recent[..3], [8, 25, 24]);
        doc.items.retain(|i| i.id != 8);
        assert_eq!(doc.results(Scope::Recent, "")[0], 25);
        assert_eq!(doc.results(Scope::Recent, "").len(), 19);
    }

    #[test]
    fn pinned_filter_does_not_depend_on_prompt_attachment() {
        let mut doc = legacy();
        assert!(doc.results(Scope::Pinned, "").is_empty());
        doc.items[0].in_brief = false;
        doc.items[0].pinned = true;
        assert_eq!(doc.results(Scope::Pinned, ""), [42]);
    }

    #[test]
    fn imported_file_keeps_folder_after_navigation() {
        let dir =
            std::env::temp_dir().join(format!("quickt-board-destination-{}", std::process::id()));
        let paths = Paths {
            data: dir.join("data"),
            config: dir.join("config"),
        };
        paths.ensure().unwrap();
        let mut doc = BoardDoc::default();
        let folder = doc.create_folder(None, "Import here").unwrap();
        let ctx = egui::Context::default();
        let mut board = Board::new(doc, paths, ctx.clone());
        board.set_library_scope(Scope::Folder(folder));
        board.import_path(Path::new("tests/fixtures/ref.png"), Pos2::ZERO);
        board.set_library_scope(Scope::All);
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while board.busy > 0 && std::time::Instant::now() < deadline {
            board.poll(&ctx);
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert_eq!(board.doc.results(Scope::Folder(folder), ""), [1]);
        assert_eq!(board.doc.camera, Camera::default());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
