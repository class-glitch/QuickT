# QuickT contributor notes

QuickT is a summonable Rust/egui Linux desktop tool (dictionary, sketch, reference board,
Prompt Architect) for writing precise prompts to AI agents.

- Runtime UI tests need an X11/XWayland session. Set `DISPLAY` and `XAUTHORITY` for your
  session. Always set `QUICKT_HOME=/tmp/...` so the user's real data in
  `~/.local/share/quickt` is never touched.
- One scripted run: `QUICKT_HOME=/tmp/x ./target/release/quickt --script tests/scripts/NAME.qts --out /tmp/out`.
  All of them: `tests/run-all.sh` (`NET=1` adds the Wikipedia/network scripts). Prompt/flow
  scripts export into `/tmp/qt-prompt-proj` and `/tmp/qt-export-proj`; `run-all.sh` creates
  those scratch directories.
- Script steps live in `src/testkit.rs` and state checks in `App::probe` (`src/app.rs`);
  new behaviour needs a probe key to be testable.
- Request TextEdit focus via `ui.memory_mut(|m| m.request_focus(id))` before the widget is
  added; `resp.request_focus()` after it drops keys typed that frame.
- Shortcuts are defined in `ACTIONS` (`src/config.rs`). Use `config::take` for chords a
  focused TextEdit would otherwise consume. Keep the old ids `mode.brief`/`brief.*`
  because users' `config.toml` files reference them.
- Persisted structs need `#[serde(default)]` on new fields and a `v` field whose `Default`
  is 1. Save through `util::save_json` (atomic write + `.bak`). `brief.json` is only read
  for migration to `prompt.json`; never write it.
- `assets/kb/seed-refs.json` is generated: refresh with
  `quickt --build-seed-refs assets/kb/seed-refs.json` after changing Wikipedia titles in
  `assets/kb/seed.txt` (check titles with `scripts/check_wiki_titles.py`).
- HTTP goes through system `curl` (`src/updates.rs`); don't add an HTTP crate (ureq pulls
  a C build of aws-lc). Only `en.wikipedia.org` is allowed, via the batched Action API;
  per-title REST calls get rate-limited (429).
- Fonts must be static TTFs; egui renders variable fonts at their default weight.
- `install.sh` copies the binary to `~/.local/bin` and binds GNOME Super+Space. Re-run it
  after changes or the hotkey keeps launching the old build. For install/uninstall testing
  use an isolated `HOME`/XDG directory and stub `gsettings`; never run `uninstall.sh`
  against the real install just to test it.
- Document import lives in `src/import.rs`. Inferred entries start unchecked and are
  labelled **Needs review**; PDF support uses Poppler `pdftotext` plus `timeout`.
- Scripted runs disable vsync in `src/main.rs`; keep that so a background window cannot
  throttle frame delivery and turn synthetic clicks into long presses.
- Windows: single-instance IPC is a localhost TCP listener whose port goes in
  `quickt.port` in the data dir (`ipc` module in `src/main.rs`). Clipboard copies call
  `arboard` directly (no `--clip-serve` helper), the file picker uses PowerShell, and the
  PDF timeout is a `try_wait` loop. Spawn helper tools through `util::command()` so no
  console window flashes. Packaging and test scripts live in `packaging/windows/`, and
  CI is `.github/workflows/windows.yml`. Scripted UI tests run only on a real PC
  (`run-tests.ps1`), because CI runners lack OpenGL 3.
- Local Windows-target clippy needs `rustup target add x86_64-pc-windows-msvc`.
  `esaxx-rs` wants MSVC `cl.exe`/`lib.exe`, so point `CXX_`/`CC_`/`AR_x86_64_pc_windows_msvc`
  at a stub that only creates its `-Fo`/`-out:` file (check only, no linking), and use a
  separate `CARGO_TARGET_DIR`.
