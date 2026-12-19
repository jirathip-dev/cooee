//! An account's sign-in state as cooee surfaces it (Settings › Sign-ins).

use crate::shed_proto;

/// An account's sign-in state as cooee surfaces it, derived from shed's `flow` and `drift`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum AccountSignIn {
    SignedOut,
    Ready,
    Limited,
    Drifted,
}

impl AccountSignIn {
    /// Maps a shed [`shed_proto::Account`]'s `drift` and `flow` to its sign-in state.
    #[must_use]
    pub fn of(a: &shed_proto::Account) -> Self {
        use shed_proto::{Drift, flow::account::State as AccountFlow};
        if a.drift == Some(Drift::Drifted) {
            return Self::Drifted;
        }
        match a.flow.as_ref().map(|f| f.state) {
            Some(AccountFlow::SignedIn) => Self::Ready,
            Some(AccountFlow::AtLimit | AccountFlow::Switched) => Self::Limited,
            Some(AccountFlow::SignedOut) | None => Self::SignedOut,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::AccountSignIn;
    use crate::shed_proto::{Account, Drift, flow::Flow, flow::account::State as AccountFlow};

    fn flow(state: AccountFlow) -> Flow<AccountFlow> {
        Flow {
            state,
            since: 1,
            row: String::new(),
            stuck: None,
        }
    }

    #[test]
    fn maps_flow_and_drift_and_serializes_kebab_case_wire_values() {
        let cases = [
            (
                Account {
                    flow: Some(flow(AccountFlow::SignedIn)),
                    ..Account::default()
                },
                AccountSignIn::Ready,
                "\"ready\"",
            ),
            (
                Account {
                    flow: Some(flow(AccountFlow::AtLimit)),
                    ..Account::default()
                },
                AccountSignIn::Limited,
                "\"limited\"",
            ),
            (
                Account {
                    flow: Some(flow(AccountFlow::Switched)),
                    ..Account::default()
                },
                AccountSignIn::Limited,
                "\"limited\"",
            ),
            (
                Account {
                    flow: Some(flow(AccountFlow::SignedOut)),
                    ..Account::default()
                },
                AccountSignIn::SignedOut,
                "\"signed-out\"",
            ),
            (
                Account::default(),
                AccountSignIn::SignedOut,
                "\"signed-out\"",
            ),
            (
                Account {
                    flow: Some(flow(AccountFlow::SignedIn)),
                    drift: Some(Drift::Drifted),
                    ..Account::default()
                },
                AccountSignIn::Drifted,
                "\"drifted\"",
            ),
        ];
        for (account, want, wire) in cases {
            let got = AccountSignIn::of(&account);
            assert_eq!(got, want);
            assert_eq!(serde_json::to_string(&got).unwrap(), wire);
        }
    }
}
