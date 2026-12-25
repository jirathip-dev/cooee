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
        match a.flow.as_ref().map(|f| f.state) {
            Some(AccountFlow::SignedIn) => Self::Ready,
            Some(AccountFlow::AtLimit | AccountFlow::Switched) => Self::Limited,
            Some(AccountFlow::SignedOut) | None if a.drift == Some(Drift::Drifted) => Self::Drifted,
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
        use AccountFlow::{AtLimit, SignedIn, SignedOut, Switched};
        let old = Some(Drift::Drifted);
        let cases = [
            (Some(SignedIn), None, AccountSignIn::Ready, "ready"),
            (Some(AtLimit), None, AccountSignIn::Limited, "limited"),
            (Some(Switched), None, AccountSignIn::Limited, "limited"),
            (
                Some(SignedOut),
                None,
                AccountSignIn::SignedOut,
                "signed-out",
            ),
            (None, None, AccountSignIn::SignedOut, "signed-out"),
            (Some(SignedIn), old, AccountSignIn::Ready, "ready"),
            (Some(AtLimit), old, AccountSignIn::Limited, "limited"),
            (Some(SignedOut), old, AccountSignIn::Drifted, "drifted"),
            (None, old, AccountSignIn::Drifted, "drifted"),
        ];
        for (state, drift, want, wire) in cases {
            let got = AccountSignIn::of(&Account {
                flow: state.map(flow),
                drift,
                ..Account::default()
            });
            assert_eq!(got, want, "{state:?} {drift:?}");
            assert_eq!(serde_json::to_value(got).unwrap(), wire);
        }
    }
}
