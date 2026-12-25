use super::Agent;

pub(super) fn kept(a: Agent, old: Agent) -> Agent {
    Agent {
        lent: old.lent,
        account: a.account.or(old.account).filter(|n| !n.is_empty()),
        settings: old.settings,
        env: old.env,
        mcp: old.mcp,
        policy: old.policy,
        fallback: old.fallback,
        mail: old.mail,
        consolidate: a.consolidate.or(old.consolidate),
        heartbeat: a.heartbeat.or(old.heartbeat),
        spoken: a.spoken.or(old.spoken),
        cards: a.cards.or(old.cards).filter(|b| !b.is_empty()),
        purpose: a.purpose.or(old.purpose).filter(|p| !p.role.is_empty()),
        mode: a.mode.or(old.mode),
        notify: a.notify.or(old.notify),
        main: old.main,
        ..a
    }
}
