//! Composer v2's bar (`docs/design/composer-v2`): `[≡] [field] [mic ↔ Send]`. Return sends, Shift-Return adds a
//! line; the mic becomes Send while the field holds text or attachments; `/` at the start opens cooee's commands,
//! filtered as you type.

/// A command the slash list offers: its name, its argument hint and whose it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Command {
    pub name: &'static str,
    pub hint: &'static str,
    pub whose: &'static str,
}

/// cooee's own commands (the menu's **cooee** section).
pub(crate) const COMMANDS: [Command; 3] = [
    Command {
        name: "/new",
        hint: "",
        whose: "cooee",
    },
    Command {
        name: "/stop",
        hint: "",
        whose: "cooee",
    },
    Command {
        name: "/model",
        hint: "<model>",
        whose: "cooee",
    },
];

/// A file attached to the next message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AttachedFile {
    pub name: String,
    pub data: Vec<u8>,
}

/// What the right-hand button is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Right {
    Mic,
    Send,
}

/// What a submit produces.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Sent {
    /// Send this text and any attached files.
    Text {
        text: String,
        files: Vec<AttachedFile>,
    },
    /// Run this command now (`/new`, `/stop`).
    Command(&'static str),
    /// `/model`: `None` opens the model picker; `Some(m)` picks `m` (empty resets to agent default).
    Model(Option<String>),
}

/// Outcome of submitting with the current chat target state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SubmitOutcome {
    /// Nothing typed or attached.
    Empty,
    /// Cannot send because no chat (or new chat) is selected; draft and attachments stay intact.
    NoTarget,
    /// Valid action; draft and attachments have been cleared.
    Send(Sent),
}

/// The field's text and queued attachments.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Composer {
    text: String,
    files: Vec<AttachedFile>,
}

impl Composer {
    #[must_use]
    pub fn text(&self) -> &str {
        &self.text
    }

    #[must_use]
    pub fn files(&self) -> &[AttachedFile] {
        &self.files
    }

    /// The field's placeholder: `Message Analyst`.
    #[must_use]
    pub fn placeholder(name: &str) -> String {
        format!("Message {name}")
    }

    #[cfg(any(target_os = "macos", test))]
    #[must_use]
    pub(crate) fn right(&self) -> Right {
        if self.text.trim().is_empty() && self.files.is_empty() {
            Right::Mic
        } else {
            Right::Send
        }
    }

    /// Types `s` (a key's character or a paste); a lone `\r` is a new line.
    pub fn insert(&mut self, s: &str) {
        self.text
            .push_str(&s.replace("\r\n", "\n").replace('\r', "\n"));
    }

    #[cfg(any(target_os = "macos", test))]
    pub(crate) fn backspace(&mut self) {
        self.text.pop();
    }

    /// Attaches a file to be sent with the next message.
    pub fn attach(&mut self, file: AttachedFile) {
        self.files.push(file);
    }

    /// Removes the attached file at `index`, if present.
    pub fn remove_file(&mut self, index: usize) {
        if index < self.files.len() {
            self.files.remove(index);
        }
    }

    /// Restores a failed first-message draft when the field is still empty.
    #[cfg(any(target_os = "macos", test))]
    pub(crate) fn restore_if_empty(&mut self, text: &str, files: Vec<AttachedFile>) {
        if self.text.is_empty() && self.files.is_empty() {
            text.clone_into(&mut self.text);
            self.files = files;
        }
    }

    /// Classifies what submitting now would do without mutating the draft.
    #[must_use]
    pub(crate) fn preview_submit(&self) -> Option<Sent> {
        let text = self.text.trim();
        if text.is_empty() && self.files.is_empty() {
            return None;
        }
        if self.files.is_empty() {
            if let Some(cmd) = COMMANDS
                .iter()
                .find(|c| c.hint.is_empty() && c.name == text)
            {
                return Some(Sent::Command(cmd.name));
            }
            if text == "/model" {
                return Some(Sent::Model(None));
            }
            if let Some(arg) = text.strip_prefix("/model ") {
                let arg = arg.trim();
                let picked = if arg.is_empty() {
                    None
                } else if arg.eq_ignore_ascii_case("default") {
                    Some(String::new())
                } else {
                    Some(arg.to_owned())
                };
                return Some(Sent::Model(picked));
            }
        }
        Some(Sent::Text {
            text: text.to_owned(),
            files: self.files.clone(),
        })
    }

    /// Submits only if the current target (`has_chat` / `has_new_chat`) can accept the action.
    /// Never clears the draft when returning [`SubmitOutcome::NoTarget`].
    pub(crate) fn submit_for(&mut self, has_chat: bool, has_new_chat: bool) -> SubmitOutcome {
        let Some(sent) = self.preview_submit() else {
            return SubmitOutcome::Empty;
        };
        let allowed = match &sent {
            Sent::Command("/new") => true,
            Sent::Command(_) | Sent::Model(_) => has_chat,
            Sent::Text { .. } => has_chat || has_new_chat,
        };
        if !allowed {
            return SubmitOutcome::NoTarget;
        }
        self.text.clear();
        self.files.clear();
        SubmitOutcome::Send(sent)
    }

    /// Convenience submit assuming an active chat is open.
    pub fn submit(&mut self) -> Option<Sent> {
        match self.submit_for(true, false) {
            SubmitOutcome::Send(sent) => Some(sent),
            SubmitOutcome::Empty | SubmitOutcome::NoTarget => None,
        }
    }

    /// The commands matching what's typed after `/` at the start of a one-line field; empty otherwise.
    #[must_use]
    pub fn commands(&self) -> Vec<Command> {
        let typed = self.text.as_str();
        if !typed.starts_with('/') || typed.contains(['\n', ' ']) {
            return Vec::new();
        }
        COMMANDS
            .into_iter()
            .filter(|c| c.name.starts_with(typed))
            .collect()
    }

    /// Fills command `c` into the field, ready for its argument.
    pub fn pick(&mut self, c: &Command) {
        self.text = format!("{} ", c.name);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_mic_becomes_send_while_there_is_text_or_files() {
        let mut c = Composer::default();
        assert_eq!(c.right(), Right::Mic);
        c.insert("  ");
        assert_eq!(c.right(), Right::Mic);
        c.attach(AttachedFile {
            name: "a.txt".into(),
            data: b"hi".to_vec(),
        });
        assert_eq!(c.right(), Right::Send);
        c.remove_file(0);
        assert_eq!(c.right(), Right::Mic);
        c.insert("hi");
        assert_eq!(c.right(), Right::Send);
        assert_eq!(Composer::placeholder("Analyst"), "Message Analyst");
    }

    #[test]
    fn return_sends_trimmed_text_and_clears_and_shift_return_is_a_line() {
        let mut c = Composer::default();
        assert_eq!(c.submit(), None);
        c.insert("one");
        c.insert("\r");
        c.insert("two ");
        assert_eq!(c.text(), "one\ntwo ");
        c.backspace();
        assert_eq!(
            c.submit(),
            Some(Sent::Text {
                text: "one\ntwo".into(),
                files: vec![]
            })
        );
        assert_eq!(c.text(), "");
    }

    #[test]
    fn submitting_from_pick_a_chat_keeps_draft_and_files_intact() {
        let file = AttachedFile {
            name: "notes.md".into(),
            data: b"# hi".to_vec(),
        };
        let mut c = Composer::default();
        c.insert("don't lose this");
        c.attach(file.clone());
        assert_eq!(c.submit_for(false, false), SubmitOutcome::NoTarget);
        assert_eq!((c.text(), c.files().len()), ("don't lose this", 1));

        // Once a new chat is active, submitting sends and clears; failed send restores only if empty.
        assert_eq!(
            c.submit_for(false, true),
            SubmitOutcome::Send(Sent::Text {
                text: "don't lose this".into(),
                files: vec![file.clone()],
            })
        );
        assert_eq!((c.text(), c.files()), ("", [].as_slice()));
        c.restore_if_empty("don't lose this", vec![file]);
        assert_eq!((c.text(), c.files().len()), ("don't lose this", 1));
        c.restore_if_empty("ignored", Vec::new());
        assert_eq!(c.text(), "don't lose this");
    }

    #[test]
    fn slash_model_is_parsed_as_a_command_not_chat_text() {
        let mut bare = Composer::default();
        bare.insert("/model");
        assert_eq!(bare.submit_for(false, false), SubmitOutcome::NoTarget);
        assert_eq!(bare.text(), "/model");
        assert_eq!(
            bare.submit_for(true, false),
            SubmitOutcome::Send(Sent::Model(None))
        );

        let mut picked = Composer::default();
        picked.insert("/model gpt-5.5");
        assert_eq!(
            picked.submit_for(true, false),
            SubmitOutcome::Send(Sent::Model(Some("gpt-5.5".into())))
        );

        let mut reset = Composer::default();
        reset.insert("/model default");
        assert_eq!(
            reset.submit_for(true, false),
            SubmitOutcome::Send(Sent::Model(Some(String::new())))
        );
    }

    #[test]
    fn a_slash_filters_the_commands_and_new_works_without_open_chat() {
        let mut c = Composer::default();
        c.insert("/");
        assert_eq!(c.commands().len(), 3);
        c.insert("m");
        let found = c.commands();
        assert_eq!(found.iter().map(|c| c.name).collect::<Vec<_>>(), ["/model"]);
        c.pick(&found[0]);
        assert_eq!((c.text(), c.commands().len()), ("/model ", 0));

        let mut new_cmd = Composer::default();
        new_cmd.insert("/new");
        assert_eq!(
            new_cmd.submit_for(false, false),
            SubmitOutcome::Send(Sent::Command("/new"))
        );
        assert_eq!(new_cmd.text(), "");

        let mut stop = Composer::default();
        stop.insert("/stop");
        assert_eq!(stop.submit_for(false, false), SubmitOutcome::NoTarget);
        assert_eq!(
            stop.submit_for(true, false),
            SubmitOutcome::Send(Sent::Command("/stop"))
        );
    }
}
