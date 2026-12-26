use anyhow::{ensure, Context, Result};
use std::path::Path;
use unicode_normalization::UnicodeNormalization;

pub fn key(name: &str) -> String {
    name.nfc()
        .collect::<String>()
        .to_uppercase()
        .nfc()
        .collect()
}

pub fn valid(name: &str) -> Result<()> {
    let stem = name
        .split('.')
        .next()
        .unwrap_or("")
        .trim_end()
        .to_uppercase();
    let device = ["COM", "LPT"].iter().any(|p| {
        stem.strip_prefix(p)
            .is_some_and(|n| n.chars().count() == 1 && "0123456789¹²³".contains(n))
    });
    ensure!(
        !name.is_empty()
            && name.len() <= 255
            && !name.ends_with(['.', ' '])
            && !name
                .chars()
                .any(|c| c.is_control() || "/\\:*?\"<>|".contains(c))
            && !device
            && !matches!(
                stem.as_str(),
                "CON" | "NUL" | "PRN" | "AUX" | "CONIN$" | "CONOUT$" | "CLOCK$"
            ),
        "Unsafe or reserved filename: {name:?}"
    );
    Ok(())
}

use std::fs;
pub const MAX_BATCH: usize = 16_384;
// Reject network/device prefixes and alternate data streams before even a stat.
pub fn local_path(path: &Path) -> Result<()> {
    ensure!(
        !path
            .components()
            .any(|c| matches!(c, std::path::Component::ParentDir)),
        "Select a path without parent traversal"
    );
    ensure!(path.is_absolute(), "Choose an absolute local path");
    #[cfg(windows)]
    if let Some(std::path::Component::Prefix(p)) = path.components().next() {
        use std::path::Prefix;
        ensure!(
            matches!(p.kind(), Prefix::Disk(_) | Prefix::VerbatimDisk(_)),
            "Choose a local drive"
        );
    }
    #[cfg(windows)]
    ensure!(
        !path.components().any(
            |c| matches!(c,std::path::Component::Normal(s) if s.to_string_lossy().contains(':'))
        ),
        "Alternate data streams are unsupported"
    );
    Ok(())
}

pub fn validate(path: &Path, directory: bool) -> Result<()> {
    local_path(path)?;
    let meta = fs::symlink_metadata(path).context("Path is no longer available")?;
    ensure!(
        if directory {
            meta.is_dir()
        } else {
            meta.is_file()
        },
        "Choose a regular local file or folder, not a link"
    );
    ensure!(
        path.canonicalize()? == path,
        "Path changed. Select it again."
    );
    Ok(())
}

#[cfg(test)]
mod path_tests {
    use super::*;

    #[test]
    fn reject_ambiguous_roots_before_io() {
        let root = std::env::temp_dir();
        assert!(local_path(&root).is_ok());
        assert!(local_path(Path::new("foo")).is_err());
        assert!(local_path(&root.join("..").join("file")).is_err());
    }

    #[cfg(windows)]
    #[test]
    fn drive_paths_only() {
        for path in [
            r"\\server\share\f",
            r"\\?\UNC\server\share\f",
            r"\\.\pipe\p",
            r"C:\dir\a.txt:stream",
        ] {
            assert!(local_path(Path::new(path)).is_err());
        }
        for path in [r"C:\dir\a.txt", r"\\?\C:\dir\a.txt"] {
            assert!(local_path(Path::new(path)).is_ok());
        }
    }
}
