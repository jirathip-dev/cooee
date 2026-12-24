use super::{CooeeClient, threads::thread_path};
use crate::FfiError;
use cooee_proto::{
    Body,
    api::{HITS, Hit, Slice},
};
use std::collections::HashSet;

/// A run of snippet text. Both renderers can style these without translating character offsets.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct SearchPart {
    pub text: String,
    pub marked: bool,
}

/// The newest matching message for a single open chat.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct MessageHit {
    pub thread: String,
    pub item: u64,
    pub at: u64,
    pub who: String,
    pub parts: Vec<SearchPart>,
}

/// Ordinary messages only. Old cards cannot approve requests and a jump never advances a read mark.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct HistoryLine {
    pub id: u64,
    pub who: String,
    pub text: String,
    pub at: u64,
}

/// Chat names and snippets share the history reader’s case-insensitive all-words rule.
#[uniffi::export]
#[must_use]
pub fn chat_name_matches(title: &str, query: &str) -> bool {
    let name = title.to_lowercase();
    !query.trim().is_empty()
        && query
            .split_whitespace()
            .all(|s| name.contains(&s.to_lowercase()))
}

fn parts(snippet: &str, marks: &[[usize; 2]]) -> Vec<SearchPart> {
    let mut ranges = marks.to_vec();
    ranges.sort_unstable();
    let mut pending = ranges.into_iter().peekable();
    let mut end = 0;
    let mut runs: Vec<SearchPart> = Vec::new();
    for (i, ch) in snippet.chars().enumerate() {
        while let Some([_, to]) = pending.next_if(|[from, _]| *from <= i) {
            end = end.max(to);
        }
        let marked = i < end;
        if let Some(last) = runs.last_mut().filter(|r| r.marked == marked) {
            last.text.push(ch);
        } else {
            runs.push(SearchPart {
                text: ch.to_string(),
                marked,
            });
        }
    }
    runs
}

impl From<Hit> for MessageHit {
    fn from(hit: Hit) -> Self {
        Self {
            thread: hit.thread,
            item: hit.item,
            at: hit.at,
            who: hit.who,
            parts: parts(&hit.snippet, &hit.marks),
        }
    }
}

#[uniffi::export]
impl CooeeClient {
    /// GET /search with the optional chat scope applied on the server, before the five-result cap.
    pub async fn search_messages(
        &self,
        query: String,
        thread: Option<String>,
    ) -> Result<Vec<MessageHit>, FfiError> {
        let query = query.trim();
        if query.is_empty() {
            return Ok(Vec::new());
        }
        if query.len() > 1024 || query.split_whitespace().count() > 128 {
            return Err(FfiError::Local {
                why: "Try a shorter search.".into(),
            });
        }
        let mut url = reqwest::Url::parse(&self.server().url).map_err(|_| FfiError::BadUrl {
            url: "/search".into(),
        })?;
        url.query_pairs_mut().append_pair("q", query);
        if let Some(id) = &thread {
            url.query_pairs_mut().append_pair("thread", id);
        }
        let path = format!("/search?{}", url.query().unwrap_or_default());
        let hits: Vec<Hit> = self.get_typed(&path).await?;
        let mut seen = HashSet::new();
        Ok(hits
            .into_iter()
            .filter(|hit| thread.as_ref().is_none_or(|t| t == &hit.thread))
            .filter(|hit| seen.insert(hit.thread.clone()))
            .take(HITS)
            .map(MessageHit::from)
            .collect())
    }

    /// Centre on the exact item, independently of the live transcript, subscription and read cursor.
    pub async fn message_context(
        &self,
        thread: String,
        item: u64,
    ) -> Result<Vec<HistoryLine>, FfiError> {
        let path = thread_path(
            &thread,
            &format!("/messages?around={item}&before=24&after=24"),
        )?;
        let page: Slice = self.get_typed(&path).await?;
        let lines: Vec<_> = page
            .items
            .into_iter()
            .filter_map(|i| {
                let (who, text) = match i.body {
                    Body::You { text, .. } => ("owner".to_owned(), text),
                    Body::Agent { text, .. } if i.speaker.is_empty() => ("reply".to_owned(), text),
                    Body::Agent { text, .. } => (i.speaker, text),
                    _ => return None,
                };
                Some(HistoryLine {
                    id: i.id,
                    at: i.at,
                    who,
                    text,
                })
            })
            .collect();
        if !lines.iter().any(|line| line.id == item) {
            return Err(FfiError::Local {
                why: "This message is no longer available.".into(),
            });
        }
        Ok(lines)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn marks_are_scalar_offsets_and_overlaps_never_duplicate_text() {
        let s = "🐦 İstanบูรณ์";
        let runs = parts(s, &[[3, 7], [2, 5], [99, 110], [10, 9]]);
        assert_eq!(runs.iter().map(|p| p.text.as_str()).collect::<String>(), s);
        assert_eq!(
            runs.iter().find(|p| p.marked).map(|p| p.text.as_str()),
            Some("İstan")
        );
        assert!(chat_name_matches("Trip to Hobart", "HOBART  trip"));
        assert!(!chat_name_matches("Trip to Hobart", "trip Melbourne"));
        assert!(!chat_name_matches("Trip to Hobart", "   "));
    }
}
