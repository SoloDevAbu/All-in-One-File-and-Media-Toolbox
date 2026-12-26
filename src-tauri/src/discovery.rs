use media_toolbox::files::{self, Info, MAX_BATCH};
use serde::Serialize;
use std::{collections::HashMap, io, path::PathBuf, sync::Mutex};

type Paths = Box<dyn Iterator<Item = io::Result<(PathBuf, PathBuf)>> + Send>;
const PAGE: usize = 256;

#[derive(Default)]
pub struct Discovery {
    paths: Option<Paths>,
    scanned: usize,
    found: usize,
}

#[derive(Serialize)]
pub struct Selection {
    pub(crate) files: Vec<Info>,
    pub(crate) errors: Vec<String>,
    pub(crate) more: bool,
}

impl Discovery {
    pub fn granted(&mut self, items: Vec<(PathBuf, PathBuf)>) -> Result<(), String> {
        self.start(Box::new(items.into_iter().map(|(path, folder)| {
            let root = path.parent().unwrap_or(&path);
            let root = if folder.as_os_str().is_empty() {
                PathBuf::new()
            } else {
                root.ancestors()
                    .nth(folder.components().count())
                    .unwrap_or(root)
                    .to_owned()
            };
            Ok((path, root))
        })))
    }
    pub fn files(&mut self, paths: Vec<PathBuf>) -> Result<(), String> {
        if paths.len() > MAX_BATCH {
            return Err("Select at most 16,384 files at once".into());
        }
        self.start(Box::new(paths.into_iter().map(|p| Ok((p, PathBuf::new())))))
    }
    // Directory enumeration starts in read(), on the existing paged selection worker.
    pub fn dropped(&mut self, paths: Vec<PathBuf>) -> Result<(), String> {
        if paths.len() > MAX_BATCH {
            return Err("Too many dropped paths".into());
        }
        for root in &paths {
            files::local_path(root).map_err(|e| e.to_string())?;
        }
        self.start(Box::new(paths.into_iter().flat_map(|root| {
            let parent = root.parent().unwrap_or(&root).to_owned();
            walkdir::WalkDir::new(root)
                .follow_root_links(false)
                .max_open(8)
                .into_iter()
                .filter_map(move |entry| match entry {
                    Ok(item) if item.file_type().is_file() => {
                        Some(Ok((item.into_path(), parent.clone())))
                    }
                    Ok(_) => None,
                    Err(e) => Some(Err(io::Error::from(e))),
                })
        })))
    }
    pub fn folder(&mut self, path: PathBuf, recursive: bool) -> Result<(), String> {
        let root = files::selected(&path, true).map_err(|e| e.to_string())?;
        let entries = walkdir::WalkDir::new(&root)
            .max_depth(if recursive { usize::MAX } else { 1 })
            .max_open(8)
            .into_iter();
        self.start(Box::new(entries.filter_map(move |entry| match entry {
            Ok(item) if item.file_type().is_file() => Some(Ok((item.into_path(), root.clone()))),
            Ok(_) => None,
            Err(e) => Some(Err(io::Error::from(e))),
        })))
    }
    fn start(&mut self, paths: Paths) -> Result<(), String> {
        if self.paths.is_some() {
            return Err("Finish the current selection first".into());
        }
        self.scanned = 0;
        self.found = 0;
        self.paths = Some(paths);
        Ok(())
    }
    pub fn read(&mut self, inputs: &Mutex<HashMap<PathBuf, PathBuf>>) -> Selection {
        let mut page = Selection {
            files: vec![],
            errors: vec![],
            more: false,
        };
        let Some(paths) = self.paths.as_mut() else {
            return page;
        };
        for _ in 0..PAGE {
            let Some(item) = paths.next() else {
                self.paths = None;
                if self.found == 0 && self.scanned == 0 {
                    page.errors.push("No regular files in this folder".into())
                }
                return page;
            };
            self.scanned += 1;
            if self.scanned > MAX_BATCH {
                self.paths = None;
                page.errors.push("Selection stopped at 16,384 files".into());
                return page;
            }
            let (path, root) = match item {
                Ok(p) => p,
                Err(e) => {
                    page.errors.push(e.to_string());
                    continue;
                }
            };
            match files::selected(&path, false).and_then(|path| files::inspect_selected(&path)) {
                Ok(info) => {
                    let mut known = inputs.lock().unwrap();
                    if known.len() >= MAX_BATCH && !known.contains_key(&info.path) {
                        self.paths = None;
                        page.errors
                            .push("Clear files before adding more (16,384 maximum)".into());
                        return page;
                    }
                    let relative = path
                        .parent()
                        .filter(|_| !root.as_os_str().is_empty())
                        .and_then(|dir| dir.strip_prefix(root).ok())
                        .unwrap_or_else(|| std::path::Path::new(""));
                    known.insert(info.path.clone(), relative.to_path_buf());
                    self.found += 1;
                    page.files.push(info);
                }
                Err(e) => page.errors.push(format!(
                    "{}: {e}",
                    path.file_name().unwrap_or_default().to_string_lossy()
                )),
            }
        }
        page.more = true;
        page
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    #[test]
    fn recursive_folder_grants_relative_parent() {
        let root = tempfile::tempdir().unwrap();
        let child = root.path().join("子");
        fs::create_dir(&child).unwrap();
        fs::write(child.join("test.png"), b"test").unwrap();
        let mut discovery = Discovery::default();
        let inputs = Mutex::default();
        discovery.folder(root.path().to_owned(), true).unwrap();
        let page = discovery.read(&inputs);
        assert_eq!(page.files.len(), 1);
        assert_eq!(
            inputs.lock().unwrap()[&page.files[0].path],
            PathBuf::from("子")
        );
    }
    #[test]
    fn dropped_folders_have_distinct_roots() {
        let root = tempfile::tempdir().unwrap();
        let paths = ["a", "b"].map(|s| root.path().join(s));
        for p in &paths {
            fs::create_dir(p).unwrap();
            fs::write(p.join("file.png"), b"test").unwrap();
        }
        let mut discovery = Discovery::default();
        discovery.dropped(paths.to_vec()).unwrap();
        let inputs = Mutex::default();
        let page = discovery.read(&inputs);
        assert_eq!(page.files.len(), 2);
        for (i, item) in page.files.iter().enumerate() {
            assert_eq!(
                inputs.lock().unwrap()[&item.path],
                PathBuf::from(["a", "b"][i])
            );
        }
    }
    #[test]
    fn pages_stop_at_capacity_and_ignore_subdirectories() {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir(dir.path().join("child")).unwrap();
        for i in 0..PAGE + 1 {
            fs::write(dir.path().join(i.to_string()), b"test").unwrap();
        }
        let mut discovery = Discovery::default();
        let inputs = Mutex::default();
        discovery.folder(dir.path().to_owned(), false).unwrap();
        assert!(discovery.files(vec![]).is_err());
        let page = discovery.read(&inputs);
        assert_eq!(page.files.len(), PAGE);
        assert!(page.more);
        let page = discovery.read(&inputs);
        assert_eq!(page.files.len(), 1);
        assert!(!page.more);
        assert_eq!(inputs.lock().unwrap().len(), PAGE + 1);
        assert!(discovery
            .files(vec![dir.path().to_owned(); MAX_BATCH + 1])
            .is_err());
    }
}
