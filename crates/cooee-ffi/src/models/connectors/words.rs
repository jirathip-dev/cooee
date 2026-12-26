use super::choice::signed_in;
use super::{ConnectorAccountInfo, ConnectorInfo};

const MAIN: &str = "default";

/// A connector's row in Settings.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct ConnectorLine {
    pub about: String,
    /// The account its `Sign in` button signs in; none: every account is signed in.
    pub sign_in: Option<String>,
}

pub(super) fn titled(name: &str) -> String {
    let words = name.replace(['_', '-'], " ");
    let mut letters = words.chars();
    letters.next().map_or_else(String::new, |first| {
        first.to_uppercase().chain(letters).collect()
    })
}

pub(super) fn asks(account: Option<&str>, when: &str) -> String {
    let named = account.filter(|a| *a != MAIN).map(titled);
    match (named, when) {
        (Some(name), "") => name,
        (Some(name), when) => format!("{name} · asks {when}"),
        (None, "") => "Only reads".to_owned(),
        (None, when) => format!("Asks {when}"),
    }
}

/// What `connector`'s row in Settings says: its accounts, or that one is signed out.
#[uniffi::export]
#[must_use]
pub fn connector_line(connector: &ConnectorInfo) -> ConnectorLine {
    let out = |a: &&ConnectorAccountInfo| !signed_in(connector, &a.name);
    let all = &connector.accounts;
    let (about, sign_in) = match (all.as_slice(), all.iter().find(out)) {
        _ if connector.auth == "none" => ("Ready".to_owned(), None),
        ([], _) => ("Signed out".to_owned(), Some(MAIN.to_owned())),
        ([_], Some(a)) => ("Signed out".to_owned(), Some(a.name.clone())),
        (_, Some(a)) => (
            format!("{} is signed out", titled(&a.name)),
            Some(a.name.clone()),
        ),
        ([a], None) if a.name == MAIN => ("Signed in".to_owned(), None),
        (_, None) => {
            let names: Vec<String> = all.iter().map(|a| titled(&a.name)).collect();
            (names.join(", "), None)
        }
    };
    ConnectorLine { about, sign_in }
}

/// Who runs `connector` and where: `Linear · mcp.linear.app`.
#[uniffi::export]
#[must_use]
pub fn connector_from(connector: &ConnectorInfo) -> String {
    let who = match connector.source.as_str() {
        "command" => return "Runs on your Mini".to_owned(),
        "typed" => "Not reviewed",
        _ => connector.publisher.as_str(),
    };
    let parts = [who, connector.host.as_str()];
    let parts: Vec<&str> = parts.into_iter().filter(|p| !p.is_empty()).collect();
    parts.join(" · ")
}

/// What the owner calls `account`: `Work`.
#[uniffi::export]
#[must_use]
pub fn connector_account_label(account: &str) -> String {
    titled(account)
}

/// What signing `account` of `connector` out does to the bots that use it.
#[uniffi::export]
#[must_use]
pub fn connector_sign_out_says(connector: &ConnectorInfo, account: &str) -> String {
    let used = connector.accounts.iter().find(|a| a.name == account);
    let label = &connector.label;
    match used.map_or(&[][..], |a| a.personas.as_slice()) {
        [] => "No bot uses this account.".to_owned(),
        [one] => format!("{one} can’t use {label} until you sign in again."),
        [first @ .., last] => format!(
            "{} and {last} can’t use {label} until you sign in again.",
            first.join(", ")
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::super::ConnectorToolsInfo;
    use super::*;

    fn info(auth: &str, accounts: &[(&str, &str)]) -> ConnectorInfo {
        let one = |(name, state): &(&str, &str)| ConnectorAccountInfo {
            name: (*name).into(),
            state: (*state).into(),
            why: None,
            scopes: Vec::new(),
            since: 0,
            personas: Vec::new(),
        };
        ConnectorInfo {
            name: "linear".into(),
            label: "Linear".into(),
            publisher: "Linear Orbit".into(),
            source: "catalogue".into(),
            reviewed: true,
            host: "mcp.linear.app".into(),
            leaves: String::new(),
            checked: None,
            auth: auth.into(),
            enabled: true,
            accounts: accounts.iter().map(one).collect(),
            tools: ConnectorToolsInfo {
                read: Vec::new(),
                write: Vec::new(),
                never: Vec::new(),
            },
        }
    }

    #[test]
    fn a_row_names_its_accounts_and_the_one_to_sign_in() {
        let (on, off) = ("signed_in", "needs_sign_in");
        let said = |auth: &str, accounts: &[(&str, &str)]| {
            let line = connector_line(&info(auth, accounts));
            (line.about, line.sign_in)
        };
        let to = |s: &str| Some(s.to_owned());
        assert_eq!(said("none", &[]), ("Ready".into(), None));
        assert_eq!(said("oauth", &[]), ("Signed out".into(), to("default")));
        assert_eq!(
            said("oauth", &[("work", off)]),
            ("Signed out".into(), to("work"))
        );
        assert_eq!(
            said("oauth", &[("default", on)]),
            ("Signed in".into(), None)
        );
        let two = [("personal", on), ("work", on)];
        assert_eq!(said("token", &two), ("Personal, Work".into(), None));
        let two = [("personal", on), ("work", off)];
        assert_eq!(
            said("token", &two),
            ("Work is signed out".into(), to("work"))
        );
    }

    #[test]
    fn a_connector_says_who_runs_it() {
        let mut c = info("none", &[]);
        assert_eq!(connector_from(&c), "Linear Orbit · mcp.linear.app");
        c.source = "typed".into();
        assert_eq!(connector_from(&c), "Not reviewed · mcp.linear.app");
        c.source = "command".into();
        assert_eq!(connector_from(&c), "Runs on your Mini");
    }

    #[test]
    fn a_sign_out_names_the_bots_that_lose_it() {
        let mut c = info("oauth", &[("work", "signed_in")]);
        assert_eq!(
            connector_sign_out_says(&c, "work"),
            "No bot uses this account."
        );
        c.accounts[0].personas = ["Chief", "Writer", "Scout"].map(Into::into).into();
        let said = "Chief, Writer and Scout can’t use Linear until you sign in again.";
        assert_eq!(connector_sign_out_says(&c, "work"), said);
    }
}
