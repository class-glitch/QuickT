//! ~/.config/quickt/config.toml: knowledge updates, export, and every keyboard shortcut.
use eframe::egui::{self, Key, Modifiers};
use std::collections::HashMap;
use std::path::Path;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Binding {
    pub key: Key,
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
}

impl Binding {
    pub fn parse(s: &str) -> Result<Binding, String> {
        let s = s.trim();
        if s.is_empty() {
            return Err("empty binding".into());
        }
        let (mut ctrl, mut shift, mut alt) = (false, false, false);
        // "Ctrl+Plus" style; a bare "+" key is spelled "Plus".
        let parts: Vec<&str> = s.split('+').map(str::trim).collect();
        let (key_part, mods) = parts.split_last().ok_or("empty")?;
        for m in mods {
            match m.to_ascii_lowercase().as_str() {
                "ctrl" | "control" | "cmd" | "super" => ctrl = true,
                "shift" => shift = true,
                "alt" | "option" => alt = true,
                other => return Err(format!("unknown modifier '{other}'")),
            }
        }
        let key_name = if key_part.len() == 1 {
            key_part.to_ascii_uppercase()
        } else {
            key_part.to_string()
        };
        let key = Key::from_name(&key_name)
            .or_else(|| Key::from_name(key_part))
            .ok_or_else(|| format!("unknown key '{key_part}'"))?;
        Ok(Binding {
            key,
            ctrl,
            shift,
            alt,
        })
    }

    pub fn label(&self) -> String {
        let mut s = String::new();
        if self.ctrl {
            s.push_str("Ctrl+");
        }
        if self.alt {
            s.push_str("Alt+");
        }
        if self.shift {
            s.push_str("Shift+");
        }
        let name = match self.key {
            Key::Enter => "Enter".to_string(),
            Key::Escape => "Esc".to_string(),
            Key::OpenBracket => "[".to_string(),
            Key::CloseBracket => "]".to_string(),
            Key::Delete => "Del".to_string(),
            Key::Backspace => "Bksp".to_string(),
            Key::ArrowUp => "Up".to_string(),
            Key::ArrowDown => "Down".to_string(),
            Key::ArrowLeft => "Left".to_string(),
            Key::ArrowRight => "Right".to_string(),
            k => k.symbol_or_name().to_string(),
        };
        s.push_str(&name);
        s
    }

    pub fn is_plain(&self) -> bool {
        !self.ctrl && !self.alt
    }

    fn matches(&self, key: Key, physical: Option<Key>, m: Modifiers) -> bool {
        let key_ok = key == self.key || physical == Some(self.key);
        key_ok && (m.ctrl || m.command) == self.ctrl && m.shift == self.shift && m.alt == self.alt
    }
}

/// (action id, default bindings, description). The order is the order in the generated file.
pub const ACTIONS: &[(&str, &[&str], &str)] = &[
    ("mode.lookup", &["Ctrl+1"], "Lookup: search terminology"),
    ("mode.sketch", &["Ctrl+2"], "Sketch canvas"),
    ("mode.board", &["Ctrl+3"], "Reference board"),
    ("mode.brief", &["Ctrl+4"], "Prompt Architect"),
    ("mode.next", &["Ctrl+Tab"], "Next mode"),
    (
        "app.actions",
        &["Ctrl+K"],
        "Show actions for the current view",
    ),
    ("app.dismiss", &["Escape"], "Back / dismiss QuickT"),
    ("app.help", &["F1", "Ctrl+Slash"], "Shortcut cheat sheet"),
    ("brief.copy", &["Ctrl+Shift+C"], "Copy prompt (Markdown)"),
    ("brief.copy_sketch", &["Ctrl+Shift+I"], "Copy sketch as PNG"),
    ("brief.export", &["Ctrl+E"], "Export prompt folder"),
    ("prompt.write", &["Alt+1"], "Prompt: write freely"),
    (
        "prompt.structure",
        &["Alt+2"],
        "Prompt: structured sections",
    ),
    ("prompt.critique", &["Alt+3"], "Prompt: critique"),
    ("prompt.compile", &["Alt+4"], "Prompt: compile & export"),
    ("prompt.new", &["Ctrl+N"], "Prompt: new from template"),
    ("prompt.drafts", &["Ctrl+O"], "Prompt: open drafts"),
    (
        "prompt.template",
        &["Ctrl+T"],
        "Prompt: add template sections",
    ),
    ("prompt.sort", &["Ctrl+Shift+Enter"], "Prompt: sort writing"),
    ("prompt.terms", &["Ctrl+J"], "Prompt: find a term to insert"),
    ("prompt.next_section", &["Alt+Down"], "Prompt: next section"),
    (
        "prompt.prev_section",
        &["Alt+Up"],
        "Prompt: previous section",
    ),
    (
        "prompt.move_down",
        &["Alt+Shift+Down"],
        "Prompt: section down",
    ),
    ("prompt.move_up", &["Alt+Shift+Up"], "Prompt: section up"),
    ("prompt.skip", &["Alt+X"], "Prompt: skip section"),
    ("prompt.hint", &["Alt+H"], "Prompt: explain section"),
    (
        "prompt.review",
        &["Ctrl+Shift+R"],
        "Prompt: AI review request",
    ),
    ("kb.copy_def", &["Ctrl+Enter"], "Copy term with definition"),
    ("kb.pin", &["Ctrl+P"], "Pin term to the current prompt"),
    ("kb.add", &["Ctrl+N"], "Add your own term"),
    ("kb.updates", &["Ctrl+U"], "Review knowledge updates"),
    (
        "kb.open_source",
        &["Ctrl+O"],
        "Open the source of a term or reference",
    ),
    ("edit.undo", &["Ctrl+Z"], "Undo"),
    ("edit.redo", &["Ctrl+Shift+Z", "Ctrl+Y"], "Redo"),
    ("edit.delete", &["Delete", "Backspace"], "Delete selection"),
    ("edit.duplicate", &["Ctrl+D"], "Duplicate selection"),
    ("edit.select_all", &["Ctrl+A"], "Select all"),
    (
        "edit.clear",
        &["Ctrl+Shift+Backspace"],
        "Clear canvas (undoable)",
    ),
    ("view.fit", &["Shift+1"], "Zoom to fit"),
    ("view.reset", &["Shift+0"], "Zoom to 100%"),
    ("view.zoom_in", &["Ctrl+Equals", "Ctrl+Plus"], "Zoom in"),
    ("view.zoom_out", &["Ctrl+Minus"], "Zoom out"),
    ("tool.select", &["V"], "Select / move"),
    ("tool.hand", &["H"], "Hand (pan)"),
    ("tool.draw", &["D", "P"], "Freehand sketch"),
    ("tool.eraser", &["E"], "Eraser"),
    ("tool.rect", &["R"], "Rectangle"),
    ("tool.block", &["B"], "Solid block"),
    ("tool.ellipse", &["O"], "Ellipse"),
    ("tool.arrow", &["A"], "Arrow"),
    ("tool.line", &["L"], "Line"),
    ("tool.text", &["T"], "Text"),
    ("tool.note", &["N"], "Sticky note"),
    ("tool.picker", &["I"], "Colour picker (pick from shape)"),
    ("style.fill", &["F"], "Cycle fill: none / tint / solid"),
    ("style.size_down", &["OpenBracket"], "Smaller stroke / text"),
    ("style.size_up", &["CloseBracket"], "Larger stroke / text"),
    ("style.color1", &["1"], "Colour 1 (white)"),
    ("style.color2", &["2"], "Colour 2 (grey)"),
    ("style.color3", &["3"], "Colour 3 (red)"),
    ("style.color4", &["4"], "Colour 4 (orange)"),
    ("style.color5", &["5"], "Colour 5 (yellow)"),
    ("style.color6", &["6"], "Colour 6 (green)"),
    ("style.color7", &["7"], "Colour 7 (blue)"),
    ("style.color8", &["8"], "Colour 8 (violet)"),
    ("style.color9", &["9"], "Colour 9 (pink)"),
    ("board.tidy", &["G"], "Tidy references into a grid"),
    ("board.toggle_brief", &["Ctrl+B"], "Attach ref to prompt"),
    (
        "board.note",
        &["Enter"],
        "Canvas: notes · Carousel: enlarge",
    ),
    ("board.copy", &["Ctrl+C"], "Copy reference image"),
    ("board.search", &["Ctrl+F"], "Search references"),
    ("board.left", &["Left"], "Library: focus left"),
    ("board.right", &["Right"], "Library: focus right"),
    ("board.up", &["Up"], "Library: focus up"),
    ("board.down", &["Down"], "Library: focus down"),
];

#[derive(Clone, Debug)]
pub struct Config {
    pub update_interval_days: f32,
    pub auto_accept: bool,
    pub updates_enabled: bool,
    pub export_dir: String,
    pub keys: HashMap<&'static str, Vec<Binding>>,
    pub warnings: Vec<String>,
}

impl Default for Config {
    fn default() -> Self {
        let mut keys = HashMap::new();
        for (id, defs, _) in ACTIONS {
            keys.insert(
                *id,
                defs.iter()
                    .map(|d| Binding::parse(d).expect("default binding"))
                    .collect(),
            );
        }
        Config {
            update_interval_days: 7.0,
            auto_accept: false,
            updates_enabled: true,
            export_dir: String::new(),
            keys,
            warnings: Vec::new(),
        }
    }
}

pub fn default_file() -> String {
    let mut s = String::from(
        "# QuickT configuration. Edit and save; QuickT reloads it automatically.\n\
         # Delete this file to restore defaults.\n\n\
         [knowledge]\n\
         # Fetch cited reference text from English Wikipedia every N days (0 disables updates).\n\
         update_interval_days = 7\n\
         # false = every update waits in the review queue (Ctrl+U) before it is used.\n\
         auto_accept = false\n\n\
         [export]\n\
         # Default project folder for \"Export brief folder\" (empty = last used).\n\
         default_dir = \"\"\n\n\
         [keys]\n\
         # Modifiers: Ctrl, Shift, Alt. Keys: A-Z, 0-9, F1-F12, Enter, Escape, Tab, Space, Delete,\n\
         # Backspace, OpenBracket, CloseBracket, Minus, Equals, Plus, Slash, arrows (Up/Down/Left/Right).\n\
         # Use a list for several bindings. Plain letter keys only fire while no text field is focused.\n",
    );
    for (id, defs, desc) in ACTIONS {
        let list = if defs.len() == 1 {
            format!("\"{}\"", defs[0])
        } else {
            format!(
                "[{}]",
                defs.iter()
                    .map(|d| format!("\"{d}\""))
                    .collect::<Vec<_>>()
                    .join(", ")
            )
        };
        s.push_str(&format!(
            "{:<22} = {:<34} # {}\n",
            format!("\"{id}\""),
            list,
            desc
        ));
    }
    s
}

impl Config {
    pub fn parse(text: &str) -> Config {
        let mut cfg = Config::default();
        let table: toml::Table = match text.parse() {
            Ok(t) => t,
            Err(e) => {
                cfg.warnings.push(format!(
                    "config.toml has a syntax error, using defaults: {}",
                    e.message()
                ));
                return cfg;
            }
        };
        if let Some(k) = table.get("knowledge").and_then(|v| v.as_table()) {
            if let Some(v) = k.get("update_interval_days") {
                match v.as_float().or_else(|| v.as_integer().map(|i| i as f64)) {
                    Some(d) if d >= 0.0 => cfg.update_interval_days = d as f32,
                    _ => cfg
                        .warnings
                        .push("knowledge.update_interval_days must be a number ≥ 0".into()),
                }
            }
            if let Some(v) = k.get("auto_accept").and_then(|v| v.as_bool()) {
                cfg.auto_accept = v;
            }
        }
        cfg.updates_enabled = cfg.update_interval_days > 0.0;
        if let Some(d) = table
            .get("export")
            .and_then(|v| v.get("default_dir"))
            .and_then(|v| v.as_str())
        {
            cfg.export_dir = d.to_string();
        }
        if let Some(keys) = table.get("keys").and_then(|v| v.as_table()) {
            for (name, val) in keys {
                let Some((id, _, _)) = ACTIONS.iter().find(|(id, _, _)| id == name) else {
                    cfg.warnings
                        .push(format!("unknown action '{name}' in [keys]"));
                    continue;
                };
                let specs: Vec<String> = match val {
                    toml::Value::String(s) => vec![s.clone()],
                    toml::Value::Array(a) => a
                        .iter()
                        .filter_map(|x| x.as_str().map(String::from))
                        .collect(),
                    _ => {
                        cfg.warnings
                            .push(format!("[keys] {name}: expected a string or list"));
                        continue;
                    }
                };
                let mut parsed = Vec::new();
                for sp in &specs {
                    match Binding::parse(sp) {
                        Ok(b) => parsed.push(b),
                        Err(e) => cfg.warnings.push(format!("[keys] {name}: {e}")),
                    }
                }
                if !parsed.is_empty() || specs.is_empty() {
                    cfg.keys.insert(id, parsed);
                }
            }
        }
        cfg
    }

    pub fn load_or_create(path: &Path) -> Config {
        match std::fs::read_to_string(path) {
            Ok(t) => Config::parse(&t),
            Err(_) => {
                let _ = crate::util::atomic_write(path, default_file().as_bytes());
                Config::default()
            }
        }
    }

    pub fn label(&self, action: &str) -> String {
        self.keys
            .get(action)
            .and_then(|b| b.first())
            .map(|b| b.label())
            .unwrap_or_default()
    }

    pub fn bindings(&self, action: &str) -> &[Binding] {
        self.keys.get(action).map(|v| v.as_slice()).unwrap_or(&[])
    }
}

/// Keyboard events of one frame, matched against configured bindings.
pub struct KeyFrame {
    presses: Vec<(Key, Option<Key>, Modifiers)>,
    pub text_focus: bool,
}

/// Like `KeyFrame::hit_global`, but removes the key event so a focused text field doesn't also act on it.
pub fn take(ctx: &egui::Context, cfg: &Config, action: &str) -> bool {
    let binds = cfg.bindings(action).to_vec();
    if binds.is_empty() {
        return false;
    }
    ctx.input_mut(|i| {
        let pos = i.events.iter().position(|e| {
            matches!(e, egui::Event::Key { key, physical_key, pressed: true, modifiers, .. }
                if binds.iter().any(|b| b.matches(*key, *physical_key, *modifiers)))
        });
        match pos {
            Some(p) => {
                i.events.remove(p);
                true
            }
            None => false,
        }
    })
}

impl KeyFrame {
    pub fn capture(ctx: &egui::Context) -> KeyFrame {
        let presses = ctx.input(|i| {
            i.events
                .iter()
                .filter_map(|e| match e {
                    egui::Event::Key {
                        key,
                        physical_key,
                        pressed: true,
                        modifiers,
                        ..
                    } => Some((*key, *physical_key, *modifiers)),
                    _ => None,
                })
                .collect()
        });
        KeyFrame {
            presses,
            text_focus: ctx.egui_wants_keyboard_input(),
        }
    }

    /// True if `action` fired. Plain (unmodified) bindings are suppressed while typing.
    pub fn hit(&self, cfg: &Config, action: &str) -> bool {
        cfg.bindings(action).iter().any(|b| {
            if self.text_focus
                && (b.is_plain()
                    || matches!(b.key, Key::A | Key::Z | Key::Y | Key::C | Key::V | Key::X))
            {
                return false;
            }
            self.presses.iter().any(|(k, p, m)| b.matches(*k, *p, *m))
        })
    }

    /// Like `hit`, but also fires while a text field is focused (for global, modified shortcuts).
    pub fn hit_global(&self, cfg: &Config, action: &str) -> bool {
        cfg.bindings(action).iter().any(|b| {
            (!b.is_plain() || b.key == Key::Escape || b.key.name().starts_with('F'))
                && self.presses.iter().any(|(k, p, m)| b.matches(*k, *p, *m))
        })
    }

    pub fn raw(&self, key: Key, m: Modifiers) -> bool {
        self.presses.iter().any(|(k, _, mm)| {
            *k == key && mm.ctrl == m.ctrl && mm.shift == m.shift && mm.alt == m.alt
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn parse_bindings() {
        let b = Binding::parse("Ctrl+Shift+C").unwrap();
        assert!(b.ctrl && b.shift && !b.alt && b.key == Key::C);
        assert_eq!(Binding::parse("[").unwrap().key, Key::OpenBracket);
        assert_eq!(Binding::parse("Shift+1").unwrap().key, Key::Num1);
        assert!(Binding::parse("Hyper+X").is_err());
        assert_eq!(Binding::parse("ctrl+k").unwrap().label(), "Ctrl+K");
    }
    #[test]
    fn default_file_round_trips() {
        let cfg = Config::parse(&default_file());
        assert!(cfg.warnings.is_empty(), "{:?}", cfg.warnings);
        assert_eq!(cfg.keys.len(), ACTIONS.len());
        assert_eq!(cfg.label("brief.copy"), "Ctrl+Shift+C");
    }
    #[test]
    fn user_overrides_and_bad_values() {
        let cfg = Config::parse(
            "[knowledge]\nupdate_interval_days = 0\n[keys]\n\"tool.draw\" = \"S\"\n\"nope\" = \"X\"\n\"tool.rect\" = \"Ctrl+Nope\"\n",
        );
        assert!(!cfg.updates_enabled);
        assert_eq!(cfg.bindings("tool.draw")[0].key, Key::S);
        assert_eq!(cfg.warnings.len(), 2);
        assert_eq!(
            cfg.bindings("tool.rect")[0].key,
            Key::R,
            "bad binding keeps default"
        );
        let broken = Config::parse("[[[");
        assert_eq!(broken.warnings.len(), 1);
    }
}
