//! Clipboard that survives QuickT closing. X11/Wayland clipboards are served by the owning
//! process, so copies are handed to a tiny helper (`quickt --clip-serve`) that keeps serving
//! until another app takes the clipboard, then exits — the same model as `wl-copy`.
//! Windows keeps clipboard contents after the owner exits, so there it is set directly.
#[cfg(not(target_os = "linux"))]
pub use direct::{copy_png, copy_text};
#[cfg(target_os = "linux")]
pub use linux::{copy_png, copy_text, serve};

#[cfg(not(target_os = "linux"))]
mod direct {
    pub fn copy_text(text: &str) -> Result<(), String> {
        arboard::Clipboard::new()
            .and_then(|mut cb| cb.set_text(text))
            .map_err(|e| e.to_string())
    }

    pub fn copy_png(png: &[u8]) -> Result<(), String> {
        let img = image::load_from_memory(png)
            .map_err(|e| e.to_string())?
            .to_rgba8();
        let (w, h) = img.dimensions();
        arboard::Clipboard::new()
            .and_then(|mut cb| {
                cb.set_image(arboard::ImageData {
                    width: w as usize,
                    height: h as usize,
                    bytes: std::borrow::Cow::Owned(img.into_raw()),
                })
            })
            .map_err(|e| e.to_string())
    }
}

#[cfg(target_os = "linux")]
mod linux {
    use std::io::Write;
    use std::path::PathBuf;
    use std::process::{Command, Stdio};

    fn spool_dir() -> PathBuf {
        std::env::var("XDG_RUNTIME_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|_| std::env::temp_dir())
    }

    fn spool(kind: &str, bytes: &[u8]) -> std::io::Result<PathBuf> {
        use std::os::unix::fs::OpenOptionsExt;
        let path = spool_dir().join(format!(
            "quickt-clip-{}-{}.{kind}",
            std::process::id(),
            crate::util::now_secs() as u128 * 1000 + rand_ms()
        ));
        let mut f = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&path)?;
        f.write_all(bytes)?;
        Ok(path)
    }

    fn rand_ms() -> u128 {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.subsec_nanos() as u128)
            .unwrap_or(0)
    }

    fn hand_off(kind: &str, bytes: &[u8]) -> Result<(), String> {
        let path = spool(kind, bytes).map_err(|e| e.to_string())?;
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        Command::new(exe)
            .arg("--clip-serve")
            .arg(kind)
            .arg(&path)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map(|_| ())
            .map_err(|e| e.to_string())
    }

    pub fn copy_text(text: &str) -> Result<(), String> {
        hand_off("txt", text.as_bytes())
    }

    /// `rgba` is width*height*4 bytes. Encoded to PNG for the helper.
    pub fn copy_png(png: &[u8]) -> Result<(), String> {
        hand_off("png", png)
    }

    /// Helper entry point. Returns process exit code.
    pub fn serve(kind: &str, path: &str) -> i32 {
        let path = PathBuf::from(path);
        // Only serve spool files QuickT created.
        let ok_name = path
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| n.starts_with("quickt-clip-"));
        if !ok_name {
            return 2;
        }
        let bytes = match std::fs::read(&path) {
            Ok(b) => b,
            Err(_) => return 2,
        };
        let _ = std::fs::remove_file(&path);
        if serve_arboard(kind, &bytes).is_ok() {
            return 0;
        }
        // Fallback for pure-Wayland sessions without XWayland.
        let mime = if kind == "png" {
            "image/png"
        } else {
            "text/plain;charset=utf-8"
        };
        match Command::new("wl-copy")
            .args(["--type", mime])
            .stdin(Stdio::piped())
            .spawn()
        {
            Ok(mut child) => {
                if let Some(mut stdin) = child.stdin.take() {
                    let _ = stdin.write_all(&bytes);
                }
                let _ = child.wait();
                0
            }
            Err(_) => 1,
        }
    }

    fn serve_arboard(kind: &str, bytes: &[u8]) -> Result<(), String> {
        use arboard::SetExtLinux;
        let mut cb = arboard::Clipboard::new().map_err(|e| e.to_string())?;
        // Serve until another app owns the clipboard, but never linger more than 12 h.
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(12 * 3600);
        if kind == "png" {
            let img = image::load_from_memory(bytes)
                .map_err(|e| e.to_string())?
                .to_rgba8();
            let (w, h) = img.dimensions();
            cb.set()
                .wait_until(deadline)
                .image(arboard::ImageData {
                    width: w as usize,
                    height: h as usize,
                    bytes: std::borrow::Cow::Owned(img.into_raw()),
                })
                .map_err(|e| e.to_string())
        } else {
            let text = String::from_utf8_lossy(bytes).to_string();
            cb.set()
                .wait_until(deadline)
                .text(text)
                .map_err(|e| e.to_string())
        }
    }
}
