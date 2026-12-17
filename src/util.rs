use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

/// Resolved storage locations. `QUICKT_HOME` isolates everything (tests, scripted runs).
#[derive(Clone, Debug)]
pub struct Paths {
    pub data: PathBuf,
    pub config: PathBuf,
}

impl Paths {
    pub fn resolve() -> Paths {
        if let Ok(home) = std::env::var("QUICKT_HOME") {
            let base = PathBuf::from(home);
            return Paths {
                data: base.join("data"),
                config: base.join("config"),
            };
        }
        #[cfg(windows)]
        {
            let home = home_dir().unwrap_or_else(std::env::temp_dir);
            let data_root = std::env::var("LOCALAPPDATA")
                .map(PathBuf::from)
                .unwrap_or_else(|_| home.join("AppData").join("Local"));
            let config_root = std::env::var("APPDATA")
                .map(PathBuf::from)
                .unwrap_or_else(|_| home.join("AppData").join("Roaming"));
            Paths {
                data: data_root.join("QuickT"),
                config: config_root.join("QuickT"),
            }
        }
        #[cfg(not(windows))]
        {
            let home = home_dir().unwrap_or_else(|| PathBuf::from("/tmp"));
            let data_root = std::env::var("XDG_DATA_HOME")
                .map(PathBuf::from)
                .unwrap_or_else(|_| home.join(".local/share"));
            let config_root = std::env::var("XDG_CONFIG_HOME")
                .map(PathBuf::from)
                .unwrap_or_else(|_| home.join(".config"));
            Paths {
                data: data_root.join("quickt"),
                config: config_root.join("quickt"),
            }
        }
    }
    pub fn ensure(&self) -> std::io::Result<()> {
        fs::create_dir_all(&self.data)?;
        fs::create_dir_all(self.refs_dir())?;
        fs::create_dir_all(&self.config)?;
        Ok(())
    }
    pub fn file(&self, name: &str) -> PathBuf {
        self.data.join(name)
    }
    pub fn refs_dir(&self) -> PathBuf {
        self.data.join("refs")
    }
    pub fn config_file(&self) -> PathBuf {
        self.config.join("config.toml")
    }
}

/// Write via temp file + rename so a crash never leaves a half-written file.
/// The previous version is kept as `<name>.bak` for recovery.
pub fn atomic_write(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("tmp");
    {
        let mut f = fs::File::create(&tmp)?;
        f.write_all(bytes)?;
        f.sync_all()?;
    }
    let had_previous = path.exists();
    if had_previous {
        let _ = fs::copy(path, backup_path(path));
    }
    fs::rename(&tmp, path)?;
    // The very first save also gets a backup, so one damaged file never means lost data.
    if !had_previous {
        let _ = fs::copy(path, backup_path(path));
    }
    Ok(())
}

const SNAPSHOTS_KEPT: usize = 20;

impl Paths {
    pub fn history_dir(&self) -> PathBuf {
        self.data.join("history")
    }
}

/// Saves `value` as `history/<kind>-<stamp>.json` before a destructive action; keeps the newest 20 per kind.
pub fn snapshot_json<T: serde::Serialize>(
    paths: &Paths,
    kind: &str,
    value: &T,
) -> std::io::Result<PathBuf> {
    let dir = paths.history_dir();
    fs::create_dir_all(&dir)?;
    let mut path = dir.join(format!("{kind}-{}.json", stamp_string(now_secs())));
    let mut n = 1;
    while path.exists() {
        n += 1;
        path = dir.join(format!("{kind}-{}-{n}.json", stamp_string(now_secs())));
    }
    save_json(&path, value)?;
    let _ = fs::remove_file(backup_path(&path));
    let all = snapshots(paths, kind);
    for old in all.iter().skip(SNAPSHOTS_KEPT) {
        let _ = fs::remove_file(old);
    }
    Ok(path)
}

/// Snapshot files for `kind`, newest first.
pub fn snapshots(paths: &Paths, kind: &str) -> Vec<PathBuf> {
    let prefix = format!("{kind}-");
    let mut v: Vec<(std::time::SystemTime, PathBuf)> = fs::read_dir(paths.history_dir())
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
            name.starts_with(&prefix) && name.ends_with(".json")
        })
        .map(|p| {
            (
                fs::metadata(&p)
                    .and_then(|m| m.modified())
                    .unwrap_or(std::time::UNIX_EPOCH),
                p,
            )
        })
        .collect();
    v.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| b.1.cmp(&a.1)));
    v.into_iter().map(|x| x.1).collect()
}

pub fn backup_path(path: &Path) -> PathBuf {
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(".bak");
    path.with_file_name(name)
}

pub enum Loaded<T> {
    Missing,
    Ok(T),
    /// Main file was unreadable; recovered from backup. Holds the quarantined path.
    Recovered(T, PathBuf),
    /// Neither file was readable; the corrupt file was quarantined.
    Failed(PathBuf),
}

/// Load JSON, falling back to the `.bak` copy and quarantining corrupt files instead of overwriting them.
pub fn load_json<T: serde::de::DeserializeOwned>(path: &Path) -> Loaded<T> {
    let bytes = match fs::read(path) {
        Ok(b) => b,
        Err(_) => return Loaded::Missing,
    };
    if let Ok(v) = serde_json::from_slice::<T>(&bytes) {
        return Loaded::Ok(v);
    }
    let quarantine = path.with_extension(format!("corrupt-{}", now_secs()));
    let _ = fs::rename(path, &quarantine);
    if let Ok(b) = fs::read(backup_path(path))
        && let Ok(v) = serde_json::from_slice::<T>(&b)
    {
        return Loaded::Recovered(v, quarantine);
    }
    Loaded::Failed(quarantine)
}

pub fn save_json<T: serde::Serialize>(path: &Path, value: &T) -> std::io::Result<()> {
    let bytes = serde_json::to_vec(value).map_err(std::io::Error::other)?;
    atomic_write(path, &bytes)
}

pub fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Civil date from unix seconds (UTC), no chrono needed.
pub fn ymd(secs: u64) -> (i64, u32, u32) {
    let z = (secs / 86400) as i64 + 719468;
    let era = z.div_euclid(146097);
    let doe = z.rem_euclid(146097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

pub fn date_string(secs: u64) -> String {
    let (y, m, d) = ymd(secs);
    format!("{y:04}-{m:02}-{d:02}")
}

pub fn stamp_string(secs: u64) -> String {
    let (y, m, d) = ymd(secs);
    let rem = secs % 86400;
    format!(
        "{y:04}{m:02}{d:02}-{:02}{:02}{:02}",
        rem / 3600,
        (rem / 60) % 60,
        rem % 60
    )
}

pub fn ago(secs: u64) -> String {
    let now = now_secs();
    if secs == 0 {
        return "never".into();
    }
    let d = now.saturating_sub(secs);
    match d {
        0..=59 => "just now".into(),
        60..=3599 => format!("{} min ago", d / 60),
        3600..=86399 => format!("{} h ago", d / 3600),
        _ => format!("{} d ago", d / 86400),
    }
}

/// Normalised key for deduplication: lowercase alphanumerics, single spaces, naive singular.
pub fn norm_key(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut last_space = true;
    for ch in s.chars() {
        if ch.is_alphanumeric() {
            for lc in ch.to_lowercase() {
                out.push(lc);
            }
            last_space = false;
        } else if !last_space {
            out.push(' ');
            last_space = true;
        }
    }
    let trimmed = out.trim_end();
    trimmed
        .split(' ')
        .map(|w| {
            if w.len() > 3
                && w.ends_with('s')
                && !w.ends_with("ss")
                && !w.ends_with("us")
                && !w.ends_with("is")
            {
                &w[..w.len() - 1]
            } else {
                w
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

pub fn slug(s: &str) -> String {
    let k = norm_key(s).replace(' ', "-");
    let k: String = k.chars().take(48).collect();
    if k.is_empty() { "untitled".into() } else { k }
}

#[cfg(target_os = "linux")]
unsafe extern "C" {
    fn malloc_trim(pad: usize) -> i32;
}

/// Hand freed heap pages back to the OS after large transient allocations (image decoding).
pub fn release_memory() {
    // SAFETY: glibc's malloc_trim only releases free memory; always safe to call.
    #[cfg(target_os = "linux")]
    unsafe {
        malloc_trim(0);
    }
}

/// The user's home directory: `HOME`, then `USERPROFILE` (Windows).
pub fn home_dir() -> Option<PathBuf> {
    pick_home(
        std::env::var("HOME").ok(),
        std::env::var("USERPROFILE").ok(),
    )
}

fn pick_home(home: Option<String>, profile: Option<String>) -> Option<PathBuf> {
    home.filter(|h| !h.is_empty())
        .or(profile.filter(|p| !p.is_empty()))
        .map(PathBuf::from)
}

/// A command for a helper tool; on Windows it never opens a console window.
pub fn command(program: impl AsRef<std::ffi::OsStr>) -> std::process::Command {
    #[allow(unused_mut)]
    let mut cmd = std::process::Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd
}

/// Open a path or URL with the desktop default handler, detached.
pub fn open_external(target: &str) {
    #[cfg(windows)]
    let mut cmd = {
        let mut c = command("rundll32");
        c.arg("url.dll,FileProtocolHandler");
        c
    };
    #[cfg(not(windows))]
    let mut cmd = std::process::Command::new("xdg-open");
    let _ = cmd
        .arg(target)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn();
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn home_prefers_home_then_userprofile() {
        let s = |v: &str| Some(v.to_string());
        assert_eq!(pick_home(s("/h"), s("C:\\U")), Some(PathBuf::from("/h")));
        assert_eq!(pick_home(None, s("C:\\U")), Some(PathBuf::from("C:\\U")));
        assert_eq!(pick_home(s(""), s("C:\\U")), Some(PathBuf::from("C:\\U")));
        assert_eq!(pick_home(None, None), None);
    }
    #[test]
    fn dates() {
        assert_eq!(date_string(0), "1970-01-01");
        assert_eq!(date_string(1_765_756_800), "2025-12-15");
        assert_eq!(date_string(951_782_400), "2000-02-29");
    }
    #[test]
    fn keys_dedupe() {
        assert_eq!(norm_key("Micro-interactions"), "micro interaction");
        assert_eq!(norm_key("Design Tokens"), norm_key("design token"));
        assert_eq!(norm_key("O–I–C–V"), "o i c v");
        assert_eq!(norm_key("Glass"), "glass");
        assert_eq!(slug("  Hello, World! "), "hello-world");
    }
    #[test]
    fn atomic_and_recovery() {
        let dir = std::env::temp_dir().join(format!("quickt-util-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let p = dir.join("x.json");
        save_json(&p, &vec![1, 2, 3]).unwrap();
        fs::write(&p, b"{torn").unwrap();
        assert!(
            matches!(load_json::<Vec<i32>>(&p), Loaded::Recovered(..)),
            "first save must be recoverable"
        );
        save_json(&p, &vec![1, 2, 3]).unwrap();
        save_json(&p, &vec![4, 5]).unwrap();
        fs::write(&p, b"{garbage").unwrap();
        match load_json::<Vec<i32>>(&p) {
            Loaded::Recovered(v, q) => {
                assert_eq!(v, vec![1, 2, 3]);
                assert!(q.exists());
            }
            _ => panic!("expected recovery"),
        }
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn snapshots_rotate_newest_first() {
        let dir = std::env::temp_dir().join(format!("quickt-snap-{}", std::process::id()));
        let paths = Paths {
            data: dir.join("data"),
            config: dir.join("config"),
        };
        for i in 0..23u32 {
            snapshot_json(&paths, "sketch", &i).unwrap();
        }
        snapshot_json(&paths, "brief", &99u32).unwrap();
        let all = snapshots(&paths, "sketch");
        assert_eq!(all.len(), 20);
        assert!(matches!(load_json::<u32>(&all[0]), Loaded::Ok(22)));
        assert_eq!(snapshots(&paths, "brief").len(), 1);
        let _ = fs::remove_dir_all(dir);
    }
}
