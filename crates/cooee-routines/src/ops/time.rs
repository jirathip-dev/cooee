//! RFC 3339 UTC timestamp formatting and parsing.

/// Formats Unix milliseconds as RFC 3339 UTC (`YYYY-MM-DDTHH:MM:SSZ`).
#[must_use]
pub fn rfc3339(unix_ms: u64) -> String {
    rfc3339_secs(unix_ms / 1000)
}

/// Formats Unix seconds as RFC 3339 UTC (`YYYY-MM-DDTHH:MM:SSZ`).
#[must_use]
fn rfc3339_secs(secs: u64) -> String {
    let (days, rest) = (secs / 86_400 + 719_468, secs % 86_400);
    let (era, doe) = (days / 146_097, days % 146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + u64::from(month <= 2);
    let (h, m, s) = (rest / 3600, rest / 60 % 60, rest % 60);
    format!("{year:04}-{month:02}-{day:02}T{h:02}:{m:02}:{s:02}Z")
}

/// Parses an RFC 3339 UTC timestamp (`YYYY-MM-DDTHH:MM:SS[.fraction]Z`) into Unix milliseconds.
#[must_use]
pub fn parse_rfc3339_ms(s: &str) -> Option<u64> {
    let body = s.strip_suffix('Z')?;
    let (whole, frac) = match body.split_once('.') {
        Some((w, f)) => (w, Some(f)),
        None => (body, None),
    };
    let (date, time) = whole.split_once('T')?;
    let mut d_parts = date.split('-');
    let mut t_parts = time.split(':');
    let y: i64 = d_parts.next()?.parse().ok()?;
    let mo: i64 = d_parts.next()?.parse().ok()?;
    let d: i64 = d_parts.next()?.parse().ok()?;
    let h: i64 = t_parts.next()?.parse().ok()?;
    let mi: i64 = t_parts.next()?.parse().ok()?;
    let sec: i64 = t_parts.next()?.parse().ok()?;
    if d_parts.next().is_some() || t_parts.next().is_some() {
        return None;
    }
    let valid = (1970..=9999).contains(&y)
        && (1..=12).contains(&mo)
        && (1..=31).contains(&d)
        && (0..24).contains(&h)
        && (0..60).contains(&mi)
        && (0..=60).contains(&sec);
    if !valid {
        return None;
    }
    let y = if mo <= 2 { y - 1 } else { y };
    let (era, yoe) = (y.div_euclid(400), y.rem_euclid(400));
    let doy = (153 * ((mo + 9) % 12) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    let secs = u64::try_from(days * 86_400 + h * 3600 + mi * 60 + sec).ok()?;
    let ms = parse_frac_ms(frac)?;
    secs.checked_mul(1000)?.checked_add(ms)
}

fn parse_frac_ms(frac: Option<&str>) -> Option<u64> {
    let Some(f) = frac else {
        return Some(0);
    };
    if f.is_empty() || !f.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let mut ms = 0u64;
    for (idx, b) in f.bytes().take(3).enumerate() {
        let digit = u64::from(b - b'0');
        let scale = match idx {
            0 => 100,
            1 => 10,
            _ => 1,
        };
        ms += digit * scale;
    }
    Some(ms)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rfc3339_round_trips_calendar_timestamps() {
        assert_eq!(rfc3339_secs(0), "1970-01-01T00:00:00Z");
        assert_eq!(rfc3339_secs(951_782_400), "2000-02-29T00:00:00Z");
        assert_eq!(rfc3339_secs(1_797_239_523), "2026-12-14T09:12:03Z");
        assert_eq!(rfc3339(1_797_239_523_456), "2026-12-14T09:12:03Z");

        assert_eq!(parse_rfc3339_ms("1970-01-01T00:00:00Z"), Some(0));
        assert_eq!(
            parse_rfc3339_ms("2000-02-29T00:00:00Z"),
            Some(951_782_400_000)
        );
        assert_eq!(
            parse_rfc3339_ms("2026-12-14T09:12:03Z"),
            Some(1_797_239_523_000)
        );
        assert_eq!(
            parse_rfc3339_ms("2026-12-14T09:12:03.45Z"),
            Some(1_797_239_523_450)
        );
        assert_eq!(
            parse_rfc3339_ms("2026-12-14T09:12:03.456789Z"),
            Some(1_797_239_523_456)
        );
    }

    #[test]
    fn invalid_timestamps_are_rejected() {
        for bad in [
            "",
            "2026-12-14T09:12:03",
            "2026-13-01T00:00:00Z",
            "2026-12-14T25:00:00Z",
            "2026-12-14T09:12:03.Z",
            "2026-12-14T09:12:03.abcZ",
        ] {
            assert_eq!(parse_rfc3339_ms(bad), None, "{bad}");
        }
    }
}
