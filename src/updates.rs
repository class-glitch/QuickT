//! Knowledge updates from an allow-listed, trustworthy source (English Wikipedia REST API).
//! Runs on one short-lived thread, rate limited, resumable across launches; every result
//! goes into the review queue unless the user enabled auto-accept.
use crate::kb::{Citation, Extract};
use crate::util;
use std::process::Command;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use std::time::Duration;

pub const ALLOWED_HOST: &str = "en.wikipedia.org";
const USER_AGENT: &str = "QuickT/1.0 (personal offline glossary; Linux desktop app)";

pub enum Msg {
    Progress {
        done: usize,
        total: usize,
    },
    Found {
        title: String,
        extract: Extract,
    },
    Checked {
        title: String,
    },
    Finished {
        fetched: usize,
        errors: usize,
        note: String,
    },
}

pub struct Job {
    pub rx: Receiver<Msg>,
    pub cancel: Arc<AtomicBool>,
    pub done: usize,
    pub total: usize,
}

pub const BATCH: usize = 20;

/// A requested title and its extract, or why it was skipped.
pub type TitleResult = (String, Result<Extract, String>);

fn host_ok(url: &str) -> bool {
    url.strip_prefix("https://")
        .map(|rest| rest.split('/').next() == Some(ALLOWED_HOST))
        .unwrap_or(false)
}

/// Keep the lead: whole paragraphs up to ~600 chars, else whole sentences, never mid-word.
pub fn clamp_text(text: &str) -> String {
    const MAX: usize = 600;
    let paras: Vec<&str> = text
        .split('\n')
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .collect();
    let mut out = String::new();
    for p in &paras {
        if out.is_empty() || out.chars().count() + p.chars().count() < MAX {
            if !out.is_empty() {
                out.push_str("\n\n");
            }
            out.push_str(p);
        } else {
            break;
        }
    }
    if out.chars().count() <= MAX + 200 {
        return out;
    }
    let cut: String = out.chars().take(MAX).collect();
    match cut.rfind(". ") {
        Some(i) => cut[..=i].to_string(),
        None => format!("{}…", cut.rsplit_once(' ').map(|x| x.0).unwrap_or(&cut)),
    }
}

/// Parse a batched MediaWiki Action API response (formatversion=2) and map every requested
/// title (following normalisation and redirects) to a validated extract or a reason.
/// Rejects disambiguation pages, missing pages, foreign hosts, missing revisions and stub text.
pub fn parse_batch(
    json: &str,
    requested: &[String],
    retrieved: &str,
) -> Result<Vec<TitleResult>, String> {
    let v: serde_json::Value = serde_json::from_str(json).map_err(|e| format!("bad json: {e}"))?;
    let q = v.get("query").ok_or("no query in response")?;
    let mut alias = std::collections::HashMap::new();
    for k in ["normalized", "redirects"] {
        for m in q.get(k).and_then(|x| x.as_array()).into_iter().flatten() {
            if let (Some(f), Some(t)) = (
                m.get("from").and_then(|x| x.as_str()),
                m.get("to").and_then(|x| x.as_str()),
            ) {
                alias.insert(f.to_string(), t.to_string());
            }
        }
    }
    let pages: Vec<&serde_json::Value> = q
        .get("pages")
        .and_then(|p| p.as_array())
        .map(|a| a.iter().collect())
        .unwrap_or_default();
    let mut out = Vec::new();
    for t in requested {
        let mut resolved = t.clone();
        let mut hops = 0;
        while let Some(n) = alias.get(&resolved) {
            resolved = n.clone();
            hops += 1;
            if hops > 5 {
                break;
            }
        }
        let page = pages
            .iter()
            .find(|p| p.get("title").and_then(|x| x.as_str()) == Some(resolved.as_str()));
        let r = match page {
            None => Err("not returned".to_string()),
            Some(p) if p.get("missing").is_some() || p.get("invalid").is_some() => {
                Err("missing".into())
            }
            Some(p) if p.pointer("/pageprops/disambiguation").is_some() => {
                Err("disambiguation".into())
            }
            Some(p) => {
                let url = p.get("fullurl").and_then(|x| x.as_str()).unwrap_or("");
                let revision = p
                    .pointer("/revisions/0/revid")
                    .and_then(|x| x.as_u64())
                    .map(|n| n.to_string())
                    .unwrap_or_default();
                let text = p.get("extract").and_then(|x| x.as_str()).unwrap_or("");
                if !host_ok(url) {
                    Err(format!("untrusted url {url}"))
                } else if revision.is_empty() {
                    Err("missing revision".into())
                } else if text.trim().chars().count() < 40 {
                    Err("extract too short".into())
                } else {
                    Ok(Extract {
                        text: clamp_text(text),
                        citation: Citation {
                            source: "Wikipedia".into(),
                            title: resolved.clone(),
                            url: Some(url.to_string()),
                            license: Some("CC BY-SA 4.0".into()),
                            retrieved: Some(retrieved.to_string()),
                        },
                        revision,
                    })
                }
            }
        };
        out.push((t.clone(), r));
    }
    Ok(out)
}

pub fn batch_url(titles: &[String]) -> String {
    let joined = titles.join("|");
    let mut enc = String::new();
    for b in joined.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'_' | b'-' | b'.' => enc.push(b as char),
            b' ' => enc.push_str("%20"),
            _ => enc.push_str(&format!("%{b:02X}")),
        }
    }
    format!(
        "https://{ALLOWED_HOST}/w/api.php?action=query&format=json&formatversion=2&prop=extracts%7Crevisions%7Cpageprops%7Cinfo&inprop=url&exintro=1&explaintext=1&exlimit=20&rvprop=ids&ppprop=disambiguation&redirects=1&maxlag=5&titles={enc}"
    )
}

enum Fetch {
    Ok(String),
    RateLimited(u64),
    Offline(String),
}

fn fetch(url: &str) -> Fetch {
    let out = Command::new("curl")
        .args([
            "-sS",
            "--max-time",
            "15",
            "--proto",
            "=https",
            "-H",
            "Accept: application/json",
            "-A",
            USER_AGENT,
            "-D",
            "-",
            "-w",
            "\n%{http_code}",
            url,
        ])
        .output();
    let out = match out {
        Ok(o) => o,
        Err(e) => return Fetch::Offline(format!("curl unavailable: {e}")),
    };
    let raw = String::from_utf8_lossy(&out.stdout).to_string();
    let (rest, code) = raw.rsplit_once('\n').unwrap_or(("", "000"));
    let (headers, body) = rest.split_once("\r\n\r\n").unwrap_or(("", rest));
    let retry_after = headers
        .lines()
        .find_map(|l| {
            l.to_ascii_lowercase()
                .strip_prefix("retry-after:")
                .map(|v| v.trim().parse::<u64>().unwrap_or(30))
        })
        .unwrap_or(30)
        .clamp(5, 300);
    match code.trim() {
        "200" if body.contains("\"maxlag\"") && body.contains("\"error\"") => {
            Fetch::RateLimited(retry_after)
        }
        "200" => Fetch::Ok(body.to_string()),
        "429" | "503" => Fetch::RateLimited(retry_after),
        "000" => Fetch::Offline(String::from_utf8_lossy(&out.stderr).trim().to_string()),
        other => Fetch::Offline(format!("HTTP {other}")),
    }
}

pub fn spawn(titles: Vec<String>, ctx: eframe::egui::Context) -> Job {
    let (tx, rx) = channel();
    let cancel = Arc::new(AtomicBool::new(false));
    let total = titles.len();
    let c2 = cancel.clone();
    std::thread::Builder::new()
        .name("quickt-updates".into())
        .spawn(move || run(titles, tx, c2, ctx))
        .expect("spawn update thread");
    Job {
        rx,
        cancel,
        done: 0,
        total,
    }
}

fn run(titles: Vec<String>, tx: Sender<Msg>, cancel: Arc<AtomicBool>, ctx: eframe::egui::Context) {
    let total = titles.len();
    let today = util::date_string(util::now_secs());
    let (mut fetched, mut errors) = (0, 0);
    let mut note = String::new();
    let mut retries = 0u32;
    let mut done = 0;
    let batches: Vec<Vec<String>> = titles.chunks(BATCH).map(|c| c.to_vec()).collect();
    let mut b = 0;
    while b < batches.len() {
        if cancel.load(Ordering::Relaxed) {
            note = "paused; will resume next time".into();
            break;
        }
        let batch = &batches[b];
        match fetch(&batch_url(batch)) {
            Fetch::Ok(body) => match parse_batch(&body, batch, &today) {
                Ok(results) => {
                    retries = 0;
                    for (title, r) in results {
                        if let Ok(extract) = r {
                            fetched += 1;
                            let _ = tx.send(Msg::Found {
                                title: title.clone(),
                                extract,
                            });
                        }
                        // Missing/disambiguation titles count as checked so they aren't hammered.
                        let _ = tx.send(Msg::Checked { title });
                    }
                    done += batch.len();
                    b += 1;
                }
                Err(e) => {
                    errors += 1;
                    note = format!("unexpected response ({e})");
                    break;
                }
            },
            Fetch::RateLimited(wait) => {
                retries += 1;
                if retries > 2 {
                    note = "Wikipedia asked us to slow down; will resume next time".into();
                    break;
                }
                sleep_cancellable(&cancel, Duration::from_secs(wait));
                continue;
            }
            Fetch::Offline(e) => {
                note = format!("offline ({e}); cached knowledge kept");
                errors += 1;
                break;
            }
        }
        let _ = tx.send(Msg::Progress { done, total });
        ctx.request_repaint();
        // Polite pacing between batches.
        sleep_cancellable(&cancel, Duration::from_millis(1500));
    }
    let _ = tx.send(Msg::Finished {
        fetched,
        errors,
        note,
    });
    ctx.request_repaint();
}

/// Fetches every title synchronously (used to build the bundled seed references).
pub fn fetch_all_blocking(titles: &[String]) -> Result<Vec<(String, Extract)>, String> {
    let today = util::date_string(util::now_secs());
    let mut out = Vec::new();
    for (i, batch) in titles.chunks(BATCH).enumerate() {
        if i > 0 {
            std::thread::sleep(Duration::from_millis(1500));
        }
        let mut tries = 0;
        loop {
            match fetch(&batch_url(batch)) {
                Fetch::Ok(body) => {
                    for (title, r) in parse_batch(&body, batch, &today)? {
                        match r {
                            Ok(x) => out.push((title, x)),
                            Err(e) => eprintln!("skipped {title}: {e}"),
                        }
                    }
                    break;
                }
                Fetch::RateLimited(wait) if tries < 3 => {
                    tries += 1;
                    std::thread::sleep(Duration::from_secs(wait));
                }
                Fetch::RateLimited(_) => return Err("rate limited".into()),
                Fetch::Offline(e) => return Err(e),
            }
        }
    }
    Ok(out)
}

fn sleep_cancellable(cancel: &AtomicBool, d: Duration) {
    let step = Duration::from_millis(100);
    let mut left = d;
    while left > Duration::ZERO && !cancel.load(Ordering::Relaxed) {
        std::thread::sleep(step.min(left));
        left = left.saturating_sub(step);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const SAMPLE: &str = r#"{"batchcomplete":true,"query":{"normalized":[{"from":"fitts's law","to":"Fitts's law"}],"redirects":[{"from":"Leading","to":"Leading (typography)"}],"pages":[
      {"pageid":1,"title":"Fitts's law","fullurl":"https://en.wikipedia.org/wiki/Fitts%27s_law","revisions":[{"revid":111}],"extract":"Fitts's law is a predictive model of human movement primarily used in human–computer interaction."},
      {"pageid":2,"title":"Leading (typography)","fullurl":"https://en.wikipedia.org/wiki/Leading","revisions":[{"revid":222}],"extract":"In typography, leading is the space between adjacent lines of type; the exact definition varies."},
      {"pageid":3,"title":"Focal point","fullurl":"https://en.wikipedia.org/wiki/Focal_point","revisions":[{"revid":3}],"pageprops":{"disambiguation":""},"extract":"Focal point may refer to many many different things in many fields."},
      {"title":"Nope","missing":true},
      {"pageid":5,"title":"Evil","fullurl":"https://en.wikipedia.org.evil.example/wiki/Evil","revisions":[{"revid":5}],"extract":"This text is long enough to pass the minimum length check easily."}
    ]}}"#;
    #[test]
    fn parses_batches_with_redirects_and_rejects_bad_pages() {
        let req: Vec<String> = ["fitts's law", "Leading", "Focal point", "Nope", "Evil"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        let out = parse_batch(SAMPLE, &req, "2026-12-15").unwrap();
        assert_eq!(out.len(), 5);
        let fitts = out[0].1.as_ref().unwrap();
        assert_eq!(fitts.revision, "111");
        assert_eq!(fitts.citation.license.as_deref(), Some("CC BY-SA 4.0"));
        assert_eq!(
            out[1].1.as_ref().unwrap().citation.title,
            "Leading (typography)"
        );
        assert_eq!(out[2].1.as_ref().unwrap_err(), "disambiguation");
        assert_eq!(out[3].1.as_ref().unwrap_err(), "missing");
        assert!(out[4].1.as_ref().unwrap_err().starts_with("untrusted"));
        assert!(parse_batch("{nope", &req, "x").is_err());
    }
    #[test]
    fn clamps_extracts() {
        let long = format!(
            "{}\n{}",
            "First sentence is here. ".repeat(10),
            "Second paragraph. ".repeat(60)
        );
        let c = clamp_text(&long);
        assert!(c.chars().count() <= 800 && c.ends_with('.'), "{c}");
        assert_eq!(
            clamp_text("Short.\n\n\nAlso short."),
            "Short.\n\nAlso short."
        );
        let one = "word ".repeat(400);
        assert!(clamp_text(&one).ends_with('…'));
    }
    #[test]
    fn encodes_titles() {
        let u = batch_url(&["Fitts's law".into(), "Aesthetic–usability effect".into()]);
        assert!(
            u.contains("Fitts%27s%20law%7CAesthetic%E2%80%93usability%20effect"),
            "{u}"
        );
        assert!(u.starts_with("https://en.wikipedia.org/w/api.php?"));
    }
}
