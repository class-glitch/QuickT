//! The pre-Prompt-Architect brief (brief.json). Kept only so existing data migrates into the
//! first prompt draft; the file itself is never modified.
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct BriefDoc {
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub observation: String,
    #[serde(default)]
    pub intent: String,
    #[serde(default)]
    pub change: String,
    #[serde(default)]
    pub verification: String,
    #[serde(default)]
    pub pinned: Vec<String>,
    #[serde(default = "yes")]
    pub include_sketch: bool,
    #[serde(default)]
    pub recent_dirs: Vec<String>,
}
fn yes() -> bool {
    true
}
