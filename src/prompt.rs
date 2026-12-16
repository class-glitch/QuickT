//! Prompt Architect model: section catalogue, task templates, drafts, the Markdown compiler and
//! the freeform → structure sorter. Pure data + functions; the UI lives in `prompt_ui.rs`.
use crate::board::RefItem;
use crate::kb::Entry;
use serde::{Deserialize, Serialize};

pub struct SectionSpec {
    pub key: &'static str,
    pub title: &'static str,
    pub question: &'static str,
    pub explain: &'static str,
    pub placeholder: &'static str,
    pub example: &'static str,
}

const fn spec(
    key: &'static str,
    title: &'static str,
    question: &'static str,
    explain: &'static str,
    placeholder: &'static str,
    example: &'static str,
) -> SectionSpec {
    SectionSpec {
        key,
        title,
        question,
        explain,
        placeholder,
        example,
    }
}

/// The twelve framework sections, in their natural order, plus the notebook's O·I·C sections.
pub const CATALOG: &[SectionSpec] = &[
    spec(
        "objective",
        "Objective",
        "What are you trying to accomplish?",
        "One or two sentences. The agent uses it to settle every trade-off you didn't foresee.",
        "The outcome you want, in a sentence…",
        "Add a shop screen where players spend coins on upgrades between levels.",
    ),
    spec(
        "observation",
        "Observation",
        "What is visible or happening now?",
        "Describe what you see, not a judgement. \"The buy button has the same weight as close\" beats \"the shop is bad\".",
        "What you observe today…",
        "Every button in the shop has the same size and colour, so buying feels like closing a menu.",
    ),
    spec(
        "intent",
        "Intent",
        "What should the user or player feel or accomplish?",
        "The experience goal behind the change. It lets the agent choose details you didn't specify.",
        "What it should feel like or achieve…",
        "Buying should feel earned and a little celebratory.",
    ),
    spec(
        "change",
        "Change",
        "What should change?",
        "Name the change, leave the implementation flexible unless it really matters.",
        "What should be different…",
        "Make the buy action the clear primary action, with feedback when a purchase lands.",
    ),
    spec(
        "vision",
        "Vision",
        "What should the result look, feel and behave like?",
        "Describe the experience, not the code. Feelings are fine when you name what causes them.",
        "How it looks, feels and behaves when it's right…",
        "Buying feels like a small celebration: the coin counter ticks down, the item pops into its slot, a short chime plays.",
    ),
    spec(
        "context",
        "Context",
        "What does the agent need to know?",
        "Current state, where things live, who it's for, what you already tried. The agent can't see your screen or your history.",
        "What exists today, where it lives, who uses it…",
        "Godot 4 project. The shop is scenes/shop.tscn; coins live in the Economy autoload. Target: phones, portrait.",
    ),
    spec(
        "references",
        "References",
        "What demonstrates the intended quality?",
        "Point at concrete examples and say what to borrow from each. Images attached from the board are listed automatically.",
        "Apps, games or screens to learn from — and what to take from each…",
        "Hades' mirror screen: clear cost and a satisfying confirm. Borrow the confirm feedback, not the art style.",
    ),
    spec(
        "requirements",
        "Requirements",
        "What functionality must be included?",
        "Only true musts, each one checkable. Label nice-to-haves so they don't compete with musts.",
        "- Must …",
        "- Show the price and what the upgrade changes\n- Disable items the player can't afford\n- Purchases survive a restart",
    ),
    spec(
        "design",
        "Design direction",
        "Which aesthetic and interaction principles should it follow?",
        "Name principles with precise terms (hierarchy, contrast, feedback) so the agent doesn't fall back on generic defaults.",
        "Principles, tone, typography, motion…",
        "Strong visual hierarchy: the price is the second thing you read. Feedback within 100 ms. Keep the existing pixel-art palette.",
    ),
    spec(
        "constraints",
        "Constraints",
        "What limitations must be respected?",
        "Tech, performance, files not to touch, things never to do. Constraints prevent confident wrong turns.",
        "Don't …, must run on …, no new dependencies…",
        "No new plugins. Hold 60 fps on a mid-range phone. Don't change the save format.",
    ),
    spec(
        "autonomy",
        "Creative autonomy",
        "What can the agent decide on its own?",
        "Say where you want initiative and where you want to be asked. Without it, agents either over-ask or over-reach.",
        "Free to choose …; ask me before …",
        "Choose the layout and animation details yourself. Ask before changing prices or the economy.",
    ),
    spec(
        "workflow",
        "Workflow",
        "How should the agent approach the work?",
        "Order of work, checkpoints, when to stop and report. Worth it for larger tasks only.",
        "Inspect first, then …; commit after …",
        "Read the shop and economy code first, propose a plan in five bullets, then implement. Commit after each working step.",
    ),
    spec(
        "acceptance",
        "Acceptance criteria",
        "What defines success?",
        "Observable outcomes that make \"done\" unambiguous. If you can't check it, neither can the agent.",
        "It's done when …",
        "- A player with 50 coins can buy the 40-coin upgrade and sees it equipped\n- Unaffordable items are visibly disabled",
    ),
    spec(
        "verification",
        "Verification",
        "How should the agent prove its work?",
        "Ask for evidence — tests, screenshots, recordings, measurements — so you don't get \"should work\" reports.",
        "Screenshots of …, run the tests, measure …",
        "Run the test suite, add a test for purchase persistence, and attach a screenshot of the shop with one item disabled.",
    ),
    spec(
        "deliverables",
        "Deliverables",
        "What should be produced and reported?",
        "Files, formats and the shape of the final report, including what is unfinished.",
        "Code changes, plus a short report covering …",
        "Code changes plus a short report: what changed, how it was verified, and anything left unresolved.",
    ),
];

/// The twelve sections of the full framework (the "Add section" menu offers these first).
pub const FRAMEWORK: &[&str] = &[
    "objective",
    "vision",
    "context",
    "references",
    "requirements",
    "design",
    "constraints",
    "autonomy",
    "workflow",
    "acceptance",
    "verification",
    "deliverables",
];

pub fn spec_for(key: &str) -> Option<&'static SectionSpec> {
    CATALOG.iter().find(|s| s.key == key)
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Section {
    pub uid: u64,
    /// Catalogue key, or "custom".
    pub key: String,
    pub title: String,
    /// The guiding question (templates may tailor it).
    #[serde(default)]
    pub question: String,
    #[serde(default)]
    pub body: String,
    #[serde(default)]
    pub skipped: bool,
    #[serde(default)]
    pub collapsed: bool,
}

impl Section {
    pub fn filled(&self) -> bool {
        !self.body.trim().is_empty()
    }
    pub fn used(&self) -> bool {
        self.filled() && !self.skipped
    }
    pub fn spec(&self) -> Option<&'static SectionSpec> {
        spec_for(&self.key)
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Template {
    pub id: String,
    pub name: String,
    pub about: String,
    /// Section layout; bodies are empty for built-ins.
    pub sections: Vec<Section>,
    #[serde(default)]
    pub custom: bool,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq, Default)]
pub enum View {
    #[default]
    Write,
    Structure,
    Critique,
    Compile,
}

pub const VIEWS: [(View, &str, &str); 4] = [
    (View::Write, "Write", "prompt.write"),
    (View::Structure, "Structure", "prompt.structure"),
    (View::Critique, "Critique", "prompt.critique"),
    (View::Compile, "Compile", "prompt.compile"),
];

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Draft {
    pub id: u64,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub template: String,
    #[serde(default)]
    pub freeform: String,
    #[serde(default = "yes")]
    pub include_freeform: bool,
    #[serde(default)]
    pub sections: Vec<Section>,
    /// Pinned dictionary entry ids.
    #[serde(default)]
    pub pinned: Vec<String>,
    #[serde(default = "yes")]
    pub include_sketch: bool,
    /// Attached board reference ids.
    #[serde(default)]
    pub refs: Vec<u64>,
    #[serde(default)]
    pub created: u64,
    #[serde(default)]
    pub updated: u64,
}

impl Draft {
    pub fn is_blank(&self) -> bool {
        self.title.trim().is_empty()
            && self.freeform.trim().is_empty()
            && self.sections.iter().all(|s| !s.filled())
            && self.pinned.is_empty()
    }
    /// Words that go into the compiled prompt (sorted-away freeform text doesn't count twice).
    pub fn words(&self) -> usize {
        let free = if self.include_freeform {
            self.freeform.split_whitespace().count()
        } else {
            0
        };
        let mut n = self.title.split_whitespace().count() + free;
        for s in &self.sections {
            n += s.body.split_whitespace().count();
        }
        n
    }
    pub fn section_mut(&mut self, uid: u64) -> Option<&mut Section> {
        self.sections.iter_mut().find(|s| s.uid == uid)
    }
    pub fn display_title(&self) -> String {
        if !self.title.trim().is_empty() {
            return self.title.trim().to_string();
        }
        let first = self
            .sections
            .iter()
            .find(|s| s.filled())
            .map(|s| s.body.as_str())
            .unwrap_or(&self.freeform);
        let line = first.trim().lines().next().unwrap_or("").trim();
        if line.is_empty() {
            return "Untitled prompt".into();
        }
        if line.chars().count() <= 48 {
            return line.to_string();
        }
        // Cut at a word boundary.
        let mut out = String::new();
        for w in line.split_whitespace() {
            if out.chars().count() + w.chars().count() + 1 > 46 {
                break;
            }
            if !out.is_empty() {
                out.push(' ');
            }
            out.push_str(w);
        }
        format!("{}…", out.trim_end_matches([',', '.', ';', ':']))
    }
}

fn yes() -> bool {
    true
}
fn one() -> u32 {
    1
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PromptDoc {
    #[serde(default = "one")]
    pub v: u32,
    #[serde(default)]
    pub drafts: Vec<Draft>,
    #[serde(default)]
    pub current: u64,
    #[serde(default)]
    pub custom_templates: Vec<Template>,
    #[serde(default)]
    pub recent_dirs: Vec<String>,
    #[serde(default)]
    pub view: View,
    #[serde(default = "first_id")]
    pub next_id: u64,
}
fn first_id() -> u64 {
    1
}

impl Default for PromptDoc {
    fn default() -> Self {
        PromptDoc {
            v: 1,
            drafts: Vec::new(),
            current: 0,
            custom_templates: Vec::new(),
            recent_dirs: Vec::new(),
            view: View::Write,
            next_id: 1,
        }
    }
}

impl PromptDoc {
    pub fn new_id(&mut self) -> u64 {
        let id = self.next_id.max(1);
        self.next_id = id + 1;
        id
    }
    pub fn current(&self) -> Option<&Draft> {
        self.drafts.iter().find(|d| d.id == self.current)
    }
    pub fn current_mut(&mut self) -> Option<&mut Draft> {
        let c = self.current;
        self.drafts.iter_mut().find(|d| d.id == c)
    }
    pub fn section(&mut self, key: &str, title: &str, question: &str) -> Section {
        Section {
            uid: self.new_id(),
            key: key.into(),
            title: title.into(),
            question: question.into(),
            body: String::new(),
            skipped: false,
            collapsed: false,
        }
    }
    pub fn section_from_spec(&mut self, key: &str) -> Section {
        let s = spec_for(key).expect("known section");
        self.section(s.key, s.title, s.question)
    }
    /// Creates a draft from a template, makes it current and returns its id.
    pub fn new_draft(&mut self, t: &Template, now: u64) -> u64 {
        let id = self.new_id();
        let sections = t
            .sections
            .iter()
            .map(|s| Section {
                uid: self.new_id(),
                ..s.clone()
            })
            .collect();
        self.drafts.insert(
            0,
            Draft {
                id,
                title: String::new(),
                template: t.name.clone(),
                freeform: String::new(),
                include_freeform: true,
                sections,
                pinned: Vec::new(),
                include_sketch: true,
                refs: Vec::new(),
                created: now,
                updated: now,
            },
        );
        self.current = id;
        self.view = if t.sections.is_empty() {
            View::Write
        } else {
            View::Structure
        };
        id
    }
    /// Adds the template's sections that the current draft lacks. Never removes or overwrites text.
    pub fn apply_template(&mut self, t: &Template) -> usize {
        let fresh: Vec<Section> = t
            .sections
            .iter()
            .map(|s| Section {
                uid: 0,
                ..s.clone()
            })
            .collect();
        let mut added = 0;
        let mut uids: Vec<u64> = (0..fresh.len()).map(|_| self.new_id()).collect();
        let Some(d) = self.current_mut() else {
            return 0;
        };
        for mut s in fresh {
            let uid = uids.remove(0);
            let exists = d.sections.iter().any(|x| {
                (s.key != "custom" && x.key == s.key) || x.title.eq_ignore_ascii_case(&s.title)
            });
            if exists {
                continue;
            }
            s.uid = uid;
            insert_in_catalog_order(&mut d.sections, s);
            added += 1;
        }
        if added > 0 && d.template.is_empty() {
            d.template = t.name.clone();
        }
        added
    }
}

fn catalog_index(key: &str) -> usize {
    CATALOG
        .iter()
        .position(|s| s.key == key)
        .unwrap_or(usize::MAX)
}

/// Inserts before the first existing catalogue section that normally comes later.
fn insert_in_catalog_order(sections: &mut Vec<Section>, s: Section) {
    let idx = catalog_index(&s.key);
    let at = sections
        .iter()
        .position(|x| x.key != "custom" && catalog_index(&x.key) > idx)
        .unwrap_or(sections.len());
    sections.insert(at, s);
}

// ------------------------------------------------------------------ templates

type Layout = &'static [(&'static str, Option<&'static str>)];

const BUILTIN: &[(&str, &str, &str, Layout)] = &[
    (
        "freeform",
        "Just write",
        "No structure yet. Get the idea out first; sort it into sections later.",
        &[],
    ),
    (
        "general",
        "General development",
        "A focused coding task with a clear finish line.",
        &[
            ("objective", None),
            ("context", None),
            ("requirements", None),
            ("constraints", None),
            ("acceptance", None),
            ("verification", None),
        ],
    ),
    (
        "app",
        "Full application",
        "A new product from scratch: the full framework, including autonomy and workflow.",
        &[
            ("objective", None),
            ("vision", None),
            ("context", None),
            ("references", None),
            ("requirements", None),
            ("design", None),
            ("constraints", None),
            ("autonomy", None),
            ("workflow", None),
            ("acceptance", None),
            ("verification", None),
            ("deliverables", None),
        ],
    ),
    (
        "game",
        "Game development",
        "Mechanics and game feel: vision and references carry most of the weight.",
        &[
            ("objective", None),
            (
                "vision",
                Some("What should playing it feel like, moment to moment?"),
            ),
            ("context", None),
            (
                "references",
                Some("Which games nail this, and what exactly should be borrowed?"),
            ),
            ("requirements", None),
            (
                "design",
                Some("Which game-feel and readability principles apply?"),
            ),
            ("constraints", None),
            ("autonomy", None),
            ("acceptance", None),
            (
                "verification",
                Some("How will we know it plays right? Playtest steps, captures, frame times…"),
            ),
        ],
    ),
    (
        "feature",
        "Feature implementation",
        "Add one feature to an existing codebase without collateral changes.",
        &[
            ("objective", None),
            (
                "context",
                Some("Where does it plug in? Relevant files, existing patterns, related features."),
            ),
            ("requirements", None),
            ("constraints", None),
            ("acceptance", None),
            ("verification", None),
        ],
    ),
    (
        "uiux",
        "UI/UX improvement",
        "Fix how something looks or feels. Start from what you observe.",
        &[
            ("observation", None),
            ("objective", None),
            ("vision", None),
            ("references", None),
            ("design", None),
            ("constraints", None),
            ("acceptance", None),
            (
                "verification",
                Some("Which screenshots or interactions prove it? Before/after?"),
            ),
        ],
    ),
    (
        "bug",
        "Bug fixing & diagnostics",
        "Reproduce, find the root cause, fix it, prevent it from coming back.",
        &[
            ("objective", Some("What is broken, in one sentence?")),
            (
                "context",
                Some("Steps to reproduce, expected vs actual, logs, when it started."),
            ),
            ("constraints", None),
            ("acceptance", Some("What does \"fixed\" look like?")),
            (
                "verification",
                Some("Which regression test or repro should prove the fix?"),
            ),
            (
                "deliverables",
                Some("Root cause, the fix, and the regression test."),
            ),
        ],
    ),
    (
        "perf",
        "Performance optimisation",
        "Make it faster or lighter, with numbers before and after.",
        &[
            ("objective", None),
            (
                "context",
                Some("Current measurements, and how you measured them."),
            ),
            ("requirements", Some("Targets, with numbers (ms, fps, MB).")),
            (
                "constraints",
                Some("What must not change? Output, behaviour, dependencies…"),
            ),
            (
                "verification",
                Some("How to benchmark before and after, on which inputs?"),
            ),
            ("deliverables", None),
        ],
    ),
    (
        "eval",
        "Product evaluation",
        "Get an honest review against criteria you define.",
        &[
            (
                "objective",
                Some("What should be evaluated, and for what decision?"),
            ),
            ("context", None),
            ("references", Some("What should it be compared against?")),
            (
                "acceptance",
                Some("Rubric: criteria, weights, what a top score means."),
            ),
            (
                "deliverables",
                Some("Scores, evidence, prioritised findings, a recommendation."),
            ),
        ],
    ),
    (
        "explore",
        "Creative exploration",
        "Divergent ideas. Leave room to wander, define what comes back.",
        &[
            ("objective", None),
            ("vision", None),
            ("references", None),
            ("autonomy", Some("How far may it wander from the brief?")),
            ("deliverables", Some("How many options, in what form?")),
        ],
    ),
    (
        "oicv",
        "Notebook brief (O·I·C·V)",
        "The Field Notebook's four-part brief: observation, intent, change, verification.",
        &[
            ("observation", None),
            ("intent", None),
            ("change", None),
            (
                "verification",
                Some("How will we confirm success? Screenshot, test, real interaction…"),
            ),
        ],
    ),
];

pub fn builtin_templates() -> Vec<Template> {
    let mut uid = 0;
    BUILTIN
        .iter()
        .map(|(id, name, about, layout)| Template {
            id: (*id).into(),
            name: (*name).into(),
            about: (*about).into(),
            sections: layout
                .iter()
                .map(|(key, q)| {
                    let s = spec_for(key).expect("template uses a known section");
                    uid += 1;
                    Section {
                        uid,
                        key: (*key).into(),
                        title: s.title.into(),
                        question: q.unwrap_or(s.question).into(),
                        body: String::new(),
                        skipped: false,
                        collapsed: false,
                    }
                })
                .collect(),
            custom: false,
        })
        .collect()
}

/// A custom template from the current draft's layout (text is not copied).
pub fn template_from_draft(d: &Draft, name: &str, id: String) -> Template {
    Template {
        id,
        name: name.trim().to_string(),
        about: format!("Your layout · {} sections", d.sections.len()),
        sections: d
            .sections
            .iter()
            .map(|s| Section {
                body: String::new(),
                collapsed: false,
                ..s.clone()
            })
            .collect(),
        custom: true,
    }
}

// ------------------------------------------------------------------ compiler

pub struct CompileInput<'a> {
    pub draft: &'a Draft,
    pub terms: Vec<&'a Entry>,
    /// Reference plus its exported file name (when exporting a folder).
    pub refs: Vec<(&'a RefItem, Option<String>)>,
    pub sketch: Option<String>,
    pub sketch_notes: Vec<String>,
    pub date: String,
}

pub fn cite(e: &Entry) -> String {
    e.citations
        .first()
        .map(|c| {
            if c.source == "QuickT glossary" {
                "QuickT glossary".to_string()
            } else {
                format!("{}, {}", c.source, c.title)
            }
        })
        .unwrap_or_default()
}

/// Agent-ready Markdown. Only what the user wrote or attached; empty and skipped sections are left out.
pub fn compile(c: &CompileInput) -> String {
    let d = c.draft;
    // No invented headline: an untitled prompt starts straight with its content.
    let mut s = if d.title.trim().is_empty() {
        String::new()
    } else {
        format!("# {}\n\n", d.title.trim())
    };
    for sec in d.sections.iter().filter(|x| x.used()) {
        let title = if sec.title.trim().is_empty() {
            "Notes"
        } else {
            sec.title.trim()
        };
        s.push_str(&format!("## {title}\n{}\n\n", sec.body.trim()));
    }
    if d.include_freeform && !d.freeform.trim().is_empty() {
        let any_section = d.sections.iter().any(|x| x.used());
        if any_section {
            s.push_str(&format!("## Notes\n{}\n\n", d.freeform.trim()));
        } else {
            s.push_str(&format!("{}\n\n", d.freeform.trim()));
        }
    }
    if !c.terms.is_empty() {
        s.push_str("## Vocabulary\n");
        for e in &c.terms {
            s.push_str(&format!("- **{}** — {} _({})_\n", e.name, e.def, cite(e)));
        }
        s.push('\n');
    }
    if let Some(sk) = &c.sketch {
        s.push_str(&format!("## Sketch\n{sk}\n"));
        if !c.sketch_notes.is_empty() {
            s.push_str("\nText on the sketch:\n");
            for n in &c.sketch_notes {
                s.push_str(&format!("- {}\n", n.replace('\n', " ")));
            }
        }
        s.push('\n');
    }
    if !c.refs.is_empty() {
        s.push_str("## Reference images\n");
        for (i, (r, file)) in c.refs.iter().enumerate() {
            let link = match file {
                Some(f) => format!("[{}]({f})", r.title),
                None => r.title.clone(),
            };
            s.push_str(&format!(
                "{}. {link} — source: {}\n",
                i + 1,
                r.attribution()
            ));
            if !r.borrow.trim().is_empty() {
                s.push_str(&format!(
                    "   - Borrow: {}\n",
                    r.borrow.trim().replace('\n', " ")
                ));
            }
            if !r.avoid.trim().is_empty() {
                s.push_str(&format!(
                    "   - Avoid: {}\n",
                    r.avoid.trim().replace('\n', " ")
                ));
            }
        }
        s.push('\n');
    }
    s.push_str(&format!("---\n_Compiled with QuickT on {}._\n", c.date));
    s
}

// ------------------------------------------------------------------ freeform → structure

const RULES: &[(&str, &[&str])] = &[
    (
        "acceptance",
        &[
            "done when",
            "success",
            "should be able to",
            "acceptance",
            "criteria",
            "definition of done",
            "it works when",
            "is done",
            "finished when",
        ],
    ),
    (
        "verification",
        &[
            "test",
            "verify",
            "screenshot",
            "benchmark",
            "prove",
            "evidence",
            "measure",
            "check that",
            "recording",
        ],
    ),
    (
        "constraints",
        &[
            "don't",
            "do not",
            "never",
            "avoid",
            "must not",
            "no new",
            "without",
            "only use",
            "budget",
            "can't",
            "cannot",
            "keep it under",
            "limit",
        ],
    ),
    (
        "autonomy",
        &[
            "you decide",
            "your call",
            "up to you",
            "feel free",
            "your judgement",
            "your judgment",
            "creative freedom",
            "ask me before",
            "ask before",
            "freedom",
        ],
    ),
    (
        "deliverables",
        &[
            "deliver",
            "report",
            "hand over",
            "summary",
            "produce",
            "output",
        ],
    ),
    (
        "workflow",
        &[
            "first,",
            "then ",
            "step by step",
            "before you",
            "plan first",
            "commit",
            "iterate",
            "checkpoint",
            "workflow",
        ],
    ),
    (
        "references",
        &[
            "like ",
            "inspired",
            "reference",
            "similar to",
            "http",
            "example of",
            "look at",
            "moodboard",
        ],
    ),
    (
        "design",
        &[
            "font",
            "colour",
            "color",
            "typography",
            "spacing",
            "minimal",
            "dark mode",
            "aesthetic",
            "style",
            "layout",
            "animation",
            "motion",
            "hierarchy",
            "contrast",
        ],
    ),
    (
        "vision",
        &[
            "feel",
            "look like",
            "should look",
            "vibe",
            "experience",
            "mood",
            "satisfying",
            "calm",
            "premium",
            "polished",
        ],
    ),
    (
        "requirements",
        &[
            "must", "need", "should", "has to", "support", "include", "allow", "add ", "able to",
        ],
    ),
    (
        "context",
        &[
            "currently",
            "right now",
            "today",
            "existing",
            "we use",
            "the project",
            "codebase",
            "file",
            "repo",
            "already",
            "uses ",
        ],
    ),
    (
        "objective",
        &[
            "i want",
            "goal",
            "i'm trying",
            "trying to",
            "build",
            "make a",
            "create",
            "so that",
        ],
    ),
];

/// Picks the best section for a chunk of text; `first` gives the opening chunk a nudge to Objective.
pub fn classify(text: &str, first: bool) -> &'static str {
    let t = format!(" {} ", text.to_lowercase());
    let mut best = ("context", 0.0f32);
    for (key, words) in RULES {
        let mut score: f32 = words.iter().filter(|w| t.contains(*w)).count() as f32;
        if first && *key == "objective" {
            score += 1.5;
        }
        if score > best.1 {
            best = (key, score);
        }
    }
    best.0
}

fn heading_key(line: &str) -> Option<&'static str> {
    let h = line
        .trim()
        .trim_end_matches(':')
        .trim()
        .trim_start_matches('#')
        .trim()
        .to_lowercase();
    if h.is_empty()
        || h.split_whitespace().count() > 4
        || !line.trim_end().ends_with(':') && !line.trim_start().starts_with('#')
    {
        return None;
    }
    CATALOG
        .iter()
        .find(|s| {
            s.title.to_lowercase() == h
                || s.key == h
                || (h.len() >= 4 && s.title.to_lowercase().starts_with(&h))
        })
        .map(|s| s.key)
        .or(match h.as_str() {
            "goal" | "goals" | "aim" => Some("objective"),
            "background" => Some("context"),
            "must haves" | "musts" | "features" => Some("requirements"),
            "don'ts" | "limits" | "rules" => Some("constraints"),
            "done when" | "success" => Some("acceptance"),
            "testing" | "tests" | "proof" => Some("verification"),
            "output" | "outputs" => Some("deliverables"),
            "style" | "look" | "aesthetic" => Some("design"),
            _ => None,
        })
}

fn is_bullet(l: &str) -> bool {
    let t = l.trim_start();
    t.starts_with("- ")
        || t.starts_with("* ")
        || t.starts_with("• ")
        || t.split_once(". ").is_some_and(|(n, _)| {
            !n.is_empty() && n.len() <= 2 && n.chars().all(|c| c.is_ascii_digit())
        })
}

/// Splits freeform text into (section key, original text) chunks. Text is never rewritten.
pub fn sort_freeform(text: &str) -> Vec<(&'static str, String)> {
    let mut out: Vec<(&'static str, String)> = Vec::new();
    let mut first = true;
    for para in text.split("\n\n").map(str::trim).filter(|p| !p.is_empty()) {
        let lines: Vec<&str> = para.lines().collect();
        let mut forced = None;
        let mut body: Vec<&str> = Vec::new();
        for (i, l) in lines.iter().enumerate() {
            if i == 0
                && let Some(k) = heading_key(l)
            {
                forced = Some(k);
                continue;
            }
            body.push(l);
        }
        if body.is_empty() {
            continue;
        }
        let bullets = body.iter().filter(|l| is_bullet(l)).count();
        if let Some(k) = forced {
            out.push((k, body.join("\n")));
        } else if bullets >= 2 && bullets * 2 >= body.len() {
            // A list: keep it together under the section most of its items point to.
            let joined = body.join("\n");
            out.push((classify(&joined, first), joined));
        } else {
            out.push((classify(para, first), para.to_string()));
        }
        first = false;
    }
    out
}

/// Moves the freeform text into sections (appending; creating missing sections). Returns how many
/// chunks were placed. The freeform text is kept but excluded from the compiled prompt.
pub fn structure_freeform(doc: &mut PromptDoc) -> usize {
    let Some(text) = doc.current().map(|d| d.freeform.clone()) else {
        return 0;
    };
    let chunks = sort_freeform(&text);
    let mut new_sections = Vec::new();
    let already: Vec<String> = doc
        .current()
        .map(|d| d.sections.iter().map(|s| s.body.clone()).collect())
        .unwrap_or_default();
    for (key, chunk) in &chunks {
        if already.iter().any(|b| b.contains(chunk.trim())) {
            continue;
        }
        let exists = doc
            .current()
            .is_some_and(|d| d.sections.iter().any(|s| s.key == *key))
            || new_sections.iter().any(|s: &Section| s.key == *key);
        if !exists {
            let s = doc.section_from_spec(key);
            new_sections.push(s);
        }
    }
    let Some(d) = doc.current_mut() else { return 0 };
    for s in new_sections {
        insert_in_catalog_order(&mut d.sections, s);
    }
    let mut placed = 0;
    for (key, chunk) in &chunks {
        // Sorting again only moves what is new; text already in a section is not added twice.
        if d.sections.iter().any(|s| s.body.contains(chunk.trim())) {
            continue;
        }
        if let Some(s) = d.sections.iter_mut().find(|s| s.key == *key) {
            if !s.body.trim().is_empty() {
                s.body.push_str("\n\n");
            }
            s.body.push_str(chunk);
            s.skipped = false;
            s.collapsed = false;
            placed += 1;
        }
    }
    if !chunks.is_empty() {
        d.include_freeform = false;
    }
    placed
}

// ------------------------------------------------------------------ migration

/// Turns the old single brief (O·I·C·V) into the first draft. The old file is left untouched.
pub fn from_legacy_brief(b: &crate::brief_legacy::BriefDoc, refs: Vec<u64>, now: u64) -> PromptDoc {
    let mut doc = PromptDoc {
        recent_dirs: b.recent_dirs.clone(),
        ..Default::default()
    };
    let blank = [
        &b.title,
        &b.observation,
        &b.intent,
        &b.change,
        &b.verification,
    ]
    .iter()
    .all(|s| s.trim().is_empty())
        && b.pinned.is_empty();
    if blank {
        return doc;
    }
    let t = builtin_templates()
        .into_iter()
        .find(|t| t.id == "oicv")
        .expect("oicv template");
    doc.new_draft(&t, now);
    let d = doc.current_mut().expect("just created");
    d.title = b.title.clone();
    for s in d.sections.iter_mut() {
        s.body = match s.key.as_str() {
            "observation" => b.observation.clone(),
            "intent" => b.intent.clone(),
            "change" => b.change.clone(),
            "verification" => b.verification.clone(),
            _ => String::new(),
        };
    }
    d.pinned = b.pinned.clone();
    d.include_sketch = b.include_sketch;
    d.refs = refs;
    doc
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kb::{Kb, KbUser};

    fn tpl(id: &str) -> Template {
        builtin_templates()
            .into_iter()
            .find(|t| t.id == id)
            .unwrap()
    }

    #[test]
    fn templates_only_use_known_sections_and_full_app_has_all_twelve() {
        let all = builtin_templates();
        assert!(all.len() >= 11);
        assert_eq!(tpl("app").sections.len(), 12);
        let app = tpl("app");
        let keys: Vec<&str> = app.sections.iter().map(|s| s.key.as_str()).collect();
        assert_eq!(keys, FRAMEWORK);
        assert!(tpl("freeform").sections.is_empty());
        assert!(
            tpl("bug").sections.len() < 12,
            "templates carry only relevant sections"
        );
        for t in &all {
            for s in &t.sections {
                let sp = s.spec().unwrap();
                assert!(
                    !sp.explain.is_empty() && !sp.placeholder.is_empty() && !sp.example.is_empty()
                );
            }
        }
    }

    #[test]
    fn compile_skips_empty_and_skipped_sections_and_adds_nothing_unasked() {
        let mut doc = PromptDoc::default();
        doc.new_draft(&tpl("general"), 1);
        let kb = Kb::build(KbUser::default());
        let d = doc.current_mut().unwrap();
        d.title = "Shop".into();
        d.sections[0].body = "Let players buy upgrades.".into();
        d.sections[1].body = "Skipped text".into();
        d.sections[1].skipped = true;
        d.pinned
            .push(kb.entries[kb.find("juiciness").unwrap()].id.clone());
        let d = doc.current().unwrap();
        let md = compile(&CompileInput {
            draft: d,
            terms: d
                .pinned
                .iter()
                .filter_map(|id| kb.find(id))
                .map(|i| &kb.entries[i])
                .collect(),
            refs: vec![],
            sketch: None,
            sketch_notes: vec![],
            date: "2026-12-15".into(),
        });
        assert!(md.starts_with("# Shop\n\n## Objective\nLet players buy upgrades.\n"));
        assert!(!md.contains("Skipped text"));
        assert!(
            !md.contains("## Context") && !md.contains("## Requirements"),
            "empty sections omitted"
        );
        assert!(md.contains("**Juiciness**"));
        let words_written = 4 + 1;
        let md_words = md.split_whitespace().count();
        assert!(md_words < words_written + 40, "no padding: {md}");
    }

    #[test]
    fn freeform_is_sorted_without_rewriting() {
        let text = "I want a shop screen for upgrades between levels.\n\n\
                    Right now the shop is scenes/shop.tscn and uses the Economy autoload.\n\n\
                    Constraints:\n- no new plugins\n- keep 60 fps\n\n\
                    It's done when a player can buy an upgrade and sees it equipped.\n\n\
                    It should feel satisfying, like the Hades mirror.\n\n\
                    Don't change the save format.";
        let chunks = sort_freeform(text);
        let keys: Vec<&str> = chunks.iter().map(|c| c.0).collect();
        assert_eq!(
            keys,
            [
                "objective",
                "context",
                "constraints",
                "acceptance",
                "vision",
                "constraints"
            ],
            "{chunks:?}"
        );
        assert_eq!(
            chunks[2].1, "- no new plugins\n- keep 60 fps",
            "heading consumed, list kept verbatim"
        );

        let mut doc = PromptDoc::default();
        doc.new_draft(&tpl("feature"), 1);
        doc.current_mut().unwrap().freeform = text.into();
        assert_eq!(structure_freeform(&mut doc), 6);
        let d = doc.current().unwrap();
        let vision = d
            .sections
            .iter()
            .find(|s| s.key == "vision")
            .expect("missing section created");
        assert!(vision.body.contains("Hades mirror"));
        let pos = |k: &str| d.sections.iter().position(|s| s.key == k).unwrap();
        assert!(
            pos("vision") < pos("context") && pos("context") < pos("constraints"),
            "catalogue order kept"
        );
        assert!(
            d.sections
                .iter()
                .find(|s| s.key == "constraints")
                .unwrap()
                .body
                .contains("save format")
        );
        assert!(
            !d.include_freeform && d.freeform == text,
            "original kept, not double-compiled"
        );
        assert_eq!(
            d.words(),
            d.sections
                .iter()
                .map(|s| s.body.split_whitespace().count())
                .sum::<usize>(),
            "sorted text counted once"
        );
        // Sorting again after adding a line only moves the new line.
        doc.current_mut()
            .unwrap()
            .freeform
            .push_str("\n\nNever show ads in the shop.");
        assert_eq!(structure_freeform(&mut doc), 1);
        let d = doc.current().unwrap();
        let all: String = d
            .sections
            .iter()
            .map(|s| s.body.as_str())
            .collect::<Vec<_>>()
            .join("\n");
        assert_eq!(
            all.matches("I want a shop screen").count(),
            1,
            "no duplicates: {all}"
        );
        assert_eq!(all.matches("Never show ads").count(), 1);
    }

    #[test]
    fn applying_a_template_never_removes_text() {
        let mut doc = PromptDoc::default();
        doc.new_draft(&tpl("general"), 1);
        doc.current_mut().unwrap().sections[0].body = "Keep me".into();
        let added = doc.apply_template(&tpl("app"));
        let d = doc.current().unwrap();
        assert_eq!(added, 6);
        assert_eq!(d.sections.len(), 12);
        assert_eq!(d.sections[0].body, "Keep me");
        let keys: Vec<&str> = d.sections.iter().map(|s| s.key.as_str()).collect();
        assert_eq!(keys, FRAMEWORK);
        let uids: std::collections::HashSet<u64> = d.sections.iter().map(|s| s.uid).collect();
        assert_eq!(uids.len(), 12, "unique section ids");
    }

    #[test]
    fn legacy_brief_migrates_into_a_notebook_draft() {
        let b = crate::brief_legacy::BriefDoc {
            title: "Shop feel".into(),
            observation: "Equal weight.".into(),
            verification: "Screenshot".into(),
            pinned: vec!["juiciness".into()],
            include_sketch: true,
            recent_dirs: vec!["/tmp".into()],
            ..Default::default()
        };
        let doc = from_legacy_brief(&b, vec![3], 5);
        let d = doc.current().unwrap();
        assert_eq!(d.template, "Notebook brief (O·I·C·V)");
        assert_eq!(d.sections[0].body, "Equal weight.");
        assert_eq!(d.refs, vec![3]);
        assert_eq!(doc.recent_dirs, vec!["/tmp".to_string()]);
        assert!(
            from_legacy_brief(&Default::default(), vec![], 5)
                .drafts
                .is_empty()
        );
    }

    #[test]
    fn custom_template_copies_layout_not_text() {
        let mut doc = PromptDoc::default();
        doc.new_draft(&tpl("bug"), 1);
        let d = doc.current_mut().unwrap();
        d.sections[0].body = "secret".into();
        d.sections[0].title = "What broke".into();
        let t = template_from_draft(doc.current().unwrap(), " Crash triage ", "c1".into());
        assert_eq!(t.name, "Crash triage");
        assert!(t.custom && t.sections.iter().all(|s| s.body.is_empty()));
        assert_eq!(t.sections[0].title, "What broke");
    }
}
