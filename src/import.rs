use crate::kb::{Citation, Entry, Kb, Origin};
use crate::util::{norm_key, slug};
use std::collections::{HashMap, HashSet};
use std::io::Read;
use std::path::{Path, PathBuf};
#[cfg(not(windows))]
use std::process::Command;
use std::process::Stdio;

const MAX_INPUT: u64 = 20 * 1024 * 1024;
const MAX_TEXT: u64 = 1024 * 1024;
const MAX_TERMS: usize = 250;

#[derive(Default, Clone)]
pub struct Candidate {
    pub name: String,
    pub def: String,
    pub example: String,
    pub category: String,
    pub locator: String,
    pub include: bool,
    /// Extracted by inference (heading, prose sentence or inferred layout), so the user
    /// confirms it in the preview instead of it being imported automatically.
    pub review: bool,
}

impl Candidate {
    fn confident(name: String, def: String, locator: String) -> Candidate {
        Candidate {
            name,
            def,
            locator,
            include: true,
            ..Candidate::default()
        }
    }

    fn uncertain(name: String, def: String, locator: String) -> Candidate {
        Candidate {
            name,
            def,
            locator,
            include: false,
            review: true,
            ..Candidate::default()
        }
    }
}

pub struct Document {
    pub name: String,
    pub terms: Vec<Candidate>,
    pub unrecognized: usize,
}

pub struct Preview {
    pub rows: Vec<Status>,
    pub ready: usize,
    pub duplicates: usize,
    pub ambiguous: usize,
    pub review: usize,
    pub unrecognized: usize,
    pub excluded: usize,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Status {
    Ready,
    Duplicate,
    Ambiguous,
    Review,
    Unrecognized,
    Excluded,
}

impl Preview {
    pub fn summary(&self, ready_label: &str) -> String {
        format!(
            "{} {ready_label} · {} duplicates · {} ambiguous · {} to review · {} unrecognized · {} excluded",
            self.ready,
            self.duplicates,
            self.ambiguous,
            self.review,
            self.unrecognized,
            self.excluded
        )
    }
}

impl Document {
    pub fn preview(&self, kb: &Kb) -> Preview {
        let mut local: HashMap<String, String> = HashMap::new();
        let mut preview = Preview {
            rows: Vec::with_capacity(self.terms.len()),
            ready: 0,
            duplicates: 0,
            ambiguous: 0,
            review: 0,
            unrecognized: self.unrecognized,
            excluded: 0,
        };
        for term in &self.terms {
            let key = norm_key(&term.name);
            let status = if !term.include {
                if term.review {
                    preview.review += 1;
                    Status::Review
                } else {
                    preview.excluded += 1;
                    Status::Excluded
                }
            } else if key.is_empty() || term.def.trim().is_empty() {
                preview.unrecognized += 1;
                Status::Unrecognized
            } else if kb.index.key_match(&key).is_some() {
                preview.duplicates += 1;
                Status::Duplicate
            } else if let Some(previous) = local.get(&key) {
                if *previous == norm_key(&term.def) {
                    preview.duplicates += 1;
                    Status::Duplicate
                } else {
                    preview.ambiguous += 1;
                    Status::Ambiguous
                }
            } else {
                local.insert(key, norm_key(&term.def));
                preview.ready += 1;
                Status::Ready
            };
            preview.rows.push(status);
        }
        preview
    }

    pub fn import(&self, kb: &mut Kb) -> (Preview, Option<String>) {
        let preview = self.preview(kb);
        let mut ids: HashSet<_> = kb.entries.iter().map(|e| e.id.clone()).collect();
        let mut first = None;
        for (term, status) in self.terms.iter().zip(&preview.rows) {
            if *status != Status::Ready {
                continue;
            }
            let name = term.name.trim().to_string();
            let mut id = format!("my-{}", slug(&name));
            while !ids.insert(id.clone()) {
                id.push('x');
            }
            first.get_or_insert_with(|| name.clone());
            kb.user.entries.push(Entry {
                id,
                name,
                aliases: Vec::new(),
                category: if term.category.trim().is_empty() {
                    "Mine".into()
                } else {
                    term.category.trim().into()
                },
                def: term.def.trim().into(),
                say: term.example.trim().into(),
                wiki: None,
                origin: Origin::User,
                citations: vec![Citation {
                    source: self.name.clone(),
                    title: term.locator.clone(),
                    url: None,
                    license: None,
                    retrieved: None,
                }],
            });
        }
        if first.is_some() {
            kb.rebuild_index();
        }
        (preview, first)
    }

    fn finish(&mut self) {
        let explicit = self.terms.iter().filter(|t| !t.review).count();
        if self.terms.len() <= MAX_TERMS {
            return;
        }
        let mut review_budget = MAX_TERMS.saturating_sub(explicit);
        let mut dropped = 0;
        self.terms.retain(|term| {
            if !term.review {
                true
            } else if review_budget > 0 {
                review_budget -= 1;
                true
            } else {
                dropped += 1;
                false
            }
        });
        self.unrecognized += dropped;
    }
}

#[cfg(windows)]
pub fn pick_file() -> Result<Option<PathBuf>, String> {
    // A top-most owner keeps the dialog in front of QuickT.
    const SCRIPT: &str = "Add-Type -AssemblyName System.Windows.Forms;\
        [Console]::OutputEncoding = [System.Text.Encoding]::UTF8;\
        $owner = New-Object System.Windows.Forms.Form -Property @{TopMost = $true};\
        $d = New-Object System.Windows.Forms.OpenFileDialog;\
        $d.Title = 'Import terminology';\
        $d.Filter = 'Documents (*.md;*.markdown;*.pdf)|*.md;*.markdown;*.pdf';\
        if ($d.ShowDialog($owner) -eq 'OK') { [Console]::Out.Write($d.FileName) }";
    let out = crate::util::command("powershell")
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-STA",
            "-ExecutionPolicy",
            "Bypass",
            "-Command",
            SCRIPT,
        ])
        .stdin(Stdio::null())
        .output()
        .map_err(|_| "File selection needs PowerShell. You can still drop a file into Lookup.")?;
    if !out.status.success() {
        return Err("Couldn't open the file picker. Drop a file into Lookup instead.".into());
    }
    let picked = String::from_utf8_lossy(&out.stdout)
        .trim_start_matches('\u{feff}')
        .trim()
        .to_string();
    Ok((!picked.is_empty()).then(|| PathBuf::from(picked)))
}

#[cfg(not(windows))]
pub fn pick_file() -> Result<Option<PathBuf>, String> {
    let out = Command::new("zenity")
        .args([
            "--file-selection",
            "--title=Import terminology",
            "--file-filter=Documents | *.md *.markdown *.pdf",
        ])
        .output()
        .map_err(|_| "File selection needs Zenity. You can still drop a file into Lookup.")?;
    if out.status.success() {
        use std::os::unix::ffi::OsStrExt;
        let bytes = out.stdout.strip_suffix(b"\n").unwrap_or(&out.stdout);
        Ok(Some(PathBuf::from(std::ffi::OsStr::from_bytes(bytes))))
    } else if out.status.code() == Some(1) && out.stderr.is_empty() {
        Ok(None)
    } else {
        Err("Couldn't open the file picker. Drop a file into Lookup instead.".into())
    }
}

pub fn read_file(path: &Path) -> Result<Document, String> {
    let pdf = match path.extension().and_then(|ext| ext.to_str()) {
        Some(ext) if ext.eq_ignore_ascii_case("pdf") => true,
        Some(ext) if ext.eq_ignore_ascii_case("md") || ext.eq_ignore_ascii_case("markdown") => {
            false
        }
        _ => {
            return Err(
                "Unsupported file type. QuickT imports Markdown (.md, .markdown) and text-based PDF (.pdf) files."
                    .into(),
            );
        }
    };
    let name = path
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned();
    let path = path
        .canonicalize()
        .map_err(|e| format!("Can't open document: {e}"))?;
    let meta = path
        .metadata()
        .map_err(|e| format!("Can't open document: {e}"))?;
    if !meta.is_file() || meta.len() > if pdf { MAX_INPUT } else { MAX_TEXT } {
        return Err("Choose a regular file under 1 MiB (Markdown) or 20 MiB (PDF).".into());
    }
    let mut bytes = Vec::new();
    if pdf {
        bytes = pdf_text(&path)?;
    } else {
        std::fs::File::open(&path)
            .and_then(|file| file.take(MAX_TEXT + 1).read_to_end(&mut bytes))
            .map_err(|e| format!("Can't read Markdown: {e}"))?;
    }
    if bytes.len() as u64 > MAX_TEXT || bytes.contains(&0) {
        return Err("Import requires text under 1 MiB.".into());
    }
    let text = std::str::from_utf8(&bytes).map_err(|_| "Import requires UTF-8 text.")?;
    if pdf && text.trim().is_empty() {
        return Err("This PDF has no text layer. Scanned PDFs need OCR before import.".into());
    }
    let mut doc = parse(text.trim_start_matches('\u{feff}'), pdf);
    doc.name = name;
    doc.finish();
    if doc.terms.len() > MAX_TERMS {
        return Err("This document has more than 250 terms. Split it into smaller files.".into());
    }
    Ok(doc)
}

const PDF_ARGS: [&str; 4] = ["-layout", "-enc", "UTF-8", "-q"];

fn pdf_failed() -> String {
    "Couldn't read the PDF. It may be damaged or password-protected.".into()
}

/// Text layer of a PDF via Poppler `pdftotext`, capped at `MAX_TEXT + 1` bytes and 10 s.
#[cfg(not(windows))]
fn pdf_text(path: &Path) -> Result<Vec<u8>, String> {
    let mut bytes = Vec::new();
    {
        let mut child = Command::new("timeout")
            .args(["-k", "1s", "10s", "pdftotext"])
            .args(PDF_ARGS)
            .arg(path)
            .arg("-")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("Can't start PDF extraction: {e}"))?;
        let result = child
            .stdout
            .take()
            .unwrap()
            .take(MAX_TEXT + 1)
            .read_to_end(&mut bytes);
        let status = child.wait().map_err(|e| format!("Can't read PDF: {e}"))?;
        result.map_err(|e| format!("Can't read PDF: {e}"))?;
        if bytes.len() as u64 > MAX_TEXT {
            return Err("Extracted PDF text exceeds 1 MiB.".into());
        }
        match status.code() {
            Some(0) => {}
            Some(127) => return Err("PDF import needs pdftotext (Poppler).".into()),
            Some(124 | 137) => return Err("PDF extraction timed out.".into()),
            _ => return Err(pdf_failed()),
        }
    }
    Ok(bytes)
}

#[cfg(windows)]
fn pdf_text(path: &Path) -> Result<Vec<u8>, String> {
    use std::time::{Duration, Instant};
    // canonicalize() yields `\\?\C:\...`; Poppler expects a plain drive path.
    let plain = path.to_string_lossy();
    let plain = match plain.strip_prefix(r"\\?\") {
        Some(rest) if !rest.starts_with("UNC\\") => rest,
        _ => &plain,
    };
    let mut child = crate::util::command("pdftotext")
        .args(PDF_ARGS)
        .arg(plain)
        .arg("-")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| match e.kind() {
            std::io::ErrorKind::NotFound => "PDF import needs pdftotext (Poppler).".to_string(),
            _ => format!("Can't start PDF extraction: {e}"),
        })?;
    let stdout = child.stdout.take().unwrap();
    // Read on a thread so the timeout below still fires if pdftotext hangs. Dropping the
    // pipe after the cap makes an oversized extraction stop instead of blocking.
    let reader = std::thread::spawn(move || {
        let mut bytes = Vec::new();
        let result = stdout.take(MAX_TEXT + 1).read_to_end(&mut bytes);
        (bytes, result)
    });
    let deadline = Instant::now() + Duration::from_secs(10);
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(20)),
            Ok(None) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err("PDF extraction timed out.".into());
            }
            Err(e) => return Err(format!("Can't read PDF: {e}")),
        }
    };
    let (bytes, result) = reader
        .join()
        .map_err(|_| "Can't read PDF: reader failed".to_string())?;
    result.map_err(|e| format!("Can't read PDF: {e}"))?;
    if bytes.len() as u64 > MAX_TEXT {
        return Err("Extracted PDF text exceeds 1 MiB.".into());
    }
    if !status.success() {
        return Err(pdf_failed());
    }
    Ok(bytes)
}

// ---------------------------------------------------------------- shared text helpers

fn clean_ws(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn unmark(term: &str) -> &str {
    let term = term.trim();
    for marker in ["**", "__", "`"] {
        if let Some(body) = term
            .strip_prefix(marker)
            .and_then(|t| t.strip_suffix(marker))
        {
            return body.trim();
        }
    }
    term
}

fn clean_term(raw: &str) -> String {
    let mut s = clean_ws(raw);
    loop {
        let t = unmark(&s);
        if t.len() == s.len() {
            break;
        }
        s = t.to_string();
    }
    let s = s
        .trim()
        .trim_end_matches(':')
        .trim()
        .trim_matches(|c| c == '"' || c == '\'')
        .trim();
    s.to_string()
}

fn clean_def(raw: &str) -> String {
    clean_ws(raw)
}

fn has_alpha(s: &str) -> bool {
    s.chars().any(char::is_alphabetic)
}

fn heading_key(s: &str) -> String {
    norm_key(s)
}

fn is_glossary_heading(s: &str) -> bool {
    let key = heading_key(s);
    let words: Vec<_> = key.split_whitespace().collect();
    words.iter().any(|w| {
        matches!(
            *w,
            "glossary" | "terminology" | "vocabulary" | "term" | "definition"
        )
    })
}

fn is_generic_heading(s: &str) -> bool {
    if is_glossary_heading(s) {
        return true;
    }
    matches!(
        heading_key(s).as_str(),
        "content"
            | "table of content"
            | "overview"
            | "introduction"
            | "note"
            | "reference"
            | "appendix"
            | "index"
            | "summary"
            | "about"
            | "how to use"
            | "further reading"
            | "see also"
            | "example"
            | "category"
            | "conclusion"
            | "preface"
            | "foreword"
    )
}

const STOP_TERMS: &[&str] = &[
    "a",
    "an",
    "the",
    "this",
    "that",
    "these",
    "those",
    "it",
    "they",
    "we",
    "you",
    "he",
    "she",
    "i",
    "here",
    "there",
    "note",
    "warning",
    "tip",
    "example",
    "examples",
    "todo",
    "see",
    "source",
    "category",
    "categories",
    "tags",
    "date",
    "author",
    "version",
    "step",
    "figure",
    "table",
    "chapter",
    "section",
    "part",
    "page",
    "your",
    "our",
    "their",
    "his",
    "her",
    "its",
    "my",
    "borrow",
    "avoid",
    "for",
    "if",
    "when",
    "because",
    "however",
    "disclaimer",
    "license",
    "result",
    "results",
    "summary",
    "objective",
    "introduction",
    "conclusion",
    "one",
    "some",
    "many",
    "most",
    "all",
    "each",
    "every",
    "both",
    "any",
    "no",
    "not",
    "what",
    "why",
    "how",
    "who",
    "which",
    "where",
    "whose",
    "such",
];

const LABEL_TERMS: &[&str] = &[
    "note",
    "warning",
    "tip",
    "example",
    "examples",
    "todo",
    "step",
    "category",
    "categories",
    "source",
    "date",
    "author",
    "version",
    "disclaimer",
    "license",
    "figure",
    "table",
    "chapter",
    "section",
    "part",
    "page",
    "see",
    "result",
    "results",
    "summary",
    "objective",
    "introduction",
    "conclusion",
];

fn term_shape(name: &str, max_words: usize, max_chars: usize, plain: bool) -> bool {
    let name = name.trim();
    if name.is_empty() || name.chars().count() > max_chars || !has_alpha(name) {
        return false;
    }
    if name.split_whitespace().count() > max_words {
        return false;
    }
    if name.ends_with(['.', '?', '!', ':', ',', ';']) {
        return false;
    }
    if name.contains("://") || name.starts_with("www.") {
        return false;
    }
    let lower = name.to_ascii_lowercase();
    if plain {
        if name.contains([',', ';', '\n']) {
            return false;
        }
        if name.contains(". ") {
            return false;
        }
        let stripped = lower.split_whitespace().collect::<Vec<_>>().join(" ");
        for verb in [
            " is ", " are ", " was ", " were ", " has ", " have ", " can ", " will ", " should ",
        ] {
            if stripped.contains(verb) {
                return false;
            }
        }
    }
    true
}

fn stop_term(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    let first = lower
        .split_whitespace()
        .next()
        .unwrap_or_default()
        .trim_matches(|c: char| !c.is_alphanumeric());
    STOP_TERMS.contains(&first)
}

fn label_term(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    let first = lower
        .split_whitespace()
        .next()
        .unwrap_or_default()
        .trim_matches(|c: char| !c.is_alphanumeric());
    LABEL_TERMS.contains(&first)
}

fn looks_like_definition(text: &str) -> bool {
    let lower = text.trim_start().to_ascii_lowercase();
    if ["a ", "an ", "the "]
        .iter()
        .any(|article| lower.starts_with(article))
    {
        return true;
    }
    let first = lower
        .split_whitespace()
        .next()
        .unwrap_or_default()
        .trim_matches(|c: char| !c.is_alphanumeric());
    if matches!(
        first,
        "do" | "does"
            | "did"
            | "don't"
            | "use"
            | "see"
            | "note"
            | "avoid"
            | "try"
            | "keep"
            | "make"
            | "let"
            | "add"
            | "remove"
            | "click"
            | "read"
            | "write"
            | "open"
            | "close"
            | "choose"
            | "start"
            | "stop"
            | "remember"
            | "consider"
            | "this"
            | "these"
            | "that"
            | "those"
            | "it"
            | "here"
            | "there"
            | "when"
            | "if"
            | "because"
            | "however"
            | "for"
            | "in"
            | "on"
            | "at"
            | "by"
            | "with"
            | "without"
            | "from"
            | "to"
            | "as"
            | "we"
            | "you"
            | "they"
    ) {
        return false;
    }
    lower.split_whitespace().count() <= 30
}

fn mentions_term(text: &str, term: &str) -> bool {
    let key = norm_key(term);
    if key.is_empty() {
        return false;
    }
    let hay = format!(" {} ", norm_key(text));
    hay.contains(&format!(" {key} "))
}

fn strip_leading_article(term: &str) -> &str {
    let lower = term.to_ascii_lowercase();
    for article in ["the ", "an ", "a "] {
        if lower.starts_with(article) {
            return term[article.len()..].trim();
        }
    }
    term
}

fn capitalize_first(s: &str) -> String {
    let mut chars = s.chars();
    match chars.next() {
        Some(c) if c.is_lowercase() => c.to_uppercase().collect::<String>() + chars.as_str(),
        Some(_) => s.to_string(),
        None => String::new(),
    }
}

fn sentences(text: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut start = 0;
    for (i, ch) in text.char_indices() {
        if !matches!(ch, '.' | '!' | '?') {
            continue;
        }
        let after = i + ch.len_utf8();
        let rest = &text[after..];
        if rest.is_empty() {
            let s = text[start..].trim();
            if !s.is_empty() {
                out.push(s);
            }
            start = text.len();
            break;
        }
        let Some(first) = rest.chars().next() else {
            continue;
        };
        if !first.is_whitespace() {
            continue;
        }
        let trimmed = rest.trim_start();
        if trimmed.is_empty() {
            let s = text[start..].trim();
            if !s.is_empty() {
                out.push(s);
            }
            start = text.len();
            break;
        }
        let next = trimmed.chars().next().unwrap();
        if next.is_uppercase() || matches!(next, '"' | '`' | '*' | '(' | '[' | '“' | '‘') {
            let end = after + (rest.len() - trimmed.len());
            let s = text[start..end].trim();
            if !s.is_empty() {
                out.push(s);
            }
            start = end;
        }
    }
    if start < text.len() {
        let s = text[start..].trim();
        if !s.is_empty() {
            out.push(s);
        }
    }
    out
}

fn marked_prefix(s: &str) -> Option<(&str, &str)> {
    for marker in ["**", "__", "`"] {
        if let Some(body) = s.strip_prefix(marker)
            && let Some(end) = body.find(marker)
        {
            let term = &body[..end];
            if !term.trim().is_empty() {
                return Some((term, &body[end + marker.len()..]));
            }
        }
    }
    None
}

fn rest_after_separator(rest: &str) -> Option<&str> {
    let rest = rest.trim_start();
    for sep in [":", "—", "–", "-"] {
        if let Some(body) = rest.strip_prefix(sep) {
            let body = body.trim_start();
            if !body.is_empty() {
                return Some(body);
            }
        }
    }
    None
}

fn split_pair(content: &str) -> Option<(&str, &str)> {
    let mut found: Option<(usize, usize)> = None;
    let mut chars = content.char_indices().peekable();
    while let Some((i, ch)) = chars.next() {
        let prev_space = i == 0
            || content[..i]
                .chars()
                .next_back()
                .is_some_and(char::is_whitespace);
        let next = chars.peek().map(|(_, c)| *c);
        let sep = match ch {
            ':' if next.is_some_and(char::is_whitespace) => {
                let before = &content[..i];
                if before.ends_with("http") || before.ends_with("https") || before.ends_with("ftp")
                {
                    None
                } else {
                    Some(1)
                }
            }
            '—' | '–' if prev_space && next.is_some_and(char::is_whitespace) => {
                Some(ch.len_utf8())
            }
            '-' if prev_space && next.is_some_and(char::is_whitespace) => Some(1),
            _ => None,
        };
        if let Some(len) = sep {
            if content[..i].trim().is_empty() {
                continue;
            }
            found = Some((i, len));
            break;
        }
    }
    let (at, len) = found?;
    let def = content[at + len..].trim_start();
    let term = content[..at].trim();
    (!term.is_empty() && !def.is_empty()).then_some((term, def))
}

fn metadata(line: &str) -> Option<(&'static str, &str)> {
    let (label, value) = line.split_once(':')?;
    let label = label.trim().to_ascii_lowercase();
    let value = value.trim();
    match label.as_str() {
        "example" | "examples" => Some(("Example", value)),
        "category" | "categories" => Some(("Category", value)),
        _ => None,
    }
}

fn metadata_line(line: &str) -> Option<(&'static str, String)> {
    let (label, value) = metadata(line)?;
    (!value.is_empty()).then_some((label, value.to_string()))
}

fn fill_metadata(candidate: &mut Candidate, label: &'static str, value: String) {
    let field = if label == "Example" {
        &mut candidate.example
    } else {
        &mut candidate.category
    };
    if field.is_empty() {
        *field = value;
    }
}

// ---------------------------------------------------------------- Markdown

#[derive(Clone)]
struct Line {
    no: usize,
    text: String,
}

impl Line {
    fn trimmed(&self) -> &str {
        self.text.trim()
    }

    fn blank(&self) -> bool {
        self.text.trim().is_empty()
    }

    fn indent(&self) -> usize {
        self.text
            .chars()
            .take_while(|c| *c == ' ' || *c == '\t')
            .count()
    }
}

fn markdown_lines(text: &str) -> Vec<Line> {
    let raw: Vec<&str> = text.lines().collect();
    let mut out = Vec::with_capacity(raw.len());
    let mut fence: Option<(char, usize)> = None;
    let mut comment = false;
    let mut frontmatter_end = None;
    if raw.first().map(|l| l.trim()) == Some("---") {
        for (i, line) in raw.iter().enumerate().skip(1) {
            if line.trim() == "---" || line.trim() == "..." {
                frontmatter_end = Some(i);
                break;
            }
        }
    }
    for (i, line) in raw.iter().enumerate() {
        let line = line.trim_end_matches('\r');
        if let Some(end) = frontmatter_end
            && i <= end
        {
            out.push(Line {
                no: i + 1,
                text: String::new(),
            });
            continue;
        }
        let trimmed = line.trim_start();
        if let Some((c, len)) = fence {
            if trimmed.len() >= len && trimmed.chars().all(|ch| ch == c) {
                fence = None;
            }
            out.push(Line {
                no: i + 1,
                text: String::new(),
            });
            continue;
        }
        if comment {
            if trimmed.contains("-->") {
                comment = false;
            }
            out.push(Line {
                no: i + 1,
                text: String::new(),
            });
            continue;
        }
        if trimmed.starts_with("<!--") {
            if !trimmed.contains("-->") {
                comment = true;
            }
            out.push(Line {
                no: i + 1,
                text: String::new(),
            });
            continue;
        }
        if trimmed.starts_with('`') || trimmed.starts_with('~') {
            let c = trimmed.chars().next().unwrap();
            let len = trimmed.chars().take_while(|ch| *ch == c).count();
            if len >= 3 {
                fence = Some((c, len));
                out.push(Line {
                    no: i + 1,
                    text: String::new(),
                });
                continue;
            }
        }
        out.push(Line {
            no: i + 1,
            text: line.to_string(),
        });
    }
    out
}

fn atx_heading(line: &str) -> Option<(usize, String)> {
    let t = line.trim_start();
    let hashes = t.chars().take_while(|c| *c == '#').count();
    if !(1..=6).contains(&hashes) {
        return None;
    }
    let rest = &t[hashes..];
    if !rest.is_empty() && !rest.starts_with([' ', '\t']) {
        return None;
    }
    let mut title = rest.trim();
    while title.ends_with('#') {
        title = title[..title.len() - 1].trim_end();
    }
    Some((hashes, clean_term(title)))
}

fn split_table_cells(line: &str) -> Option<Vec<String>> {
    let t = line.trim();
    if !t.contains('|') {
        return None;
    }
    let body = if t.len() >= 2 && t.starts_with('|') && t.ends_with('|') {
        &t[1..t.len() - 1]
    } else {
        t
    };
    let mut cells = vec![String::new()];
    let mut chars = body.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\\' && chars.peek() == Some(&'|') {
            chars.next();
            cells.last_mut().unwrap().push('|');
        } else if c == '|' {
            cells.push(String::new());
        } else {
            cells.last_mut().unwrap().push(c);
        }
    }
    if cells.len() < 2 {
        return None;
    }
    Some(cells.into_iter().map(|c| c.trim().to_string()).collect())
}

fn separator_row(cells: &[String]) -> bool {
    !cells.is_empty()
        && cells.iter().all(|s| {
            let s = s.trim().trim_matches(':');
            !s.is_empty() && s.chars().all(|c| c == '-')
        })
}

fn header_column(names: &[String], aliases: &[&str]) -> Option<usize> {
    let mut found = None;
    for (i, name) in names.iter().enumerate() {
        let key = unmark(name).trim().to_ascii_lowercase();
        if aliases.contains(&key.as_str()) {
            if found.is_some() {
                return None;
            }
            found = Some(i);
        }
    }
    found
}

const TERM_HEADERS: &[&str] = &[
    "term",
    "terms",
    "name",
    "concept",
    "keyword",
    "word",
    "phrase",
    "entry",
    "glossary term",
];
const DEF_HEADERS: &[&str] = &[
    "definition",
    "definitions",
    "meaning",
    "description",
    "explanation",
    "def",
    "summary",
];
const EXAMPLE_HEADERS: &[&str] = &["example", "examples", "usage", "sample", "sentence"];
const CATEGORY_HEADERS: &[&str] = &["category", "categories", "group", "topic", "domain", "type"];

fn table_header_at(lines: &[Line], i: usize) -> Option<(Vec<String>, usize, bool)> {
    let line = lines.get(i)?;
    let header = split_table_cells(&line.text)?;
    let next = lines.get(i + 1);
    let sep = next
        .and_then(|n| split_table_cells(&n.text))
        .is_some_and(|cells| cells.len() == header.len() && separator_row(&cells));
    let outer = line.text.trim().starts_with('|') && line.text.trim().ends_with('|');
    if sep || outer {
        Some((header, if sep { i + 2 } else { i + 1 }, sep))
    } else {
        None
    }
}

fn strip_list_marker(line: &str) -> Option<(&str, bool)> {
    let t = line.trim_start();
    for marker in ["- ", "* ", "+ ", "• ", "· ", "– ", "— "] {
        if let Some(rest) = t.strip_prefix(marker) {
            return Some((rest.trim_start(), true));
        }
    }
    let digits = t.chars().take_while(|c| c.is_ascii_digit()).count();
    if digits > 0 {
        let rest = &t[digits..];
        if let Some(body) = rest.strip_prefix(". ").or_else(|| rest.strip_prefix(") ")) {
            return Some((body.trim_start(), true));
        }
    }
    Some((line, false))
}

fn definition_colon(line: &str) -> Option<&str> {
    let t = line.trim_start();
    let body = t.strip_prefix(':')?;
    Some(body.trim_start())
}

fn md_pair_line(content: &str, bullet: bool, in_glossary: bool) -> Option<(String, String, bool)> {
    let content = content.trim();
    if content.is_empty() {
        return None;
    }
    if let Some((raw_term, rest)) = marked_prefix(content) {
        let had_colon = raw_term.trim().ends_with(':');
        let term = clean_term(raw_term);
        if !label_term(&term) && term_shape(&term, 10, 100, false) {
            let def = if had_colon {
                Some(rest.trim())
            } else {
                rest_after_separator(rest)
            };
            if let Some(def) = def {
                let def = clean_def(def);
                if !def.is_empty() {
                    return Some((term, def, false));
                }
            }
        }
    }
    let (term_raw, def_raw) = split_pair(content)?;
    let term = clean_term(term_raw);
    if stop_term(&term) || !term_shape(&term, 6, 60, true) {
        return None;
    }
    let def = clean_def(def_raw);
    if def.is_empty() {
        return None;
    }
    let review = !(bullet || in_glossary);
    Some((term, def, review))
}

const DEFINITION_VERBS: &[&str] = &[
    " is defined as ",
    " are defined as ",
    " refers to ",
    " refer to ",
    " stands for ",
    " stand for ",
    " describes ",
    " describe ",
    " denotes ",
    " denote ",
    " means ",
    " mean ",
    " is ",
    " are ",
    " was ",
    " were ",
];

fn definition_verb(sentence: &str) -> Option<(usize, usize)> {
    let lower = sentence.to_ascii_lowercase();
    let mut best: Option<(usize, usize)> = None;
    for verb in DEFINITION_VERBS {
        let mut from = 0;
        while let Some(pos) = lower[from..].find(verb) {
            let at = from + pos;
            let end = at + verb.len();
            if at > 0 {
                let ok = match best {
                    None => true,
                    Some((b, _)) => at < b || (at == b && end > b),
                };
                if ok {
                    best = Some((at, end));
                }
            }
            from = at + 1;
        }
    }
    best
}

fn sentence_definition(sentence: &str) -> Option<(String, String)> {
    let sentence = sentence.trim();
    if sentence.is_empty() {
        return None;
    }
    if let Some((raw_term, rest)) = marked_prefix(sentence) {
        let term = clean_term(raw_term);
        if !label_term(&term) && term_shape(&term, 8, 80, false) {
            let rest = rest.trim_start();
            let def = if let Some(def) = rest_after_separator(rest) {
                Some(clean_def(def))
            } else if let Some((at, end)) = definition_verb(&format!(" {rest}")) {
                let _ = at;
                Some(clean_def(&format!(" {rest}")[end..]))
            } else {
                None
            };
            if let Some(def) = def
                && !def.is_empty()
            {
                return Some((term, capitalize_first(&def)));
            }
        }
    }
    let (at, end) = definition_verb(sentence)?;
    let subject = sentence[..at].trim();
    let def = sentence[end..].trim();
    if subject.is_empty() || def.is_empty() {
        return None;
    }
    let subject = strip_leading_article(subject);
    let term = capitalize_first(subject);
    if stop_term(&term) || !term_shape(&term, 6, 60, true) {
        return None;
    }
    let lower_subject = term.to_ascii_lowercase();
    for bad in [
        " a ",
        " an ",
        " the ",
        " that ",
        " which ",
        " who ",
        " whose ",
        " where ",
        " when ",
        " because ",
        " although ",
        " while ",
        " if ",
        " then ",
        " than ",
        " but ",
        " however ",
        " so ",
    ] {
        if lower_subject.contains(bad) {
            return None;
        }
    }
    if def.chars().count() > 600 {
        return None;
    }
    let def = capitalize_first(&clean_def(def));
    Some((term, def))
}

fn paragraph_candidate_def(paragraph: &str, term: &str) -> String {
    let p = clean_ws(paragraph);
    if p.chars().count() <= 500 {
        return p;
    }
    let parts = sentences(&p);
    if let Some(i) = parts.iter().position(|s| mentions_term(s, term)) {
        return capitalize_first(parts[i]);
    }
    parts.first().map_or(p.clone(), |s| capitalize_first(s))
}

struct Heading {
    level: usize,
    text: String,
}

struct HeadingState {
    stack: Vec<Heading>,
    pending: Option<(Heading, usize)>,
}

impl HeadingState {
    fn new() -> Self {
        HeadingState {
            stack: Vec::new(),
            pending: None,
        }
    }

    fn category(&self) -> Option<String> {
        self.stack
            .iter()
            .rev()
            .find(|h| !is_generic_heading(&h.text))
            .map(|h| h.text.clone())
    }

    fn in_glossary(&self) -> bool {
        self.stack.iter().any(|h| is_glossary_heading(&h.text))
    }

    fn push(&mut self, heading: Heading) {
        while self
            .stack
            .last()
            .is_some_and(|last| last.level >= heading.level)
        {
            self.stack.pop();
        }
        self.stack.push(heading);
    }

    fn resolve_as_category(&mut self) {
        if let Some((heading, _)) = self.pending.take() {
            self.push(heading);
        }
    }
}

#[derive(Default)]
struct Parser {
    terms: Vec<Candidate>,
    unrecognized: usize,
}

impl Parser {
    fn push_sentence_defs(&mut self, text: &str, category: Option<&str>, locator: &str) -> usize {
        let mut added = 0;
        for sentence in sentences(&clean_ws(text)) {
            if let Some((term, def)) = sentence_definition(sentence) {
                let mut c = Candidate::uncertain(term, def, locator.to_string());
                if let Some(cat) = category {
                    c.category = cat.to_string();
                }
                self.terms.push(c);
                added += 1;
            }
        }
        added
    }
}

fn parse_markdown(text: &str) -> Parser {
    let lines = markdown_lines(text);
    let mut parser = Parser::default();
    let mut headings = HeadingState::new();
    let mut i = 0;
    let mut unmatched = false;

    while i < lines.len() {
        if lines[i].blank() {
            i += 1;
            unmatched = false;
            continue;
        }
        let trimmed = lines[i].trimmed().to_string();
        let line_no = lines[i].no;

        if lines[i].indent() >= 4 {
            // An indented code block line at block level is not Markdown markup.
            i += 1;
            unmatched = false;
            continue;
        }

        if let Some((level, title)) = atx_heading(&trimmed) {
            headings.resolve_as_category();
            headings.pending = Some((Heading { level, text: title }, line_no));
            i += 1;
            continue;
        }

        if let Some((header, mut j, sep)) = table_header_at(&lines, i) {
            headings.resolve_as_category();
            let names: Vec<String> = header.clone();
            let term_col = header_column(&names, TERM_HEADERS);
            let def_col = header_column(&names, DEF_HEADERS);
            let example_col = header_column(&names, EXAMPLE_HEADERS);
            let category_col = header_column(&names, CATEGORY_HEADERS);
            let columns_ok = term_col.is_some() && def_col.is_some();
            if !sep {
                parser.unrecognized += 1;
            }
            let mut rows = 0usize;
            let max = lines.len();
            while j < max {
                let row_line = lines[j].trimmed();
                if row_line.is_empty() {
                    break;
                }
                let Some(cells) = split_table_cells(row_line) else {
                    break;
                };
                if cells.len() != header.len() {
                    parser.unrecognized += 1;
                    rows += 1;
                    j += 1;
                    continue;
                }
                if !columns_ok || !sep {
                    parser.unrecognized += 1;
                    rows += 1;
                    j += 1;
                    continue;
                }
                let name = clean_term(&cells[term_col.unwrap()]);
                let def = clean_def(&cells[def_col.unwrap()]);
                if term_shape(&name, 10, 100, false) && !def.is_empty() {
                    let mut c = Candidate::confident(name, def, format!("line {}", lines[j].no));
                    if let Some(col) = example_col {
                        c.example = clean_ws(&cells[col]);
                    }
                    if let Some(col) = category_col {
                        c.category = clean_ws(&cells[col]);
                    }
                    if c.category.is_empty()
                        && let Some(cat) = headings.category()
                    {
                        c.category = cat;
                    }
                    parser.terms.push(c);
                } else {
                    parser.unrecognized += 1;
                }
                rows += 1;
                j += 1;
            }
            let _ = rows;
            i = j;
            unmatched = false;
            continue;
        }

        if let Some((content, _)) = strip_list_marker(&trimmed)
            && content.len() != trimmed.len()
        {
            headings.resolve_as_category();
            let mut block = vec![content.trim().to_string()];
            let mut j = i + 1;
            while j < lines.len() && !lines[j].blank() {
                let next = lines[j].trimmed();
                if strip_list_marker(next).is_some_and(|(_, marked)| marked) {
                    break;
                }
                if atx_heading(next).is_some() || table_header_at(&lines, j).is_some() {
                    break;
                }
                if definition_colon(next).is_some() {
                    break;
                }
                let indented = lines[j].indent() > lines[i].indent();
                if !indented && md_pair_line(next, false, headings.in_glossary()).is_some() {
                    break;
                }
                if !indented && metadata_line(next).is_some() {
                    break;
                }
                if !indented
                    && !block.is_empty()
                    && next.chars().next().is_some_and(char::is_uppercase)
                {
                    break;
                }
                block.push(next.to_string());
                j += 1;
            }
            if let Some((name, def, review)) = md_pair_line(&block[0], true, headings.in_glossary())
            {
                let mut candidate = Candidate::confident(name, def, format!("line {}", line_no));
                candidate.review = review;
                candidate.include = !review;
                if let Some(cat) = headings.category() {
                    candidate.category = cat;
                }
                let mut k = 1;
                while k < block.len() {
                    if let Some((label, value)) = metadata_line(&block[k]) {
                        fill_metadata(&mut candidate, label, value);
                    } else if !block[k].is_empty() {
                        if candidate.def.is_empty() {
                            candidate.def = block[k].clone();
                        } else {
                            candidate.def.push(' ');
                            candidate.def.push_str(&block[k]);
                        }
                    }
                    k += 1;
                }
                parser.terms.push(candidate);
                unmatched = false;
            } else if block.len() > 1
                && let Some((raw_term, _)) =
                    marked_prefix(&block[0]).or_else(|| Some((block[0].as_str(), "")))
            {
                let term = clean_term(raw_term);
                let def = clean_ws(&block[1..].join(" "));
                if !stop_term(&term) && term_shape(&term, 8, 80, false) && !def.is_empty() {
                    let mut c = Candidate::uncertain(term, def, format!("line {}", line_no));
                    if let Some(cat) = headings.category() {
                        c.category = cat;
                    }
                    parser.terms.push(c);
                    unmatched = false;
                } else if parser.push_sentence_defs(
                    &block.join(" "),
                    headings.category().as_deref(),
                    &format!("line {}", line_no),
                ) == 0
                {
                    parser.unrecognized += 1;
                }
            } else if parser.push_sentence_defs(
                &block.join(" "),
                headings.category().as_deref(),
                &format!("line {}", line_no),
            ) == 0
            {
                parser.unrecognized += 1;
            }
            i = j;
            continue;
        }

        if definition_colon(&lines[i].text).is_none()
            && i + 1 < lines.len()
            && !lines[i + 1].blank()
            && let Some(first_def) = definition_colon(&lines[i + 1].text)
        {
            let term = clean_term(&trimmed);
            if !stop_term(&term) && term_shape(&term, 8, 80, true) {
                headings.resolve_as_category();
                let mut j = i + 1;
                let mut defs: Vec<(String, usize)> = Vec::new();
                let mut current = String::from(first_def);
                let mut start_line = lines[j].no;
                j += 1;
                while j < lines.len() {
                    if lines[j].blank() {
                        break;
                    }
                    if let Some(def) = definition_colon(&lines[j].text) {
                        defs.push((clean_ws(&current), start_line));
                        current = def.to_string();
                        start_line = lines[j].no;
                        j += 1;
                    } else if lines[j].indent() > lines[i].indent() {
                        if !current.is_empty() {
                            current.push(' ');
                        }
                        current.push_str(lines[j].trimmed());
                        j += 1;
                    } else {
                        break;
                    }
                }
                defs.push((clean_ws(&current), start_line));
                for (def, def_line) in defs {
                    if def.is_empty() {
                        continue;
                    }
                    let mut c =
                        Candidate::confident(term.clone(), def, format!("line {}", line_no));
                    if let Some(cat) = headings.category() {
                        c.category = cat;
                    }
                    // Metadata immediately after a definition list applies to it.
                    while j < lines.len() && !lines[j].blank() {
                        if let Some((label, value)) = metadata_line(lines[j].trimmed()) {
                            fill_metadata(&mut c, label, value);
                            j += 1;
                        } else {
                            break;
                        }
                    }
                    let _ = def_line;
                    parser.terms.push(c);
                }
                unmatched = false;
                i = j;
                continue;
            }
        }

        if let Some((name, def, review)) = md_pair_line(&trimmed, false, headings.in_glossary()) {
            headings.resolve_as_category();
            let mut c = Candidate::confident(name, def, format!("line {}", line_no));
            c.review = review;
            c.include = !review;
            if let Some(cat) = headings.category() {
                c.category = cat;
            }
            let mut j = i + 1;
            while j < lines.len() && !lines[j].blank() {
                if let Some((label, value)) = metadata_line(lines[j].trimmed()) {
                    fill_metadata(&mut c, label, value);
                    j += 1;
                } else {
                    break;
                }
            }
            parser.terms.push(c);
            unmatched = false;
            i = j;
            continue;
        }

        // Paragraph: collect until a blank line or a block that starts its own entry.
        let mut paragraph = Vec::new();
        let mut j = i;
        while j < lines.len() && !lines[j].blank() {
            let line = lines[j].trimmed();
            if j > i {
                if atx_heading(line).is_some()
                    || table_header_at(&lines, j).is_some()
                    || strip_list_marker(line).is_some_and(|(_, marked)| marked)
                    || definition_colon(&lines[j].text).is_some()
                    || metadata_line(line).is_some()
                    || md_pair_line(line, false, headings.in_glossary()).is_some()
                {
                    break;
                }
            } else if lines[j].indent() >= 4 {
                // An indented code block at the start of a block is not prose.
                break;
            }
            paragraph.push(line.to_string());
            j += 1;
        }
        if paragraph.is_empty() {
            i += 1;
            continue;
        }
        let text = clean_ws(&paragraph.join(" "));
        let pending = headings.pending.take();
        let mut consumed_heading = false;
        if let Some((heading, heading_line)) = pending {
            let heading_clean = clean_term(&heading.text);
            let generic = is_generic_heading(&heading.text);
            let glossary_parent = headings.in_glossary();
            let can_entry = !generic
                && !stop_term(&heading_clean)
                && term_shape(&heading_clean, 10, 80, false)
                && (glossary_parent && looks_like_definition(&text)
                    || mentions_term(&text, &heading_clean));
            if can_entry {
                let def = paragraph_candidate_def(&text, &heading_clean);
                if !def.is_empty() {
                    let mut c = Candidate::uncertain(
                        heading_clean.clone(),
                        def,
                        format!("line {heading_line}"),
                    );
                    if let Some(cat) = headings.category() {
                        c.category = cat;
                    }
                    parser.terms.push(c);
                    consumed_heading = true;
                }
            }
            if !consumed_heading {
                headings.push(heading);
            }
        }
        if !consumed_heading
            && parser.push_sentence_defs(
                &text,
                headings.category().as_deref(),
                &format!("line {}", lines[i].no),
            ) == 0
        {
            if !unmatched {
                parser.unrecognized += 1;
                unmatched = true;
            }
        } else {
            unmatched = false;
        }
        i = j;
    }

    parser
}

// ---------------------------------------------------------------- PDF

struct PdfLine {
    page: usize,
    text: String,
}

impl PdfLine {
    fn trimmed(&self) -> &str {
        self.text.trim()
    }

    fn blank(&self) -> bool {
        self.text.trim().is_empty()
    }

    fn indent(&self) -> usize {
        self.text.chars().take_while(|c| c.is_whitespace()).count()
    }
}

fn page_chrome(line: &str) -> bool {
    let t = line.trim();
    if t.is_empty() {
        return false;
    }
    if t.chars().all(|c| c.is_ascii_digit()) {
        return true;
    }
    let lower = t.to_ascii_lowercase();
    if lower.starts_with("page ") && lower[5..].chars().all(|c| c.is_ascii_digit()) {
        return true;
    }
    let compact: String = t.chars().filter(|c| !c.is_whitespace()).collect();
    if let Some((a, b)) = compact.split_once('/')
        && !a.is_empty()
        && !b.is_empty()
        && a.chars().all(|c| c.is_ascii_digit())
        && b.chars().all(|c| c.is_ascii_digit())
    {
        return true;
    }
    if let Some((a, b)) = lower.split_once(" of ")
        && !a.trim().is_empty()
        && a.trim().chars().all(|c| c.is_ascii_digit())
        && b.trim().chars().all(|c| c.is_ascii_digit())
    {
        return true;
    }
    false
}

fn pdf_lines(text: &str) -> Vec<PdfLine> {
    let pages: Vec<&str> = text.split('\u{c}').collect();
    let page_count = pages.len();
    let mut counts: HashMap<String, usize> = HashMap::new();
    for page in &pages {
        let mut seen: HashSet<String> = HashSet::new();
        for line in page.lines() {
            let t = line.trim();
            if !t.is_empty() && t.chars().count() <= 100 {
                seen.insert(t.to_string());
            }
        }
        for line in seen {
            *counts.entry(line).or_default() += 1;
        }
    }
    let repeated: HashSet<String> = counts
        .into_iter()
        .filter(|(line, count)| {
            *count >= 2 && *count * 2 >= page_count.max(2) && !page_chrome(line)
        })
        .map(|(line, _)| line)
        .collect();
    let mut out = Vec::new();
    for (page_index, page) in pages.iter().enumerate() {
        for raw in page.lines() {
            let line = raw.trim_end_matches('\r').trim_end();
            let t = line.trim();
            let chrome = page_chrome(t) || repeated.contains(t);
            out.push(PdfLine {
                page: page_index + 1,
                text: if chrome {
                    String::new()
                } else {
                    line.to_string()
                },
            });
        }
    }
    out
}

/// Returns (gap start byte, right column start byte, left text, right text) for the first
/// run of three or more spaces that separates two non-empty cells.
fn split_at_gap(line: &str) -> Option<(usize, usize, String, String)> {
    let raw = line.trim_end();
    let mut run_start: Option<usize> = None;
    let mut prev_space = false;
    for (i, ch) in raw.char_indices() {
        if ch.is_whitespace() {
            if !prev_space {
                run_start = Some(i);
            }
            prev_space = true;
        } else {
            if let Some(start) = run_start.take() {
                let before = &raw[..start];
                let after = &raw[i..];
                if i - start >= 3 && !before.trim().is_empty() && !after.trim().is_empty() {
                    return Some((
                        start,
                        i,
                        before.trim().to_string(),
                        after.trim().to_string(),
                    ));
                }
            }
            prev_space = false;
        }
    }
    None
}

fn has_internal_gap(line: &str) -> bool {
    split_at_gap(line).is_some()
}

fn pdf_pair_content(content: &str) -> Option<(String, String)> {
    let content = content.trim();
    if content.is_empty() {
        return None;
    }
    let (term_raw, def_raw) = split_pair(content)?;
    let term = clean_term(term_raw);
    if stop_term(&term)
        || !term_shape(&term, 6, 60, true)
        || !term.chars().next().is_some_and(char::is_uppercase)
    {
        return None;
    }
    let def = clean_def(def_raw);
    if def.is_empty() || def.ends_with(['?', ':']) {
        return None;
    }
    Some((term, def))
}

fn pdf_pair_line(line: &str) -> Option<(String, String)> {
    let (content, _) = strip_list_marker(line)?;
    if has_internal_gap(content) {
        return None;
    }
    pdf_pair_content(content)
}

fn join_wrapped(a: &str, b: &str) -> String {
    let b = b.trim();
    if b.is_empty() {
        return a.to_string();
    }
    let a = a.trim_end();
    if a.ends_with('-') && b.chars().next().is_some_and(char::is_lowercase) && !a.ends_with(" -") {
        format!("{}{}", &a[..a.len() - 1], b)
    } else if a.is_empty() {
        b.to_string()
    } else {
        format!("{a} {b}")
    }
}

fn pdf_heading_like(line: &str) -> Option<String> {
    let (content, marked) = strip_list_marker(line)?;
    if marked {
        return None;
    }
    let t = content.trim();
    if t.is_empty()
        || t.chars().count() > 60
        || t.split_whitespace().count() > 8
        || t.ends_with(['.', '?', '!', ',', ';'])
        || !t.chars().next().is_some_and(char::is_alphabetic)
        || has_internal_gap(t)
        || metadata_line(t).is_some()
    {
        return None;
    }
    Some(clean_term(t))
}

fn pdf_header_cell(text: &str) -> bool {
    let key = unmark(text).trim().to_ascii_lowercase();
    TERM_HEADERS.contains(&key.as_str())
        || DEF_HEADERS.contains(&key.as_str())
        || EXAMPLE_HEADERS.contains(&key.as_str())
        || CATEGORY_HEADERS.contains(&key.as_str())
}

struct PdfTable {
    rows: Vec<(String, String, usize)>,
    end: usize,
}

fn pdf_table_at(lines: &[PdfLine], i: usize) -> Option<PdfTable> {
    let (_, right_start, left, right) = split_at_gap(&lines[i].text)?;
    let col = right_start;
    let mut rows: Vec<(String, String, usize)> = vec![(left, right, i)];
    let mut j = i + 1;
    while j < lines.len() && !lines[j].blank() {
        let raw = lines[j].text.trim_end();
        let trimmed = raw.trim();
        let leading = raw.len() - raw.trim_start().len();
        if leading > 0
            && leading.abs_diff(col) <= 2
            && !trimmed.is_empty()
            && split_at_gap(raw).is_none()
            && let Some(last) = rows.last_mut()
        {
            last.1 = join_wrapped(&last.1, trimmed);
            j += 1;
            continue;
        }
        let Some((_, right_start, left, right)) = split_at_gap(raw) else {
            break;
        };
        if right_start.abs_diff(col) > 2 {
            break;
        }
        rows.push((left, right, j));
        j += 1;
    }
    if rows.len() < 2 {
        return None;
    }
    if pdf_header_cell(&rows[0].0) && pdf_header_cell(&rows[0].1) {
        rows.remove(0);
    }
    if rows.is_empty() {
        return None;
    }
    Some(PdfTable { rows, end: j })
}

fn parse_pdf_page(
    page: usize,
    lines: &[PdfLine],
    parser: &mut Parser,
    category: &mut Option<String>,
) {
    let n = lines.len();
    let mut i = 0;
    let mut last_was_blank = true;

    let locator = || format!("p. {page}");

    while i < n {
        if lines[i].blank() {
            last_was_blank = true;
            i += 1;
            continue;
        }
        let trimmed = lines[i].trimmed().to_string();
        let line_indent = lines[i].indent();

        if let Some((label, value)) = metadata_line(&trimmed) {
            let _ = (label, value);
            parser.unrecognized += 1;
            last_was_blank = false;
            i += 1;
            continue;
        }

        if has_internal_gap(&lines[i].text) {
            if let Some(table) = pdf_table_at(lines, i) {
                for (left, right, row) in table.rows {
                    let name = clean_term(&left);
                    let def = clean_def(&right);
                    if term_shape(&name, 10, 80, false) && !def.is_empty() {
                        let mut c = Candidate::uncertain(name, def, locator());
                        if let Some(cat) = category.clone() {
                            c.category = cat;
                        }
                        parser.terms.push(c);
                    } else {
                        parser.unrecognized += 1;
                    }
                    let _ = row;
                }
                i = table.end;
                last_was_blank = false;
                continue;
            }
            parser.unrecognized += 1;
            last_was_blank = false;
            i += 1;
            continue;
        }

        if let Some((name, def)) = pdf_pair_line(&lines[i].text) {
            let mut candidate = Candidate::confident(name, def, locator());
            if let Some(cat) = category.clone() {
                candidate.category = cat;
            }
            let mut j = i + 1;
            while j < n && !lines[j].blank() {
                let next = lines[j].trimmed();
                if let Some((label, value)) = metadata_line(next) {
                    fill_metadata(&mut candidate, label, value);
                    j += 1;
                    continue;
                }
                if has_internal_gap(&lines[j].text) {
                    break;
                }
                if pdf_pair_line(&lines[j].text).is_some() {
                    break;
                }
                let indented = lines[j].indent() > line_indent;
                let continues = indented
                    || (!candidate.def.ends_with(['.', '!', '?', ':'])
                        && next.chars().next().is_some_and(char::is_lowercase));
                if !continues {
                    break;
                }
                candidate.def = join_wrapped(&candidate.def, next);
                j += 1;
            }
            parser.terms.push(candidate);
            last_was_blank = false;
            i = j;
            continue;
        }

        if let Some(heading) = pdf_heading_like(&lines[i].text).filter(|_| last_was_blank) {
            let next_blank = i + 1 >= n || lines[i + 1].blank();
            let next_indented = i + 1 < n
                && !lines[i + 1].blank()
                && lines[i + 1].indent() > line_indent
                && !has_internal_gap(&lines[i + 1].text)
                && pdf_pair_line(&lines[i + 1].text).is_none()
                && metadata_line(lines[i + 1].trimmed()).is_none();
            if next_indented {
                let mut j = i + 1;
                let mut def = String::new();
                while j < n && !lines[j].blank() {
                    if lines[j].indent() <= line_indent
                        || has_internal_gap(&lines[j].text)
                        || pdf_pair_line(&lines[j].text).is_some()
                        || metadata_line(lines[j].trimmed()).is_some()
                    {
                        break;
                    }
                    def = join_wrapped(&def, lines[j].trimmed());
                    j += 1;
                }
                if !def.is_empty() && term_shape(&heading, 10, 80, false) {
                    let mut c = Candidate::uncertain(heading, def, locator());
                    if let Some(cat) = category.clone() {
                        c.category = cat;
                    }
                    while j < n && !lines[j].blank() {
                        if let Some((label, value)) = metadata_line(lines[j].trimmed()) {
                            fill_metadata(&mut c, label, value);
                            j += 1;
                        } else {
                            break;
                        }
                    }
                    parser.terms.push(c);
                }
                last_was_blank = false;
                i = j;
                continue;
            }
            if next_blank {
                let mut k = i + 1;
                while k < n && lines[k].blank() {
                    k += 1;
                }
                if k < n {
                    let next_is_entry_start =
                        pdf_pair_line(&lines[k].text).is_some() || has_internal_gap(&lines[k].text);
                    if next_is_entry_start {
                        if !is_generic_heading(&heading) {
                            *category = Some(heading);
                        }
                        last_was_blank = false;
                        i = k;
                        continue;
                    }
                    let mut end = k;
                    let mut paragraph = String::new();
                    while end < n && !lines[end].blank() {
                        if has_internal_gap(&lines[end].text)
                            || pdf_pair_line(&lines[end].text).is_some()
                            || metadata_line(lines[end].trimmed()).is_some()
                        {
                            break;
                        }
                        let (content, _) = strip_list_marker(&lines[end].text)
                            .unwrap_or((lines[end].trimmed(), false));
                        paragraph = join_wrapped(&paragraph, content.trim());
                        end += 1;
                    }
                    if !paragraph.is_empty() {
                        let generic = is_generic_heading(&heading);
                        let mention = mentions_term(&paragraph, &heading);
                        if !generic && mention && term_shape(&heading, 10, 80, false) {
                            let def = paragraph_candidate_def(&paragraph, &heading);
                            let mut c = Candidate::uncertain(heading, def, locator());
                            if let Some(cat) = category.clone() {
                                c.category = cat;
                            }
                            while end < n && !lines[end].blank() {
                                if let Some((label, value)) = metadata_line(lines[end].trimmed()) {
                                    fill_metadata(&mut c, label, value);
                                    end += 1;
                                } else {
                                    break;
                                }
                            }
                            parser.terms.push(c);
                        } else {
                            if !generic {
                                *category = Some(heading);
                            }
                            if parser.push_sentence_defs(
                                &paragraph,
                                category.as_deref(),
                                &locator(),
                            ) == 0
                            {
                                parser.unrecognized += 1;
                            }
                        }
                        last_was_blank = false;
                        i = end;
                        continue;
                    }
                }
            }
        }

        let mut j = i;
        let mut paragraph = String::new();
        let mut first = true;
        while j < n && !lines[j].blank() {
            if has_internal_gap(&lines[j].text)
                || pdf_pair_line(&lines[j].text).is_some()
                || metadata_line(lines[j].trimmed()).is_some()
            {
                break;
            }
            if !first && lines[j].indent() > line_indent + 1 && paragraph.is_empty() {
                break;
            }
            let (content, _) =
                strip_list_marker(&lines[j].text).unwrap_or((lines[j].trimmed(), false));
            paragraph = join_wrapped(&paragraph, content.trim());
            first = false;
            j += 1;
        }
        if paragraph.is_empty() {
            i += 1;
            continue;
        }
        if parser.push_sentence_defs(&paragraph, category.as_deref(), &locator()) == 0 {
            parser.unrecognized += 1;
        }
        last_was_blank = false;
        i = j.max(i + 1);
    }
}

fn parse_pdf(text: &str) -> Parser {
    let lines = pdf_lines(text);
    let mut parser = Parser::default();
    let mut i = 0;
    while i < lines.len() {
        let page = lines[i].page;
        let mut end = i;
        while end < lines.len() && lines[end].page == page {
            end += 1;
        }
        // Section categories do not leak across page boundaries unless a heading is
        // extracted again on the new page.
        let mut category = None;
        parse_pdf_page(page, &lines[i..end], &mut parser, &mut category);
        i = end;
    }
    parser
}

fn parse(text: &str, pdf: bool) -> Document {
    let parser = if pdf {
        parse_pdf(text)
    } else {
        parse_markdown(text)
    };
    let mut doc = Document {
        name: String::new(),
        terms: parser.terms,
        unrecognized: parser.unrecognized,
    };
    doc.finish();
    doc
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn published_notebook_imports_cleanly() {
        let doc = parse(include_str!("../docs/examples/notebook.md"), false);
        let mut kb = Kb::build(Default::default());
        assert_eq!(doc.preview(&kb).ready, 3);
        doc.import(&mut kb);
        assert_eq!(doc.preview(&kb).duplicates, 3);
        let entry = &kb.entries[kb.duplicate_of("Rhythm marker").unwrap()];
        assert_eq!(entry.category, "Motion");
        assert_eq!(entry.say, "Put a small marker on each beat.");
    }

    fn names(doc: &Document) -> Vec<&str> {
        doc.terms.iter().map(|t| t.name.as_str()).collect()
    }

    fn find<'a>(doc: &'a Document, name: &str) -> &'a Candidate {
        doc.terms
            .iter()
            .find(|t| norm_key(&t.name) == norm_key(name))
            .unwrap_or_else(|| panic!("missing term {name} in {:?}", names(doc)))
    }

    #[test]
    fn wrapped_pdf_definitions_are_joined_and_unrelated_columns_are_not_imported() {
        let document = parse(
            "Ink gauge: Measures how much ink is\n    left in the cartridge.\n\nPaper guide: Aligns the paper.    Job status: Active\n\nRoller: A cylinder that feeds paper.\n",
            true,
        );
        assert_eq!(names(&document), vec!["Ink gauge", "Roller"]);
        assert_eq!(
            find(&document, "Ink gauge").def,
            "Measures how much ink is left in the cartridge."
        );
        assert_eq!(document.unrecognized, 1);
    }

    #[test]
    fn ambiguous_markdown_never_shifts_cells_or_matches_code() {
        let document = parse(
            "```md\n- **Mock term**: Not a definition.\n```\n\n| Term | Definition | Example |\n| --- | --- | --- |\n| Incomplete | The wrong shape |\n| `A*B` | A \\| B preserves a literal pipe and `*`. | text |\n",
            false,
        );
        assert_eq!(names(&document), vec!["A*B"]);
        assert_eq!(
            find(&document, "A*B").def,
            "A | B preserves a literal pipe and `*`."
        );
        assert_eq!(find(&document, "A*B").locator, "line 8");
        assert_eq!(document.unrecognized, 1);
    }

    #[test]
    fn headings_and_definition_lists_are_detected_with_categories() {
        let document = parse(
            "# Design glossary\n\n## Drawing\n\n### Quill lattice\n\nA grid that aligns pen strokes.\n\nProgressive disclosure\n: Showing only what is needed, when it is needed.\n\n## Ordinary prose\n\nDo not attach this paragraph to the heading as a definition.\n",
            false,
        );
        let quill = find(&document, "Quill lattice");
        assert_eq!(quill.def, "A grid that aligns pen strokes.");
        assert!(quill.review && !quill.include);
        assert_eq!(quill.category, "Drawing");
        assert_eq!(quill.locator, "line 5");
        let progressive = find(&document, "Progressive disclosure");
        assert_eq!(
            progressive.def,
            "Showing only what is needed, when it is needed."
        );
        assert!(!progressive.review && progressive.include);
        assert!(document.terms.iter().all(|t| t.name != "Ordinary prose"));
        assert_eq!(document.unrecognized, 1);
    }

    #[test]
    fn bullet_lists_prose_and_wiki_style_are_extracted_for_review() {
        let document = parse(
            "# Wiki article\n\n## Frobnicator\n\nIn design, a frobnicator is a property of an object that suggests how it can be used.\n\n- **Dinglehopper**: A cue that communicates a frobnicator.\n- Widget alignment: The arrangement of elements by importance.\n\nWidget alignment is the arrangement of elements so the eye knows where to look first.\n",
            false,
        );
        let dinglehopper = find(&document, "Dinglehopper");
        assert_eq!(dinglehopper.def, "A cue that communicates a frobnicator.");
        assert!(dinglehopper.include && !dinglehopper.review);
        let bullet = find(&document, "Widget alignment");
        assert!(bullet.include);
        let heading = find(&document, "Frobnicator");
        assert!(heading.review);
        assert!(heading.def.contains("property of an object"));
        // The plain sentence candidate is the same term as the bullet; the preview
        // flags it rather than overwriting the explicit entry.
        let sentence = document
            .terms
            .iter()
            .find(|t| t.review && t.name == "Widget alignment")
            .expect("sentence candidate");
        assert!(sentence.def.starts_with("The arrangement of elements"));
        let kb = Kb::build(Default::default());
        let preview = document.preview(&kb);
        assert_eq!(preview.ready, 2);
        assert_eq!(preview.review, 2);
        let mut included = Document {
            name: String::new(),
            terms: document.terms.clone(),
            unrecognized: document.unrecognized,
        };
        let sentence_index = included
            .terms
            .iter()
            .position(|t| t.review && t.name == "Widget alignment")
            .unwrap();
        included.terms[sentence_index].include = true;
        assert_eq!(included.preview(&kb).ambiguous, 1);
    }

    #[test]
    fn bold_metadata_labels_are_not_terms_and_indented_markup_is_skipped() {
        let document = parse(
            "    # Not a heading\n    **Fake term**: Not a definition.\n\n- **Note**: This is a label, not a term.\n- **Warning**: Also a label.\n- **Example**: Still a label.\n- **Step 1**: Not a term.\n- **Kept term**: A real definition.\n",
            false,
        );
        assert_eq!(names(&document), vec!["Kept term"]);
        assert_eq!(find(&document, "Kept term").def, "A real definition.");
    }

    #[test]
    fn editing_and_excluding_rows_changes_the_confirmed_import() {
        let mut kb = Kb::build(Default::default());
        let mut document = parse(
            "- **Affordance**: Draft definition.\n- **Not imported**: Skipped definition.\n- **cue**: A built-in alias.\n",
            false,
        );
        document.terms[0].name = "Edited term".into();
        document.terms[0].def = "Edited definition.".into();
        document.terms[1].include = false;
        let (result, first) = document.import(&mut kb);
        assert_eq!(first.as_deref(), Some("Edited term"));
        assert_eq!(
            (result.ready, result.duplicates, result.excluded),
            (1, 1, 1)
        );
        assert_eq!(kb.user.entries.len(), 1);
        assert_eq!(kb.user.entries[0].def, "Edited definition.");
    }

    #[test]
    fn fixture_documents_parse_diverse_markdown_and_pdf_layouts() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
        let md = std::fs::read_to_string(root.join("markdown-formats.md")).unwrap();
        let document = parse(&md, false);
        assert_eq!(
            names(&document),
            vec![
                "Quill lattice",
                "Brush taper",
                "Inkwell",
                "Tone map",
                "Easing curve",
                "Spline anchor",
                "Stagger",
                "Spline anchor",
                "Easing Curve"
            ]
        );
        let kb = Kb::build(Default::default());
        let preview = document.preview(&kb);
        assert_eq!(
            (
                preview.rows.len(),
                preview.ready,
                preview.review,
                preview.ambiguous,
                preview.duplicates,
                preview.unrecognized,
                preview.excluded
            ),
            (9, 4, 2, 1, 2, 1, 0)
        );
        assert_eq!(find(&document, "Quill lattice").category, "Drawing");
        assert_eq!(find(&document, "Brush taper").category, "Drawing");
        assert_eq!(find(&document, "Inkwell").category, "Drawing");
        assert_eq!(find(&document, "Easing curve").category, "Motion");
        assert_eq!(
            find(&document, "Easing curve").example,
            "Ease-out at the end."
        );
        assert!(find(&document, "Tone map").review);
        assert!(
            find(&document, "Tone map")
                .def
                .contains("matches artwork values")
        );
        assert!(document.terms.iter().all(|t| !t.name.starts_with("Do not")));

        // Expected layouts are Poppler's; Xpdf's pdftotext (shipped with Git for Windows) differs.
        let poppler = std::process::Command::new("pdftotext")
            .arg("-v")
            .output()
            .is_ok_and(|o| String::from_utf8_lossy(&o.stderr).contains("Poppler"));
        if !poppler {
            return;
        }
        let pdf = read_file(&root.join("pdf-formats.pdf")).unwrap();
        assert_eq!(
            names(&pdf),
            vec![
                "Quill lattice",
                "Spline anchor",
                "Inkwell",
                "Easing curve",
                "Stagger",
                "Gear ratio",
                "Roller"
            ]
        );
        let quill = find(&pdf, "Quill lattice");
        assert_eq!(quill.def, "A grid that aligns pen strokes.");
        assert_eq!(quill.example, "Align each stroke to a grid point.");
        assert_eq!(quill.category, "Drawing");
        assert!(!quill.review && quill.include);
        let spline = find(&pdf, "Spline anchor");
        assert_eq!(spline.def, "A point that fixes the position of a curve.");
        assert!(!spline.review && spline.include);
        let easing = find(&pdf, "Easing curve");
        assert_eq!(easing.category, "Motion");
        assert!(easing.review);
        let gear = find(&pdf, "Gear ratio");
        assert!(gear.review && gear.category.is_empty());
        assert!(find(&pdf, "Roller").include);
        assert_eq!(pdf.unrecognized, 1);

        let table = read_file(&root.join("pdf-table.pdf")).unwrap();
        assert_eq!(
            names(&table),
            vec!["Quill lattice", "Ink gauge", "Foil stamp"]
        );
        assert!(table.terms.iter().all(|t| t.review && !t.include));
        assert!(table.terms.iter().all(|t| t.category == "Drawing"));
        assert_eq!(table.unrecognized, 0);
    }

    #[test]
    fn review_candidates_need_confirmation_and_duplicates_are_flagged() {
        let mut kb = Kb::build(Default::default());
        let document = parse(
            "# Handbook\n\n## Alpha\n\nAlpha is the first thing.\n\n## Beta\n\nBeta is the second thing.\n\n- **Gamma**: First definition.\n- **Gamma**: Second definition.\n",
            false,
        );
        let preview = document.preview(&kb);
        assert_eq!(preview.ready, 1);
        assert_eq!(preview.review, 2);
        assert_eq!(preview.ambiguous, 1);
        let (result, first) = document.import(&mut kb);
        assert_eq!(first.as_deref(), Some("Gamma"));
        assert_eq!(result.ready, 1);
        assert_eq!(kb.user.entries.len(), 1);
        assert_eq!(kb.user.entries[0].def, "First definition.");
    }
}
