use super::{AttachedFile, Composer};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Returned {
    pub(crate) random_id: String,
    pub(crate) order: u64,
    pub(crate) text: String,
    pub(crate) files: Vec<AttachedFile>,
}

fn joined(returned: &[Returned]) -> String {
    let texts = returned.iter().map(|r| r.text.as_str());
    let texts: Vec<&str> = texts.filter(|t| !t.is_empty()).collect();
    texts.join("\n")
}

impl Composer {
    fn typed_since(&self) -> Option<&str> {
        let files = self.returned.iter().flat_map(|r| &r.files);
        let mut have = self.files.iter();
        let whole = files.into_iter().all(|f| have.next() == Some(f));
        let before = joined(&self.returned);
        let since = self.text.strip_prefix(&before)?;
        let apart = before.is_empty() || since.is_empty() || since.starts_with('\n');
        (whole && apart).then_some(since)
    }

    pub(super) fn forget_changed(&mut self) {
        if self.typed_since().is_none() {
            self.returned.clear();
        }
    }
}

#[cfg(any(target_os = "macos", test))]
impl Composer {
    fn put_first(&mut self, returned: Vec<Returned>) {
        self.forget_changed();
        let since = self.typed_since().unwrap_or_default();
        let since = match since.strip_prefix('\n') {
            Some(typed) if !joined(&self.returned).is_empty() => typed.to_owned(),
            _ => since.to_owned(),
        };
        let files = self.returned.iter().map(|r| r.files.len()).sum();
        let added = self.files.split_off(files);
        let mut parts = vec![joined(&returned), since];
        parts.retain(|p| !p.is_empty());
        self.text = parts.join("\n");
        self.files = returned.iter().flat_map(|r| r.files.clone()).collect();
        self.files.extend(added);
        self.returned = returned;
    }

    pub(crate) fn give_back(&mut self, back: Returned) {
        self.forget_changed();
        let mut returned = self.returned.clone();
        let at = returned.partition_point(|r| r.order < back.order);
        returned.insert(at, back);
        self.put_first(returned);
    }

    pub(crate) fn delivered(&mut self, arrived: impl Fn(&str) -> bool) -> bool {
        self.forget_changed();
        let mut left = self.returned.clone();
        left.retain(|r| !arrived(&r.random_id));
        let some = left.len() < self.returned.len();
        if some {
            self.put_first(left);
        }
        some
    }

    pub(crate) fn key_for(&mut self, text: &str, files: &[AttachedFile]) -> Option<String> {
        let mut returned = std::mem::take(&mut self.returned).into_iter();
        let same = returned.find(|r| r.text == text && r.files == files);
        same.map(|r| r.random_id)
    }
}
