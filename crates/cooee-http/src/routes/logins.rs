use std::sync::Arc;

use axum::{
    Router,
    extract::{Path, State},
};
use cooee_core::{
    agents::Agent,
    api::{AccountRef, Empty, LoginCode, LoginStart, SignIn, WARN_PCT},
    logins::{Logins, View},
    provider::AccountSignIn,
    shed_proto::{Account, Window},
};

use super::settings_io::on_logins;
use crate::{
    HubError,
    http::{Answer, AppState, Json, Paired, Result},
    recipe::refused,
    routing::{get, post},
};

fn windows(a: &Account) -> &[Window] {
    a.usage.as_ref().map_or(&[], |u| &u.windows)
}

fn fullest(a: &Account) -> Option<&Window> {
    windows(a)
        .iter()
        .reduce(|top, w| if w.used_pct > top.used_pct { w } else { top })
}

fn title(a: &Account) -> String {
    let who = match (&a.who, a.name.as_str()) {
        (Some(who), _) => who.as_str(),
        (None, "default") => "main login",
        (None, name) => name,
    };
    format!("{} · {who}", a.provider)
}

fn sign_in(a: Account) -> SignIn {
    let resets_at = a
        .limited_until
        .or_else(|| fullest(&a).and_then(|w| w.resets_at));
    let hot = fullest(&a)
        .filter(|w| w.used_pct >= WARN_PCT)
        .map(|w| w.id.clone());
    SignIn {
        id: format!("{}/{}", a.provider, a.name),
        title: title(&a),
        state: AccountSignIn::of(&a),
        resets_at,
        hot,
        bots: Vec::new(),
        can_sign_out: false,
        account: a,
    }
}

fn accounts(l: &Logins) -> Vec<Account> {
    l.sheets().into_iter().flat_map(|s| s.accounts).collect()
}

fn done(r: Result<(), HubError>) -> Answer<Empty> {
    Answer(r.map(|()| Empty {}))
}

fn listed(l: &Logins, personas: &[Agent]) -> Vec<SignIn> {
    let all = accounts(l);
    let row = |a: &Account| SignIn {
        bots: l.bots(a, &all, personas),
        can_sign_out: l.can_sign_out(a),
        ..sign_in(a.clone())
    };
    all.iter().map(row).collect()
}

async fn signins(State(app): State<AppState>, _: Paired) -> Result<Answer<Vec<SignIn>>> {
    let hub = Arc::clone(&app.hub);
    let all = on_logins(&app.logins, move |l| Ok(listed(l, &hub.personas())));
    Ok(Answer(all.await))
}

async fn signin(
    State(app): State<AppState>,
    _: Paired,
    Path((provider, name)): Path<(String, String)>,
) -> Result<Answer<SignIn>> {
    let hub = Arc::clone(&app.hub);
    let found = on_logins(&app.logins, move |l| {
        let id = format!("{provider}/{name}");
        let mut all = listed(l, &hub.personas()).into_iter();
        (all.find(|s| s.id == id)).ok_or_else(|| refused(format!("no account {id}")))
    });
    Ok(Answer(found.await))
}

async fn login_start(
    State(app): State<AppState>,
    _: Paired,
    Path(name): Path<String>,
    Json(s): Json<Option<LoginStart>>,
) -> Result<Answer<Empty>> {
    let s = s.unwrap_or_default();
    let started = on_logins(&app.logins, move |l| {
        Ok(l.start(&name, s.account.as_deref(), s.new)?)
    });
    Ok(done(started.await))
}

async fn login_signout(
    State(app): State<AppState>,
    _: Paired,
    Path(name): Path<String>,
    Json(p): Json<AccountRef>,
) -> Result<Answer<Empty>> {
    let out = on_logins(&app.logins, move |l| Ok(l.sign_out(&name, &p.account)?));
    Ok(done(out.await))
}

async fn logins_check(State(app): State<AppState>, _: Paired) -> Json<Empty> {
    app.logins.ask();
    Json(Empty {})
}

async fn login_view(
    State(app): State<AppState>,
    _: Paired,
    Path(name): Path<String>,
) -> Result<Answer<View>> {
    Ok(Answer(
        on_logins(&app.logins, move |l| Ok(l.view(&name)?)).await,
    ))
}

async fn login_send(
    State(app): State<AppState>,
    _: Paired,
    Path(name): Path<String>,
    Json(c): Json<LoginCode>,
) -> Result<Answer<Empty>> {
    let sent = on_logins(&app.logins, move |l| Ok(l.send(&name, &c.text)?));
    Ok(done(sent.await))
}

async fn login_cancel(
    State(app): State<AppState>,
    _: Paired,
    Path(name): Path<String>,
) -> Result<Answer<Empty>> {
    Ok(done(
        on_logins(&app.logins, move |l| Ok(l.cancel(&name)?)).await,
    ))
}

pub(super) fn routes() -> Router<AppState> {
    Router::new()
        .route("/signins", get(signins))
        .route("/signins/{provider}/{name}", get(signin))
        .route("/logins", post(logins_check))
        .route("/logins/{id}", post(login_start).merge(get(login_view)))
        .route("/logins/{id}/send", post(login_send))
        .route("/logins/{id}/cancel", post(login_cancel))
        .route("/logins/{id}/signout", post(login_signout))
}

#[cfg(test)]
mod tests {
    use cooee_core::shed_proto::Account;

    use super::sign_in;

    #[test]
    fn the_default_account_is_the_main_login() {
        let a = Account {
            provider: "claude".into(),
            name: "default".into(),
            ..Account::default()
        };
        let s = sign_in(a);
        assert_eq!(
            (s.id.as_str(), s.title.as_str()),
            ("claude/default", "claude · main login")
        );
        assert_eq!(s.hot, None);
    }
}
