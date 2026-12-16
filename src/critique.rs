//! Local, explainable prompt critique. Pure rules — no model, no network — so it is instant,
//! deterministic and works offline. Findings teach: each says why it matters and how to fix it.
use crate::prompt::Draft;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Severity {
    Important,
    Suggestion,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Finding {
    pub severity: Severity,
    /// Short category label, e.g. "Ambiguity".
    pub category: &'static str,
    pub title: String,
    /// Section the finding points at (uid), if any.
    pub section: Option<u64>,
    pub excerpt: String,
    pub why: String,
    pub how: String,
    /// Dictionary query for precise alternatives.
    pub terms: Option<String>,
}

pub struct Context {
    pub refs_attached: usize,
    pub refs_without_notes: usize,
}

struct Vague {
    word: &'static str,
    how: &'static str,
    terms: &'static str,
    measurable: bool,
}

const VAGUE: &[Vague] = &[
    Vague {
        word: "clean",
        how: "Name what makes it clean: less visual noise, more whitespace, fewer competing colours.",
        terms: "visual noise whitespace",
        measurable: false,
    },
    Vague {
        word: "modern",
        how: "\"Modern\" dates fast and means something different to everyone. Point at a reference or name the traits (flat, generous spacing, one accent colour).",
        terms: "flat design minimalism",
        measurable: false,
    },
    Vague {
        word: "sleek",
        how: "Describe the traits you mean: thin borders, restrained colour, smooth motion?",
        terms: "minimalism easing",
        measurable: false,
    },
    Vague {
        word: "pop",
        how: "Say what should stand out and against what: stronger contrast, size, or a single accent colour on the primary action.",
        terms: "visual hierarchy contrast emphasis",
        measurable: false,
    },
    Vague {
        word: "intuitive",
        how: "Describe the behaviour you expect: what a first-time user should understand without help, and how fast.",
        terms: "affordance discoverability signifier",
        measurable: false,
    },
    Vague {
        word: "user-friendly",
        how: "Name the friction to remove: fewer steps, clearer labels, forgiving errors?",
        terms: "friction cognitive load",
        measurable: false,
    },
    Vague {
        word: "nice",
        how: "Replace \"nice\" with the property you want to see or feel.",
        terms: "",
        measurable: false,
    },
    Vague {
        word: "better",
        how: "Better how? Name the dimension (clearer, faster, calmer) and the before/after.",
        terms: "",
        measurable: false,
    },
    Vague {
        word: "good",
        how: "Say what \"good\" looks like here, ideally as something checkable.",
        terms: "",
        measurable: false,
    },
    Vague {
        word: "polished",
        how: "Polish is many small things: name the ones you care about (alignment, transitions, empty states).",
        terms: "juiciness microinteraction empty state",
        measurable: false,
    },
    Vague {
        word: "smooth",
        how: "Smooth as in frame rate, easing, or no layout jumps? Name it, ideally with a number.",
        terms: "easing frame rate layout shift",
        measurable: true,
    },
    Vague {
        word: "snappy",
        how: "Give a response-time target, e.g. \"feedback within 100 ms\".",
        terms: "latency feedback",
        measurable: true,
    },
    Vague {
        word: "fast",
        how: "Give a number and a condition: \"opens in under 200 ms on this laptop\".",
        terms: "latency performance budget",
        measurable: true,
    },
    Vague {
        word: "quick",
        how: "Give a number and a condition so speed can be checked.",
        terms: "latency",
        measurable: true,
    },
    Vague {
        word: "lightweight",
        how: "Lightweight in what — memory, download size, dependencies? Give a budget.",
        terms: "performance budget",
        measurable: true,
    },
    Vague {
        word: "responsive",
        how: "Responsive layout (screen sizes) or responsive input (latency)? Say which, with a target.",
        terms: "responsive design latency",
        measurable: true,
    },
    Vague {
        word: "fun",
        how: "Name the moment-to-moment feeling or mechanic that should be fun.",
        terms: "game feel juiciness core loop",
        measurable: false,
    },
    Vague {
        word: "engaging",
        how: "What should make people stay: progression, feedback, curiosity?",
        terms: "core loop feedback",
        measurable: false,
    },
    Vague {
        word: "simple",
        how: "Simple for whom, in what way: fewer options, fewer steps, plainer look?",
        terms: "progressive disclosure cognitive load",
        measurable: false,
    },
    Vague {
        word: "stuff",
        how: "List the actual things.",
        terms: "",
        measurable: false,
    },
    Vague {
        word: "things",
        how: "List the actual things.",
        terms: "",
        measurable: false,
    },
    Vague {
        word: "etc",
        how: "\"Etc.\" asks the agent to guess the rest of the list. Finish the list or say \"for example\".",
        terms: "",
        measurable: false,
    },
    Vague {
        word: "somehow",
        how: "If you have a preferred approach, name it; if not, say the agent may choose.",
        terms: "",
        measurable: false,
    },
    Vague {
        word: "properly",
        how: "Define \"properly\": which behaviour, which edge cases?",
        terms: "",
        measurable: false,
    },
];

const HEDGES: &[&str] = &[
    "maybe",
    "possibly",
    "if possible",
    "try to",
    "ideally",
    "perhaps",
    "might want",
    "could also",
    "kind of",
    "sort of",
];

// "without" is left out on purpose: "works without network" is a condition, not a prohibition.
const NEGATIONS: &[&str] = &[
    "don't",
    "do not",
    "never",
    "must not",
    "mustn't",
    "should not",
    "shouldn't",
    "avoid",
    "no ",
];

const COMPETING: &[(&str, &[&str])] = &[
    (
        "minimal",
        &[
            "feature-rich",
            "every feature",
            "lots of features",
            "all the features",
            "packed with",
        ],
    ),
    (
        "offline",
        &["cloud", "online-only", "requires internet", "server-side"],
    ),
    (
        "simple",
        &["comprehensive", "advanced options", "every option"],
    ),
    ("quick", &["thorough", "exhaustive", "comprehensive"]),
    (
        "no new dependencies",
        &["add a library", "use a framework", "install"],
    ),
];

const STOP: &[&str] = &[
    "the", "a", "an", "and", "or", "to", "of", "in", "on", "for", "with", "it", "is", "be", "that",
    "this", "any", "use", "using", "make", "should", "must", "need", "have", "will", "from",
    "into", "your", "you", "can", "more", "less", "new", "all", "keep", "also",
];

fn words(s: &str) -> usize {
    s.split_whitespace().count()
}

fn sentences(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    for line in text.lines() {
        let mut cur = String::new();
        for ch in line.chars() {
            cur.push(ch);
            if matches!(ch, '.' | '!' | '?') {
                let t = cur.trim().to_string();
                if !t.is_empty() {
                    out.push(t);
                }
                cur.clear();
            }
        }
        let t = cur
            .trim()
            .trim_start_matches(['-', '*', '•'])
            .trim()
            .to_string();
        if !t.is_empty() {
            out.push(t);
        }
    }
    out
}

fn has_word(hay: &str, w: &str) -> bool {
    let h = hay.to_lowercase();
    let mut start = 0;
    while let Some(i) = h[start..].find(w) {
        let a = start + i;
        let b = a + w.len();
        let before_ok = a == 0 || !h[..a].chars().last().is_some_and(|c| c.is_alphanumeric());
        let after_ok = b >= h.len()
            || !h[b..]
                .chars()
                .next()
                .is_some_and(|c| c.is_alphanumeric() || c == '-');
        if before_ok && after_ok {
            return true;
        }
        start = b;
    }
    false
}

fn quote(s: &str) -> String {
    let t: String = s.trim().chars().take(140).collect();
    if s.trim().chars().count() > 140 {
        format!("{t}…")
    } else {
        t
    }
}

fn content_words(s: &str) -> Vec<String> {
    s.to_lowercase()
        .split(|c: char| !c.is_alphanumeric() && c != '-')
        .filter(|w| w.len() >= 4 && !STOP.contains(w))
        .map(str::to_string)
        .collect()
}

/// Runs every local check. Results are ordered: important first, then by position in the prompt.
pub fn critique(d: &Draft, ctx: &Context) -> Vec<Finding> {
    let mut f = Vec::new();
    let used: Vec<_> = d.sections.iter().filter(|s| s.used()).collect();
    let freeform_counts = d.include_freeform && !d.freeform.trim().is_empty();
    // (section uid, text) pairs that make up the prompt.
    let mut parts: Vec<(Option<u64>, &str)> = used
        .iter()
        .map(|s| (Some(s.uid), s.body.as_str()))
        .collect();
    if freeform_counts {
        parts.push((None, d.freeform.as_str()));
    }
    let all: String = parts.iter().map(|p| p.1).collect::<Vec<_>>().join("\n\n");
    let all_l = all.to_lowercase();
    let total = words(&all);
    if total < 4 {
        return vec![Finding {
            severity: Severity::Suggestion,
            category: "Getting started",
            title: "Nothing to check yet".into(),
            section: None,
            excerpt: String::new(),
            why: "The checks need a few sentences to work with.".into(),
            how: "Write freely first (Write view), or fill the first section. Come back here when there is a draft.".into(),
            terms: None,
        }];
    }
    let present = |key: &str| d.sections.iter().find(|s| s.key == key && !s.skipped);
    let filled = |key: &str| d.sections.iter().any(|s| s.key == key && s.used());
    let mentions = |ws: &[&str]| ws.iter().any(|w| all_l.contains(w));

    // --- missing pieces
    let has_goal = filled("objective")
        || filled("change")
        || filled("intent")
        || mentions(&[
            "i want",
            "goal",
            "need to",
            "build",
            "create",
            "add ",
            "fix",
            "make ",
            "implement",
            "improve",
        ]);
    if !has_goal {
        f.push(Finding {
            severity: Severity::Important,
            category: "Missing context",
            title: "No clear objective".into(),
            section: present("objective").map(|s| s.uid),
            excerpt: String::new(),
            why: "Without a stated goal the agent optimises for whatever it guesses you want, and can't make sensible trade-offs.".into(),
            how: "Add one sentence that starts with the outcome: \"Players can …\", \"The page should …\".".into(),
            terms: None,
        });
    } else if let Some(s) = present("objective").filter(|s| !s.filled()) {
        f.push(Finding {
            severity: Severity::Suggestion,
            category: "Missing context",
            title: "Objective section is empty".into(),
            section: Some(s.uid),
            excerpt: String::new(),
            why: "The goal is implied elsewhere, but agents weigh an explicit objective most when instructions conflict.".into(),
            how: "Lift your goal into the Objective section in one sentence.".into(),
            terms: None,
        });
    }
    let has_acceptance = filled("acceptance")
        || mentions(&[
            "done when",
            "success",
            "should be able to",
            "acceptance",
            "is done",
            "it works when",
            "finished when",
        ]);
    if !has_acceptance {
        f.push(Finding {
            severity: if total >= 40 || present("acceptance").is_some() { Severity::Important } else { Severity::Suggestion },
            category: "Acceptance criteria",
            title: "No definition of done".into(),
            section: present("acceptance").map(|s| s.uid),
            excerpt: String::new(),
            why: "Without a finish line the agent decides when it's \"done\" — usually earlier or later than you would.".into(),
            how: "List two or three observable outcomes: \"It's done when a player with 50 coins can buy …\".".into(),
            terms: None,
        });
    }
    let has_verification = filled("verification")
        || mentions(&[
            "test",
            "screenshot",
            "verify",
            "benchmark",
            "measure",
            "prove",
            "recording",
            "evidence",
        ]);
    if !has_verification {
        f.push(Finding {
            severity: if present("verification").is_some() && total >= 60 { Severity::Important } else { Severity::Suggestion },
            category: "Acceptance criteria",
            title: "No way to verify".into(),
            section: present("verification").map(|s| s.uid),
            excerpt: String::new(),
            why: "If you don't ask for evidence you get \"this should work\". Proof is cheaper to ask for than to chase later.".into(),
            how: "Ask for something checkable: tests to run, screenshots of specific states, or a measurement.".into(),
            terms: None,
        });
    }
    if let Some(s) = present("context").filter(|s| !s.filled()) {
        f.push(Finding {
            severity: if total < 80 { Severity::Important } else { Severity::Suggestion },
            category: "Missing context",
            title: "Context is empty".into(),
            section: Some(s.uid),
            excerpt: String::new(),
            why: "The agent can't see your screen, project or history. Missing context is the most common cause of confident wrong answers.".into(),
            how: "Say what exists today, where it lives (files, scenes, URLs) and who it is for.".into(),
            terms: None,
        });
    } else if present("context").is_none() && !freeform_counts && total < 40 {
        f.push(Finding {
            severity: Severity::Suggestion,
            category: "Missing context",
            title: "Very little context".into(),
            section: None,
            excerpt: String::new(),
            why: "Short prompts force the agent to fill gaps with defaults.".into(),
            how: "Add a Context section: current state, relevant files, audience.".into(),
            terms: None,
        });
    }
    let creative_keys = ["vision", "design", "references", "intent"];
    let creative_present: Vec<_> = d
        .sections
        .iter()
        .filter(|s| creative_keys.contains(&s.key.as_str()) && !s.skipped)
        .collect();
    if !creative_present.is_empty()
        && creative_present.iter().all(|s| !s.filled())
        && ctx.refs_attached == 0
    {
        f.push(Finding {
            severity: Severity::Important,
            category: "Creative direction",
            title: "No creative direction".into(),
            section: Some(creative_present[0].uid),
            excerpt: String::new(),
            why: "With no vision, references or design principles the agent falls back to generic defaults — the \"AI look\".".into(),
            how: "Describe how it should feel, attach one or two references from the board, or name two design principles.".into(),
            terms: Some("visual hierarchy".into()),
        });
    }
    if ctx.refs_without_notes > 0 {
        f.push(Finding {
            severity: Severity::Suggestion,
            category: "Creative direction",
            title: format!("{} reference(s) without borrow/avoid notes", ctx.refs_without_notes),
            section: None,
            excerpt: String::new(),
            why: "An image alone invites copying the wrong thing — the colours instead of the layout, the art instead of the feedback.".into(),
            how: "On the board, press Enter on the reference and say what to borrow and what to avoid.".into(),
            terms: None,
        });
    }

    // --- wording
    let mut seen_vague = 0;
    for v in VAGUE {
        if seen_vague >= 6 {
            break;
        }
        let Some((uid, sentence)) = parts.iter().find_map(|(uid, text)| {
            sentences(text)
                .into_iter()
                .find(|s| has_word(s, v.word))
                .map(|s| (*uid, s))
        }) else {
            continue;
        };
        if v.measurable && sentence.chars().any(|c| c.is_ascii_digit()) {
            continue;
        }
        seen_vague += 1;
        f.push(Finding {
            severity: Severity::Suggestion,
            category: if v.measurable { "Unmeasurable" } else { "Imprecise terminology" },
            title: format!("\"{}\" is open to interpretation", v.word),
            section: uid,
            excerpt: format!("“{}”", quote(&sentence)),
            why: if v.measurable {
                "Without a number the agent can't tell when it's fast enough, and neither can you.".into()
            } else {
                format!("\"{}\" means something different to everyone; the agent will pick its own default.", v.word)
            },
            how: v.how.into(),
            terms: (!v.terms.is_empty()).then(|| v.terms.to_string()),
        });
    }
    let hedges: Vec<(Option<u64>, String)> = parts
        .iter()
        .flat_map(|(uid, text)| {
            sentences(text)
                .into_iter()
                .filter(|s| HEDGES.iter().any(|h| has_word(s, h)))
                .map(move |s| (*uid, s))
        })
        .collect();
    if let Some((uid, s)) = hedges.first() {
        f.push(Finding {
            severity: Severity::Suggestion,
            category: "Ambiguity",
            title: if hedges.len() > 1 { format!("{} hedged instructions", hedges.len()) } else { "Hedged instruction".into() },
            section: *uid,
            excerpt: format!("“{}”", quote(s)),
            why: "\"Maybe\", \"try to\", \"if possible\" leave the priority open. Agents treat hedges inconsistently: sometimes as musts, sometimes as noise.".into(),
            how: "Decide: is it required, optional, or out? Write \"Optional:\" in front of nice-to-haves.".into(),
            terms: None,
        });
    }
    for s in used.iter() {
        let start = s.body.trim_start().to_lowercase();
        if [
            "it ", "this ", "that ", "they ", "fix it", "do it", "same as",
        ]
        .iter()
        .any(|p| start.starts_with(p))
        {
            f.push(Finding {
                severity: Severity::Suggestion,
                category: "Ambiguity",
                title: format!("Unclear reference in {}", s.title),
                section: Some(s.uid),
                excerpt: format!("“{}”", quote(s.body.lines().next().unwrap_or(""))),
                why: "Sections are read on their own. \"It\" or \"this\" at the start has nothing to point to.".into(),
                how: "Name the thing: \"The shop's buy button …\" instead of \"It …\".".into(),
                terms: None,
            });
            break;
        }
    }

    // --- contradictions
    let all_sentences: Vec<(Option<u64>, String)> = parts
        .iter()
        .flat_map(|(uid, text)| sentences(text).into_iter().map(move |s| (*uid, s)))
        .collect();
    let mut contradiction = None;
    'outer: for (uid_n, neg) in &all_sentences {
        let nl = neg.to_lowercase();
        let Some(pos_neg) = NEGATIONS
            .iter()
            .filter_map(|n| nl.find(n).map(|i| i + n.len()))
            .min()
        else {
            continue;
        };
        let Some(object) = content_words(&nl[pos_neg..]).into_iter().next() else {
            continue;
        };
        for (_, pos) in &all_sentences {
            let pl = pos.to_lowercase();
            if pos == neg || NEGATIONS.iter().any(|n| pl.contains(n)) {
                continue;
            }
            let demands = [
                "must", "should", "always", "need", "add ", "use ", "include", "require",
            ]
            .iter()
            .any(|w| pl.contains(w));
            if demands && content_words(&pl).contains(&object) {
                contradiction = Some((*uid_n, format!("“{}”  vs  “{}”", quote(pos), quote(neg))));
                break 'outer;
            }
        }
    }
    if let Some((uid, ex)) = contradiction {
        f.push(Finding {
            severity: Severity::Important,
            category: "Contradiction",
            title: "Possible contradiction".into(),
            section: uid,
            excerpt: ex,
            why: "When two instructions disagree the agent silently picks one — often not the one you meant.".into(),
            how: "Keep one, or state which wins and when (\"No new dependencies, except a JSON parser if needed\").".into(),
            terms: None,
        });
    }
    for (a, bs) in COMPETING {
        if has_word(&all_l, a)
            && let Some(b) = bs.iter().find(|b| all_l.contains(*b))
        {
            f.push(Finding {
                severity: Severity::Suggestion,
                category: "Contradiction",
                title: format!("Competing priorities: \"{a}\" and \"{b}\""),
                section: None,
                excerpt: String::new(),
                why: "Both can be reasonable, but the agent needs to know which wins when they collide.".into(),
                how: "Rank them: \"Minimal first; add features only if they keep the main screen uncluttered.\"".into(),
                terms: None,
            });
            break;
        }
    }

    // --- complexity
    if let Some((uid, s)) = all_sentences.iter().find(|(_, s)| words(s) > 45) {
        f.push(Finding {
            severity: Severity::Suggestion,
            category: "Unnecessary complexity",
            title: "Very long sentence".into(),
            section: *uid,
            excerpt: format!("“{}”", quote(s)),
            why: "Long sentences hide several instructions in one; agents tend to act on the first and drop the rest.".into(),
            how: "Split it: one instruction per sentence or bullet.".into(),
            terms: None,
        });
    }
    let mut norm: Vec<String> = all_sentences
        .iter()
        .map(|(_, s)| {
            s.to_lowercase()
                .chars()
                .filter(|c| c.is_alphanumeric() || *c == ' ')
                .collect::<String>()
        })
        .filter(|s| words(s) >= 4)
        .collect();
    let before = norm.len();
    norm.sort();
    norm.dedup();
    if norm.len() < before {
        f.push(Finding {
            severity: Severity::Suggestion,
            category: "Unnecessary complexity",
            title: "Repeated instruction".into(),
            section: None,
            excerpt: String::new(),
            why: "Repetition reads as extra emphasis and skews priorities, and it costs context."
                .into(),
            how: "Keep each instruction once, in the section where it belongs.".into(),
            terms: None,
        });
    }
    if let Some(r) = d
        .sections
        .iter()
        .find(|s| s.key == "requirements" && s.used())
        && r.body.lines().filter(|l| !l.trim().is_empty()).count() > 15
    {
        f.push(Finding {
            severity: Severity::Suggestion,
            category: "Unnecessary complexity",
            title: "Many requirements".into(),
            section: Some(r.uid),
            excerpt: String::new(),
            why: "When everything is a must, nothing is. Long lists dilute the few that really matter.".into(),
            how: "Mark the true musts; move the rest under \"Nice to have\" or cut them.".into(),
            terms: None,
        });
    }
    if total > 1500 {
        f.push(Finding {
            severity: Severity::Suggestion,
            category: "Unnecessary complexity",
            title: format!("Long prompt ({total} words)"),
            section: None,
            excerpt: String::new(),
            why: "Every extra paragraph competes for the agent's attention with the ones that matter.".into(),
            how: "Cut background the agent can read from files itself; link to it instead.".into(),
            terms: None,
        });
    }
    if total > 200
        && !filled("autonomy")
        && !mentions(&[
            "you decide",
            "ask me",
            "your call",
            "feel free",
            "up to you",
            "your judgement",
            "your judgment",
        ])
    {
        f.push(Finding {
            severity: Severity::Suggestion,
            category: "Creative direction",
            title: "Autonomy not stated".into(),
            section: present("autonomy").map(|s| s.uid),
            excerpt: String::new(),
            why: "On bigger tasks the agent will hit decisions you didn't cover. Without guidance it either stops to ask or guesses.".into(),
            how: "Say what it may decide alone and what needs your sign-off.".into(),
            terms: None,
        });
    }

    let order = |uid: Option<u64>| {
        uid.and_then(|u| d.sections.iter().position(|s| s.uid == u))
            .unwrap_or(usize::MAX)
    };
    f.sort_by_key(|x| (x.severity, order(x.section)));
    f
}

/// A request the user can paste into their own agent for a deeper (AI) review. Optional; QuickT
/// itself never calls a model.
pub fn review_request(compiled: &str) -> String {
    format!(
        "Act as a prompt-writing coach. Review the prompt below. Do not rewrite it.\n\
         List the five most important weaknesses — ambiguity, missing context, unclear creative direction, \
         contradictions, missing acceptance criteria, unnecessary complexity or imprecise terminology. \
         For each: quote the text, explain why it matters, and suggest how I could phrase it myself.\n\n\
         ---\n\n{compiled}"
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::prompt::{PromptDoc, builtin_templates};

    fn draft(template: &str, fill: &[(&str, &str)]) -> Draft {
        let t = builtin_templates()
            .into_iter()
            .find(|t| t.id == template)
            .unwrap();
        let mut doc = PromptDoc::default();
        doc.new_draft(&t, 1);
        let d = doc.current_mut().unwrap();
        for (k, v) in fill {
            d.sections.iter_mut().find(|s| s.key == *k).unwrap().body = (*v).into();
        }
        d.clone()
    }
    const CTX: Context = Context {
        refs_attached: 0,
        refs_without_notes: 0,
    };
    fn titles(f: &[Finding]) -> Vec<String> {
        f.iter().map(|x| x.title.clone()).collect()
    }

    #[test]
    fn flags_missing_acceptance_and_vague_words() {
        let d = draft(
            "uiux",
            &[
                ("objective", "Make the shop look clean and modern."),
                ("observation", "All buttons look the same."),
            ],
        );
        let f = critique(&d, &CTX);
        let t = titles(&f);
        assert!(t.iter().any(|x| x == "No definition of done"), "{t:?}");
        assert!(t.iter().any(|x| x.contains("\"clean\"")), "{t:?}");
        assert!(t.iter().any(|x| x.contains("\"modern\"")), "{t:?}");
        assert!(t.iter().any(|x| x == "No creative direction"), "{t:?}");
        assert_eq!(f[0].severity, Severity::Important, "important first");
        let clean = f.iter().find(|x| x.title.contains("clean")).unwrap();
        assert!(clean.terms.is_some() && !clean.why.is_empty() && !clean.how.is_empty());
    }

    #[test]
    fn a_complete_prompt_gets_few_findings() {
        let d = draft(
            "general",
            &[
                (
                    "objective",
                    "Add CSV export to the reports page so managers can open data in a spreadsheet.",
                ),
                (
                    "context",
                    "Rust backend in src/reports.rs; the page lists rows from the orders table.",
                ),
                (
                    "requirements",
                    "- Export the rows currently filtered\n- Include a header row",
                ),
                ("constraints", "No new dependencies."),
                (
                    "acceptance",
                    "Done when the downloaded file opens in LibreOffice with the same rows as the page.",
                ),
                (
                    "verification",
                    "Add a unit test for the CSV writer and attach a screenshot of the opened file.",
                ),
            ],
        );
        let f = critique(&d, &CTX);
        assert!(
            f.iter().all(|x| x.severity == Severity::Suggestion),
            "{:?}",
            titles(&f)
        );
        assert!(f.len() <= 1, "{:?}", titles(&f));
    }

    #[test]
    fn numbers_silence_unmeasurable_and_detects_contradiction() {
        let d = draft(
            "general",
            &[
                ("objective", "Make startup fast: under 200 ms."),
                ("requirements", "Must use the charting library for graphs."),
                ("constraints", "Never use a charting library."),
            ],
        );
        let f = critique(&d, &CTX);
        let t = titles(&f);
        assert!(!t.iter().any(|x| x.contains("\"fast\"")), "{t:?}");
        assert!(t.iter().any(|x| x == "Possible contradiction"), "{t:?}");
        let c = f
            .iter()
            .find(|x| x.title == "Possible contradiction")
            .unwrap();
        assert!(
            !c.excerpt.contains("\"\""),
            "no doubled quotes: {}",
            c.excerpt
        );
        // A condition ("without network") next to an unrelated "should" is not a contradiction.
        let ok = draft(
            "general",
            &[(
                "requirements",
                "It must work without network. The footer should show network status.",
            )],
        );
        assert!(
            !titles(&critique(&ok, &CTX))
                .iter()
                .any(|x| x == "Possible contradiction")
        );
    }

    #[test]
    fn skipped_sections_are_respected_and_empty_draft_is_gentle() {
        let mut d = draft(
            "general",
            &[(
                "objective",
                "Build a tiny todo app with local storage for my own use.",
            )],
        );
        for s in d.sections.iter_mut().filter(|s| s.key != "objective") {
            s.skipped = true;
        }
        let t = titles(&critique(&d, &CTX));
        assert!(!t.iter().any(|x| x == "Context is empty"), "{t:?}");
        let empty = draft("general", &[]);
        assert_eq!(
            titles(&critique(&empty, &CTX)),
            vec!["Nothing to check yet"]
        );
    }

    #[test]
    fn whole_word_matching() {
        assert!(has_word("make it pop.", "pop"));
        assert!(!has_word("a popular choice", "pop"));
        assert!(!has_word("fasten", "fast"));
    }
}
