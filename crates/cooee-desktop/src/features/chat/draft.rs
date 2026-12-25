/// A command the slash list offers: its name, its argument hint and whose it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Command {
    pub name: &'static str,
    pub hint: &'static str,
    pub whose: &'static str,
}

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

/// What a submit produces.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Sent {
    Text {
        text: String,
        files: Vec<AttachedFile>,
    },
    Command(&'static str),
    Model(Option<String>),
}

/// Outcome of submitting with the current chat target state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SubmitOutcome {
    Empty,
    NoTarget,
    Send(Sent),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Target {
    Nobody,
    #[cfg(any(target_os = "macos", test))]
    New,
    Chat,
    Group,
}

impl Target {
    pub(crate) fn commands(self) -> impl Iterator<Item = Command> {
        let of = move |c: &Command| self != Self::Group || c.name == "/stop";
        COMMANDS.into_iter().filter(of)
    }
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
    pub(crate) fn is_empty(&self) -> bool {
        self.text.trim().is_empty() && self.files.is_empty()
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

    #[cfg(any(target_os = "macos", test))]
    pub(crate) fn give_back(&mut self, text: &str, files: Vec<AttachedFile>) {
        let since = std::mem::replace(&mut self.text, text.to_owned());
        if !since.is_empty() {
            self.text.push('\n');
            self.text.push_str(&since);
        }
        self.files.splice(0..0, files);
    }

    #[must_use]
    pub(crate) fn preview_submit(&self, to: Target) -> Option<Sent> {
        let text = self.text.trim();
        if text.is_empty() && self.files.is_empty() {
            return None;
        }
        if self.files.is_empty()
            && let Some(cmd) = to.commands().find(|c| c.hint.is_empty() && c.name == text)
        {
            return Some(Sent::Command(cmd.name));
        }
        if self.files.is_empty() && to != Target::Group {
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

    pub(crate) fn submit_for(&mut self, to: Target) -> SubmitOutcome {
        let Some(sent) = self.preview_submit(to) else {
            return SubmitOutcome::Empty;
        };
        let allowed = match &sent {
            Sent::Command("/new") => true,
            Sent::Command(_) | Sent::Model(_) => matches!(to, Target::Chat | Target::Group),
            Sent::Text { .. } => to != Target::Nobody,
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
        match self.submit_for(Target::Chat) {
            SubmitOutcome::Send(sent) => Some(sent),
            SubmitOutcome::Empty | SubmitOutcome::NoTarget => None,
        }
    }

    #[cfg(any(target_os = "macos", test))]
    #[must_use]
    pub(crate) fn commands(&self, to: Target) -> Vec<Command> {
        let typed = self.text.as_str();
        if !typed.starts_with('/') || typed.contains(['\n', ' ']) {
            return Vec::new();
        }
        to.commands()
            .filter(|c| c.name.starts_with(typed))
            .collect()
    }

    /// Fills command `c` into the field, ready for its argument.
    pub fn pick(&mut self, c: &Command) {
        self.text = format!("{} ", c.name);
    }

    #[cfg(target_os = "macos")]
    pub(crate) fn name(&mut self, typed: usize, handle: &str) {
        self.text.truncate(self.text.len().saturating_sub(typed));
        self.text.push_str(handle);
        self.text.push(' ');
    }
}

#[cfg(test)]
mod tests;
