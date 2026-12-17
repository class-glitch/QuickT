use super::*;
use egui::{Align, Layout, RichText, ScrollArea, StrokeKind, UiBuilder};

const GAP: f32 = 8.0;
const GRID_TILE: egui::Vec2 = vec2(124.0, 112.0);

#[derive(Default)]
pub(super) struct Library {
    pub(super) scope: Scope,
    pub(super) query: String,
    recent_order: Vec<u64>,
    folder_edit: Option<FolderEdit>,
    item_edit: Option<ItemEdit>,
    pub(super) reveal: bool,
    pub(super) focus_search: bool,
    columns: usize,
    details: bool,
    enlarged: bool,
    pub(super) preview: Option<u64>,
    hover: Option<(u64, f64)>,
    keyboard: bool,
}

struct FolderEdit {
    rename: Option<u64>,
    parent: Option<u64>,
    name: String,
    focus: bool,
}

struct ItemEdit {
    id: u64,
    title: String,
    tags: String,
}

fn pane(ui: &mut egui::Ui, rect: Rect, name: &str) -> egui::Ui {
    let mut child = ui.new_child(
        UiBuilder::new()
            .id_salt(name)
            .max_rect(rect)
            .layout(Layout::top_down(Align::Min)),
    );
    child.set_clip_rect(ui.clip_rect().intersect(rect));
    child
}

impl Board {
    pub(super) fn set_view(&mut self, view: BoardView) {
        if view != self.doc.view {
            self.doc.view = view;
            self.library.enlarged = false;
            self.library.hover = None;
            self.library.preview = None;
            self.library.keyboard = false;
            self.drag = Drag::None;
            self.focus_notes = false;
            self.library.reveal = view != BoardView::Canvas;
            self.dirty = true;
        }
    }

    pub(super) fn select_reference(&mut self, id: u64) {
        self.selected = Some(id);
        self.dirty |= self.doc.record_recent(id);
    }

    pub(super) fn library_results(&self) -> Vec<u64> {
        let mut ids = self.doc.results(self.library.scope, &self.library.query);
        // Browsing Recent must not reorder the strip under the arrow keys.
        if self.library.scope == Scope::Recent && self.doc.recent_sort.is_none() {
            ids.sort_by_key(|id| {
                self.library
                    .recent_order
                    .iter()
                    .position(|other| other == id)
                    .unwrap_or(usize::MAX)
            });
        }
        ids
    }

    pub(super) fn set_library_scope(&mut self, scope: Scope) {
        self.library.scope = scope;
        self.library.folder_edit = None;
        self.library.reveal = true;
        if scope == Scope::Recent {
            self.library.recent_order.clone_from(&self.doc.recent);
        }
    }

    pub(super) fn escape_library(&mut self) -> bool {
        if std::mem::take(&mut self.library.enlarged) || self.library.preview.is_some() {
            self.library.keyboard = true;
            self.library.preview = None;
            return true;
        }
        if self.library.folder_edit.take().is_some() {
            return true;
        }
        if !self.library.query.is_empty() {
            self.library.query.clear();
            self.library.reveal = true;
            return true;
        }
        if self.selected.is_none() && self.library.scope != Scope::All {
            self.set_library_scope(Scope::All);
            return true;
        }
        false
    }

    pub(super) fn library_keys(&mut self, ctx: &egui::Context, cfg: &Config) {
        if self.doc.view == BoardView::Carousel
            && ctx.memory(|m| m.focused().is_none())
            && crate::config::take(ctx, cfg, "board.note")
        {
            let ids = self.library_results();
            if let Some(&first) = ids.first() {
                if !self.selected.is_some_and(|id| ids.contains(&id)) {
                    self.select_reference(first);
                }
                self.library.enlarged = !self.library.enlarged;
                self.library.keyboard = true;
            }
            return;
        }
        let stride = if self.doc.view == BoardView::Carousel {
            1
        } else {
            self.library.columns.max(1)
        } as isize;
        let Some(delta) = [
            ("board.left", -1),
            ("board.right", 1),
            ("board.up", -stride),
            ("board.down", stride),
        ]
        .into_iter()
        .find_map(|(action, delta)| crate::config::take(ctx, cfg, action).then_some(delta)) else {
            return;
        };
        let ids = self.library_results();
        if ids.is_empty() {
            return;
        }
        let index = ids
            .iter()
            .position(|id| Some(*id) == self.selected)
            .map_or(0, |i| i.saturating_add_signed(delta).min(ids.len() - 1));
        self.select_reference(ids[index]);
        self.library.keyboard = true;
        self.library.reveal = true;
        ctx.memory_mut(|m| {
            if let Some(id) = m.focused() {
                m.surrender_focus(id);
            }
        });
    }

    pub(super) fn board_toolbar(&mut self, ui: &mut egui::Ui, rect: Rect) {
        let mut bar = pane(ui, rect.shrink2(vec2(12.0, 6.0)), "board-toolbar");
        let painter = ui.painter_at(rect);
        painter.hline(
            rect.x_range(),
            rect.bottom() - 1.0,
            Stroke::new(1.0, theme::LINE),
        );
        bar.horizontal(|ui| {
            for (view, label) in [
                (BoardView::Grid, "Grid"),
                (BoardView::Carousel, "Carousel"),
                (BoardView::Canvas, "Canvas"),
            ] {
                if ui.selectable_label(self.doc.view == view, label).clicked() {
                    self.set_view(view);
                }
            }
            if self.doc.view == BoardView::Canvas {
                return;
            }
            ui.separator();
            let id = ui.make_persistent_id("board-search");
            if std::mem::take(&mut self.library.focus_search) {
                ui.memory_mut(|m| m.request_focus(id));
            }
            let search = ui.add(
                egui::TextEdit::singleline(&mut self.library.query)
                    .id(id)
                    .hint_text("Search references")
                    .desired_width(190.0),
            );
            search.widget_info(|| {
                egui::WidgetInfo::labeled(egui::Role::TextInput, true, "Search references")
            });
            if search.changed() {
                self.library.reveal = true;
            }
            if !self.library.query.is_empty() && ui.small_button("Clear").clicked() {
                self.library.query.clear();
                self.library.reveal = true;
            }
            let previous_sort = self.doc.sort_for(self.library.scope);
            let mut sort = previous_sort;
            let sort_name = match sort {
                Some(BoardSort::Name) => "Name",
                None if self.library.scope == Scope::Recent => "Viewed order",
                _ => "Newest",
            };
            egui::ComboBox::from_id_salt("board-sort")
                .selected_text(sort_name)
                .show_ui(ui, |ui| {
                    if self.library.scope == Scope::Recent {
                        ui.selectable_value(&mut sort, None, "Viewed order");
                    }
                    ui.selectable_value(&mut sort, Some(BoardSort::Newest), "Newest");
                    ui.selectable_value(&mut sort, Some(BoardSort::Name), "Name");
                });
            if sort != previous_sort {
                if self.library.scope == Scope::Recent {
                    self.doc.recent_sort = sort;
                } else {
                    self.doc.sort = sort;
                }
                self.library.reveal = true;
                self.dirty = true;
            }
        });
    }

    pub(super) fn library_ui(&mut self, ui: &mut egui::Ui, rect: Rect, cfg: &Config) {
        let body = rect.shrink(10.0);
        let sidebar = Rect::from_min_max(body.min, pos2(body.left() + 156.0, body.bottom()));
        let inspector = Rect::from_min_max(pos2(body.right() - 244.0, body.top()), body.max);
        let strip = self.doc.view == BoardView::Carousel;
        let details = !strip || self.library.details;
        let gallery = Rect::from_min_max(
            pos2(sidebar.right() + 10.0, body.top()),
            pos2(
                if details {
                    inspector.left() - 10.0
                } else {
                    body.right()
                },
                body.bottom(),
            ),
        );
        let preview_painter = ui.painter_at(body);
        let mut library_ui = pane(ui, rect, "library-body");
        let ui = &mut library_ui;
        if self.library.enlarged {
            ui.disable();
            if ui.input(|i| {
                i.pointer.primary_clicked()
                    && i.pointer.hover_pos().is_some_and(|p| body.contains(p))
            }) {
                self.library.enlarged = false;
                self.library.keyboard = true;
            }
        }
        self.library_sidebar(ui, sidebar);
        let ids = self.library_results();
        if strip {
            if ui.input(|i| i.pointer.delta() != egui::Vec2::ZERO) {
                self.library.keyboard = false;
            }
            if !self.selected.is_some_and(|id| ids.contains(&id)) {
                self.library.enlarged = false;
            }
        }
        let previous = self.library.hover.take();
        self.gallery(ui, gallery, &ids, cfg);
        if details {
            self.library_inspector(ui, inspector, &ids, cfg);
        }
        if strip {
            let mut preview = self.selected.filter(|_| self.library.enlarged);
            if let Some((id, now)) = self.library.hover
                && !self.library.keyboard
                && preview.is_none()
            {
                let start = previous.filter(|p| p.0 == id).map_or(now, |p| p.1);
                self.library.hover = Some((id, start));
                if now - start >= 0.38 {
                    preview = Some(id)
                } else {
                    ui.ctx()
                        .request_repaint_after(std::time::Duration::from_millis(390));
                }
            }
            self.library.preview = preview;
            if let Some(id) = preview
                && let Some(texture) = self.thumb(ui.ctx(), id)
                && let Some(item) = self.doc.items.iter().find(|it| it.id == id)
            {
                let p = preview_painter;
                let px = vec2(item.px[0].max(1) as f32, item.px[1].max(1) as f32);
                let scale = ((body.width() - 40.) / px.x).min((body.height() - 72.) / px.y);
                p.rect_filled(body, 0, Color32::from_black_alpha(242));
                p.image(
                    texture,
                    Rect::from_center_size(body.center() - vec2(0., 16.), px * scale),
                    Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
                    Color32::WHITE,
                );
                p.text(
                    body.center_bottom() - vec2(0., 12.),
                    Align2::CENTER_BOTTOM,
                    &item.title,
                    theme::display(16.),
                    theme::TEXT,
                );
            }
        }
    }

    fn library_sidebar(&mut self, ui: &mut egui::Ui, rect: Rect) {
        ui.painter().rect_filled(rect, 6, theme::SURFACE);
        let mut child = pane(ui, rect.shrink(8.0), "board-folders");
        ScrollArea::vertical()
            .auto_shrink([false; 2])
            .show(&mut child, |ui| {
                ui.set_max_width(rect.width() - 24.0);
                for (scope, name) in [
                    (Scope::All, "All references"),
                    (Scope::Pinned, "Pinned"),
                    (Scope::Recent, "Recent"),
                    (Scope::Unfiled, "Unfiled"),
                ] {
                    if ui
                        .selectable_label(self.library.scope == scope, name)
                        .clicked()
                    {
                        self.set_library_scope(scope);
                    }
                }
                ui.separator();
                let current = match self.library.scope {
                    Scope::Folder(id) => Some(id),
                    _ => None,
                };
                let mut open_editor = false;
                if matches!(self.library.scope, Scope::All | Scope::Folder(_)) {
                    if ui
                        .small_button(if current.is_some() {
                            "+ Subfolder"
                        } else {
                            "+ Folder"
                        })
                        .clicked()
                    {
                        open_editor = true;
                        self.library.folder_edit = Some(FolderEdit {
                            rename: None,
                            parent: current,
                            name: String::new(),
                            focus: true,
                        });
                    }
                    if let Some(id) = current
                        && ui.small_button("Rename folder").clicked()
                    {
                        let name = self
                            .doc
                            .folders
                            .iter()
                            .find(|f| f.id == id)
                            .map(|f| f.name.clone())
                            .unwrap_or_default();
                        open_editor = true;
                        self.library.folder_edit = Some(FolderEdit {
                            rename: Some(id),
                            parent: None,
                            name,
                            focus: true,
                        });
                    }
                }
                if open_editor {
                    ui.ctx().request_repaint();
                } else if let Some(edit) = &mut self.library.folder_edit {
                    let id = ui.make_persistent_id("folder-name");
                    if std::mem::take(&mut edit.focus) {
                        ui.memory_mut(|m| m.request_focus(id));
                    }
                    let edit_response = ui.add(
                        egui::TextEdit::singleline(&mut edit.name)
                            .id(id)
                            .hint_text("Folder name")
                            .desired_width(112.0),
                    );
                    let enter =
                        edit_response.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                    let mut save = enter;
                    let mut cancel = false;
                    ui.horizontal(|ui| {
                        save |= ui.small_button("Save").clicked();
                        cancel = ui.small_button("Cancel").clicked();
                    });
                    if cancel {
                        self.library.folder_edit = None;
                    } else if save {
                        let result = match edit.rename {
                            Some(id) => self.doc.rename_folder(id, &edit.name).map(|()| id),
                            None => self.doc.create_folder(edit.parent, &edit.name),
                        };
                        match result {
                            Ok(id) => {
                                self.dirty = true;
                                self.set_library_scope(Scope::Folder(id));
                            }
                            Err(message) => self.toast = Some(message.into()),
                        }
                    }
                }
                let mut folders: Vec<_> = self
                    .doc
                    .folders
                    .iter()
                    .filter_map(|f| {
                        let path = self.doc.folder_path(f.id)?;
                        Some((
                            path.iter()
                                .map(|name| name.to_lowercase())
                                .collect::<Vec<_>>(),
                            f.id,
                            path.join(" / "),
                            f.name.clone(),
                        ))
                    })
                    .collect();
                folders.sort_unstable();
                for (path, id, full, name) in folders {
                    ui.horizontal(|ui| {
                        ui.add_space((path.len().saturating_sub(1).min(5) * 9) as f32);
                        if ui
                            .add(
                                egui::Button::selectable(
                                    self.library.scope == Scope::Folder(id),
                                    name,
                                )
                                .truncate(),
                            )
                            .on_hover_text(full)
                            .clicked()
                        {
                            self.set_library_scope(Scope::Folder(id));
                        }
                    });
                }
            });
    }

    fn gallery(&mut self, ui: &mut egui::Ui, rect: Rect, ids: &[u64], cfg: &Config) {
        let mut child = pane(ui, rect, "board-gallery");
        child.horizontal(|ui| {
            let scope = match self.library.scope {
                Scope::All => "All references".into(),
                Scope::Pinned => "Pinned".into(),
                Scope::Recent => "Recent".into(),
                Scope::Unfiled => "Unfiled".into(),
                Scope::Folder(id) => self.doc.folder_path(id).unwrap_or_default().join(" / "),
            };
            ui.label(
                RichText::new(ids.len().to_string())
                    .font(theme::mono(11.0))
                    .color(theme::MUTED),
            );
            ui.add(egui::Label::new(RichText::new(scope).font(theme::display(17.0))).truncate());
        });
        child.add_space(2.0);
        if ids.is_empty() {
            child.label(
                RichText::new(if !self.library.query.trim().is_empty() {
                    "No matching references."
                } else if matches!(
                    self.library.scope,
                    Scope::All | Scope::Unfiled | Scope::Folder(_)
                ) {
                    "Drop or paste images to add references."
                } else {
                    "No references here yet."
                })
                .color(theme::MUTED),
            );
            return;
        }
        let strip = self.doc.view == BoardView::Carousel;
        let tile = if strip {
            child.horizontal_wrapped(|ui| {
                if ui
                    .button(if self.library.details {
                        "Hide details"
                    } else {
                        "Details"
                    })
                    .clicked()
                {
                    self.library.details = !self.library.details;
                    self.library.reveal = true;
                }
                if ui.button("Enlarge").clicked() {
                    if !self.selected.is_some_and(|id| ids.contains(&id)) {
                        self.select_reference(ids[0]);
                    }
                    self.library.enlarged = true;
                }
                ui.label(
                    RichText::new(format!(
                        "{} / {} Browse    {} Enlarge    {} Attach",
                        cfg.label("board.left"),
                        cfg.label("board.right"),
                        cfg.label("board.note"),
                        cfg.label("board.toggle_brief")
                    ))
                    .color(theme::MUTED)
                    .font(theme::body(12.)),
                );
            });
            let size = (child.available_width() * 0.42)
                .clamp(270., 460.)
                .min(child.available_width() - 12.)
                .min(child.available_height() - 70.)
                .max(100.);
            child.add_space(((child.available_height() - size - 54.) * 0.42).max(0.));
            vec2(size, size + 34.)
        } else {
            GRID_TILE
        };
        let step = tile + vec2(GAP, GAP);
        let width = child.available_width();
        let columns = if strip {
            ids.len()
        } else {
            Self::grid_columns(width)
        };
        let rows = ids.len().div_ceil(columns);
        self.library.columns = columns;
        let area = if strip {
            ScrollArea::horizontal().max_height(step.y + 10.0)
        } else {
            ScrollArea::vertical()
        };
        let reveal = std::mem::take(&mut self.library.reveal);
        area.id_salt(if strip { "strip" } else { "grid" })
            .auto_shrink([false, true])
            .show_viewport(&mut child, |ui, viewport| {
                let content = vec2(
                    columns.min(ids.len()) as f32 * step.x - GAP,
                    rows as f32 * step.y - GAP,
                );
                let (_, content_rect) = ui.allocate_space(content);
                let left = (viewport.left() / step.x).floor() as usize;
                let right = ((viewport.right() / step.x).ceil() as usize).min(columns);
                let top = (viewport.top() / step.y).floor() as usize;
                let bottom = ((viewport.bottom() / step.y).ceil() as usize).min(rows);
                let tile_rect = |col: usize, row: usize| {
                    Rect::from_min_size(
                        content_rect.min + vec2(col as f32 * step.x, row as f32 * step.y),
                        tile,
                    )
                };
                for row in top..bottom {
                    for col in left..right {
                        if let Some(&id) = ids.get(row * columns + col) {
                            let rect = tile_rect(col, row);
                            if ui.is_rect_visible(rect) {
                                self.tile(ui, rect, id);
                            }
                        }
                    }
                }
                if reveal && let Some(index) = ids.iter().position(|id| Some(*id) == self.selected)
                {
                    ui.scroll_to_rect(
                        tile_rect(index % columns, index / columns),
                        strip.then_some(Align::Center),
                    );
                }
            });
    }

    fn grid_columns(width: f32) -> usize {
        ((width + GAP - 12.0) / (GRID_TILE.x + GAP))
            .floor()
            .max(1.0) as usize
    }

    fn tile(&mut self, ui: &mut egui::Ui, rect: Rect, id: u64) {
        let Some(item) = self.doc.items.iter().find(|i| i.id == id) else {
            return;
        };
        let label = item.title.clone();
        let pinned = item.pinned;
        let selected = self.selected == Some(id);
        let px = vec2(item.px[0].max(1) as f32, item.px[1].max(1) as f32);
        let r = ui.interact(
            rect,
            ui.make_persistent_id(("ref-tile", id)),
            Sense::click(),
        );
        r.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, selected, &label));
        let painter = ui.painter().clone();
        painter.rect_filled(
            rect,
            6,
            if r.hovered() {
                theme::RAISED
            } else {
                theme::SURFACE
            },
        );
        let image = Rect::from_min_max(rect.min + vec2(5.0, 5.0), rect.max - vec2(5.0, 27.0));
        painter.rect_filled(image, 3, theme::SURFACE2);
        if let Some(texture) = self.thumb(ui.ctx(), id) {
            let size = px * (image.width() / px.x).min(image.height() / px.y);
            painter.image(
                texture,
                Rect::from_center_size(image.center(), size),
                Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0)),
                Color32::WHITE,
            );
        } else {
            let failed = matches!(self.tex.get(&id), Some(Tex::Failed));
            painter.text(
                image.center(),
                Align2::CENTER_CENTER,
                if failed {
                    "Missing image"
                } else {
                    "Loading…"
                },
                theme::mono(10.0),
                if failed { theme::BAD } else { theme::MUTED },
            );
        }
        let title = Rect::from_min_max(
            pos2(rect.left() + 7.0, image.bottom() + 2.0),
            pos2(
                rect.right() - if pinned { 23.0 } else { 7.0 },
                rect.bottom() - 3.0,
            ),
        );
        ui.put(
            title,
            egui::Label::new(RichText::new(&label).font(theme::body(12.0))).truncate(),
        );
        if pinned {
            painter.circle_filled(
                pos2(rect.right() - 10.0, title.center().y),
                3.0,
                theme::ACCENT,
            );
        }
        painter.rect_stroke(
            rect,
            6,
            if selected || r.has_focus() {
                Stroke::new(2.5, theme::ACCENT)
            } else {
                Stroke::new(1.0, theme::LINE)
            },
            StrokeKind::Inside,
        );
        if r.clicked() {
            self.select_reference(id);
        }
        if self.doc.view == BoardView::Carousel {
            if r.hovered() && !self.library.keyboard {
                self.library.hover = Some((id, ui.input(|i| i.time)));
            }
            if r.clicked() {
                self.library.keyboard = true;
                r.surrender_focus();
            }
            if r.double_clicked() {
                self.library.enlarged = true;
            }
        } else {
            r.on_hover_text(label);
        }
    }

    fn library_inspector(&mut self, ui: &mut egui::Ui, rect: Rect, ids: &[u64], cfg: &Config) {
        ui.painter().rect_filled(rect, 6, theme::SURFACE);
        let mut child = pane(ui, rect.shrink(10.0), "library-inspector");
        let Some(id) = self.selected.filter(|id| ids.contains(id)) else {
            child.label(RichText::new("Select a reference to inspect it.").color(theme::MUTED));
            return;
        };
        let Some(item) = self.selected_item().cloned() else {
            return;
        };
        let mut edit = self
            .library
            .item_edit
            .take()
            .filter(|e| e.id == id)
            .unwrap_or_else(|| ItemEdit {
                id,
                title: item.title.clone(),
                tags: item.tags.join(", "),
            });
        ScrollArea::vertical()
            .id_salt(id)
            .auto_shrink([false; 2])
            .show(&mut child, |ui| {
                if ui
                    .selectable_label(
                        item.pinned,
                        if item.pinned {
                            "Unpin reference"
                        } else {
                            "Pin reference"
                        },
                    )
                    .clicked()
                {
                    self.checkpoint();
                    if let Some(it) = self.doc.items.iter_mut().find(|it| it.id == id) {
                        it.pinned = !it.pinned;
                    }
                }
                if ui
                    .button("Copy reference image")
                    .on_hover_text(cfg.label("board.copy"))
                    .clicked()
                {
                    self.copy_selected_image(ui.ctx());
                }
                ui.label("Title");
                ui.add(egui::TextEdit::singleline(&mut edit.title).desired_width(f32::INFINITY));
                ui.label("Tags");
                ui.add(
                    egui::TextEdit::singleline(&mut edit.tags)
                        .hint_text("Comma-separated tags")
                        .desired_width(f32::INFINITY),
                );
                let tags: Vec<_> = edit
                    .tags
                    .split(',')
                    .map(str::trim)
                    .filter(|tag| !tag.is_empty())
                    .map(str::to_owned)
                    .collect();
                let changed = edit.title.trim() != item.title || tags != item.tags;
                if ui
                    .add_enabled(changed, egui::Button::new("Save details"))
                    .clicked()
                {
                    if edit.title.trim().is_empty() {
                        self.toast = Some("Enter a reference title".into());
                    } else {
                        self.checkpoint();
                        if let Some(it) = self.doc.items.iter_mut().find(|it| it.id == id) {
                            it.title = edit.title.trim().into();
                            it.tags = tags;
                        }
                    }
                }
                let membership = item
                    .folder_id
                    .and_then(|id| self.doc.folder_path(id).map(|path| (id, path.join(" / "))));
                let mut destination = membership.as_ref().map(|(id, _)| *id);
                ui.label("Folder");
                egui::ComboBox::from_id_salt("move-reference")
                    .width(174.0)
                    .truncate()
                    .selected_text(
                        membership
                            .as_ref()
                            .map_or("Unfiled", |(_, name)| name.as_str()),
                    )
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut destination, None, "Unfiled");
                        let mut folders: Vec<_> = self
                            .doc
                            .folders
                            .iter()
                            .filter_map(|f| Some((self.doc.folder_path(f.id)?.join(" / "), f.id)))
                            .collect();
                        folders.sort_unstable();
                        for (path, folder) in folders {
                            ui.selectable_value(&mut destination, Some(folder), path);
                        }
                    });
                if destination != membership.map(|(id, _)| id) {
                    self.checkpoint();
                    if let Err(message) = self.doc.move_reference(id, destination) {
                        self.toast = Some(message.into());
                    }
                }
                ui.separator();
                self.reference_notes(ui, id, cfg);
            });
        self.library.item_edit = Some(edit);
    }

    pub(super) fn clear_item_edit(&mut self) {
        self.library.item_edit = None;
    }
}
