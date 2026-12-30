use std::fs;
use std::path::Path;
use std::time::UNIX_EPOCH;

use crate::timeutil;

pub struct Entry {
    pub name: String,
    pub is_dir: bool,
    pub size: u64,
    pub modified: i64,
}

pub fn read_dir(path: &Path) -> std::io::Result<Vec<Entry>> {
    let mut out = Vec::new();
    for item in fs::read_dir(path)? {
        let item = match item {
            Ok(i) => i,
            Err(_) => continue,
        };
        let name = item.file_name().to_string_lossy().into_owned();
        let meta = match item.metadata() {
            Ok(m) => m,
            Err(_) => continue,
        };
        out.push(Entry {
            name,
            is_dir: meta.is_dir(),
            size: meta.len(),
            modified: mtime(&meta),
        });
    }
    out.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    Ok(out)
}

pub fn entry_from(path: &Path, name: String) -> std::io::Result<Entry> {
    let meta = fs::metadata(path)?;
    Ok(Entry {
        name,
        is_dir: meta.is_dir(),
        size: meta.len(),
        modified: mtime(&meta),
    })
}

fn mtime(meta: &fs::Metadata) -> i64 {
    meta.modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// Names must never break the line-based listing format.
pub fn clean(name: &str) -> String {
    name.chars()
        .map(|c| if c == '\r' || c == '\n' { '?' } else { c })
        .collect()
}

/// One line for LIST, in the Unix format that Windows Explorer can parse.
pub fn list_line(e: &Entry, now: i64, read_only: bool) -> String {
    let perms = if e.is_dir {
        if read_only {
            "dr-xr-xr-x"
        } else {
            "drwxr-xr-x"
        }
    } else if read_only {
        "-r--r--r--"
    } else {
        "-rw-r--r--"
    };
    let size = if e.is_dir { 0 } else { e.size };
    format!(
        "{} 1 ftp ftp {:>12} {} {}",
        perms,
        size,
        timeutil::list_time(e.modified, now),
        clean(&e.name)
    )
}

pub fn facts(e: &Entry, read_only: bool) -> String {
    let (kind, perm) = if e.is_dir {
        ("dir", if read_only { "el" } else { "flcdmpe" })
    } else {
        ("file", if read_only { "r" } else { "adfrw" })
    };
    let size = if e.is_dir {
        String::new()
    } else {
        format!("size={};", e.size)
    };
    format!(
        "type={};{}modify={};perm={};",
        kind,
        size,
        timeutil::stamp(e.modified),
        perm
    )
}

/// One line for MLSD, a machine-readable directory entry.
pub fn mlsd_line(e: &Entry, read_only: bool) -> String {
    format!("{} {}", facts(e, read_only), clean(&e.name))
}
