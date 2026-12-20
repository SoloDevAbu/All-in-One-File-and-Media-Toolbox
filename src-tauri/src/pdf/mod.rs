//! Offline PDF processing. No document, credentials or rendering engine at startup.
#[cfg(target_os = "macos")]
#[path = "apple.rs"]
mod backend;
#[cfg(not(target_os = "macos"))]
#[path = "pdfium.rs"]
mod backend;
use backend::Reader;
#[cfg(any(test, target_os = "macos"))]
mod assemble;
#[cfg(any(test, target_os = "macos"))]
mod embedded;
mod export;
mod structure;
mod view;
use crate::{
    files::validate,
    processing::{JobContext, Processor},
};
use anyhow::{bail, ensure, Context, Result};

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
pub use view::{inspect, render, search};
use zeroize::Zeroize;

pub const MAX_PAGES: usize = 10000;
const MAX_FILE: u64 = 256 * 1024 * 1024;

#[derive(Default, Clone, Deserialize)]
#[serde(transparent)]
pub struct Secret(pub String);
impl std::fmt::Debug for Secret {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("[redacted]")
    }
}
impl Drop for Secret {
    fn drop(&mut self) {
        self.0.zeroize();
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Page {
    pub file: usize,
    /// One-based. Zero denotes a new blank page.
    pub page: i32,
    pub turn: u16,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase", deny_unknown_fields)]
pub struct Edit {
    pub mode: String,
    pub extra: Vec<PathBuf>,
    pub logo: Option<PathBuf>,
    pub pages: Vec<Page>,
    pub ranges: String,
    pub individual: bool,
    pub format: String,
    pub quality: u8,
    pub dpi: u16,
    pub paper: String,
    pub landscape: bool,
    pub margin: u16,
    pub lossy: bool,
    pub downsample: u16,
    pub strip: bool,
    pub text: String,
    pub header: String,
    pub footer: String,
    pub numbers: bool,
    pub crop: [u16; 4],
    pub title: String,
    pub author: String,
    pub subject: String,
    pub keywords: String,
    pub acknowledge: bool,
    pub allow_plain: bool,
    #[serde(skip_serializing)]
    pub password: Secret,
    #[serde(skip_serializing)]
    pub new_password: Secret,
}
impl Default for Edit {
    fn default() -> Self {
        Self {
            mode: "organize".into(),
            extra: vec![],
            logo: None,
            pages: vec![],
            ranges: String::new(),
            individual: false,
            format: "png".into(),
            quality: 85,
            dpi: 144,
            paper: "a4".into(),
            landscape: false,
            margin: 24,
            lossy: false,
            downsample: 0,
            strip: false,
            text: String::new(),
            header: String::new(),
            footer: String::new(),
            numbers: false,
            crop: [0; 4],
            title: String::new(),
            author: String::new(),
            subject: String::new(),
            keywords: String::new(),
            acknowledge: false,
            allow_plain: false,
            password: Secret::default(),
            new_password: Secret::default(),
        }
    }
}
impl Edit {
    pub fn sources(&self) -> impl Iterator<Item = &PathBuf> {
        self.extra.iter().chain(self.logo.iter())
    }
    pub fn validate(&self) -> Result<()> {
        ensure!(
            matches!(
                self.mode.as_str(),
                "organize"
                    | "merge"
                    | "split"
                    | "extract"
                    | "compress"
                    | "raster"
                    | "images"
                    | "text"
                    | "embedded"
                    | "info"
                    | "stamp"
                    | "crop"
                    | "protect"
                    | "unlock"
                    | "metadata"
            ),
            "Unknown PDF operation"
        );
        ensure!(
            self.extra.len() < 128 && self.pages.len() <= MAX_PAGES && self.ranges.len() <= 60000,
            "Too many pages or documents"
        );
        ensure!(
            self.extra.is_empty() || matches!(self.mode.as_str(), "organize" | "merge" | "images"),
            "Unexpected additional inputs"
        );
        ensure!(
            self.logo.is_none() || self.mode == "stamp",
            "Unexpected watermark"
        );
        ensure!(
            self.pages.iter().all(|p| p.file <= self.extra.len()
                && (0..=MAX_PAGES as i32).contains(&p.page)
                && matches!(p.turn, 0 | 90 | 180 | 270)),
            "Invalid page edits"
        );
        ensure!(
            matches!(self.format.as_str(), "jpg" | "png" | "webp")
                && matches!(self.paper.as_str(), "a4" | "letter" | "original")
                && (36..=600).contains(&self.dpi)
                && self.margin <= 200
                && (1..=100).contains(&self.quality)
                && (self.downsample == 0 || (256..=8192).contains(&self.downsample)),
            "Invalid PDF output settings"
        );
        for field in [
            &self.text,
            &self.header,
            &self.footer,
            &self.title,
            &self.author,
            &self.subject,
            &self.keywords,
        ] {
            ensure!(
                field.len() <= 512 && !field.chars().any(char::is_control),
                "Invalid PDF text"
            );
        }
        check_password(&self.password.0)?;
        check_password(&self.new_password.0)?;
        if self.mode == "protect" {
            ensure!(
                self.new_password.0.chars().count() >= 8,
                "Enter a new password of at least eight characters"
            );
        }
        if self.mode == "stamp" {
            ensure!(
                self.numbers
                    || self.logo.is_some()
                    || ![&self.text, &self.header, &self.footer]
                        .iter()
                        .all(|v| v.is_empty()),
                "Add a watermark, header, footer or page number"
            );
        }
        if self.mode == "crop" {
            ensure!(self.crop != [0; 4], "Specify a crop inset");
        }
        Ok(())
    }
    pub fn multiple(&self) -> bool {
        matches!(self.mode.as_str(), "split" | "raster" | "embedded")
    }
}
fn check_password(value: &str) -> Result<()> {
    ensure!(
        value.len() <= 127 && !value.contains('\0'),
        "Password must be at most 127 UTF-8 bytes without NUL"
    );
    Ok(())
}
fn open(path: &Path, password: &str) -> Result<Reader> {
    validate(path, false)?;
    check_password(password)?;
    ensure!(path.metadata()?.len() <= MAX_FILE, "PDF exceeds 256 MiB");
    let doc = Reader::load(path, password)?;
    ensure!(
        (1..=MAX_PAGES as i32).contains(&doc.count()),
        "PDF must have 1–10,000 pages"
    );
    Ok(doc)
}

fn ranges(spec: &str, total: i32) -> Result<Vec<Vec<i32>>> {
    if spec.trim().is_empty() {
        return Ok(vec![(1..=total).collect()]);
    }
    let mut count = 0;
    let mut groups = vec![];
    for token in spec.split(',') {
        let (start, end) = token.split_once('-').unwrap_or((token, token));
        let a = start
            .trim()
            .parse::<i32>()
            .context("Enter page ranges like 1-3,5")?;
        let b = end.trim().parse::<i32>().context("Invalid last page")?;
        ensure!(
            a >= 1 && b >= a && b <= total,
            "Page range outside document"
        );
        count += b - a + 1;
        ensure!(count <= MAX_PAGES as i32, "Too many pages");
        groups.push((a..=b).collect());
    }
    Ok(groups)
}

impl Processor for Edit {
    fn extension(&self) -> Option<&'static str> {
        Some(match self.mode.as_str() {
            "text" => "txt",
            "info" => "json",
            _ => "pdf",
        })
    }
    fn run(
        &self,
        path: &Path,
        ctx: &JobContext,
        stage: Option<&mut tempfile::NamedTempFile>,
    ) -> Result<String> {
        self.single(path, ctx, stage.context("PDF requires staging")?)
    }
}

pub fn self_check() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().canonicalize()?.join("test.pdf");
    fixture(&path, 2)?;
    let info = inspect(&path, "")?;
    ensure!(info.pages == 2 && !info.scanned, "Unexpected PDF output");
    ensure!(!render(&path, "", 1, 128)?.is_empty(), "Empty PDF render");
    Ok(())
}

pub fn fixture(path: &Path, count: usize) -> Result<()> {
    structure::fixture(path, count)
}
pub use export::multiple;

/// Run the same encoder and verification as export, without publishing.
pub fn estimate(path: &Path, edit: &Edit, valid: impl Fn() -> bool) -> Result<u64> {
    ensure!(
        edit.mode == "compress",
        "Only compression supports estimation"
    );
    edit.validate()?;
    let dir = tempfile::tempdir()?;
    let mut stage = tempfile::NamedTempFile::new_in(dir.path().canonicalize()?)?;
    let cancel = std::sync::atomic::AtomicBool::new(false);
    edit.single(
        path,
        &JobContext {
            cancel: &cancel,
            progress: &|_| {
                if !valid() {
                    cancel.store(true, std::sync::atomic::Ordering::Release)
                }
            },
        },
        &mut stage,
    )?;
    Ok(stage.as_file().metadata()?.len())
}

pub(crate) use export::Batch;
pub(crate) fn editable_text(path: &Path, spec: &str, ctx: &JobContext) -> Result<(String, usize)> {
    let doc = open(path, "")?;
    let selected = ranges(spec, doc.count())?
        .into_iter()
        .flatten()
        .collect::<Vec<_>>();
    let mut data = String::new();
    for (n, i) in selected.iter().enumerate() {
        ctx.step(2 + (n * 40 / selected.len()) as u8)?;
        if n > 0 {
            data.push('\x0c');
        }
        data.push_str(&doc.text(i - 1)?);
        ensure!(
            data.len() <= 32 * 1024 * 1024,
            "Select fewer pages (32 MiB text limit)"
        );
    }
    Ok((data, selected.len()))
}
