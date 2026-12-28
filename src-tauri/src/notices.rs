//! Read only adjacent, bounded package notices. No caller-supplied paths.
use anyhow::{ensure, Result};
use std::{fs, path::Path};

fn files(root: &Path) -> Result<Vec<String>> {
    let mut names = Vec::new();
    for entry in fs::read_dir(root)? {
        let entry = entry?;
        let name = entry.file_name().into_string().unwrap_or_default();
        if entry.file_type()?.is_file() && name.ends_with(".txt") {
            names.push(name);
        }
    }
    names.sort();
    ensure!(!names.is_empty(), "No packaged notices found");
    Ok(names)
}

fn read(root: &Path, name: String) -> Result<String> {
    ensure!(files(root)?.contains(&name), "Unknown notice");
    let path = root.join(name);
    ensure!(
        fs::metadata(&path)?.len() <= 4 * 1024 * 1024,
        "Notice too large"
    );
    Ok(String::from_utf8_lossy(&fs::read(path)?).into_owned())
}

#[tauri::command]
pub async fn license_files() -> Result<Vec<String>, String> {
    files(&media_toolbox::media::runner::runtime()).map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn license_text(name: String) -> Result<String, String> {
    read(&media_toolbox::media::runner::runtime(), name).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adjacent_text_only() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let root = dir.path();
        fs::write(root.join("LICENSE.txt"), "terms")?;
        fs::write(root.join("worker.exe"), "binary")?;
        #[cfg(unix)]
        std::os::unix::fs::symlink(root.join("worker.exe"), root.join("link.txt"))?;
        assert_eq!(files(root)?, ["LICENSE.txt"]);
        assert_eq!(read(root, "LICENSE.txt".into())?, "terms");
        assert!(read(root, "../LICENSE.txt".into()).is_err());
        assert!(read(root, "worker.exe".into()).is_err());
        Ok(())
    }
}
