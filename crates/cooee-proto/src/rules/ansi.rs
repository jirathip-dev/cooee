fn number(text: &str, radix: u32, most: usize) -> Option<(u32, &str)> {
    let digits = text.chars().take(most).take_while(|c| c.is_digit(radix));
    let (number, rest) = text.split_at_checked(digits.count())?;
    Some((u32::from_str_radix(number, radix).ok()?, rest))
}

fn byte(n: u32) -> Vec<u8> {
    n.to_le_bytes().into_iter().take(1).collect()
}

fn braced(text: &str) -> Option<(Vec<u8>, &str)> {
    let digits = text.strip_prefix('{')?;
    let rest = digits.trim_start_matches(|c: char| c.is_ascii_hexdigit());
    let number = digits.strip_suffix(rest)?;
    let last = number.get(number.len().saturating_sub(2)..)?;
    let n = u32::from_str_radix(last, 16).unwrap_or_default();
    Some((byte(n), rest.strip_prefix('}').unwrap_or(rest)))
}

fn control(text: &str) -> Option<(Vec<u8>, &str)> {
    let (&key, _) = text.as_bytes().split_first()?;
    let code = key & 0x1f;
    let separates = key.is_ascii() && matches!(code, 0 | b'\t' | b'\n');
    Some((separates.then(|| vec![code])?, text.get(1..)?))
}

fn escaped(text: &str) -> (Vec<u8>, &str) {
    let mut chars = text.chars();
    let Some(c) = chars.next() else {
        return (Vec::new(), text);
    };
    let rest = chars.as_str();
    let unicode = |most| {
        let (n, rest) = number(rest, 16, most)?;
        Some((char::from_u32(n)?.to_string().into_bytes(), rest))
    };
    let decoded = match c {
        'a' => Some((vec![0x07], rest)),
        'b' => Some((vec![0x08], rest)),
        't' => Some((vec![b'\t'], rest)),
        'n' => Some((vec![b'\n'], rest)),
        'v' => Some((vec![0x0b], rest)),
        'f' => Some((vec![0x0c], rest)),
        'r' => Some((vec![b'\r'], rest)),
        'e' | 'E' => Some((vec![0x1b], rest)),
        '0'..='7' => number(text, 8, 3).map(|(n, rest)| (byte(n), rest)),
        'x' => braced(rest).or_else(|| number(rest, 16, 2).map(|(n, rest)| (byte(n), rest))),
        'u' => unicode(4),
        'U' => unicode(8),
        'c' => control(rest),
        'C' => rest.strip_prefix('-').and_then(control),
        _ => None,
    };
    decoded.unwrap_or_else(|| (c.to_string().into_bytes(), rest))
}

pub(super) fn ansi(text: &str) -> (String, &str) {
    let (mut out, mut rest, mut ended) = (Vec::new(), text, false);
    loop {
        let mut chars = rest.chars();
        let c = chars.next();
        rest = chars.as_str();
        let bytes = match c {
            None | Some('\'') => break,
            Some('\\') => {
                let (bytes, after) = escaped(rest);
                rest = after;
                bytes
            }
            Some(c) => c.to_string().into_bytes(),
        };
        ended |= bytes == [0];
        if !ended {
            out.extend(bytes);
        }
    }
    (String::from_utf8_lossy(&out).into_owned(), rest)
}
