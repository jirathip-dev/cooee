//! The archive's month files: `<data>/archive/<yyyy-mm>.jsonl.zst`, one line per item moved out of `cooee.db`.

use std::{
    fs::{self, File},
    io::{self, Read, Write},
    path::Path,
};

use super::Line;
use crate::store::{
    Store, StoreError,
    error::{db_err, io_err},
};

impl Store {
    pub(super) fn archived(&self, whole: bool) -> Result<Vec<Line>, StoreError> {
        let mut lines = Vec::new();
        let entries = match fs::read_dir(&self.archive) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(lines),
            entries => entries.map_err(io_err(&self.archive))?,
        };
        for entry in entries {
            let path = entry.map_err(io_err(&self.archive))?.path();
            if path.to_string_lossy().ends_with(".jsonl.zst") {
                lines.extend(read_month(&path)?.into_iter().filter(|l| l.whole == whole));
            }
        }
        Ok(lines)
    }

    pub(super) fn lines<P: rusqlite::Params>(
        &self,
        db: &rusqlite::Connection,
        sql: &str,
        params: P,
    ) -> Result<Vec<Line>, StoreError> {
        let rows = db
            .prepare(sql)
            .and_then(|mut q| {
                q.query_map(params, |r| {
                    Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
                })?
                .collect::<Result<Vec<_>, _>>()
            })
            .map_err(db_err(&self.path))?;
        rows.into_iter()
            .map(|(thread, body)| {
                let item =
                    crate::store::items::read(&body).map_err(|source| StoreError::Parse {
                        path: self.path.clone(),
                        source,
                    })?;
                Ok(Line {
                    thread,
                    whole: false,
                    item,
                })
            })
            .collect()
    }

    pub(in crate::store) fn month_path(&self, month: &str) -> std::path::PathBuf {
        self.archive.join(format!("threads-{month}.jsonl.zst"))
    }

    pub(super) fn write_month(&self, month: &str, lines: &[Line]) -> Result<(), StoreError> {
        let path = self.month_path(month);
        let mut text = unpack_file(&path)?;
        // A line the file already holds is skipped: a retain whose commit failed wrote it, and its retry writes it again.
        let held: std::collections::HashSet<Vec<u8>> = text
            .split(|b| *b == b'\n')
            .filter(|l| !l.is_empty())
            .map(<[u8]>::to_vec)
            .collect();
        for line in lines {
            let line = serde_json::to_vec(line).map_err(|source| StoreError::Parse {
                path: path.clone(),
                source,
            })?;
            if !held.contains(&line) {
                text.extend_from_slice(&line);
                text.push(b'\n');
            }
        }
        self.put_month(&path, &text)
    }

    /// Takes thread `id`'s lines out of every month file, so a new thread with that id starts empty.
    pub(in crate::store) fn forget_archived(&self, id: &str) -> Result<(), StoreError> {
        let entries = match fs::read_dir(&self.archive) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
            entries => entries.map_err(io_err(&self.archive))?,
        };
        for entry in entries {
            let path = entry.map_err(io_err(&self.archive))?.path();
            if !path.to_string_lossy().ends_with(".jsonl.zst") {
                continue;
            }
            let text = unpack_file(&path)?;
            let mut kept = Vec::with_capacity(text.len());
            for l in text.split(|b| *b == b'\n').filter(|l| !l.is_empty()) {
                if serde_json::from_slice::<Line>(l).is_ok_and(|line| line.thread == id) {
                    continue;
                }
                kept.extend_from_slice(l);
                kept.push(b'\n');
            }
            if kept.len() < text.len() {
                self.put_month(&path, &kept)?;
            }
        }
        Ok(())
    }

    fn put_month(&self, path: &Path, text: &[u8]) -> Result<(), StoreError> {
        fs::create_dir_all(&self.archive).map_err(io_err(&self.archive))?;
        let tmp = path.with_extension("zst.tmp");
        let mut file = File::create(&tmp).map_err(io_err(&tmp))?;
        file.write_all(&pack(text))
            .and_then(|()| file.sync_all())
            .map_err(io_err(&tmp))?;
        fs::rename(&tmp, path).map_err(io_err(path))?;
        File::open(&self.archive)
            .and_then(|dir| dir.sync_all())
            .map_err(io_err(&self.archive))
    }
}

pub(super) fn strings<P: rusqlite::Params>(
    db: &rusqlite::Connection,
    sql: &str,
    params: P,
) -> rusqlite::Result<Vec<String>> {
    db.prepare(sql)?.query_map(params, |r| r.get(0))?.collect()
}

pub(in crate::store) fn month(ms: u64) -> String {
    crate::history::date(ms).chars().take(7).collect()
}

pub(super) fn read_month(path: &Path) -> Result<Vec<Line>, StoreError> {
    let text = unpack_file(path)?;
    Ok(text
        .split(|b| *b == b'\n')
        .filter_map(|l| serde_json::from_slice(l).ok())
        .collect())
}

pub(super) fn unpack_file(path: &Path) -> Result<Vec<u8>, StoreError> {
    match fs::read(path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Vec::new()),
        bytes => bytes.and_then(|b| unpack(&b)).map_err(io_err(path)),
    }
}

pub(super) fn pack(text: &[u8]) -> Vec<u8> {
    ruzstd::encoding::compress_to_vec(text, ruzstd::encoding::CompressionLevel::Fastest)
}

pub(super) fn unpack(mut bytes: &[u8]) -> io::Result<Vec<u8>> {
    let mut text = Vec::new();
    while !bytes.is_empty() {
        ruzstd::decoding::StreamingDecoder::new(&mut bytes)
            .map_err(io::Error::other)?
            .read_to_end(&mut text)?;
    }
    Ok(text)
}
