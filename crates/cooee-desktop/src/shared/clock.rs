#[cfg(any(target_os = "macos", test))]
#[must_use]
pub(crate) fn read_offset() -> Option<i32> {
    let out = std::process::Command::new("/bin/date")
        .arg("+%z")
        .output()
        .ok()?;
    offset(String::from_utf8(out.stdout).ok()?.trim())
}

#[cfg(any(target_os = "macos", test))]
fn offset(text: &str) -> Option<i32> {
    let number: i32 = text.parse().ok()?;
    (text.len() == 5).then_some(number / 100 * 60 + number % 100)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn offsets_read_as_minutes() {
        assert_eq!(offset("+0700"), Some(420));
        assert_eq!(offset("-0330"), Some(-210));
        assert_eq!(offset("UTC"), None);
    }
}
