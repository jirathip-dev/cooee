use cooee_proto::{FileKind, SentFile};

/// A file in a chat, in the words its card shows.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct ChatFile {
    /// Its stored name, for the client's `file`.
    pub name: String,
    pub title: String,
    pub kind: FileKind,
    /// The word on its icon.
    pub badge: String,
    /// The line under its title; empty when nothing is known.
    pub about: String,
    /// The name it is shared or saved with.
    pub save_as: String,
}

impl From<&SentFile> for ChatFile {
    fn from(f: &SentFile) -> Self {
        Self {
            name: f.name.clone(),
            title: f.title.clone(),
            kind: f.kind(),
            badge: f.badge(),
            about: f.about(),
            save_as: f.save_as(),
        }
    }
}

/// The owner's own file `name`, stored or still to be sent.
#[uniffi::export]
#[must_use]
pub fn own_file(name: &str) -> ChatFile {
    (&SentFile::own(name)).into()
}

/// A bot's page as the app shows it: it runs no script and loads nothing from the internet.
#[uniffi::export]
#[must_use]
pub fn sealed_page(html: &str) -> String {
    cooee_proto::sealed_page(html)
}

/// The line under an open file's title: `Page from Writer`.
#[uniffi::export]
#[must_use]
pub fn file_from(file: &ChatFile, sender: &str) -> String {
    SentFile::own(&file.name).from(sender)
}

/// A text file as the app shows it: its own characters, in lines that wrap.
#[uniffi::export]
#[must_use]
pub fn text_page(text: &str) -> String {
    cooee_proto::text_page(text)
}
