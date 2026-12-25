use super::SignInStep;
use crate::{provider::AccountSignIn, shed_proto::Account};

const DEFAULT: &str = "default";

const WEEK: &str = "7d";

/// What the owner calls `provider`: `ChatGPT` for `codex`.
#[must_use]
pub fn label(provider: &str) -> String {
    let known = match provider {
        "codex" => "ChatGPT",
        "antigravity-acp" => "Antigravity",
        "copilot-365" => "Copilot",
        _ => "",
    };
    if !known.is_empty() {
        return known.to_owned();
    }
    let mut letters = provider.chars();
    letters.next().map_or_else(String::new, |first| {
        first.to_uppercase().chain(letters).collect()
    })
}

fn whose(a: &Account) -> Option<String> {
    let numbered = a.name.strip_prefix("account-");
    match (numbered, a.name.as_str()) {
        (None, name) if name != DEFAULT => Some(format!("{name} account")),
        (Some(n), _) => a.who.clone().or_else(|| Some(format!("account {n}"))),
        (None, _) => a.who.clone(),
    }
}

/// An account's line under its provider: `Signed in · work account · 15% of this week used`.
#[must_use]
pub fn about(a: &Account, state: AccountSignIn) -> String {
    let (said, on) = match state {
        AccountSignIn::Ready => ("Signed in", true),
        AccountSignIn::Limited => ("Signed in · limit reached", true),
        AccountSignIn::Drifted => ("Needs a new sign-in", false),
        AccountSignIn::SignedOut if a.who.is_some() => ("Signed out", false),
        AccountSignIn::SignedOut => ("Not signed in", false),
    };
    let mut windows = a.usage.iter().flat_map(|u| &u.windows);
    let week = windows.rfind(|w| on && w.id == WEEK);
    let used = week.map(|w| format!("{}% of this week used", w.used_pct));
    let parts = [Some(said.to_owned()), whose(a), used];
    parts.into_iter().flatten().collect::<Vec<_>>().join(" · ")
}

/// What to do when `provider`'s sign-in shows no page or code.
#[must_use]
pub fn stuck(provider: &str) -> String {
    let name = label(provider);
    if provider == "codex" {
        return format!(
            "{name} gave no code. Turn on device code sign-in in {name}’s security settings, then try again."
        );
    }
    format!(
        "Cooee couldn’t find the sign-in page. Try again. If it happens again, sign in to {name} on the Mini itself."
    )
}

/// What the card of `provider`'s sign-in tells the owner at `step`.
#[must_use]
pub fn says(provider: &str, step: SignInStep) -> String {
    match step {
        SignInStep::None | SignInStep::Done | SignInStep::Failed => String::new(),
        SignInStep::Starting => "Getting the sign-in page…".to_owned(),
        SignInStep::EnterCode => {
            "Open the page on this device and enter this code. This card closes by itself when you’re done.".to_owned()
        }
        SignInStep::PasteCode => {
            "1. Open the page and sign in.\n2. Copy the code it shows.\n3. Paste it here.".to_owned()
        }
        SignInStep::PasteAddress => {
            "1. Open the page and sign in.\n2. The last page won’t open. Copy its address.\n3. Paste it here.".to_owned()
        }
        SignInStep::Checking => "Checking the sign-in…".to_owned(),
        SignInStep::Unclear => stuck(provider),
    }
}

/// What signing out of `account` of `provider` does to the `bots` that use it.
#[must_use]
pub fn sign_out_says(provider: &str, account: &str, bots: &[String]) -> String {
    let who = match bots {
        [] => "No bot needs this account.".to_owned(),
        [one] => format!("{one} uses this account and can’t work until you sign in again."),
        [first @ .., last] => format!(
            "{} and {last} use this account and can’t work until you sign in again.",
            first.join(", ")
        ),
    };
    if account == DEFAULT {
        let name = label(provider);
        return format!("{who} It also signs you out of {name} on the Mini itself.");
    }
    who
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shed_proto::{Usage, Window};

    fn account(name: &str, who: Option<&str>, windows: &[(&str, u32)]) -> Account {
        let window = |(id, used_pct): &(&str, u32)| Window {
            id: (*id).to_owned(),
            used_pct: *used_pct,
            resets_at: None,
        };
        Account {
            provider: "claude".to_owned(),
            name: name.to_owned(),
            who: who.map(str::to_owned),
            usage: Some(Usage {
                windows: windows.iter().map(window).collect(),
                read_at: 1,
                extra: None,
            }),
            ..Account::default()
        }
    }

    #[test]
    fn a_line_says_the_state_the_account_and_the_weeks_use() {
        use AccountSignIn::{Drifted, Limited, Ready, SignedOut};
        let both = [("5h", 40), ("7d", 15)];
        let cases = [
            (
                account("work", Some("a@b.example"), &both),
                Ready,
                "Signed in · work account · 15% of this week used",
            ),
            (
                account("work", None, &[]),
                Ready,
                "Signed in · work account",
            ),
            (
                account("default", None, &[("7d", 100)]),
                Limited,
                "Signed in · limit reached · 100% of this week used",
            ),
            (
                account("account-2", Some("a@b.example"), &[("5h", 3)]),
                Ready,
                "Signed in · a@b.example",
            ),
            (
                account("account-2", None, &both),
                SignedOut,
                "Not signed in · account 2",
            ),
            (
                account("default", Some("a@b.example"), &both),
                SignedOut,
                "Signed out · a@b.example",
            ),
            (
                account("default", None, &both),
                Drifted,
                "Needs a new sign-in",
            ),
        ];
        for (a, state, want) in cases {
            assert_eq!(about(&a, state), want);
        }
    }

    #[test]
    fn a_provider_has_the_name_the_owner_knows() {
        let names = ["claude", "codex", "gemini", "antigravity-acp", ""].map(label);
        assert_eq!(names, ["Claude", "ChatGPT", "Gemini", "Antigravity", ""]);
    }

    #[test]
    fn signing_out_names_the_bots_and_says_when_the_mini_itself_is_signed_out() {
        let bots = ["Chief", "Planner", "Writer"].map(str::to_owned);
        let says = |n: usize| sign_out_says("claude", "work", &bots[..n]);
        assert_eq!(says(0), "No bot needs this account.");
        assert_eq!(
            says(1),
            "Chief uses this account and can’t work until you sign in again."
        );
        assert_eq!(
            says(3),
            "Chief, Planner and Writer use this account and can’t work until you sign in again."
        );
        assert_eq!(
            sign_out_says("codex", "default", &[]),
            "No bot needs this account. It also signs you out of ChatGPT on the Mini itself."
        );
    }

    #[test]
    fn a_screen_that_is_not_understood_says_what_to_do_next() {
        assert!(says("codex", SignInStep::Unclear).contains("device code sign-in"));
        assert!(says("claude", SignInStep::Unclear).contains("on the Mini itself"));
        assert_eq!(says("claude", SignInStep::Done), "");
    }
}
