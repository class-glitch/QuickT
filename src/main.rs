#![cfg_attr(
    all(windows, not(debug_assertions), not(test)),
    windows_subsystem = "windows"
)]
mod app;
mod board;
mod brief_legacy;
mod canvas;
mod clip;
mod config;
mod critique;
mod embed;
mod export;
mod import;
mod kb;
mod prompt;
mod prompt_ui;
mod sketch;
mod testkit;
mod theme;
mod updates;
mod util;

use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

const HELP: &str = "QuickT — summonable prompting, sketching and reference companion

USAGE:
  quickt                 summon (or dismiss, if already focused)
  quickt --script FILE [--out DIR]   run a scripted UI test in a real window
  quickt --bench         headless benchmarks (knowledge base, search, export)
  quickt --version

";

#[cfg(not(windows))]
const DATA_HELP: &str = "Data:   ~/.local/share/quickt   Config: ~/.config/quickt/config.toml\n";
#[cfg(windows)]
const DATA_HELP: &str = "Data:   %LOCALAPPDATA%\\QuickT   Config: %APPDATA%\\QuickT\\config.toml\n";

/// Single-instance endpoint: a Unix socket, or on Windows a localhost TCP listener whose
/// port is published in a file in the data dir. The protocol is the same on both.
#[cfg(unix)]
mod ipc {
    use std::path::{Path, PathBuf};
    pub type Listener = std::os::unix::net::UnixListener;
    pub type Stream = std::os::unix::net::UnixStream;

    pub fn endpoint() -> PathBuf {
        let dir = std::env::var("XDG_RUNTIME_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|_| std::env::temp_dir());
        dir.join(format!("quickt{}.sock", super::endpoint_tag()))
    }
    pub fn connect(ep: &Path) -> std::io::Result<Stream> {
        Stream::connect(ep)
    }
    pub fn bind(ep: &Path) -> std::io::Result<Listener> {
        let _ = std::fs::remove_file(ep);
        Listener::bind(ep).or_else(|e| {
            eprintln!("quickt: cannot create {}: {e}", ep.display());
            // Still usable without single-instance support.
            Listener::bind(std::env::temp_dir().join(format!("quickt-{}.sock", std::process::id())))
        })
    }
}

#[cfg(windows)]
mod ipc {
    use std::net::{Ipv4Addr, SocketAddr};
    use std::path::{Path, PathBuf};
    use std::time::Duration;
    pub type Listener = std::net::TcpListener;
    pub type Stream = std::net::TcpStream;

    pub fn endpoint() -> PathBuf {
        crate::util::Paths::resolve()
            .data
            .join(format!("quickt{}.port", super::endpoint_tag()))
    }
    pub fn connect(ep: &Path) -> std::io::Result<Stream> {
        let port: u16 = std::fs::read_to_string(ep)?
            .trim()
            .parse()
            .map_err(std::io::Error::other)?;
        let addr = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
        Stream::connect_timeout(&addr, Duration::from_millis(500))
    }
    pub fn bind(ep: &Path) -> std::io::Result<Listener> {
        let listener = Listener::bind((Ipv4Addr::LOCALHOST, 0))?;
        let port = listener.local_addr()?.port();
        let published = ep
            .parent()
            .map_or(Ok(()), std::fs::create_dir_all)
            .and_then(|_| std::fs::write(ep, port.to_string()));
        if let Err(e) = published {
            // Still usable without single-instance support.
            eprintln!("quickt: cannot write {}: {e}", ep.display());
        }
        Ok(listener)
    }
}

fn endpoint_tag() -> String {
    std::env::var("QUICKT_HOME")
        .map(|h| {
            format!(
                "-{:x}",
                h.len() * 31 + h.bytes().map(|b| b as usize).sum::<usize>()
            )
        })
        .unwrap_or_default()
}

enum Summon {
    /// We are the only instance: keep the listener.
    Primary(ipc::Listener),
    /// The running, focused instance was dismissed: exit.
    Dismissed,
}

/// Single-instance protocol. A second launch asks the running instance to close. If it was
/// focused that's a toggle-off; otherwise this launch takes over (a fresh window is the only
/// reliable way to get focus on GNOME/Wayland).
fn summon() -> Summon {
    summon_at(&ipc::endpoint(), Duration::from_secs(4))
}

fn summon_at(ep: &Path, wait: Duration) -> Summon {
    if let Ok(mut s) = ipc::connect(ep) {
        let _ = s.set_read_timeout(Some(wait));
        let _ = s.write_all(b"summon\n");
        let mut reader = BufReader::new(s);
        let mut reply = String::new();
        let _ = reader.read_line(&mut reply);
        // Wait until the old instance has saved and exited (connection closes).
        let mut sink = Vec::new();
        let _ = reader.read_to_end(&mut sink);
        if std::env::var("QUICKT_DEBUG").is_ok() {
            eprintln!("quickt: running instance replied {:?}", reply.trim());
        }
        if reply.trim() == "dismissed" {
            return Summon::Dismissed;
        }
        std::thread::sleep(Duration::from_millis(30));
    }
    Summon::Primary(ipc::bind(ep).expect("single-instance listener"))
}

fn serve_ipc(
    listener: ipc::Listener,
    tx: std::sync::mpsc::Sender<app::AppCmd>,
    focused: Arc<AtomicBool>,
    ctx_slot: Arc<std::sync::Mutex<Option<eframe::egui::Context>>>,
) {
    std::thread::Builder::new()
        .name("quickt-ipc".into())
        .spawn(move || {
            for stream in listener.incoming().flatten() {
                let mut line = String::new();
                let mut r = BufReader::new(&stream);
                if r.read_line(&mut line).is_err() || line.trim() != "summon" {
                    continue;
                }
                let reply = if focused.load(Ordering::Relaxed) {
                    "dismissed\n"
                } else {
                    "yield\n"
                };
                let mut w = &stream;
                let _ = w.write_all(reply.as_bytes());
                let _ = tx.send(app::AppCmd::Close);
                if let Some(c) = ctx_slot.lock().unwrap().as_ref() {
                    c.request_repaint();
                }
                // Keep the stream open: it closes when this process exits, signalling the new one.
                std::mem::forget(stream);
            }
        })
        .expect("ipc thread");
}

fn bench() {
    let t = Instant::now();
    let k = kb::Kb::build(kb::KbUser::default());
    println!(
        "kb build: {} entries ({} merged duplicates) in {:.2} ms",
        k.entries.len(),
        k.folded,
        t.elapsed().as_secs_f64() * 1000.0
    );
    let paths = util::Paths::resolve();
    let t = Instant::now();
    match embed::Embedder::load(&paths.data) {
        Ok(e) => {
            println!("model load: {:.1} ms", t.elapsed().as_secs_f64() * 1000.0);
            let texts: Vec<String> = k.entries.iter().map(kb::Index::embed_text).collect();
            let t = Instant::now();
            let vecs = e.encode_many(&texts);
            println!(
                "embed all entries: {:.1} ms",
                t.elapsed().as_secs_f64() * 1000.0
            );
            let mut k = k;
            k.index.vectors = Some(vecs);
            let qs = [
                "When a game makes buying something feel really satisfying through animation and sound",
                "the eye doesn't know where to look first",
                "make the button look clickable",
                "too much stuff on screen",
                "the numbers don't line up in the table",
                "an agent made up an API that doesn't exist",
                "stop polishing, it's good enough",
            ];
            for q in qs {
                let t = Instant::now();
                let qv = e.encode(q);
                let hits = k.index.search(q, Some(&qv), 5);
                let dt = t.elapsed().as_secs_f64() * 1000.0;
                let names: Vec<&str> = hits
                    .iter()
                    .map(|h| k.entries[h.idx].name.as_str())
                    .collect();
                println!("{dt:6.3} ms  {q:?}\n          → {}", names.join(" · "));
            }
        }
        Err(e) => println!("model: {e}"),
    }
    let shapes: Vec<sketch::Shape> = (0..2000)
        .map(|i| sketch::Shape {
            id: i,
            kind: sketch::Kind::Stroke,
            pts: (0..40)
                .map(|j| {
                    [
                        (i % 50) as f32 * 30.0 + j as f32,
                        (i / 50) as f32 * 30.0 + (j as f32 * 0.3).sin() * 8.0,
                    ]
                })
                .collect(),
            color: (i % 9) as u8,
            size: 1,
            fill: 0,
            text: String::new(),
        })
        .collect();
    let t = Instant::now();
    let png = export::render_png(&shapes, 2.0).unwrap();
    println!(
        "export 2000 strokes → {}×{} PNG ({} KB) in {:.1} ms",
        png.1,
        png.2,
        png.0.len() / 1024,
        t.elapsed().as_secs_f64() * 1000.0
    );
    let t = Instant::now();
    let doc = sketch::SketchDoc {
        shapes,
        ..Default::default()
    };
    let json = serde_json::to_vec(&doc).unwrap();
    let back: sketch::SketchDoc = serde_json::from_slice(&json).unwrap();
    println!(
        "sketch save+load round-trip 2000 strokes ({} KB): {:.1} ms (ok={})",
        json.len() / 1024,
        t.elapsed().as_secs_f64() * 1000.0,
        back.shapes.len() == 2000
    );
}

fn main() {
    let started = Instant::now();
    let args: Vec<String> = std::env::args().collect();
    let arg = |name: &str| {
        args.iter()
            .position(|a| a == name)
            .and_then(|i| args.get(i + 1))
            .cloned()
    };
    if args.iter().any(|a| a == "--help" || a == "-h") {
        print!("{HELP}{DATA_HELP}");
        return;
    }
    if args.iter().any(|a| a == "--version") {
        println!("quickt {}", env!("CARGO_PKG_VERSION"));
        return;
    }
    #[cfg(target_os = "linux")]
    if let (Some(i), true) = (
        args.iter().position(|a| a == "--clip-serve"),
        args.len() >= 4,
    ) {
        std::process::exit(clip::serve(&args[i + 1], &args[i + 2]));
    }
    if args.iter().any(|a| a == "--clip-get") {
        // Diagnostics: print the current clipboard text (used by tests).
        match arboard::Clipboard::new().and_then(|mut c| c.get_text()) {
            Ok(t) => print!("{t}"),
            Err(e) => {
                eprintln!("{e}");
                std::process::exit(1)
            }
        }
        return;
    }
    if let Some(out) = arg("--build-seed-refs") {
        build_seed_refs(&out);
        return;
    }
    if args.iter().any(|a| a == "--bench") {
        bench();
        return;
    }

    let runner = arg("--script").map(|f| {
        let script = std::fs::read_to_string(&f).unwrap_or_else(|e| {
            eprintln!("cannot read script {f}: {e}");
            std::process::exit(2)
        });
        let out = PathBuf::from(arg("--out").unwrap_or_else(|| "shots".into()));
        testkit::Runner::new(&script, out)
    });
    let scripted = runner.is_some();

    let listener = match summon() {
        Summon::Primary(l) => l,
        Summon::Dismissed => return,
    };

    let paths = util::Paths::resolve();
    let _ = paths.ensure();
    let state: app::UiState = match util::load_json(&paths.file("state.json")) {
        util::Loaded::Ok(s) | util::Loaded::Recovered(s, _) => s,
        _ => app::UiState::default(),
    };
    let size = state.window.unwrap_or([1180.0, 760.0]);
    let size = if scripted { [1180.0, 760.0] } else { size };

    let (tx, rx) = std::sync::mpsc::channel();
    let focused = Arc::new(AtomicBool::new(true));
    let ctx_slot = Arc::new(std::sync::Mutex::new(None));
    serve_ipc(listener, tx, focused.clone(), ctx_slot.clone());

    let mut options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_title("QuickT")
            .with_app_id("quickt")
            .with_inner_size(size)
            .with_min_inner_size([760.0, 520.0])
            .with_decorations(false)
            .with_transparent(true)
            .with_drag_and_drop(true),
        centered: true,
        persist_window: false,
        ..Default::default()
    };
    if scripted {
        // A blocking swap can be throttled to about 1 fps while another window has
        // focus, which makes injected clicks look like long presses. Scripted runs
        // do not need vsync.
        options.glow_options.vsync = false;
    }
    #[cfg(target_os = "linux")]
    if std::env::var("DISPLAY").is_ok() && std::env::var("QUICKT_WAYLAND").is_err() {
        // X11 via XWayland: reliable file drag-and-drop, centring and focus on GNOME.
        options.event_loop_builder = Some(Box::new(|b| {
            use winit::platform::x11::EventLoopBuilderExtX11;
            b.with_x11();
        }));
    }
    let exit_code = Arc::new(std::sync::atomic::AtomicI32::new(0));
    let ec = exit_code.clone();
    let res = eframe::run_native(
        "QuickT",
        options,
        Box::new(move |cc| {
            *ctx_slot.lock().unwrap() = Some(cc.egui_ctx.clone());
            let app = app::App::new(cc, paths, rx, focused, runner, started);
            Ok(Box::new(ExitTracker { app, ec }))
        }),
    );
    let _ = std::fs::remove_file(ipc::endpoint());
    if let Err(e) = res {
        eprintln!("quickt: {e}");
        std::process::exit(1);
    }
    std::process::exit(exit_code.load(Ordering::Relaxed));
}

/// Wraps the app so a scripted run can report failures through the exit code.
struct ExitTracker {
    app: app::App,
    ec: Arc<std::sync::atomic::AtomicI32>,
}
impl eframe::App for ExitTracker {
    fn ui(&mut self, ui: &mut eframe::egui::Ui, frame: &mut eframe::Frame) {
        self.app.ui(ui, frame);
        if let Some(r) = &self.app.runner
            && r.done
        {
            self.ec
                .store(if r.failures > 0 { 1 } else { 0 }, Ordering::Relaxed);
        }
    }
    fn clear_color(&self, v: &eframe::egui::Visuals) -> [f32; 4] {
        self.app.clear_color(v)
    }
    fn raw_input_hook(&mut self, ctx: &eframe::egui::Context, raw: &mut eframe::egui::RawInput) {
        self.app.raw_input_hook(ctx, raw);
    }
    fn on_exit(&mut self, gl: Option<&eframe::glow::Context>) {
        self.app.on_exit(gl);
    }
}

/// Maintainer tool: refresh assets/kb/seed-refs.json from Wikipedia.
fn build_seed_refs(out: &str) {
    let kb = kb::Kb::build(kb::KbUser::default());
    let mut titles: Vec<String> = kb.entries.iter().filter_map(|e| e.wiki.clone()).collect();
    titles.sort();
    titles.dedup();
    match updates::fetch_all_blocking(&titles) {
        Ok(found) => {
            let map: std::collections::BTreeMap<String, kb::Extract> = found.into_iter().collect();
            let json = serde_json::to_string_pretty(&map).expect("serialize");
            if let Err(e) = util::atomic_write(std::path::Path::new(out), json.as_bytes()) {
                eprintln!("write failed: {e}");
                std::process::exit(1);
            }
            let _ = std::fs::remove_file(util::backup_path(std::path::Path::new(out)));
            println!("{} of {} titles written to {out}", map.len(), titles.len());
        }
        Err(e) => {
            eprintln!("fetch failed: {e}");
            std::process::exit(1);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn round_trip(focused: bool) -> (bool, bool) {
        let dir = std::env::temp_dir().join(format!("quickt-ipc-{}-{focused}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let ep = dir.join(if cfg!(windows) { "q.port" } else { "q.sock" });
        let listener = ipc::bind(&ep).unwrap();
        let (tx, rx) = std::sync::mpsc::channel();
        serve_ipc(
            listener,
            tx,
            Arc::new(AtomicBool::new(focused)),
            Arc::new(std::sync::Mutex::new(None)),
        );
        // The old instance never exits here, so the short wait ends the hand-off.
        let dismissed = matches!(
            summon_at(&ep, Duration::from_millis(300)),
            Summon::Dismissed
        );
        let closed = matches!(
            rx.recv_timeout(Duration::from_secs(2)),
            Ok(app::AppCmd::Close)
        );
        let _ = std::fs::remove_dir_all(&dir);
        (dismissed, closed)
    }

    #[test]
    fn summon_dismisses_focused_instance() {
        assert_eq!(round_trip(true), (true, true));
    }

    #[test]
    fn summon_takes_over_unfocused_instance() {
        assert_eq!(round_trip(false), (false, true));
    }
}
