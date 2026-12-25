mod words;

use std::fmt;

use serde::{Deserialize, Serialize};

pub use words::{about, label, says, sign_out_says, stuck};

/// Where a sign-in stands, and so what its card shows.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum SignInStep {
    #[default]
    None,
    Starting,
    EnterCode,
    PasteCode,
    PasteAddress,
    Checking,
    Unclear,
    Done,
    Failed,
}

impl SignInStep {
    /// A view of this step with nothing else to show.
    #[must_use]
    pub fn into_view(self) -> View {
        View {
            step: self,
            ..View::default()
        }
    }
}

/// A provider's sign-in, as `GET /logins/{provider}` answers it.
#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct View {
    /// Where it stands.
    pub step: SignInStep,
    /// The provider's sign-in page.
    pub link: Option<String>,
    /// The code the page asks for.
    pub code: Option<String>,
    /// Why it failed, or why the last code was refused.
    pub why: Option<String>,
}

impl fmt::Debug for View {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("View")
            .field("step", &self.step)
            .field("why", &self.why)
            .finish_non_exhaustive()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_views_debug_text_holds_neither_its_link_nor_its_code() {
        let view = View {
            step: SignInStep::EnterCode,
            link: Some("https://auth.example/device?state=s1".to_owned()),
            code: Some("KMRT-28VX".to_owned()),
            why: None,
        };
        let shown = format!("{view:?}");
        assert!(shown.contains("EnterCode"), "{shown}");
        assert!(!shown.contains("KMRT") && !shown.contains("auth.example"));
        let wire = serde_json::to_string(&view).unwrap();
        assert!(wire.contains("\"enter-code\""), "{wire}");
        assert_eq!(serde_json::from_str::<View>(&wire).unwrap(), view);
    }
}
