//! Scripted runtime testing: drives the real window with injected input, takes real
//! screenshots, checks app state and records timings. `quickt --script file --out dir`.
use crate::app::App;
use crate::config::Binding;
use eframe::egui::{self, Event, Modifiers, PointerButton, Pos2, RawInput, pos2};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Instant;

#[derive(Debug)]
struct DroppedPath(PathBuf);
impl egui::DroppedFile for DroppedPath {
    fn path(&self) -> &std::path::Path {
        &self.0
    }
    fn bytes(&self) -> Result<Vec<u8>, String> {
        std::fs::read(&self.0).map_err(|e| e.to_string())
    }
}

pub struct Runner {
    lines: Vec<String>,
    idx: usize,
    wait: u32,
    sleep_until: Option<Instant>,
    queued: Vec<Vec<Event>>,
    drops: Vec<PathBuf>,
    pub out: PathBuf,
    pub log: Vec<String>,
    pub failures: usize,
    pending_shot: Arc<Mutex<Option<String>>>,
    shot_wait: u32,
    pointer: Pos2,
    pub allow_network: bool,
    started: Instant,
    pub done: bool,
    wait_started: Option<Instant>,
}

impl Runner {
    pub fn new(script: &str, out: PathBuf) -> Runner {
        let _ = std::fs::create_dir_all(&out);
        let lines: Vec<String> = script
            .lines()
            .map(|l| l.trim().to_string())
            .filter(|l| !l.is_empty() && !l.starts_with('#'))
            .collect();
        let allow_network = lines.iter().any(|l| l == "network on");
        Runner {
            lines,
            idx: 0,
            wait: 3,
            sleep_until: None,
            queued: Vec::new(),
            drops: Vec::new(),
            out,
            log: Vec::new(),
            failures: 0,
            pending_shot: Arc::new(Mutex::new(None)),
            shot_wait: 0,
            pointer: pos2(10.0, 10.0),
            allow_network,
            started: Instant::now(),
            done: false,
            wait_started: None,
        }
    }

    fn say(&mut self, s: String) {
        println!("{s}");
        self.log.push(s);
    }

    /// Called before each frame: deliver the next batch of synthetic events.
    pub fn inject(&mut self, raw: &mut RawInput) {
        // Ignore physical input; still allow the native response to RequestPaste.
        raw.events.retain(|e| {
            !matches!(
                e,
                Event::PointerMoved(_)
                    | Event::MouseMoved(_)
                    | Event::PointerButton { .. }
                    | Event::PointerGone
                    | Event::MouseWheel { .. }
                    | Event::Zoom(_)
                    | Event::Key { .. }
                    | Event::Text(_)
                    | Event::Ime(_)
                    | Event::Copy
                    | Event::Cut
            )
        });
        if !self.queued.is_empty() {
            let evs = self.queued.remove(0);
            for e in &evs {
                if let Event::Key { modifiers, .. } | Event::PointerButton { modifiers, .. } = e {
                    raw.events.push(Event::ModifiersChanged(*modifiers));
                }
            }
            raw.events.extend(evs);
        }
        for d in self.drops.drain(..) {
            raw.dropped_files.push(Arc::new(DroppedPath(d)));
        }
        raw.focused = true;
    }

    pub fn after_frame(&mut self, app: &mut App, ctx: &egui::Context) {
        ctx.request_repaint();
        if self.done {
            return;
        }
        if self.shot_wait > 0 {
            if self.pending_shot.lock().unwrap().is_none() {
                self.shot_wait = 0;
            } else {
                self.shot_wait -= 1;
                if self.shot_wait == 0 {
                    self.failures += 1;
                    self.say("FAIL screenshot timed out".into());
                    *self.pending_shot.lock().unwrap() = None;
                }
                return;
            }
        }
        if !self.queued.is_empty() {
            return;
        }
        if let Some(t) = self.sleep_until {
            if Instant::now() < t {
                return;
            }
            self.sleep_until = None;
        }
        if self.wait > 0 {
            self.wait -= 1;
            return;
        }
        while self.idx < self.lines.len() {
            let line = self.lines[self.idx].clone();
            self.idx += 1;
            if self.exec(&line, app, ctx) {
                return;
            }
        }
        self.finish(app, ctx);
    }

    fn key_events(&self, spec: &str) -> Option<Vec<Vec<Event>>> {
        let b = Binding::parse(spec).ok()?;
        if b == Binding::parse("Ctrl+C").ok()? {
            return Some(vec![vec![Event::Copy]]);
        }
        let m = Modifiers {
            alt: b.alt,
            ctrl: b.ctrl,
            shift: b.shift,
            mac_cmd: false,
            command: b.ctrl,
        };
        Some(vec![
            vec![Event::Key {
                key: b.key,
                physical_key: Some(b.key),
                pressed: true,
                repeat: false,
                modifiers: m,
            }],
            vec![Event::Key {
                key: b.key,
                physical_key: Some(b.key),
                pressed: false,
                repeat: false,
                modifiers: m,
            }],
        ])
    }

    /// Returns true when the step needs frames to elapse.
    fn exec(&mut self, line: &str, app: &mut App, ctx: &egui::Context) -> bool {
        let (cmd, rest) = line.split_once(' ').unwrap_or((line, ""));
        let nums: Vec<f32> = rest
            .split_whitespace()
            .filter_map(|x| x.parse().ok())
            .collect();
        let none = Modifiers::NONE;
        match cmd {
            "network" => false,
            "wait" => {
                self.wait = nums.first().copied().unwrap_or(1.0) as u32;
                true
            }
            "sleep" => {
                self.sleep_until = Some(
                    Instant::now()
                        + std::time::Duration::from_millis(
                            nums.first().copied().unwrap_or(100.0) as u64
                        ),
                );
                true
            }
            "key" => {
                match self.key_events(rest) {
                    Some(evs) => self.queued.extend(evs),
                    None => {
                        self.failures += 1;
                        self.say(format!("FAIL bad key spec {rest}"));
                    }
                }
                self.wait = 2;
                true
            }
            "type" => {
                for ch in rest.chars() {
                    self.queued.push(vec![Event::Text(ch.to_string())]);
                }
                self.wait = 2;
                true
            }
            "resize" => {
                ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(egui::vec2(
                    nums[0], nums[1],
                )));
                self.wait = 5;
                true
            }
            "move" => {
                self.pointer = pos2(nums[0], nums[1]);
                self.queued.push(vec![Event::PointerMoved(self.pointer)]);
                self.wait = 1;
                true
            }
            "click" | "dclick" => {
                let p = pos2(nums[0], nums[1]);
                self.pointer = p;
                self.queued.push(vec![Event::PointerMoved(p)]);
                let times = if cmd == "dclick" { 2 } else { 1 };
                for _ in 0..times {
                    self.queued.push(vec![Event::PointerButton {
                        pos: p,
                        button: PointerButton::Primary,
                        pressed: true,
                        modifiers: none,
                    }]);
                    self.queued.push(vec![Event::PointerButton {
                        pos: p,
                        button: PointerButton::Primary,
                        pressed: false,
                        modifiers: none,
                    }]);
                }
                self.wait = 2;
                true
            }
            "drag" | "shiftdrag" => {
                let (a, b) = (pos2(nums[0], nums[1]), pos2(nums[2], nums[3]));
                let steps = nums.get(4).copied().unwrap_or(12.0).max(2.0) as usize;
                let m = if cmd == "shiftdrag" {
                    Modifiers::SHIFT
                } else {
                    none
                };
                self.queued.push(vec![Event::PointerMoved(a)]);
                self.queued.push(vec![Event::PointerButton {
                    pos: a,
                    button: PointerButton::Primary,
                    pressed: true,
                    modifiers: m,
                }]);
                for i in 1..=steps {
                    let t = i as f32 / steps as f32;
                    // A gentle curve so freehand strokes look like strokes.
                    let wobble =
                        (t * std::f32::consts::PI).sin() * nums.get(5).copied().unwrap_or(0.0);
                    let p = a + (b - a) * t + egui::vec2(0.0, wobble);
                    self.queued.push(vec![Event::PointerMoved(p)]);
                }
                self.queued.push(vec![Event::PointerButton {
                    pos: b,
                    button: PointerButton::Primary,
                    pressed: false,
                    modifiers: m,
                }]);
                self.pointer = b;
                self.wait = 2;
                true
            }
            "scroll" => {
                self.queued.push(vec![Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Point,
                    delta: egui::vec2(
                        nums.first().copied().unwrap_or(0.0),
                        nums.get(1).copied().unwrap_or(0.0),
                    ),
                    phase: egui::TouchPhase::Move,
                    source: egui::MouseWheelSource::Wheel,
                    modifiers: none,
                }]);
                self.wait = 4;
                true
            }
            "paste-image" => {
                match image::open(rest) {
                    Ok(img) => {
                        let rgba = img.to_rgba8();
                        let ci = egui::ColorImage::from_rgba_unmultiplied(
                            [rgba.width() as usize, rgba.height() as usize],
                            rgba.as_raw(),
                        );
                        self.queued.push(vec![Event::PasteImage(Arc::new(ci))]);
                    }
                    Err(e) => {
                        self.failures += 1;
                        self.say(format!("FAIL cannot open {rest}: {e}"));
                    }
                }
                self.wait = 2;
                true
            }
            "paste-text" => {
                self.queued
                    .push(vec![Event::Paste(rest.replace("\\n", "\n"))]);
                self.wait = 2;
                true
            }
            "paste-path" => {
                // Simulates a clipboard containing an absolute file path.
                match std::fs::canonicalize(rest) {
                    Ok(path) => {
                        self.queued
                            .push(vec![Event::Paste(path.to_string_lossy().to_string())]);
                    }
                    Err(e) => {
                        self.failures += 1;
                        self.say(format!("FAIL cannot resolve {rest}: {e}"));
                    }
                }
                self.wait = 2;
                true
            }
            "drop" => {
                self.drops.push(PathBuf::from(rest));
                self.wait = 2;
                true
            }
            "shot" => {
                let path = self.out.join(format!("{rest}.png"));
                *self.pending_shot.lock().unwrap() = Some(path.to_string_lossy().to_string());
                let slot = self.pending_shot.clone();
                ctx.request_screenshot(move |img| {
                    let p = slot.lock().unwrap().take();
                    if let Some(p) = p {
                        let [w, h] = img.resolution();
                        let mut buf = Vec::with_capacity(w * h * 4);
                        for c in img.pixels() {
                            buf.extend_from_slice(&[c.r(), c.g(), c.b(), 255]);
                        }
                        let _ = image::save_buffer(
                            &p,
                            &buf,
                            w as u32,
                            h as u32,
                            image::ColorType::Rgba8,
                        );
                    }
                });
                self.say(format!("shot {rest}"));
                self.shot_wait = 120;
                true
            }
            "expect" | "expect-contains" | "expect-lacks" | "expect-not" | "expect-lt"
            | "expect-gt" => {
                let (key, want) = rest.split_once(' ').unwrap_or((rest, ""));
                let got = app.probe(key);
                let ok = match cmd {
                    "expect" => got == want,
                    "expect-contains" => got.contains(want),
                    "expect-lacks" => !got.contains(want),
                    "expect-not" => got != want,
                    "expect-lt" => got
                        .parse::<f64>()
                        .ok()
                        .zip(want.parse::<f64>().ok())
                        .is_some_and(|(g, w)| g < w),
                    _ => got
                        .parse::<f64>()
                        .ok()
                        .zip(want.parse::<f64>().ok())
                        .is_some_and(|(g, w)| g > w),
                };
                if ok {
                    self.say(format!("ok   {cmd} {key} {want}"));
                } else {
                    self.failures += 1;
                    self.say(format!("FAIL {cmd} {key} {want:?} — got {got:?}"));
                }
                false
            }
            "wait-until" => {
                // wait-until KEY VALUE [timeout_ms]
                let mut it = rest.split_whitespace();
                let key = it.next().unwrap_or("");
                let want = it.next().unwrap_or("");
                let timeout = it
                    .next()
                    .and_then(|t| t.parse::<u128>().ok())
                    .unwrap_or(10_000);
                let got = app.probe(key);
                let started = *self.wait_started.get_or_insert_with(Instant::now);
                if got == want {
                    self.wait_started = None;
                    self.say(format!(
                        "ok   wait-until {key} {want} ({} ms)",
                        started.elapsed().as_millis()
                    ));
                    return false;
                }
                if started.elapsed().as_millis() > timeout {
                    self.wait_started = None;
                    self.failures += 1;
                    self.say(format!(
                        "FAIL wait-until {key} {want:?} timed out — got {got:?}"
                    ));
                    return false;
                }
                self.idx -= 1;
                self.sleep_until = Some(Instant::now() + std::time::Duration::from_millis(50));
                true
            }
            "expect-file" => {
                // expect-file PROBE_KEY_OR_PATH [suffix]
                let (a, b) = rest.split_once(' ').unwrap_or((rest, ""));
                let base = if std::path::Path::new(a).is_absolute() {
                    a.to_string()
                } else {
                    app.probe(a)
                };
                let path = std::path::Path::new(&base).join(b);
                if path.exists()
                    && std::fs::metadata(&path)
                        .map(|m| m.len() > 0 || m.is_dir())
                        .unwrap_or(false)
                {
                    self.say(format!("ok   expect-file {}", path.display()));
                } else {
                    self.failures += 1;
                    self.say(format!("FAIL expect-file {} missing", path.display()));
                }
                false
            }
            "wait-semantic" => {
                if !app.semantic_ready() {
                    self.idx -= 1;
                    self.sleep_until = Some(Instant::now() + std::time::Duration::from_millis(20));
                    return true;
                }
                self.say(format!(
                    "semantic ready after {} ms",
                    self.started.elapsed().as_millis()
                ));
                false
            }
            "bench-search" => {
                let queries = [
                    "juice",
                    "when a game makes buying feel satisfying through animation and sound",
                    "spacing",
                    "make the button obvious",
                    "cta",
                    "how the eye moves across the screen",
                    "type",
                    "make it feel premium and calm",
                ];
                let n = nums.first().copied().unwrap_or(400.0) as usize;
                let mut times = Vec::with_capacity(n);
                for i in 0..n {
                    app.query = queries[i % queries.len()].to_string();
                    let t = Instant::now();
                    app.run_search();
                    times.push(t.elapsed().as_secs_f64() * 1000.0);
                }
                times.sort_by(|a, b| a.total_cmp(b));
                let p50 = times[n / 2];
                let p95 = times[(n as f64 * 0.95) as usize];
                self.say(format!("bench search: n={n} p50={p50:.3} ms p95={p95:.3} ms max={:.3} ms (semantic={})", times[n - 1], app.semantic_ready()));
                app.query.clear();
                false
            }
            "config-append" => {
                let path = app.paths.config_file();
                let mut text = std::fs::read_to_string(&path).unwrap_or_default();
                // Values replace earlier lines with the same key so the TOML stays valid.
                if let Some((k, _)) = rest.split_once('=') {
                    let k = k.trim();
                    text = text
                        .lines()
                        .filter(|l| {
                            l.split_once('=')
                                .map(|(a, _)| a.trim() != k)
                                .unwrap_or(true)
                        })
                        .collect::<Vec<_>>()
                        .join("\n");
                }
                text.push('\n');
                text.push_str(rest);
                text.push('\n');
                let _ = std::fs::write(&path, text);
                self.sleep_until = Some(Instant::now() + std::time::Duration::from_millis(1300));
                true
            }
            "stress-sketch" => {
                let n = nums.first().copied().unwrap_or(1000.0) as u64;
                for i in 0..n {
                    let id = app.sketch.doc.next_id + i;
                    let (x, y) = (
                        (i % 40) as f32 * 26.0 - 500.0,
                        (i / 40) as f32 * 22.0 - 300.0,
                    );
                    let pts = (0..48)
                        .map(|j| [x + j as f32 * 0.5, y + (j as f32 * 0.4).sin() * 6.0])
                        .collect();
                    app.sketch.doc.shapes.push(crate::sketch::Shape {
                        id,
                        kind: crate::sketch::Kind::Stroke,
                        pts,
                        color: (i % 9) as u8,
                        size: 1,
                        fill: 0,
                        text: String::new(),
                    });
                }
                app.sketch.doc.next_id += n;
                app.frame_ms.clear();
                app.frame_cpu_ms.clear();
                self.say(format!("# added {n} strokes ({} points)", n * 48));
                false
            }
            "forget-bundled" => {
                // Simulates an older app build whose bundled references are all out of date.
                app.kb.bundled.clear();
                false
            }
            "reset-frames" => {
                app.frame_ms.clear();
                app.frame_cpu_ms.clear();
                false
            }
            "request-paste" => {
                // Real system clipboard → egui-winit → Paste/PasteImage events (same path as Ctrl+V).
                ctx.send_viewport_cmd(egui::ViewportCommand::RequestPaste);
                self.wait = 6;
                true
            }
            "say" => {
                self.say(format!("# {rest}"));
                false
            }
            "quit" => {
                self.finish(app, ctx);
                true
            }
            other => {
                self.failures += 1;
                self.say(format!("FAIL unknown step {other}"));
                false
            }
        }
    }

    fn finish(&mut self, app: &mut App, ctx: &egui::Context) {
        if self.done {
            return;
        }
        self.done = true;
        for (label, src) in [("ui-pass", &app.frame_ms), ("frame-cpu", &app.frame_cpu_ms)] {
            let mut ft = src.clone();
            ft.sort_by(|a, b| a.total_cmp(b));
            if !ft.is_empty() {
                let p = |q: f64| ft[((ft.len() as f64 - 1.0) * q) as usize];
                self.say(format!(
                    "frames {label}: n={} p50={:.2} ms p95={:.2} ms max={:.2} ms",
                    ft.len(),
                    p(0.5),
                    p(0.95),
                    ft[ft.len() - 1]
                ));
            }
        }
        if let Some(ms) = app.first_frame_ms {
            self.say(format!(
                "startup: first frame built {ms:.1} ms after process start"
            ));
        }
        if let Ok(status) = std::fs::read_to_string("/proc/self/status") {
            let pick = |k: &str| {
                status
                    .lines()
                    .find(|l| l.starts_with(k))
                    .map(|l| {
                        l.split_whitespace()
                            .nth(1)
                            .unwrap_or("0")
                            .parse::<f64>()
                            .unwrap_or(0.0)
                            / 1024.0
                    })
                    .unwrap_or(0.0)
            };
            self.say(format!(
                "memory: rss={:.1} MB peak={:.1} MB",
                pick("VmRSS:"),
                pick("VmHWM:")
            ));
        }
        self.say(format!("RESULT {} failure(s)", self.failures));
        let _ = std::fs::write(self.out.join("log.txt"), self.log.join("\n"));
        app.close(ctx);
    }
}
