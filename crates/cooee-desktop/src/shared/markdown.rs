/// A run of text and how it looks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Span {
    pub text: String,
    pub bold: bool,
    pub italic: bool,
    pub code: bool,
}

/// One block of a message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Block {
    Paragraph(Vec<Span>),
    Heading(Vec<Span>),
    Bullet(Vec<Span>),
    Code { lang: String, text: String },
    Table(Vec<Vec<String>>),
}

impl Block {
    #[cfg(any(target_os = "macos", test))]
    const fn alone(&self) -> bool {
        matches!(self, Self::Code { .. } | Self::Table(_))
    }

    #[cfg(target_os = "macos")]
    pub(crate) fn words(&self) -> String {
        match self {
            Self::Paragraph(spans) | Self::Heading(spans) | Self::Bullet(spans) => {
                spans.iter().map(|s| s.text.as_str()).collect()
            }
            Self::Code { text, .. } => text.clone(),
            Self::Table(rows) => rows.concat().join(" "),
        }
    }
}

#[cfg(any(target_os = "macos", test))]
pub(crate) fn bubbles(blocks: &[Block]) -> impl Iterator<Item = &[Block]> {
    blocks.chunk_by(|a, b| !a.alone() && !b.alone())
}

/// `text`'s blocks.
#[must_use]
pub fn parse(text: &str) -> Vec<Block> {
    let mut blocks = Vec::new();
    let mut lines = text.lines().peekable();
    let mut para: Vec<&str> = Vec::new();
    let flush = |para: &mut Vec<&str>, blocks: &mut Vec<Block>| {
        if !para.is_empty() {
            blocks.push(Block::Paragraph(spans(&para.join("\n"))));
            para.clear();
        }
    };
    while let Some(line) = lines.next() {
        let trimmed = line.trim_start();
        if let Some(lang) = trimmed.strip_prefix("```") {
            flush(&mut para, &mut blocks);
            let mut code = Vec::new();
            for l in lines.by_ref() {
                if l.trim_start().starts_with("```") {
                    break;
                }
                code.push(l);
            }
            let lang = lang.trim().to_owned();
            blocks.push(Block::Code {
                lang,
                text: code.join("\n"),
            });
        } else if trimmed.starts_with('|') {
            flush(&mut para, &mut blocks);
            let mut rows = vec![cells(trimmed)];
            while let Some(next) = lines.next_if(|l| l.trim_start().starts_with('|')) {
                rows.push(cells(next.trim_start()));
            }
            rows.retain(|r| {
                !r.iter()
                    .all(|c| !c.is_empty() && c.chars().all(|ch| matches!(ch, '-' | ':')))
            });
            blocks.push(Block::Table(rows));
        } else if let Some(h) = heading(trimmed) {
            flush(&mut para, &mut blocks);
            blocks.push(Block::Heading(spans(h)));
        } else if let Some(item) = trimmed
            .strip_prefix("- ")
            .or_else(|| trimmed.strip_prefix("* "))
        {
            flush(&mut para, &mut blocks);
            blocks.push(Block::Bullet(spans(item)));
        } else if trimmed.is_empty() {
            flush(&mut para, &mut blocks);
        } else {
            para.push(line);
        }
    }
    flush(&mut para, &mut blocks);
    blocks
}

fn heading(line: &str) -> Option<&str> {
    let rest = line.trim_start_matches('#');
    let level = line.len() - rest.len();
    ((1..=6).contains(&level) && rest.starts_with(' ')).then(|| rest.trim())
}

fn cells(line: &str) -> Vec<String> {
    let inner = line.trim().trim_start_matches('|').trim_end_matches('|');
    inner.split('|').map(|c| c.trim().to_owned()).collect()
}

#[must_use]
pub(crate) fn spans(text: &str) -> Vec<Span> {
    let mut out: Vec<Span> = Vec::new();
    let (mut bold, mut italic) = (false, false);
    let mut rest = text;
    while !rest.is_empty() {
        if let Some(after) = rest.strip_prefix('`')
            && let Some(end) = after.find('`')
        {
            push(&mut out, &after[..end], (bold, italic, true));
            rest = &after[end + 1..];
        } else if let Some(after) = rest.strip_prefix("**") {
            bold = !bold;
            rest = after;
        } else if let Some(after) = rest.strip_prefix('*') {
            italic = !italic;
            rest = after;
        } else {
            let first = rest.chars().next().map_or(1, char::len_utf8);
            let next = rest[first..]
                .find(['`', '*'])
                .map_or(rest.len(), |i| i + first);
            push(&mut out, &rest[..next], (bold, italic, false));
            rest = &rest[next..];
        }
    }
    out
}

fn push(out: &mut Vec<Span>, text: &str, (bold, italic, code): (bool, bool, bool)) {
    if text.is_empty() {
        return;
    }
    if let Some(last) = out.last_mut()
        && (last.bold, last.italic, last.code) == (bold, italic, code)
    {
        last.text.push_str(text);
        return;
    }
    out.push(Span {
        text: text.to_owned(),
        bold,
        italic,
        code,
    });
}

#[cfg(test)]
mod tests;
