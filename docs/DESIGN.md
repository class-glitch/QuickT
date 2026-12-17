# QuickT — design

## Product vision
QuickT is a black, summonable studio for **turning a feeling into a brief an AI agent can act on**.
One key (Super+Space) opens it; Esc peels back one layer at a time and finally hides it.
The loop it optimises is the one in the Field Notebook:

```
summon → discover the term → sketch the idea → collect references → export the brief → back to code
         Lookup (Ctrl+1)     Sketch (Ctrl+2)    Board (Ctrl+3)        Prompt (Ctrl+4)
```

Success = less ambiguity per prompt, not longer prompts (notebook, p.1 "main rule").

## What each reference contributed (principles, not looks)

| Reference | Borrowed | Deliberately avoided |
|---|---|---|
| **Raycast** | One input owns the screen; grouped results; footer action bar that always shows the primary action + its key; Ctrl+K actions; everything keyboard-reachable; Esc steps back | Glass blur / wallpaper bleed (cost + noise), app-launcher scope |
| **FLame concept search** (attached feature) | Describe it in plain words → ranked concepts, one-line definitions, copy button per row | Nothing — implemented as the Lookup mode with local semantic search |
| **tldraw** (sketch screenshot) | Floating bottom toolbar of single-letter tools, compact style panel (9 colours, S/M/L/XL, fill), sticky notes, arrows, dot grid, zoom badge | Page menus, multiplayer chrome, hand-drawn font |
| **Paint / Paint 3D** | Immediacy: pick a colour with a number key, draw at once; solid "block" tool; colour picker; status bar with coordinates | Ribbon UI, layers panel, generative "Cocreator" (needs paid AI) |
| **PureRef-style moodboard** | Borderless infinite board, paste/drop lands where you are, free move/scale, no folders | Overlap chaos → `G` tidies into rows; every image carries source + borrow/avoid notes (notebook p.4 "reference rule") |
| **Field Notebook** | Seed vocabulary with page citations, O–I–C–V brief structure, prompt templates, evaluation rubric | — |

## Visual language
QuickT uses a black background, white primary actions and quiet gray secondary text.
Adwaita Sans regular and semibold carry the interface. JetBrains Mono is reserved for
compact hints and data. Pip, the pixel rabbit, sits beside the wordmark.
In Lookup the selected term takes priority. In Carousel a large horizontal image strip
takes priority, with optional details and a temporary enlarged preview.

## Architecture (and why)
Environment inspected: a Linux desktop (GNOME/Wayland with XWayland) and Rust 1.100,
with no GTK/WebKit development headers installed.

* **Pure Rust, egui/eframe on OpenGL (glow)** — one ~19 MB binary, no system packages, no sudo,
  ~100–200 ms to first frame. Tauri was rejected: needs WebKitGTK dev packages and ~2–3× memory.
* **Runs through XWayland** when available: GNOME/Wayland gives no file drag-and-drop to winit,
  no window centring and unreliable focus. Display scale is 1, so there is no blur penalty.
  `QUICKT_WAYLAND=1` forces native Wayland.
* **Summon** = GNOME custom shortcut → `quickt`. A Unix socket makes it single-instance:
  a second launch while QuickT is focused dismisses it (toggle); otherwise the old window saves and
  hands off to a fresh, focused one. No resident daemon.
* **Semantic search offline** with model2vec `potion-base-8M` (MIT, 30 MB, int8 in RAM): ~0.2 ms/query,
  hybrid with lexical matching on names and plain-language aliases. Falls back to keyword search if the
  model is missing.
* **Knowledge updates**: English Wikipedia Action API (allow-listed host, batched 20 titles/request,
  1.5 s pacing, Retry-After back-off, resumable). Extracts are validated (no disambiguation, revision id,
  length) and go into a **review queue** (Ctrl+U) unless `auto_accept = true`. Rejections are remembered
  per revision. Citations keep source, title, URL, licence (CC BY-SA 4.0) and retrieval date.
  The seed's Wikipedia intros are bundled (`quickt --build-seed-refs assets/kb/seed-refs.json` refreshes
  them), so a fresh install has cited references offline and the first update only queues real changes.
* **Deduplication**: names and aliases are normalised (case, punctuation, plural); a name colliding with
  another entry's name/alias merges citations and aliases; shared aliases alone never merge. Adding a term
  that already exists is refused with a pointer to the existing one.
* **Persistence**: JSON files in `~/.local/share/quickt`, autosaved ~0.6 s after changes and on exit;
  atomic writes (temp + fsync + rename) with a `.bak` of the previous save; unreadable files are
  quarantined (`*.corrupt-<time>`), never overwritten, and the backup is restored automatically.
  Every file carries a schema version `v` for future migrations.
* **Clipboard** survives QuickT closing: copies are handed to a short-lived helper
  (`quickt --clip-serve`, like `wl-copy`) that exits as soon as another app owns the clipboard (max 12 h).
* **Export** renders the sketch on the CPU (tiny-skia + ab_glyph) — deterministic and window-independent.

## Prompt Architect (added later)
* **It replaces the Brief tab instead of sitting beside it.** Two modules that both compile and export
  prompts would split attention. The brief's O·I·C·V form lives on as a template, and old briefs migrate
  into the first draft.
* **It teaches rather than generates.** Sorting freeform text only moves your sentences. Critique explains
  why and how, and links to dictionary terms. It never rewrites. The optional "deeper review" hands a coaching request to
  *your* agent, so nothing here needs a paid or online model.
* **Critique is rules, not a model:** instant, explainable, testable and offline. Semantic help comes from
  the same local embedding model as Lookup (term suggestions and precise-word chips).
* **Progressive disclosure:** a template shows only its sections. Explanations and examples sit behind `?`
  / `Alt+H`, and the rail appears only where it helps (Write, Structure, Critique).
* **Attachments are per draft.** The board stays a shared library, so nothing on it is dimmed and attached
  items get a mark. New imports attach to the current draft, like the old brief behaviour.
* **Storage:** one `prompt.json` (drafts, custom templates, last view). It uses the same atomic write,
  `.bak`, quarantine and schema version as every other file.
