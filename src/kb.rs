//! Knowledge base: seed (notebook + curated), user entries, reviewed Wikipedia extracts, search.
use crate::util::{self, norm_key};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

pub static SEED: &str = include_str!("../assets/kb/seed.txt");
const SUPPLEMENT: &str = include_str!("../assets/kb/notebook.txt");
pub const NOTEBOOK: &str = "Field Notebook";

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Citation {
    pub source: String,
    pub title: String,
    #[serde(default)]
    pub url: Option<String>,
    #[serde(default)]
    pub license: Option<String>,
    #[serde(default)]
    pub retrieved: Option<String>,
}

impl Citation {
    pub fn notebook(page: &str) -> Citation {
        Citation {
            source: NOTEBOOK.into(),
            title: format!("p. {page}"),
            url: None,
            license: None,
            retrieved: None,
        }
    }
    pub fn short(&self) -> String {
        let mut s = format!("{} — {}", self.source, self.title);
        if let Some(l) = &self.license {
            s.push_str(&format!(" · {l}"));
        }
        if let Some(r) = &self.retrieved {
            s.push_str(&format!(" · retrieved {r}"));
        }
        s
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum Origin {
    Notebook,
    Curated,
    User,
}

impl Origin {
    pub fn label(self) -> &'static str {
        match self {
            Origin::Notebook => "Notebook",
            Origin::Curated => "Curated",
            Origin::User => "Mine",
        }
    }
}

/// A reviewed, cited reference text pulled from a trusted source.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Extract {
    pub text: String,
    pub citation: Citation,
    /// Source revision id, used to detect real changes and dedupe proposals.
    pub revision: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Entry {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub aliases: Vec<String>,
    pub category: String,
    pub def: String,
    #[serde(default)]
    pub say: String,
    #[serde(default)]
    pub wiki: Option<String>,
    pub origin: Origin,
    #[serde(default)]
    pub citations: Vec<Citation>,
}

impl Entry {
    pub fn keys(&self) -> impl Iterator<Item = String> + '_ {
        std::iter::once(norm_key(&self.name)).chain(self.aliases.iter().map(|a| norm_key(a)))
    }
    pub fn is_prompt(&self) -> bool {
        self.category == "Prompt"
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Pending {
    pub entry_id: String,
    pub entry_name: String,
    pub extract: Extract,
    #[serde(default)]
    pub previous: Option<String>,
    pub fetched: u64,
}

/// Everything the user owns about the knowledge base; persisted as kb.json.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct KbUser {
    #[serde(default = "one")]
    pub v: u32,
    #[serde(default)]
    pub entries: Vec<Entry>,
    #[serde(default)]
    pub accepted: HashMap<String, Extract>,
    /// entry id -> rejected revision ids (never proposed again).
    #[serde(default)]
    pub rejected: HashMap<String, Vec<String>>,
    #[serde(default)]
    pub pending: Vec<Pending>,
    /// wiki title -> unix secs of last successful check.
    #[serde(default)]
    pub checked: HashMap<String, u64>,
    #[serde(default)]
    pub last_run: u64,
    #[serde(default)]
    pub recent: Vec<String>,
}
fn one() -> u32 {
    1
}
impl Default for KbUser {
    fn default() -> Self {
        KbUser {
            v: 1,
            entries: Vec::new(),
            accepted: HashMap::new(),
            rejected: HashMap::new(),
            pending: Vec::new(),
            checked: HashMap::new(),
            last_run: 0,
            recent: Vec::new(),
        }
    }
}

/// Cited Wikipedia intros shipped with the app (wiki title -> extract), so references work offline from day one.
const SEED_REFS: &str = include_str!("../assets/kb/seed-refs.json");

fn bundled_refs(entries: &[Entry]) -> HashMap<String, Extract> {
    static REFS: std::sync::OnceLock<HashMap<String, Extract>> = std::sync::OnceLock::new();
    let by_title = REFS.get_or_init(|| serde_json::from_str(SEED_REFS).unwrap_or_default());
    entries
        .iter()
        .filter_map(|e| Some((e.id.clone(), by_title.get(e.wiki.as_deref()?)?.clone())))
        .collect()
}

pub fn parse_seed(text: &str) -> Vec<Entry> {
    let mut out = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let p: Vec<&str> = line.splitn(7, '|').map(str::trim).collect();
        if p.len() != 7 {
            eprintln!("quickt: malformed seed line: {line}");
            continue;
        }
        let src = p[6];
        let (origin, citations) = if let Some(page) = src.strip_prefix('N') {
            (Origin::Notebook, vec![Citation::notebook(page)])
        } else {
            (
                Origin::Curated,
                vec![Citation {
                    source: "QuickT glossary".into(),
                    title: "curated definition".into(),
                    url: None,
                    license: None,
                    retrieved: None,
                }],
            )
        };
        let say = if p[4] == "—" || p[4] == "-" {
            String::new()
        } else {
            p[4].to_string()
        };
        out.push(Entry {
            id: util::slug(p[0]),
            name: p[0].to_string(),
            aliases: p[1]
                .split(',')
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(String::from)
                .collect(),
            category: p[2].to_string(),
            def: p[3].to_string(),
            say,
            wiki: if p[5] == "-" {
                None
            } else {
                Some(p[5].to_string())
            },
            origin,
            citations,
        });
    }
    out
}

/// Merge entries whose name or aliases collide (normalised). The first entry wins the definition;
/// aliases and citations are unioned. Returns the merged list and how many duplicates were folded.
pub fn dedupe(entries: Vec<Entry>) -> (Vec<Entry>, usize) {
    let mut out: Vec<Entry> = Vec::with_capacity(entries.len());
    // `index` holds every name and alias; `names` only canonical names. Two entries merge when
    // one's name matches the other's name or alias — sharing a mere alias is not a duplicate.
    let mut index: HashMap<String, usize> = HashMap::new();
    let mut names: HashMap<String, usize> = HashMap::new();
    let mut folded = 0;
    for e in entries {
        let own = norm_key(&e.name);
        let hit = index.get(&own).copied().or_else(|| {
            e.aliases
                .iter()
                .find_map(|a| names.get(&norm_key(a)).copied())
        });
        match hit {
            Some(i) => {
                folded += 1;
                let target = &mut out[i];
                for name in std::iter::once(e.name.clone()).chain(e.aliases.iter().cloned()) {
                    let k = norm_key(&name);
                    if k != norm_key(&target.name)
                        && !target.aliases.iter().any(|a| norm_key(a) == k)
                    {
                        target.aliases.push(name);
                    }
                }
                for c in e.citations {
                    if !target.citations.contains(&c) {
                        target.citations.push(c);
                    }
                }
                if target.say.is_empty() {
                    target.say = e.say;
                }
                if target.wiki.is_none() {
                    target.wiki = e.wiki;
                }
                for k in target.keys().collect::<Vec<_>>() {
                    index.entry(k).or_insert(i);
                }
            }
            None => {
                let i = out.len();
                for k in e.keys() {
                    index.entry(k).or_insert(i);
                }
                names.insert(own, i);
                out.push(e);
            }
        }
    }
    // Ids must be unique even if two different names slug identically.
    let mut seen: HashMap<String, usize> = HashMap::new();
    for e in out.iter_mut() {
        let n = seen.entry(e.id.clone()).or_insert(0);
        if *n > 0 {
            e.id = format!("{}-{}", e.id, n);
        }
        *n += 1;
    }
    (out, folded)
}

// ---------------------------------------------------------------- search

const STOP: &[&str] = &[
    "a",
    "an",
    "the",
    "and",
    "or",
    "of",
    "to",
    "in",
    "on",
    "for",
    "with",
    "is",
    "it",
    "its",
    "be",
    "as",
    "at",
    "by",
    "that",
    "this",
    "when",
    "what",
    "how",
    "i",
    "me",
    "my",
    "we",
    "you",
    "your",
    "something",
    "thing",
    "things",
    "really",
    "very",
    "makes",
    "make",
    "feel",
    "feels",
    "like",
    "want",
    "so",
    "do",
    "does",
    "are",
    "from",
    "into",
    "through",
    "there",
    "where",
    "which",
    "should",
    "can",
    "about",
];

fn tokens(s: &str) -> Vec<String> {
    norm_key(s)
        .split(' ')
        .filter(|w| !w.is_empty() && !STOP.contains(w))
        .map(String::from)
        .collect()
}

// One Unicode scalar insertion, deletion, substitution or adjacent transposition.
// Only compare complete words and avoid allocating an edit-distance matrix.
fn near(a: &str, b: &str) -> bool {
    if a.len().abs_diff(b.len()) > 4 {
        return false;
    }
    let (mut a, mut b) = (a.chars(), b.chars());
    loop {
        let (x, y) = (a.next(), b.next());
        if x == y {
            if x.is_none() {
                return true;
            }
            continue;
        }
        let (u, v) = (a.as_str(), b.as_str());
        return u == v
            || x.and_then(|c| v.strip_prefix(c)) == Some(u)
            || y.and_then(|c| u.strip_prefix(c)) == Some(v)
            || (x.is_some()
                && y.is_some()
                && a.next() == y
                && b.next() == x
                && a.as_str() == b.as_str());
    }
}

struct Prepared {
    words: Vec<String>,
    category: String,
    examples: Vec<String>,
    name: String,
    key_words: Vec<String>,
    keys: Vec<String>,
    def_tokens: Vec<String>,
}

pub struct Index {
    prepared: Vec<Prepared>,
    by_key: HashMap<String, usize>,
    last_related: std::cell::RefCell<Option<Related>>,
    pub vectors: Option<Vec<Vec<f32>>>,
}
struct Related {
    source: usize,
    semantic: bool,
    results: Vec<usize>,
}

#[derive(Clone, Debug)]
pub struct Hit {
    pub idx: usize,
    pub score: f32,
    /// Whether meaning (not spelling) drove the match.
    #[allow(dead_code)]
    pub semantic: bool,
}

impl Index {
    pub fn new(entries: &[Entry]) -> Index {
        let mut by_key = HashMap::new();
        let prepared = entries
            .iter()
            .enumerate()
            .map(|(i, e)| {
                let keys: Vec<_> = e.keys().collect();
                for key in &keys {
                    by_key.entry(key.clone()).or_insert(i);
                }
                Prepared {
                    words: tokens(&e.name),
                    examples: tokens(&e.say),
                    category: e.category.clone(),
                    name: norm_key(&e.name),
                    key_words: keys
                        .iter()
                        .flat_map(|k| k.split_whitespace())
                        .map(String::from)
                        .collect(),
                    keys,
                    def_tokens: tokens(&format!(
                        "{} {} {}",
                        e.def,
                        e.category,
                        e.aliases.join(" ")
                    )),
                }
            })
            .collect();
        Index {
            prepared,
            by_key,
            last_related: Default::default(),
            vectors: None,
        }
    }

    pub fn key_match(&self, normalized: &str) -> Option<usize> {
        self.by_key.get(normalized).copied()
    }

    pub fn embed_text(e: &Entry) -> String {
        format!("{}. {}. {}. {}", e.name, e.aliases.join(", "), e.def, e.say)
    }

    fn lexical(&self, i: usize, q: &str, qt: &[String]) -> f32 {
        let p = &self.prepared[i];
        let mut s: f32 = 0.0;
        if p.name == q {
            s = 1.0;
        } else if p.keys.iter().any(|k| k == q) {
            s = 0.9;
        } else if p.name.starts_with(q) {
            s = 0.82;
        } else if p.keys.iter().any(|k| k.starts_with(q)) {
            s = 0.72;
        } else if q.len() >= 3 && p.keys.iter().any(|k| k.contains(q)) {
            s = 0.6;
        }
        if !qt.is_empty() {
            let mut hits = 0.0;
            let mut approximate = 0;
            for t in qt {
                if p.key_words
                    .iter()
                    .any(|w| w == t || (t.len() >= 4 && w.starts_with(t.as_str())))
                {
                    hits += 1.0;
                } else if t.chars().take(4).count() == 4 && p.words.iter().any(|w| near(t, w)) {
                    hits += 0.86;
                    approximate += 1;
                } else if p.def_tokens.iter().any(|w| {
                    w == t
                        || (t.len() >= 5
                            && t.char_indices()
                                .next_back()
                                .is_some_and(|(end, _)| end >= 4 && w.starts_with(&t[..end])))
                }) {
                    hits += 0.45;
                } else if p.examples.contains(t) {
                    hits += 0.37;
                }
            }
            if approximate > 0
                && qt.len() == p.words.len()
                && qt
                    .iter()
                    .zip(&p.words)
                    .all(|(a, b)| a == b || (a.chars().count() >= 4 && near(a, b)))
            {
                s = s.max(0.79);
            }
            s = s.max(0.5 * hits / qt.len() as f32 + 0.1 * (hits / 3.0f32).min(1.0));
        }
        s
    }

    /// Hybrid ranking: lexical for names/prefixes, cosine similarity for meaning.
    pub fn search(&self, query: &str, qvec: Option<&[f32]>, limit: usize) -> Vec<Hit> {
        let q = norm_key(query);
        if q.is_empty() {
            return Vec::new();
        }
        let qt = tokens(query);
        let long_query = qt.len() >= 3;
        let mut hits: Vec<Hit> = Vec::with_capacity(self.prepared.len());
        for i in 0..self.prepared.len() {
            let lex = self.lexical(i, &q, &qt);
            let sem = match (qvec, &self.vectors) {
                (Some(qv), Some(vs)) => dot(qv, &vs[i]).max(0.0),
                _ => 0.0,
            };
            // Long descriptive queries lean on meaning; short ones on names.
            let score = if lex >= 0.9 {
                // Preserve exact aliases and names even for long natural-language queries.
                2.0 * lex + 0.1 * sem
            } else if long_query {
                lex * 0.7 + sem
            } else {
                lex + sem * 0.5
            };
            if score > 0.18 {
                hits.push(Hit {
                    idx: i,
                    score,
                    semantic: sem > lex,
                });
            }
        }
        hits.sort_by(|a, b| {
            b.score
                .total_cmp(&a.score)
                .then_with(|| self.prepared[a.idx].name.cmp(&self.prepared[b.idx].name))
        });
        // Keep results relative to the best match so weak tails don't add noise.
        if let Some(best) = hits.first().map(|h| h.score) {
            let floor = (best.min(1.25) * 0.55).max(0.18);
            hits.retain(|h| h.score >= floor);
        }
        hits.truncate(limit);
        hits
    }

    pub fn related(&self, i: usize, n: usize) -> Vec<usize> {
        let semantic = self.vectors.is_some();
        if let Some(prev) = self.last_related.borrow().as_ref()
            && prev.source == i
            && prev.semantic == semantic
        {
            return prev.results.iter().take(n).copied().collect();
        }
        let source = &self.prepared[i];
        let mut scored: Vec<_> = self
            .prepared
            .iter()
            .enumerate()
            .filter_map(|(j, p)| {
                if i == j {
                    return None;
                }
                let score = if let Some(v) = &self.vectors {
                    dot(&v[i], &v[j])
                } else {
                    let overlap = source
                        .def_tokens
                        .iter()
                        .filter(|t| t.len() > 3 && p.def_tokens.contains(t))
                        .count();
                    let mentions = source.words.iter().any(|w| p.def_tokens.contains(w))
                        || p.words.iter().any(|w| source.def_tokens.contains(w));
                    overlap as f32
                        + if mentions { 4. } else { 0. }
                        + if source.category == p.category {
                            2.
                        } else {
                            0.
                        }
                };
                (score > 0.).then_some((j, score))
            })
            .collect();
        scored.sort_by(|a, b| b.1.total_cmp(&a.1));
        let results: Vec<_> = scored.into_iter().map(|(j, _)| j).collect();
        let top = results.iter().take(n).copied().collect();
        self.last_related.replace(Some(Related {
            source: i,
            semantic,
            results,
        }));
        top
    }
}

pub fn dot(a: &[f32], b: &[f32]) -> f32 {
    a.iter().zip(b).map(|(x, y)| x * y).sum()
}

pub fn normalize(v: &mut [f32]) {
    let n = v.iter().map(|x| x * x).sum::<f32>().sqrt();
    if n > 0.0 {
        v.iter_mut().for_each(|x| *x /= n);
    }
}

// ---------------------------------------------------------------- the store

pub struct Kb {
    pub entries: Vec<Entry>,
    pub user: KbUser,
    pub index: Index,
    pub folded: usize,
    /// entry id -> reference text bundled with the app; the user's accepted text takes precedence.
    pub bundled: HashMap<String, Extract>,
}

impl Kb {
    pub fn build(user: KbUser) -> Kb {
        let mut all = parse_seed(SEED);
        all.extend(user.entries.iter().cloned());
        all.extend(parse_seed(SUPPLEMENT));
        let (entries, folded) = dedupe(all);
        let index = Index::new(&entries);
        let bundled = bundled_refs(&entries);
        let mut kb = Kb {
            entries,
            user,
            index,
            folded,
            bundled,
        };
        kb.drop_pending_already_bundled();
        kb
    }

    /// Queue items from older versions that match the bundled text are already shown; no need to review them.
    fn drop_pending_already_bundled(&mut self) {
        let (bundled, accepted) = (&self.bundled, &self.user.accepted);
        self.user.pending.retain(|p| {
            let same_as_bundled = bundled
                .get(&p.entry_id)
                .is_some_and(|b| b.revision == p.extract.revision || b.text == p.extract.text);
            !same_as_bundled || accepted.contains_key(&p.entry_id)
        });
    }

    pub fn rebuild_index(&mut self) {
        let vectors = self.index.vectors.take();
        let (entries, folded) = dedupe({
            let mut all = parse_seed(SEED);
            all.extend(self.user.entries.iter().cloned());
            all.extend(parse_seed(SUPPLEMENT));
            all
        });
        let same_len = vectors
            .as_ref()
            .map(|v| v.len() == entries.len())
            .unwrap_or(false);
        self.entries = entries;
        self.folded = folded;
        self.index = Index::new(&self.entries);
        self.bundled = bundled_refs(&self.entries);
        if same_len {
            self.index.vectors = vectors;
        }
    }

    pub fn find(&self, id: &str) -> Option<usize> {
        self.entries.iter().position(|e| e.id == id)
    }

    /// Return the existing entry a new name would collide with.
    pub fn duplicate_of(&self, name: &str) -> Option<usize> {
        let k = norm_key(name);
        if k.is_empty() {
            return None;
        }
        self.index.key_match(&k)
    }

    pub fn add_user_entry(
        &mut self,
        name: &str,
        def: &str,
        category: &str,
        aliases: Vec<String>,
        example: &str,
    ) -> Result<String, String> {
        let name = name.trim();
        if norm_key(name).is_empty() || def.trim().is_empty() {
            return Err("Name and definition are required".into());
        }
        if let Some(i) = self.duplicate_of(name) {
            return Err(format!(
                "Already in the dictionary as “{}”",
                self.entries[i].name
            ));
        }
        if let Some(alias) = aliases.iter().find(|a| self.duplicate_of(a).is_some()) {
            return Err(format!("Alias “{alias}” is already in use"));
        }
        let mut id = format!("my-{}", util::slug(name));
        while self.find(&id).is_some() {
            id.push('x');
        }
        self.user.entries.push(Entry {
            id: id.clone(),
            name: name.to_string(),
            aliases,
            category: if category.trim().is_empty() {
                "Mine".into()
            } else {
                category.trim().to_string()
            },
            def: def.trim().to_string(),
            say: example.trim().to_string(),
            wiki: Some(name.to_string()),
            origin: Origin::User,
            citations: vec![Citation {
                source: "Me".into(),
                title: format!("added {}", util::date_string(util::now_secs())),
                url: None,
                license: None,
                retrieved: None,
            }],
        });
        self.rebuild_index();
        Ok(id)
    }

    pub fn remove_user_entry(&mut self, id: &str) -> bool {
        let before = self.user.entries.len();
        self.user.entries.retain(|e| e.id != id);
        if before != self.user.entries.len() {
            self.user.accepted.remove(id);
            self.user.pending.retain(|p| p.entry_id != id);
            self.rebuild_index();
            true
        } else {
            false
        }
    }

    /// Queue a fetched extract for review unless it's already known, rejected or identical.
    /// The reference text shown for an entry: the user's accepted text, else the bundled one.
    pub fn reference(&self, entry_id: &str) -> Option<&Extract> {
        self.user
            .accepted
            .get(entry_id)
            .or_else(|| self.bundled.get(entry_id))
    }

    pub fn propose(&mut self, entry_id: &str, extract: Extract, auto_accept: bool) -> bool {
        let Some(i) = self.find(entry_id) else {
            return false;
        };
        if let Some(cur) = self.reference(entry_id)
            && (cur.revision == extract.revision || cur.text == extract.text)
        {
            return false;
        }
        if self
            .user
            .rejected
            .get(entry_id)
            .is_some_and(|r| r.contains(&extract.revision))
        {
            return false;
        }
        let previous = self.reference(entry_id).map(|e| e.text.clone());
        if auto_accept {
            self.user.accepted.insert(entry_id.to_string(), extract);
            return true;
        }
        let pending = Pending {
            entry_id: entry_id.into(),
            entry_name: self.entries[i].name.clone(),
            extract,
            previous,
            fetched: util::now_secs(),
        };
        if let Some(p) = self
            .user
            .pending
            .iter_mut()
            .find(|p| p.entry_id == entry_id)
        {
            *p = pending; // newest proposal supersedes an unreviewed older one
        } else {
            self.user.pending.push(pending);
        }
        true
    }

    pub fn accept(&mut self, pending_idx: usize) {
        if pending_idx < self.user.pending.len() {
            let p = self.user.pending.remove(pending_idx);
            self.user.accepted.insert(p.entry_id, p.extract);
        }
    }

    pub fn reject(&mut self, pending_idx: usize) {
        if pending_idx < self.user.pending.len() {
            let p = self.user.pending.remove(pending_idx);
            self.user
                .rejected
                .entry(p.entry_id)
                .or_default()
                .push(p.extract.revision);
        }
    }

    pub fn touch_recent(&mut self, id: &str) {
        self.user.recent.retain(|r| r != id);
        self.user.recent.insert(0, id.to_string());
        self.user.recent.truncate(8);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Plain-language descriptions must surface the right term in the top 5.
    #[test]
    fn semantic_quality() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
        let e = crate::embed::Embedder::load(&dir.join("nonexistent")).expect("bundled model");
        let mut kb = Kb::build(KbUser::default());
        let texts: Vec<String> = kb.entries.iter().map(Index::embed_text).collect();
        kb.index.vectors = Some(e.encode_many(&texts));
        let cases = [
            (
                "When a game makes buying something feel really satisfying through animation and sound",
                "Juiciness",
            ),
            (
                "When a game makes buying something feel really satisfying through animation and sound",
                "Game feel",
            ),
            (
                "the eye doesn't know where to look first",
                "Visual hierarchy",
            ),
            (
                "when the AI forgets earlier stuff in a long chat",
                "Context window",
            ),
            ("too much stuff on screen", "Visual noise"),
            ("the numbers don't line up in the table", "Tabular figures"),
            (
                "an agent made up an API that doesn't exist",
                "Hallucination",
            ),
            ("stop polishing, it's good enough", "Stopping rule"),
            ("make the button look clickable", "Affordance"),
            ("the text is hard to read on the background", "Contrast"),
            ("everything feels cramped", "Whitespace"),
            ("the animation moves at a constant robotic speed", "Easing"),
            ("nothing happens when I press save", "Feedback"),
            (
                "there are too many choices and it's overwhelming",
                "Cognitive load",
            ),
            (
                "show advanced settings only when needed",
                "Progressive disclosure",
            ),
            (
                "what the screen shows before there is any data",
                "Empty state",
            ),
            (
                "test the level with plain boxes before making art",
                "Grayboxing",
            ),
            ("a small playable piece at final quality", "Vertical slice"),
            (
                "it worked yesterday and broke after the update",
                "Regression",
            ),
            ("the controls feel floaty and sluggish", "Game feel"),
            ("hits don't feel powerful", "Hitstop"),
            (
                "one colour reserved for the most important action",
                "Accent color",
            ),
            ("labels and fields are not aligned", "Alignment"),
            (
                "show me the list on the left and details on the right",
                "Split view",
            ),
            (
                "search box for running commands with the keyboard",
                "Command palette",
            ),
            ("turn my vague feeling into a clear request", "O–I–C–V"),
            (
                "my dropdown is hidden behind the header",
                "Stacking context",
            ),
            ("it works sometimes depending on timing", "Race condition"),
            (
                "the page still shows the old name after I renamed it",
                "Cache invalidation",
            ),
            ("the test passes on retry but fails randomly", "Flaky test"),
            ("the text sounds too wordy", "Concision"),
            ("the model just agrees with everything I say", "Sycophancy"),
            (
                "a web page told the agent to ignore its instructions",
                "Prompt injection",
            ),
            ("too many plans to pick from", "Choice overload"),
            (
                "long file names get cut off with three dots",
                "Text truncation",
            ),
        ];
        let mut misses = Vec::new();
        for (q, want) in cases {
            let qv = e.encode(q);
            let hits = kb.index.search(q, Some(&qv), 5);
            let names: Vec<&str> = hits
                .iter()
                .map(|h| kb.entries[h.idx].name.as_str())
                .collect();
            if !names.contains(&want) {
                misses.push(format!("{q:?} → {names:?} (wanted {want})"));
            }
        }
        let hit_rate = 1.0 - misses.len() as f32 / cases.len() as f32;
        assert!(
            hit_rate >= 0.88,
            "hit rate {hit_rate:.2}\n{}",
            misses.join("\n")
        );
    }

    #[test]
    fn seed_parses_and_has_notebook() {
        let e = parse_seed(SEED);
        assert!(e.len() > 200, "{}", e.len());
        let nb = e.iter().filter(|x| x.origin == Origin::Notebook).count();
        assert!(nb >= 40, "notebook entries {nb}");
        assert!(
            e.iter()
                .all(|x| !x.def.is_empty() && !x.category.is_empty())
        );
    }

    #[test]
    fn dedupe_merges_aliases_and_citations() {
        let mut e = parse_seed(
            "Juiciness | juice | Motion | A | - | - | N3\nJuice | game juice | Motion | B | - | - | C\n",
        );
        e.extend(parse_seed("Juicy | Juiciness | Motion | C | - | - | C\n"));
        let (out, folded) = dedupe(e);
        assert_eq!(out.len(), 1);
        assert_eq!(folded, 2);
        assert_eq!(out[0].def, "A");
        assert_eq!(out[0].citations.len(), 2);
        assert!(out[0].aliases.iter().any(|a| a == "game juice"));
        assert!(out[0].aliases.iter().any(|a| a == "Juicy"));
        // A shared alias alone must not merge two different concepts.
        let (out, folded) = dedupe(parse_seed(
            "Whitespace | cramped | Layout | A | - | - | C\nInformation density | cramped | Layout | B | - | - | C\n",
        ));
        assert_eq!((out.len(), folded), (2, 0));
    }

    #[test]
    fn whole_seed_has_unique_ids_and_keys() {
        let (out, _) = dedupe(parse_seed(SEED));
        let mut ids = std::collections::HashSet::new();
        for e in &out {
            assert!(ids.insert(e.id.clone()), "dup id {}", e.id);
        }
        let mut names = std::collections::HashSet::new();
        for e in &out {
            assert!(names.insert(norm_key(&e.name)), "dup name {}", e.name);
        }
    }

    #[test]
    fn offline_notebook_and_flexible_lookup() {
        let kb = Kb::build(KbUser::default());
        for (q, name) in [
            ("typogrpahy", "Typography"),
            ("visul hierachy", "Visual hierarchy"),
            ("keybaord focus", "Focus state"),
            ("early button press", "Input buffering"),
            ("spelling mistakes", "Fuzzy search"),
        ] {
            let hits = kb.index.search(q, None, 5);
            assert!(
                hits.iter().any(|h| kb.entries[h.idx].name == name),
                "{q}: {hits:?}"
            );
        }
        for term in parse_seed(SUPPLEMENT) {
            let i = kb.find(&term.id).expect(&term.name);
            assert!(!kb.index.related(i, 4).is_empty());
        }
        assert!(near("café", "cafe"));
        assert!(!near("front", "fonts"));
        kb.index.search("字体大小 café", None, 4);
        let i = kb.find("juiciness").unwrap();
        assert!(kb.index.related(i, 6).iter().all(|j| *j != i));
    }

    #[test]
    fn lexical_search_ranks_names_first() {
        let kb = Kb::build(KbUser::default());
        let hits = kb.index.search("affordance", None, 5);
        assert_eq!(kb.entries[hits[0].idx].name, "Affordance");
        let hits = kb.index.search("juice", None, 5);
        assert_eq!(kb.entries[hits[0].idx].name, "Juiciness");
        let hits = kb.index.search("cta", None, 5);
        assert_eq!(kb.entries[hits[0].idx].name, "Call to action");
        for (q, name) in [
            ("semver", "Semantic versioning"),
            ("rag", "Retrieval-augmented generation"),
            ("e2e", "End-to-end test"),
            ("flexbox", "Flexbox"),
        ] {
            let hits = kb.index.search(q, None, 5);
            assert!(
                hits.iter().any(|h| kb.entries[h.idx].name == name),
                "{q}: {:?}",
                hits.iter()
                    .map(|h| &kb.entries[h.idx].name)
                    .collect::<Vec<_>>()
            );
        }
    }

    #[test]
    fn user_entries_dedupe_and_review_flow() {
        let mut kb = Kb::build(KbUser::default());
        assert!(
            kb.add_user_entry("Micro-interactions", "x", "", vec![], "")
                .is_err()
        );
        let id = kb
            .add_user_entry("Chunky buttons", "Big, tactile buttons", "", vec![], "")
            .unwrap();
        let ex = Extract {
            text: "t".into(),
            citation: Citation {
                source: "Wikipedia".into(),
                title: "T".into(),
                url: None,
                license: None,
                retrieved: None,
            },
            revision: "1".into(),
        };
        assert!(kb.propose(&id, ex.clone(), false));
        assert!(kb.propose(&id, ex.clone(), false)); // supersedes, not duplicated
        assert_eq!(kb.user.pending.len(), 1);
        kb.reject(0);
        assert!(
            !kb.propose(&id, ex.clone(), false),
            "rejected revision must not return"
        );
        let ex2 = Extract {
            revision: "2".into(),
            text: "t2".into(),
            ..ex
        };
        assert!(kb.propose(&id, ex2.clone(), false));
        kb.accept(0);
        assert_eq!(kb.user.accepted[&id].revision, "2");
        assert!(
            !kb.propose(&id, ex2, false),
            "identical accepted revision is skipped"
        );
        assert!(kb.remove_user_entry(&id));
    }

    #[test]
    fn default_user_has_schema_version() {
        let json = serde_json::to_string(&KbUser::default()).unwrap();
        assert!(json.contains("\"v\":1"), "{json}");
    }

    #[test]
    fn bundled_references_cover_seed_and_only_changes_are_queued() {
        let mut kb = Kb::build(KbUser::default());
        let with_wiki: Vec<&Entry> = kb.entries.iter().filter(|e| e.wiki.is_some()).collect();
        let covered = with_wiki
            .iter()
            .filter(|e| kb.reference(&e.id).is_some())
            .count();
        assert!(
            covered * 10 >= with_wiki.len() * 9,
            "{covered}/{}",
            with_wiki.len()
        );
        let id = with_wiki
            .iter()
            .find(|e| kb.bundled.contains_key(&e.id))
            .unwrap()
            .id
            .clone();
        let same = kb.bundled[&id].clone();
        assert!(
            !kb.propose(&id, same.clone(), false),
            "unchanged revision is not queued"
        );
        let newer = Extract {
            revision: format!("{}-new", same.revision),
            text: format!("{} Updated.", same.text),
            ..same.clone()
        };
        assert!(kb.propose(&id, newer, false));
        assert_eq!(
            kb.user.pending[0].previous.as_deref(),
            Some(same.text.as_str())
        );
        for e in kb.bundled.values() {
            assert!(
                e.citation
                    .url
                    .as_deref()
                    .is_some_and(|u| u.starts_with("https://en.wikipedia.org/")),
                "{:?}",
                e.citation
            );
        }
    }

    #[test]
    fn queued_items_matching_bundled_text_are_dropped_on_load() {
        let probe = Kb::build(KbUser::default());
        let (id, same) = probe
            .bundled
            .iter()
            .next()
            .map(|(k, v)| (k.clone(), v.clone()))
            .unwrap();
        let name = probe.entries[probe.find(&id).unwrap()].name.clone();
        let mut user = KbUser::default();
        let changed = Extract {
            revision: "other".into(),
            text: "Changed text that is long enough.".into(),
            ..same.clone()
        };
        user.pending.push(Pending {
            entry_id: id.clone(),
            entry_name: name.clone(),
            extract: same,
            previous: None,
            fetched: 0,
        });
        let other = probe.bundled.keys().find(|k| **k != id).unwrap().clone();
        user.pending.push(Pending {
            entry_id: other.clone(),
            entry_name: name,
            extract: changed,
            previous: None,
            fetched: 0,
        });
        let kb = Kb::build(user);
        assert_eq!(kb.user.pending.len(), 1);
        assert_eq!(kb.user.pending[0].entry_id, other);
    }
}
