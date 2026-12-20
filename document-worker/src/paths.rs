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
pub fn validate(path: &Path, directory: bool) -> Result<()> {
    ensure!(path.is_absolute(), "Choose an absolute local path");
    #[cfg(windows)]
    if let Some(std::path::Component::Prefix(p)) = path.components().next() {
        use std::path::Prefix;
        ensure!(
            matches!(p.kind(), Prefix::Disk(_) | Prefix::VerbatimDisk(_)),
            "Choose a local drive"
        );
    }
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
