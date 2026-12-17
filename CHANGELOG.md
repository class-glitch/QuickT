# Changelog

## 1.2.0 — 2026-12-17

* Added 87 bundled terms across frontend, engineering, interface patterns, writing and tone, and AI agents, each with a prompt example. 56 cite Wikipedia.
* Added a Lookup demo GIF to the README (`scripts/demo-gif.sh` re-records it).
* Added a Flatpak manifest and an AUR `quickt-bin` PKGBUILD under `packaging/`.

## 1.1.0 — 2026-12-17

* Introduced Pip, monochrome controls and Adwaita Sans. Lookup gives the selected definition more space.
* Enlarged Board carousel images and added hover preview, keyboard zoom and an optional inspector.
* Added 26 bundled terms, typo matching, example search and offline related terms. Fixed a Unicode search crash.
* Added a direct New note action, prompt examples, compact import review and a [Markdown starter](docs/examples/notebook.md).
* Reused indexed keys and related results and skipped offscreen result text layout.

## 1.0.0 — 2026-12-16

First public release of QuickT: a summonable, offline-first Linux desktop companion
for finding precise terminology, sketching an idea, collecting visual references and
writing a prompt for an AI agent.

### Highlights

- **Lookup** (`Ctrl+1`): semantic and keyword search across the bundled knowledge base,
  with definitions, example phrasing, related terms, cited Wikipedia references and a
  local dictionary you can extend.
- **Sketch** (`Ctrl+2`): fast freehand/vector sketching with shapes, text, sticky notes,
  arrows, colours, fills, selection, pan/zoom, undo/redo, PNG copy and session recovery.
- **Reference Board** (`Ctrl+3`): Grid, Carousel and Canvas views over the same library,
  with folders, tags, search, pinning, recent items, borrow/avoid notes, prompt
  attachments and full-resolution image copy.
- **Prompt Architect** (`Ctrl+4`): templates, structured writing, local rule-based
  critique, terminology insertion, compile preview, draft persistence and Markdown/image
  export folders.
- **Documentation import**: Markdown and text-based PDF terminology extraction with an
  editable preview, duplicate detection, ambiguity warnings and a review state for
  inferred entries.
- **Linux packaging**: user-level `install.sh` / `uninstall.sh`, GNOME Super+Space
  binding with input-source shortcut backup and restoration, desktop entry, icon and
  bundled model.

### Import compatibility

- Markdown: pipe tables (`Term`/`Definition` and common column-name synonyms), ATX
  headings with definitions, definition lists (`Term` + `: Definition`), bullet lists,
  explicit `Term: Definition` / dash forms, fenced-code and HTML-comment exclusion, and
  conservative definitional sentence extraction from prose.
- Text PDFs: single-line pairs, wrapped definitions, bullet lists, indented
  definition-list layouts, heading/paragraph pairs, definitional sentences and aligned
  two-column term/definition tables. Extracted page citations are retained.
- Review safeguards: inferred associations start unchecked; explicit duplicates against
  the dictionary are never overwritten; conflicting definitions within one document are
  marked **Ambiguous**; same-name/same-definition rows are **Duplicate**; malformed or
  unparseable content increments the **Unrecognized** counter; definitions are extracted
  from the source (prose-inferred entries normalize whitespace and capitalize the first
  letter), never generated.

### Verification and stabilization

- Added unit and real-window regression coverage for the new importer, PDF fixtures,
  reference library, clipboard image transfer and previously uncovered shortcuts.
- Verified clipboard image bytes with an independent X11 receiver for both the seeded
  reference library and a freshly pasted image.
- Fixed the documented `Ctrl+Shift+R` (“Copy review request”) shortcut, which was exposed
  in the shortcut reference but not wired to the command.
- Made scripted-window tests deterministic by disabling vsync in scripted mode; blocking
  swaps on a background window could throttle frame delivery to about 1 fps and turn
  synthetic clicks into long presses.
- Fixed Markdown/PDF import false positives from lowercase prose fragments, form labels
  and unrelated PDF columns, and added an explicit review path for inferred entries.
- Verified persistence, corruption recovery, legacy brief migration, draft recovery,
  export, settings reload, offline behaviour and the headless benchmark suite.

### Known limitations

- Scanned/image-only PDFs require OCR before import; `.docx`, `.txt` and image documents
  are rejected as unsupported.
- Complex multi-column PDF page layouts, setext Markdown headings and arbitrary HTML
  documents are not interpreted as terminology sources.
- Clipboard interoperability was verified on X11 through GNOME XWayland; native Wayland
  clipboard behaviour was not tested.
- GNOME's Super+Space binding is installed through `gsettings`; other desktop
  environments need a manual shortcut.
- Semantic search quality and speed depend on the bundled small static embedding model;
  keyword search works without it.
