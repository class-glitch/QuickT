# QuickT

**Describe it vaguely, get the exact term to tell your AI.**

![Typing vague descriptions into QuickT Lookup and getting Visual hierarchy, Stacking context and Sycophancy](docs/demo-lookup.gif)

Type what you mean in plain words, such as *"the eye doesn't know where to look first"*,
and QuickT finds the precise term (**visual hierarchy**). You also get a definition, a
ready-to-paste prompt phrase and a cited reference. It covers 359 terms across design,
frontend, engineering, writing and AI agents. Search runs fully offline in under a
millisecond, and QuickT opens with Super+Space.

When the right word isn't enough, the same window lets you sketch the idea, collect
references and write the prompt:
**find the right words → sketch the idea → collect references → write and check the prompt → export it.**
Version 1.2.0. Black, fast, free. Built in Rust for Linux (GNOME tested).

| Mode | Key | What it does |
|---|---|---|
| Lookup | `Ctrl+1` | Describe a feeling in plain words; get the design/dev term, its definition, "say it like" phrasing, related terms and a cited Wikipedia reference |
| Sketch | `Ctrl+2` | tldraw-speed canvas: `D` sketch · `R` box · `B` solid block · `O` ellipse · `A` arrow · `L` line · `T` text · `N` sticky note · `E` eraser · `I` colour picker · `1–9` colour · `[ ]` size · `F` fill |
| Board | `Ctrl+3` | Browse references in Grid, Carousel or Canvas; paste or drop images; copy the original image back to the clipboard; note what to **borrow** and **avoid** |
| Prompt | `Ctrl+4` | **Prompt Architect** — Write freely · Structure · Critique · Compile (`Alt+1–4`). Templates per task, terms inserted at your cursor, sketch + references attached. `Ctrl+Shift+C` copy, `Ctrl+E` export a folder into your project |

`Ctrl+K` shows actions for the current view, `F1` lists every shortcut, `Esc` steps back and finally hides QuickT.

| | |
|---|---|
| ![Lookup searching terminology](docs/screenshots/lookup.png) | ![Sketch canvas](docs/screenshots/sketch.png) |
| ![Reference Board library](docs/screenshots/board.png) | ![Prompt Architect](docs/screenshots/prompt.png) |

## Requirements

* A Linux desktop with X11 or XWayland. GNOME is tested; native Wayland is available with
  `QUICKT_WAYLAND=1` but is not the tested default. macOS and Windows are not supported.
* An OpenGL-capable graphics driver (QuickT draws through `glow`/OpenGL).
* Rust **1.95 or newer** (the bundled `eframe`/`egui` 0.38 dependencies declare MSRV 1.95;
  edition 2024) and Cargo only if building from source. The 1.2.0 build was compiled and
  tested with Rust 1.100.0. A C linker and the usual OpenGL/X11 or Wayland development
  libraries may be needed by the Rust toolchain.
* Optional runtime tools:
  * **Poppler `pdftotext`** and `timeout` (coreutils) for PDF terminology import.
  * **Zenity** for the Import file picker; drag-and-drop works without it.
  * **`curl`** for Wikipedia knowledge updates and image-link imports.
  * **Python 3** for `install.sh`'s GNOME input-source shortcut backup/restore.
  * **`wl-copy`** as a clipboard fallback on native Wayland.

No sudo, no background service and no resident daemon are needed. `install.sh` installs
only into your home directory and GNOME's user settings.

## Install / uninstall

```bash
./install.sh            # builds with Cargo --locked, installs to ~/.local, binds Super+Space (GNOME)
./install.sh --no-hotkey
./uninstall.sh          # removes the program and the shortcut, restores your input-source key; keeps your data
./uninstall.sh --purge  # …and deletes data + settings
```

The installer copies `target/release/quickt` to `~/.local/bin/quickt`, the bundled semantic
model to `~/.local/share/quickt/model`, and a desktop entry and icon for your application
menu. Re-running it is safe. On GNOME, Super+Space is freed from input-source switching
(Shift+Super+Space still switches); the original value is backed up and restored on
uninstall. On other desktops bind `~/.local/bin/quickt` in your keyboard settings.

For a reproducible build from source:

```bash
cargo build --release --locked
./target/release/quickt
```

`Cargo.lock` is committed and `install.sh` uses `--locked`.

For a portable Linux build, run `./packaging/portable.sh`. It writes a compressed archive
and SHA-256 checksum to `target/`. Extract it and launch `bin/quickt`. Keep `share/` next
to `bin/` for offline search. This uses the same user data as the installed app unless you
set `QUICKT_HOME` to a separate directory.

### Packages

* **AUR (Arch):** `packaging/aur/` holds a `quickt-bin` PKGBUILD that installs the
  release tarball. Install it with `makepkg -si` from that folder.
* **Flatpak:** `packaging/flatpak/` holds the manifest for
  `io.github.class_glitch.QuickT`. To build and install it locally:

  ```bash
  cd packaging/flatpak
  flatpak run org.flatpak.Builder --user --install --force-clean build io.github.class_glitch.QuickT.yml
  ```

  The sandbox can't add a GNOME shortcut, so bind
  `flatpak run io.github.class_glitch.QuickT` to Super+Space in Settings → Keyboard →
  Custom Shortcuts. Flatpak data lives in `~/.var/app/io.github.class_glitch.QuickT/`,
  separate from a `./install.sh` install. After changing `Cargo.lock`, regenerate the crate
  list with `packaging/flatpak/cargo-sources.py Cargo.lock packaging/flatpak/cargo-sources.json`.

### Windows (preview)

Every push runs the `windows` GitHub Actions workflow (`.github/workflows/windows.yml`):
clippy, the unit tests, a release build, and `packaging/windows/package.ps1`. Download
the `quickt-windows-x64` artifact from the run. It contains `quickt.exe`, the model, and
`install.cmd`, `uninstall.cmd` and `run-tests.cmd` (wrappers for the `.ps1` scripts), plus
`README-Windows.txt`.

* `install.cmd` copies QuickT to `%LOCALAPPDATA%\Programs\QuickT` and adds a Start Menu
  shortcut with the hotkey **Ctrl+Alt+F12** (Windows doesn't allow Space in shortcut
  hotkeys). Pressing it again hides QuickT. `uninstall.cmd` removes the app and keeps
  your data.
* Data lives in `%LOCALAPPDATA%\QuickT` and settings in `%APPDATA%\QuickT\config.toml`.
  `QUICKT_HOME` overrides both.
* `run-tests.cmd` runs the scripted UI tests with a throwaway `QUICKT_HOME` in `%TEMP%`
  and saves `quickt-test-results.zip` on the Desktop. Scripted tests can't run in CI
  because GitHub's Windows runners have no OpenGL 3 driver.
* The build is unsigned, so SmartScreen warns about it. PDF import needs Poppler's
  `pdftotext` on `PATH`.

## Where things live

* Data: `~/.local/share/quickt/` — `kb.json` (your terms, reviewed references, review queue),
  `sketch.json`, `board.json` + `refs/` (image copies), `prompt.json` (drafts + your
  templates) and `state.json`. Each JSON file has a `.bak`; damaged files are quarantined
  and the backup restored automatically. Unused reference files go to `refs/.trash` for
  30 days. Clearing the canvas saves the previous sketch in `history/` (newest 20 kept);
  type "restore previous sketch" in Lookup to bring it back. Deleted prompt drafts are
  also saved in `history/`; type "restore deleted prompt" in Lookup to restore the latest
  one, even after closing.
* Settings: `~/.config/quickt/config.toml` — update interval, auto-accept, export folder and
  **every shortcut**. Saved changes apply within a second; `Ctrl+K` → *Edit settings* opens
  the file.
* Installed licence/attribution files: `~/.local/share/quickt/licenses/` (QuickT MIT,
  third-party notices, model card, font OFL texts).

## Knowledge base

QuickT opens with 359 entries, including the *Field Notebook*, design, frontend and
engineering terms, interaction patterns, writing and tone, AI agent vocabulary, game
vocabulary and prompt templates. Browse the list with
an empty search. Try `visul hierachy`, `early button press` or `everything feels cramped`.
Lookup searches names, aliases, definitions, categories and example wording. Related terms
use the local model when available and shared vocabulary and categories otherwise.

Use **New note** to save a term with aliases, a category and an optional prompt example.
For bulk imports, see the [Markdown guide](docs/NOTEBOOK.md) and [starter notebook](docs/examples/notebook.md).

Cited Wikipedia intros for 131 terms ship with the app (`assets/kb/seed-refs.json`), so references work
offline from the first launch. Every 7 days (configurable, 0 = off) QuickT checks English
Wikipedia again; only text whose revision changed waits for your review (`Ctrl+U`: `A`
accept, `X` reject, `Shift+A` accept all). Everything works offline; the network is only
used for these updates and for image links you paste.

### Import terminology

Click **Import** in Lookup to choose a document, or drop one `.md`/`.markdown`/`.pdf` file
into the window. The importer builds an editable **preview first**; nothing enters your
dictionary until you press **Import / Finish review**. Existing names and aliases are never
overwritten. Every proposed entry keeps its filename and line or page citation.

Supported structures:

* **Markdown:** pipe tables with `Term`/`Definition` columns (common synonyms such as
  `Name`, `Concept`, `Meaning`, `Description` are accepted) and optional `Example`/`Category`
  columns; ATX headings followed by a definition paragraph; definition lists
  (`Term` followed by `: Definition`); bullet lists such as `- **Term**: Definition` or
  `- Term — Definition`; explicit `Term: Definition` lines; and conservative definitional
  sentences from prose (`Term is …`, `Term refers to …`). YAML front matter, fenced code,
  HTML comments and indented code are skipped.
* **Text-based PDFs:** single-line `Term: Definition` / `Term — Definition` entries,
  wrapped definition lines, bullets, indented definition-list layout, heading/paragraph
  pairs, definitional prose sentences, adjacent `Example:`/`Category:` lines and
  clearly aligned two-column Term/Definition tables. PDF import requires the Poppler
  `pdftotext` tool.

Valid candidates are shown as editable rows with a status: **Ready**, **Duplicate**,
**Conflicting definition**, **Needs review** or **Skipped**. Malformed table/PDF rows and text blocks
that yield no candidate increment the separate **Unrecognized** counter but are not shown
as editable rows:

* Explicit table, bold/plain bullet, definition-list, PDF pair and table entries are
  proposed as ready. Plain non-bullet Markdown `Term: Definition` lines are ready only
  inside a glossary section; elsewhere they are offered for review.
* Inferred associations (heading → paragraph, prose sentences, PDF heading/paragraph and
  column-table layout) are marked **Needs review** and start unchecked. Check the box
  after checking the term and definition.
* A name already in your dictionary (or one of its aliases) is **Duplicate** and is not
  overwritten. Two rows for the same term with different definitions in one document are
  **Conflicting definition**. Identical repeats are **Duplicate**. Rows missing a name or definition
  are **Unrecognized**.
* Definitions come from the source text without generated wording; prose-inferred entries
  normalize whitespace and capitalize the first letter, and Markdown markers that are part
  of the text are preserved. QuickT never invents a term–definition link.
* Category detection uses table columns, adjacent `Category:` lines and non-generic
  section headings. Source attribution is `<file> — line N` for Markdown or
  `<file> — p. N` for PDFs.

Limits and unsupported inputs: Markdown files up to 1 MiB, PDF files up to 20 MiB and 1 MiB
of extracted text, and at most 250 proposed entries. Scanned/image-only PDFs need OCR
before import; `.docx`, `.txt`, HTML documents and image files are rejected. Complex
multi-column PDF page layouts, setext-style Markdown headings and arbitrary HTML are not
interpreted; a line that mixes unrelated PDF columns is left as unrecognized rather than
guessed. Extraction is offline and fast; preview edits, duplicate exclusion and import are
all local.

## Reference Board (`Ctrl+3`)

* Choose **Grid**, **Carousel**, or **Canvas** in the Board toolbar. New libraries start in
  Grid; older boards open in Canvas until you choose another view. QuickT remembers the
  last view.
* **Carousel** shows a horizontal strip of large, uncropped images. Pause over a picture
  to peek without changing selection. Press **Enter** to enlarge the selection, use
  **Left / Right** to browse at that size, and press **Esc** to return. **Details** opens
  the inspector. **Ctrl+B** attaches or detaches the selected reference.
* **Search references** (`Ctrl+F`) by file name, title, folder name, or tag. The **arrow
  keys** move reference focus in Grid and Carousel when you're not typing. Use Tab and
  Enter for toolbar buttons.
* Create nested folders in the sidebar and drop or paste images into the folder you're
  browsing. The inspector can change titles, edit comma-separated tags, move references,
  and pin them separately from prompt attachments. Recent shows up to 20 references
  you've selected or navigated to.
* **Copy reference image** (`Ctrl+C`, the inspector, or Actions) writes the original image
  (not a thumbnail) to the system clipboard at full resolution, up to 40 MB, 8192 pixels
  per side and 32 megapixels. The copy helper keeps serving the clipboard after QuickT
  closes until another application takes it (with a 12-hour safety limit). Canvas still
  supports `G` to tidy and `Enter` to edit borrow / avoid notes.

Clipboard interoperability was verified on X11 via GNOME XWayland with an independent
receiver process (imported and freshly pasted images, matching RGBA pixels) and
post-close ownership; native Wayland was not tested.

Board regression checks use a scratch library and that independent receiver. With an X11
session (`DISPLAY` and `XAUTHORITY` set as needed):

```bash
cargo build --offline
cargo build --offline --example board_clipboard
python3 tests/support/run-board-library.py
```

## Prompt Architect (`Ctrl+4`)

The goal is to help you write prompts yourself, not to write them for you.

* **Templates** (`Ctrl+N`): Just write, General development, Full application (all 12
  sections), Game development, Feature implementation, UI/UX improvement, Bug fixing,
  Performance, Product evaluation, Creative exploration and the Field Notebook's O·I·C·V
  brief. Each one asks only the sections that matter for that task. `Ctrl+T` adds another
  template's sections to the current draft; your text is never removed. Save your own
  layout with "Save prompt layout as a template".
* **Write** (`Alt+1`): a distraction-free page. `Ctrl+Shift+Enter` sorts the paragraphs into
  sections. It moves your text without rewriting it, and Ctrl+K → "Undo sorting" reverts it.
* **Structure** (`Alt+2`): each section has a guiding question. `Alt+H` shows why it
  matters plus an example.
  * `Alt+Up/Down` jumps between sections and `Alt+Shift+Up/Down` reorders them.
  * `Alt+X` skips a section. You can also collapse, remove (when empty), rename, or add
    custom sections.
* **Critique** (`Alt+3`): local, rule-based checks. They're instant, offline and
  deterministic, and cover:
  * missing objective, context, acceptance criteria and verification
  * unclear creative direction
  * vague or unmeasurable words, with precise dictionary terms to pin
  * hedges, possible contradictions, overlong sentences and repetition

  Each finding says why it matters and how to improve. For a deeper review, "Copy review
  request" (`Ctrl+Shift+R`) copies a coaching request for your own agent. QuickT never
  calls an AI.
* **Compile** (`Alt+4`): pick what goes in and see the Markdown live. Empty and skipped
  sections are left out, and nothing you didn't write or attach is added. `Ctrl+E` writes
  `<project>/quickt-prompts/<time>-<title>/prompt.md` with `sketch.png` and `refs/`. It also
  copies a one-line instruction for your agent.
* **Context rail**: describe a fuzzy idea and Enter inserts the precise term at your cursor,
  pinning its definition. Suggestions follow what you're typing. Click to attach the sketch
  and board references. New board images and terms pinned in Lookup (`Ctrl+P`) join the
  current draft.
* Drafts (`Ctrl+O`) autosave and survive restarts. Deleted drafts go to `history/`, and
  typing "restore deleted prompt" in Lookup brings the latest one back. An existing
  `brief.json` from older versions becomes the first draft, and the file itself is left
  untouched.

## Keyboard shortcuts

In-app `F1` (or `Ctrl+/`) shows every action with your current bindings. The complete
default reference is also in [docs/SHORTCUTS.md](docs/SHORTCUTS.md).

| Scope | Default shortcuts |
|---|---|
| Global | `Ctrl+1`–`Ctrl+4` switch modes · `Ctrl+Tab` next mode · `Ctrl+K` actions · `F1` / `Ctrl+/` help · `Esc` back / dismiss |
| Lookup | type to search · arrows / PageUp / PageDown navigate · `Enter` copy term · `Ctrl+Enter` copy term with definition · `Ctrl+P` pin · `Ctrl+N` add term · `Ctrl+U` review updates · `Ctrl+O` open source |
| Sketch | `V H D P E R B O A L T N I` tools · `1`–`9` colour · `[` `]` size · `F` fill · `Ctrl+Z` / `Ctrl+Shift+Z` undo/redo · `Shift+1` fit · `Shift+0` 100% · `Ctrl+Equals` / `Ctrl+Minus` zoom |
| Board | `Ctrl+F` search · arrows move focus · `Ctrl+C` copy image · `Ctrl+B` attach to prompt · `G` tidy (Canvas) · `Enter` enlarge in Carousel or edit Canvas notes · `Delete` remove · `Ctrl+Z` undo |
| Prompt | `Alt+1`–`Alt+4` views · `Ctrl+N` new · `Ctrl+O` drafts · `Ctrl+T` add template sections · `Ctrl+Shift+Enter` sort · `Ctrl+J` find term · `Alt+Up/Down` sections · `Alt+Shift+Up/Down` reorder · `Alt+X` skip · `Alt+H` hint · `Ctrl+Shift+R` review request · `Ctrl+Shift+C` copy · `Ctrl+E` export |

Most action keys can be rebound in `config.toml`; the desktop-level Super+Space summon
key and a few text-field/navigation keys (Lookup `Enter`/arrows/Page keys, term-rail
`Enter`, and paste) are fixed. Text fields keep normal typing and editing; the relevant
action keys are consumed only where documented.

## Tests

```bash
cargo test --release           # unit tests (incl. semantic search quality ≥ 88% top-5)
cargo clippy --all-targets -- -D warnings
tests/run-all.sh               # unit + isolated install/uninstall + scripted runtime tests, timings, benchmark
NET=1 tests/run-all.sh         # + Wikipedia update flow and image-link import
quickt --bench                 # headless benchmarks
```

`tests/install-test.sh` installs into a temporary HOME with stub desktop tools and checks
uninstall and `--purge` without touching your real installation. The scripted suite needs
a desktop session (X11 or XWayland). It isolates all data in
temporary `QUICKT_HOME` directories, drives the real window with injected input, and takes
screenshots into `/tmp/quickt-test-run`; it never touches your real `~/.local/share/quickt`.
Scripted runs disable vsync so a background window cannot throttle click timing. The board
library regression is described under [Reference Board](#reference-board-ctrl3).

Document import tests include Markdown headings, tables, definition lists, bullets,
prose and duplicates, plus generated text-based PDFs with wrapped definitions,
definition-list layouts, prose and a two-column table (`tests/fixtures/`). PDF fixture
tests and runtime import tests are skipped automatically if `pdftotext` is unavailable.

## Known limitations

* Scanned/image-only PDFs need OCR; PDF extraction relies on `pdftotext` and is
  heuristic. Multi-column page layouts, unrelated sidebar columns and arbitrarily
  structured documents may yield nothing or review candidates; check the preview.
* Markdown import is lightweight and does not parse setext headings, HTML documents,
  nested complex tables or arbitrary Wiki markup.
* Category detection is heuristic for prose/heading inference; review and edit it in the
  preview.
* Clipboard interoperability has been verified on X11 via GNOME XWayland, not on native
  Wayland. Copy success means the clipboard helper was started; on a backend where neither
  `arboard` nor `wl-copy` can take clipboard ownership, the image may not be available to
  other apps.
* The semantic search model is a small bundled static model; search quality is bounded by
  it and falls back to lexical search if the model is missing.
* The GNOME Super+Space binding is installed through `gsettings`; other desktops need a
  manual shortcut. Native Wayland and macOS are untested; Windows is a preview build.
* This release was tested on one Linux desktop environment. No software is completely
  bug-free; see [CHANGELOG.md](CHANGELOG.md) for verified fixes and remaining caveats.

## Credits & licences

QuickT is MIT-licensed (see [LICENSE](LICENSE)). Adwaita Sans, JetBrains Mono and Space Grotesk
are included under the SIL OFL 1.1 (`assets/fonts/*-OFL.txt`); the potion-base-8M Model2Vec
model is MIT (`assets/model/MODEL-README.md`); bundled Wikipedia extracts are CC BY-SA 4.0
with per-entry attribution. Dependency and source credits are listed in
[THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md). See [docs/DESIGN.md](docs/DESIGN.md) for
the design rationale and [CHANGELOG.md](CHANGELOG.md) for release notes. The bundled
Field Notebook excerpts are by the QuickT author and are covered by the MIT license.
