//! Compile portable recipes to the same concrete adapters used by the studios.
//! Runtime grants, session text and execution state never enter a recipe.
mod checkpoint;
mod execute;
use crate::{
    archive, documents, files, imaging, media, metadata, pdf, portable,
    processing::{Algorithm, Operation, Options, Task},
    vision,
};
use anyhow::{bail, ensure, Context, Result};
pub use checkpoint::{discard, review, Review};
use serde::{Deserialize, Serialize};
use std::{
    path::{Path, PathBuf},
    sync::{atomic::AtomicBool, Arc},
};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum Step {
    Image {
        edit: Box<imaging::Recipe>,
    },
    Media {
        edit: Box<media::Media>,
        merge: bool,
        watermark: bool,
    },
    Document {
        edit: Box<documents::Edit>,
    },
    Pdf {
        mode: String,
        quality: u8,
        dpi: u16,
        ranges: String,
        lossy: bool,
    },
    Archive {
        format: String,
        level: u32,
    },
    Extract {
        limit: u64,
    },
    Metadata {
        action: String,
    },
    Ocr {
        format: String,
        flags: u8,
        pages: String,
        best: bool,
    },
    Cutout {
        format: String,
        feather: u8,
        smooth: u8,
        full: bool,
    },
    Rename {
        pattern: String,
    },
    Filter {
        extensions: String,
    },
    Checksum {
        algorithm: Algorithm,
    },
    Info {},
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Plan {
    pub version: u8,
    pub steps: Vec<Step>,
    pub pattern: String,
    pub folders: bool,
    pub stop: bool,
}
#[derive(Debug, Clone)]
enum Action {
    Process(Operation, bool),
    Rename(String),
    Filter(Vec<String>),
}
#[derive(Debug)]
pub struct Run {
    actions: Vec<Action>,
    sources: Vec<checkpoint::Source>,
    journal: checkpoint::Journal,
    stopped: AtomicBool,
    grouped: bool,
}
#[derive(Debug, Clone, Serialize, Default)]
pub struct Ticket {
    pub group: String,
    pub steps: usize,
    pub index: usize,
    #[serde(skip)]
    pub run: Option<Arc<Run>>,
}

fn pattern(s: &str) -> Result<()> {
    let plain = s.replace("{name}", "x").replace("{n}", "1");
    ensure!(
        !plain.contains(['{', '}']) && s.len() <= 96,
        "Use {{name}} or {{n}} in a short filename"
    );
    portable::valid(&plain)
}
fn ext(path: &Path) -> String {
    path.extension()
        .unwrap_or_default()
        .to_string_lossy()
        .to_ascii_lowercase()
}
fn archive_format(path: &Path) -> String {
    if path
        .to_string_lossy()
        .to_ascii_lowercase()
        .ends_with(".tar.gz")
    {
        "tar.gz".into()
    } else {
        ext(path)
    }
}
fn accepts(list: &str, format: &str) -> bool {
    list.split_ascii_whitespace().any(|s| s == format)
}
const STILL: &str = "png jpg jpeg bmp webp gif avif ico tif tiff svg";
const MOVIE: &str = "mp4 m4v mkv mov avi webm mpeg mpg gif";
const AUDIO: &str = "aac mp3 wav flac ogg opus m4a aiff aif";
const DOC: &str =
    "doc docx odt txt rtf md markdown html htm ppt pptx odp xls xlsx ods csv tsv json pdf";
impl Plan {
    pub fn validate_portable(&self) -> Result<()> {
        self.compile(Path::new(""), "preview")?;
        Ok(())
    }
    fn compile(&self, models: &Path, mark: &str) -> Result<Vec<Action>> {
        ensure!(
            self.version == 1 && (1..=12).contains(&self.steps.len()),
            "Choose 1–12 steps from recipe version 1"
        );
        pattern(&self.pattern)?;
        let mut result = vec![];
        for (i, step) in self.steps.iter().enumerate() {
            let mut group = false;
            let operation = match step {
                Step::Image { edit } => {
                    ensure!(
                        edit.pattern == "{name}{suffix}" && !edit.keep_folders,
                        "Set naming and folders on the workflow"
                    );
                    Operation::Image { edit: edit.clone() }
                }
                Step::Media {
                    edit,
                    merge,
                    watermark,
                } => {
                    ensure!(
                        edit.sources().next().is_none()
                            && edit.text.is_empty()
                            && edit.pattern == "{name}{suffix}"
                            && !edit.sequence,
                        "No linked files or private text in recipes"
                    );
                    let mut edit = edit.clone();
                    if *watermark {
                        ensure!(!mark.trim().is_empty(), "Enter watermark text for this run");
                        edit.text = mark.into()
                    }
                    group = *merge;
                    Operation::Media { edit }
                }
                Step::Document { edit } => Operation::Document { edit: edit.clone() },
                Step::Pdf {
                    mode,
                    quality,
                    dpi,
                    ranges,
                    lossy,
                } => {
                    ensure!(
                        accepts(
                            "merge compress split raster images text embedded info extract",
                            mode
                        ) && ranges
                            .bytes()
                            .all(|c| c.is_ascii_digit() || b" ,-".contains(&c)),
                        "Unsupported PDF settings"
                    );
                    group = matches!(mode.as_str(), "merge" | "images");
                    Operation::Pdf {
                        edit: Box::new(pdf::Edit {
                            mode: mode.clone(),
                            quality: *quality,
                            dpi: *dpi,
                            ranges: ranges.clone(),
                            lossy: *lossy,
                            individual: mode == "split",
                            ..Default::default()
                        }),
                    }
                }
                Step::Archive { format, level } => {
                    group = format != "gz";
                    Operation::Archive {
                        edit: Box::new(archive::Edit {
                            action: "create".into(),
                            format: format.clone(),
                            level: *level,
                            max_mib: 16384,
                            max_entries: files::MAX_BATCH,
                            ..Default::default()
                        }),
                    }
                }
                Step::Extract { limit } => {
                    ensure!(*limit <= 1_048_576, "Extraction limit too high");
                    Operation::Archive {
                        edit: Box::new(archive::Edit {
                            action: "extract".into(),
                            format: "zip".into(),
                            level: 6,
                            max_mib: *limit,
                            max_entries: files::MAX_BATCH,
                            ..Default::default()
                        }),
                    }
                }
                Step::Metadata { action } => {
                    ensure!(
                        accepts("clear gps personal json", action),
                        "Unknown metadata action"
                    );
                    // A fresh image export without EXIF or ICC already drops private tags.
                    if action == "clear"
                        && matches!(result.last(),Some(Action::Process(Operation::Image{edit},_)) if !edit.keep_exif && !edit.keep_profile)
                    {
                        continue;
                    }
                    let remove = matches!(action.as_str(), "gps" | "personal");
                    Operation::Metadata {
                        edit: Box::new(metadata::Edit {
                            action: if remove {
                                "edit".into()
                            } else {
                                action.clone()
                            },
                            remove: if remove { vec![action.clone()] } else { vec![] },
                            ..Default::default()
                        }),
                    }
                }
                Step::Ocr {
                    format,
                    flags,
                    pages,
                    best,
                } => {
                    ensure!(
                        pages
                            .bytes()
                            .all(|c| c.is_ascii_digit() || b" ,-".contains(&c)),
                        "Invalid OCR range"
                    );
                    Operation::Vision {
                        edit: Box::new(vision::Edit {
                            model: if *best { "best" } else { "fast" }.into(),
                            flags: *flags,
                            pages: pages.clone(),
                            format: format.clone(),
                            dir: models.into(),
                            ..Default::default()
                        }),
                    }
                }
                Step::Cutout {
                    format,
                    smooth,
                    feather,
                    full,
                } => Operation::Vision {
                    edit: Box::new(vision::Edit {
                        model: if *full { "full" } else { "compact" }.into(),
                        format: format.clone(),
                        smooth: *smooth,
                        feather: *feather,
                        background: "transparent".into(),
                        dir: models.into(),
                        ..Default::default()
                    }),
                },
                Step::Info {} => Operation::Info,
                Step::Checksum { algorithm } => Operation::Checksum {
                    algorithm: *algorithm,
                },
                Step::Rename { pattern: p } => {
                    pattern(p)?;
                    result.push(Action::Rename(p.clone()));
                    continue;
                }
                Step::Filter { extensions } => {
                    let list: Vec<_> = extensions
                        .split_whitespace()
                        .map(|s| s.to_ascii_lowercase())
                        .collect();
                    ensure!(
                        i > 0
                            && !list.is_empty()
                            && extensions.len() <= 128
                            && list
                                .iter()
                                .all(|s| s.bytes().all(|b| b.is_ascii_alphanumeric())),
                        "Filter requires preceding output and extensions"
                    );
                    result.push(Action::Filter(list));
                    continue;
                }
            };
            options(operation.clone(), None)
                .validate()
                .with_context(|| format!("Step {}", i + 1))?;
            result.push(Action::Process(operation, group));
        }
        Ok(result)
    }
}
fn options(operation: Operation, directory: Option<PathBuf>) -> Options {
    let report = matches!(operation, Operation::Checksum { .. } | Operation::Info);
    Options {
        operation,
        directory,
        report,
        overwrite: false,
        suffix: String::new(),
    }
}

fn compatible(op: &Operation, f: &str) -> bool {
    match op {
        Operation::Image { .. } => accepts(STILL, f),
        Operation::Vision { edit } if matches!(edit.model.as_str(), "fast" | "best") => {
            f == "pdf"
                || if edit.format == "pdf" {
                    accepts("png jpeg jpg webp", f)
                } else {
                    accepts(STILL, f)
                }
        }
        Operation::Vision { .. } => accepts(STILL, f),
        Operation::Metadata { .. } => accepts(
            "jpg jpeg png mp4 mov m4a mp3 flac mkv webm wav ogg opus pdf docx pptx xlsx",
            f,
        ),
        Operation::Document { .. } => accepts(DOC, f),
        Operation::Media { edit } => {
            accepts(MOVIE, f) || accepts(AUDIO, f) && accepts(AUDIO, &edit.format)
        }
        Operation::Pdf { edit } => {
            if edit.mode == "images" {
                accepts("jpg jpeg png webp", f)
            } else {
                f == "pdf"
            }
        }
        Operation::Archive { edit } if edit.action == "extract" => accepts("zip tar 7z gz", f),
        _ => true,
    }
}
fn preflight(actions: &[Action], source: &Path) -> Result<()> {
    let mut f = ext(source);
    if f.is_empty() {
        f = "(none)".into()
    }
    for (i, a) in actions.iter().enumerate() {
        match a {
            Action::Filter(list) => {
                if !f.is_empty() {
                    ensure!(list.contains(&f), "Step {} filters out {f}", i + 1)
                }
            }
            Action::Rename(_) => {}
            Action::Process(op, _) => {
                ensure!(
                    f.is_empty() || compatible(op, &f),
                    "Step {} cannot process .{f}",
                    i + 1
                );
                f = match op {
                    Operation::Archive { edit } if edit.action == "extract" => String::new(),
                    Operation::Pdf { edit } if edit.mode == "raster" => edit.format.clone(),
                    Operation::Pdf { edit } if edit.mode == "embedded" => String::new(),
                    Operation::Metadata { edit } if edit.action != "json" => f,
                    Operation::Info => "json".into(),
                    Operation::Checksum { .. } => "txt".into(),
                    _ => crate::processing::registry(op)?
                        .extension()
                        .unwrap_or("")
                        .rsplit('.')
                        .next()
                        .unwrap_or("")
                        .into(),
                };
            }
        }
    }
    Ok(())
}
impl Ticket {
    pub fn tasks(
        plan: Plan,
        items: Vec<(PathBuf, PathBuf)>,
        destination: Option<PathBuf>,
        config: &Path,
        mark: &str,
        resume: Option<&str>,
    ) -> Result<Vec<Task>> {
        ensure!(
            !items.is_empty() && items.len() <= files::MAX_BATCH,
            "Select 1–16,384 inputs"
        );
        let actions = plan.compile(&config.join("vision-packs-v1"), mark)?;
        let grouped = actions
            .iter()
            .any(|a| matches!(a, Action::Process(_, true)));
        let mut sources = Vec::with_capacity(items.len());
        for (path, folder) in items {
            preflight(&actions, &path).with_context(|| {
                format!(
                    "Check {}",
                    path.file_name().unwrap_or_default().to_string_lossy()
                )
            })?;
            sources.push(checkpoint::Source::new(path, folder)?);
        }
        if let Some(dir) = &destination {
            files::validate(dir, true)?
        }
        let journal = checkpoint::Journal::create(
            config,
            plan,
            &mut sources,
            destination.clone(),
            grouped,
            resume,
        )?;
        let count = if grouped { 1 } else { sources.len() };
        let run = Arc::new(Run {
            actions,
            sources,
            journal,
            grouped,
            stopped: AtomicBool::new(false),
        });
        Ok((0..count)
            .map(|index| {
                let ticket = Self {
                    group: run.journal.id.clone(),
                    steps: run.actions.len(),
                    index,
                    run: Some(run.clone()),
                };
                Task {
                    source: run.sources[index].path.clone(),
                    protected: Arc::default(),
                    options: options(Operation::Workflow { ticket }, destination.clone()),
                }
            })
            .collect())
    }
}
