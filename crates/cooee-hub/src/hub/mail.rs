pub use cooee_core::mail::{MailAsk, Outgoing, Search};
use cooee_core::{
    mail::{self, Codes},
    rules::Effect,
};

use super::{Hub, HubError};

#[derive(Default)]
pub(super) struct State {
    codes: Codes,
}

impl Hub {
    /// An agent's `mail` in thread `id`, on its persona's inbox: a send goes at once only when a rule allows `mail/<to>`, else on the owner's approved card; a read's verification code is kept for `secret MAIL_CODE`.
    pub fn mail(&self, id: &str, token: &str, a: MailAsk) -> Result<String, HubError> {
        let persona = self.persona(&self.token_of(id, token)?.profile);
        let folder = persona.work_folder().unwrap_or_default();
        let rules = self.rules_of(&persona);
        let codes = &self.areas.mail.codes;
        mail::answer(
            &self.data,
            &persona,
            a,
            codes,
            |action| rules.decide(action, &folder, Effect::Ask).effect,
            |card, send| {
                let raised = self.ask_card(id, card, send);
                raised.map(drop).map_err(|e| e.to_string())
            },
        )
        .map_err(HubError::Refused)
    }

    pub(super) fn mail_code(&self, persona: &str) -> Option<String> {
        self.areas.mail.codes.take(persona)
    }
}
