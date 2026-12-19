//! Live model discovery (#193): the lists sessions report, kept per agent and account, refreshed daily.

use super::{Offered, Resolved};

/// How old a list may get before the daily refresh probes its agent again, in ms.
pub const DAY: u64 = 24 * 60 * 60 * 1000;

/// `agent`'s models on `account` among `lists`: none until a session reported them.
#[must_use]
pub fn offered(lists: &[Offered], agent: &str, account: &str) -> Option<Offered> {
    let mut found = lists.iter().filter(|o| o.agent == agent);
    found.find(|o| o.account == account).cloned()
}

/// # Errors `String` when `agent`'s reported models on `account` have nothing `pick` resolves to; an empty pick or no list yet is fine.
pub fn offers(lists: &[Offered], agent: &str, account: &str, pick: &str) -> Result<(), String> {
    match offered(lists, agent, account) {
        Some(o) if !pick.is_empty() && o.resolve(pick).is_none() => {
            Err(format!("{agent} offers no model {pick:?}"))
        }
        _ => Ok(()),
    }
}

/// Keeps `models` as `agent`'s on `account`, seen `at`, over its last list; an empty report keeps the last: whether it changed.
pub fn seen(
    lists: &mut Vec<Offered>,
    (agent, account): (&str, &str),
    models: &[[String; 2]],
    at: u64,
) -> bool {
    if models.is_empty() {
        return false;
    }
    lists.retain(|o| (o.agent.as_str(), o.account.as_str()) != (agent, account));
    lists.push(Offered {
        agent: agent.to_owned(),
        account: account.to_owned(),
        models: models.to_vec(),
        seen: at,
    });
    true
}

/// The agents and accounts whose models were last seen a day or more before `at`.
#[must_use]
pub fn stale(lists: &[Offered], at: u64) -> Vec<(String, String)> {
    let old = lists.iter().filter(|o| at.saturating_sub(o.seen) >= DAY);
    old.map(|o| (o.agent.clone(), o.account.clone())).collect()
}

/// The note a thread (and its persona's memory) gets when its pinned `pick` is gone and `r` fell back; none when it didn't.
#[must_use]
pub fn gone(pick: &str, r: &Resolved) -> Option<String> {
    let short = r.fallback.as_ref()?;
    Some(format!("model {pick} is gone: now {short} ({})", r.id))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn list(agent: &str, account: &str, ids: &[&str], seen: u64) -> Offered {
        Offered {
            agent: agent.to_owned(),
            account: account.to_owned(),
            models: ids
                .iter()
                .map(|i| [(*i).to_owned(), (*i).to_owned()])
                .collect(),
            seen,
        }
    }

    #[test]
    fn a_report_replaces_its_agent_and_accounts_list_and_an_empty_one_keeps_it() {
        let mut lists = vec![list("claude-acp", "", &["claude-opus-4-1"], 1)];
        let ids = [["claude-opus-4-5".to_owned(), "Opus".to_owned()]];
        assert!(seen(&mut lists, ("claude-acp", "work"), &ids, 2));
        assert!(seen(&mut lists, ("claude-acp", ""), &ids, 3));
        assert!(!seen(&mut lists, ("claude-acp", ""), &[], 4));
        assert_eq!(lists.len(), 2);
        let own = offered(&lists, "claude-acp", "").unwrap();
        assert_eq!((own.models.len(), own.seen), (1, 3));
        assert!(offered(&lists, "codex-acp", "").is_none());
    }

    #[test]
    fn a_pick_must_resolve_once_models_are_known_and_old_lists_are_stale_after_a_day() {
        let lists = vec![
            list(
                "claude-acp",
                "",
                &["claude-opus-4-5", "claude-haiku-4-5"],
                0,
            ),
            list("codex-acp", "", &["gpt-5-codex"], DAY),
        ];
        assert!(offers(&lists, "claude-acp", "", "opus").is_ok());
        assert!(offers(&lists, "claude-acp", "", "").is_ok());
        assert!(
            offers(&lists, "gemini-acp", "", "pro").is_ok(),
            "nothing seen yet"
        );
        assert_eq!(
            offers(&lists, "claude-acp", "", "sonnet"),
            Err("claude-acp offers no model \"sonnet\"".to_owned())
        );
        assert_eq!(
            stale(&lists, DAY),
            [("claude-acp".to_owned(), String::new())]
        );
        assert_eq!(stale(&lists, DAY - 1).len(), 0);
    }

    #[test]
    fn a_gone_pin_says_what_it_fell_back_to() {
        let o = list("claude-acp", "", &["claude-opus-4-5-20251101"], 0);
        let r = o.resolve("claude-opus-3-20240229").unwrap();
        assert_eq!(
            gone("claude-opus-3-20240229", &r).as_deref(),
            Some(
                "model claude-opus-3-20240229 is gone: now claude-opus (claude-opus-4-5-20251101)"
            )
        );
        assert_eq!(gone("opus", &o.resolve("opus").unwrap()), None);
    }
}
