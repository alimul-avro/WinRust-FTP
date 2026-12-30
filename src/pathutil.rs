use std::path::{Path, PathBuf};

/// Remove one pair of surrounding double quotes, if present.
pub fn strip_quotes(s: &str) -> &str {
    let s = s.trim();
    if s.len() >= 2 && s.starts_with('"') && s.ends_with('"') {
        &s[1..s.len() - 1]
    } else {
        s
    }
}

/// True for names that Windows reserves for devices, such as `CON` or `nul.txt`.
fn is_device_name(name: &str) -> bool {
    let stem = name.split('.').next().unwrap_or("").trim_end();
    let stem = stem.to_ascii_uppercase();
    if matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL") {
        return true;
    }
    match stem.strip_prefix("COM").or_else(|| stem.strip_prefix("LPT")) {
        Some(n) => n.len() == 1 && matches!(n.as_bytes()[0], b'1'..=b'9'),
        None => false,
    }
}

/// Turn an FTP path argument into a clean absolute FTP path.
/// Returns None for names that are not allowed on the local file system.
pub fn resolve(cwd: &str, arg: &str) -> Option<String> {
    let arg = strip_quotes(arg);
    let base = if arg.starts_with('/') { "" } else { cwd };
    let mut parts: Vec<&str> = Vec::new();
    for seg in base.split('/').chain(arg.split('/')) {
        match seg {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            s => {
                if s.contains('\\')
                    || s.contains(':')
                    || s.contains('\0')
                    || s.chars().any(|c| c.is_control())
                    || s.ends_with(['.', ' '])
                    || is_device_name(s)
                {
                    return None;
                }
                parts.push(s);
            }
        }
    }
    if parts.is_empty() {
        Some("/".to_string())
    } else {
        Some(format!("/{}", parts.join("/")))
    }
}

/// Map an FTP path to a native path below the shared root.
pub fn to_native(root: &Path, ftp: &str) -> PathBuf {
    let mut p = root.to_path_buf();
    for seg in ftp.split('/') {
        if !seg.is_empty() {
            p.push(seg);
        }
    }
    p
}

/// True when the target (or its nearest existing parent) stays inside the root.
/// This blocks symlinks and junctions that point outside the shared folder.
pub fn is_inside(root_canon: &Path, ftp: &str) -> bool {
    let target = to_native(root_canon, ftp);
    let mut cur: &Path = &target;
    loop {
        if let Ok(c) = std::fs::canonicalize(cur) {
            return c.starts_with(root_canon);
        }
        match cur.parent() {
            Some(p) if p != cur => cur = p,
            _ => return false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_relative_and_absolute() {
        assert_eq!(resolve("/", "").unwrap(), "/");
        assert_eq!(resolve("/", "a").unwrap(), "/a");
        assert_eq!(resolve("/a", "b").unwrap(), "/a/b");
        assert_eq!(resolve("/a/b", "../c").unwrap(), "/a/c");
        assert_eq!(resolve("/a", "/x/y").unwrap(), "/x/y");
        assert_eq!(resolve("/", "..").unwrap(), "/");
        assert_eq!(resolve("/", "../../etc").unwrap(), "/etc");
    }

    #[test]
    fn accepts_spaces_and_quotes() {
        assert_eq!(resolve("/", "\"my file.txt\"").unwrap(), "/my file.txt");
        assert_eq!(resolve("/", "a b/c d.txt").unwrap(), "/a b/c d.txt");
    }

    #[test]
    fn rejects_unsafe_names() {
        assert!(resolve("/", "..\\..\\windows").is_none());
        assert!(resolve("/", "c:/windows").is_none());
        assert!(resolve("/", "a\0b").is_none());
        assert!(resolve("/", "a\nb").is_none());
    }

    #[test]
    fn rejects_names_windows_changes_or_reserves() {
        for name in ["CON", "nul.txt", "dir/com1", "LPT9.log", "a.", "a "] {
            assert!(resolve("/", &format!("\"{name}\"")).is_none(), "{name}");
        }
        for name in ["console.txt", "com10", "com", "nul_file", ".hidden"] {
            assert!(resolve("/", name).is_some(), "{name}");
        }
    }
}
