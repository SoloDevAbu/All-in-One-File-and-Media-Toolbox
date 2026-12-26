use crate::files::{decode, inspect_selected, validate};
use crate::imaging::Recipe;
use anyhow::{bail, ensure, Context, Result};
use image::{codecs::webp::WebPEncoder, DynamicImage};
use serde::{Deserialize, Serialize};
use sha2::Digest;
use std::{
    fs::{self, File},
    io::{BufWriter, Read, Write},
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
};
use tempfile::NamedTempFile;

#[derive(Deserialize, Serialize, Debug, Clone, Copy)]
pub enum Algorithm {
    #[serde(rename = "MD5")]
    Md5,
    #[serde(rename = "SHA-1")]
    Sha1,
    #[serde(rename = "SHA-256")]
    Sha256,
}
#[derive(Deserialize, Serialize, Debug, Clone, Copy)]
#[serde(rename_all = "lowercase")]
pub enum Format {
    Jpg,
    Png,
    Webp,
}
#[derive(Deserialize, Serialize, Debug, Clone)]
#[serde(tag = "tool", rename_all = "lowercase", deny_unknown_fields)]
pub enum Operation {
    #[serde(skip_deserializing)]
    Workflow {
        ticket: crate::workflow::Ticket,
    },
    Vision {
        edit: Box<crate::vision::Edit>,
    },
    Metadata {
        edit: Box<crate::metadata::Edit>,
    },
    #[serde(skip_deserializing)]
    Rename {
        #[serde(skip)]
        edit: Box<crate::rename::Transaction>,
    },
    Archive {
        edit: Box<crate::archive::Edit>,
    },
    Document {
        edit: Box<crate::documents::Edit>,
    },
    Pdf {
        edit: Box<crate::pdf::Edit>,
    },
    Info,
    Checksum {
        algorithm: Algorithm,
    },
    Convert {
        format: Format,
    },
    Image {
        edit: Box<Recipe>,
    },
    Media {
        edit: Box<crate::media::Media>,
    },
}

#[derive(Deserialize, Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct Options {
    pub operation: Operation,
    pub directory: Option<PathBuf>,
    pub suffix: String,
    pub overwrite: bool,
    pub report: bool,
}
impl Options {
    pub fn validate(&self) -> Result<()> {
        ensure!(
            self.suffix.len() <= 32
                && self
                    .suffix
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || "-_".contains(c)),
            "Use up to 32 letters, digits, hyphens or underscores"
        );
        if let Operation::Vision { edit } = &self.operation {
            edit.validate()?;
            ensure!(
                !self.overwrite && !self.report,
                "Vision exports preserve originals"
            );
        }
        if let Operation::Metadata { edit } = &self.operation {
            edit.validate()?;
            ensure!(
                !self.overwrite && !self.report,
                "Metadata jobs preserve originals"
            );
        }
        if let Operation::Archive { edit } = &self.operation {
            edit.validate()?;
            ensure!(
                !self.overwrite && !self.report,
                "Archive jobs preserve originals"
            );
        }
        if let Operation::Document { edit } = &self.operation {
            edit.validate()?;
            ensure!(!self.overwrite, "Document jobs preserve originals");
        }
        if let Operation::Pdf { edit } = &self.operation {
            edit.validate()?;
            ensure!(!self.overwrite, "PDF jobs preserve originals");
        }
        if let Operation::Image { edit } = &self.operation {
            edit.validate()?;
        }
        if let Operation::Media { edit } = &self.operation {
            edit.validate()?;
            ensure!(!self.overwrite, "Media jobs preserve existing files");
        }
        if let Some(dir) = &self.directory {
            validate(dir, true)?;
        }
        Ok(())
    }
}

#[derive(Clone)]
pub struct Task {
    pub source: PathBuf,
    pub options: Options,
    pub protected: Arc<Vec<PathBuf>>,
}
#[derive(Default, Serialize, Clone, Debug)]
pub struct Output {
    pub value: String,
    pub input_bytes: u64,
    pub output_bytes: u64,
    pub path: Option<PathBuf>,
}

pub struct JobContext<'a> {
    pub cancel: &'a AtomicBool,
    pub progress: &'a dyn Fn(u8),
}
impl JobContext<'_> {
    pub(crate) fn step(&self, percent: u8) -> Result<()> {
        ensure!(!self.cancel.load(Ordering::Acquire), "Cancelled");
        (self.progress)(percent);
        Ok(())
    }
}

// Adapters write only to a staging file. The engine owns publication and cleanup.
pub trait Processor: Sync {
    fn run(
        &self,
        source: &Path,
        ctx: &JobContext,
        stage: Option<&mut NamedTempFile>,
    ) -> Result<String>;
    fn extension(&self) -> Option<&'static str> {
        None
    }
}
struct Information;
// The task owns the recipe for the entire run. Borrow even large grouped
// operations so dispatch doesn't copy file lists, page maps or credentials.
pub fn registry(operation: &Operation) -> Result<&dyn Processor> {
    Ok(match operation {
        Operation::Workflow { .. } => bail!("A workflow requires an authorized task"),
        Operation::Vision { edit } => edit.as_ref(),
        Operation::Metadata { edit } => edit.as_ref(),
        Operation::Rename { edit } => edit.as_ref(),
        Operation::Archive { edit } => edit.as_ref(),
        Operation::Document { edit } => edit.as_ref(),
        Operation::Pdf { edit } => edit.as_ref(),
        Operation::Media { edit } => edit.as_ref(),
        Operation::Image { edit } => edit.as_ref(),
        Operation::Info => &Information,
        Operation::Checksum { algorithm } => algorithm,
        Operation::Convert { format } => format,
    })
}
impl Processor for Information {
    fn run(&self, path: &Path, ctx: &JobContext, _: Option<&mut NamedTempFile>) -> Result<String> {
        ctx.step(25)?;
        Ok(serde_json::to_string_pretty(&inspect_selected(path)?)?)
    }
}

fn digest<D: Digest>(path: &Path, ctx: &JobContext) -> Result<String> {
    let mut hash = D::new();
    let mut file = File::open(path)?;
    let meta = file.metadata()?;
    let mut buffer = vec![0; meta.len().clamp(1, 256 * 1024) as usize];
    let mut read = 0u64;
    let mut percent = 0;
    loop {
        let n = file.read(&mut buffer)?;
        if n == 0 {
            break;
        }
        read += n as u64;
        ensure!(read <= meta.len(), "File changed during hashing");
        hash.update(&buffer[..n]);
        let next = (read as u128 * 95 / meta.len() as u128) as u8;
        if next != percent || ctx.cancel.load(Ordering::Acquire) {
            ctx.step(next)?;
            percent = next;
        }
    }
    ensure!(
        read == meta.len() && file.metadata()?.modified().ok() == meta.modified().ok(),
        "File changed during hashing"
    );
    use std::fmt::Write as _;
    let mut hex = String::with_capacity(<D as Digest>::output_size() * 2);
    for byte in hash.finalize() {
        write!(hex, "{byte:02x}")?;
    }
    Ok(hex)
}
impl Processor for Algorithm {
    fn run(&self, path: &Path, ctx: &JobContext, _: Option<&mut NamedTempFile>) -> Result<String> {
        match self {
            Algorithm::Md5 => digest::<md5::Md5>(path, ctx),
            Algorithm::Sha1 => digest::<sha1::Sha1>(path, ctx),
            Algorithm::Sha256 => digest::<sha2::Sha256>(path, ctx),
        }
    }
}

impl Processor for Format {
    fn extension(&self) -> Option<&'static str> {
        Some(match self {
            Format::Jpg => "jpg",
            Format::Png => "png",
            Format::Webp => "webp",
        })
    }
    fn run(
        &self,
        path: &Path,
        ctx: &JobContext,
        stage: Option<&mut NamedTempFile>,
    ) -> Result<String> {
        ctx.step(10)?;
        let img = decode(path)?;
        ctx.step(55)?;
        let mut out = BufWriter::with_capacity(128 * 1024, stage.context("Missing output")?);
        let summary = format!("{} × {} px", img.width(), img.height());
        match self {
            Format::Png => crate::files::write_png(&img, &mut out)?,
            Format::Webp => DynamicImage::ImageRgba8(img.into_rgba8())
                .write_with_encoder(WebPEncoder::new_lossless(&mut out))?,
            Format::Jpg if !img.color().has_alpha() => {
                toolbox_jpeg::rgb(&mut out, &img.into_rgb8(), 90)?;
            }
            Format::Jpg => {
                let mut rgb = image::RgbImage::new(img.width(), img.height());
                for (dst, src) in rgb.pixels_mut().zip(img.into_rgba8().pixels()) {
                    let alpha = src[3] as u16;
                    for i in 0..3 {
                        dst[i] = ((src[i] as u16 * alpha + 255 * (255 - alpha) + 127) / 255) as u8;
                    }
                }
                toolbox_jpeg::rgb(&mut out, &rgb, 90)?;
            }
        }
        out.flush()?;
        Ok(summary)
    }
}

fn publish(task: &Task, dir: &Path, ext: &str, mut stage: NamedTempFile) -> Result<PathBuf> {
    let stem = task
        .source
        .file_stem()
        .and_then(|s| s.to_str())
        .context("Invalid filename")?;
    let base = match &task.options.operation {
        Operation::Media { edit } => edit.stem(stem, &task.options.suffix)?,
        Operation::Image { edit } => edit.stem(stem, &task.options.suffix)?,
        _ => format!("{}{}", stem, task.options.suffix),
    };
    for n in 0..10000 {
        let name = if n == 0 {
            format!("{base}.{ext}")
        } else {
            format!("{base} ({n}).{ext}")
        };
        let target = dir.join(name);
        if task.options.overwrite && n == 0 && target.try_exists()? {
            let meta = fs::symlink_metadata(&target)?;
            ensure!(meta.is_file(), "Output is not a regular file");
            if task
                .protected
                .iter()
                .chain(std::iter::once(&task.source))
                .any(|p| same_file::is_same_file(p, &target).unwrap_or(true))
            {
                continue;
            }
            stage.persist(&target)?;
            return Ok(target);
        }
        match stage.persist_noclobber(&target) {
            Ok(_) => return Ok(target),
            Err(err) if err.error.kind() == std::io::ErrorKind::AlreadyExists => stage = err.file,
            Err(err) => return Err(err.error.into()),
        }
    }
    bail!("Too many files with this name")
}

pub fn process(task: &Task, ctx: &JobContext) -> Result<Output> {
    ctx.step(1)?;
    if let Operation::Workflow { ticket } = &task.options.operation {
        return ticket.process(task, ctx);
    }
    if matches!(task.options.operation, Operation::Rename { .. }) {
        let value = registry(&task.options.operation)?.run(&task.source, ctx, None)?;
        return Ok(Output {
            value,
            ..Default::default()
        });
    }
    if !matches!(task.options.operation, Operation::Convert { .. }) {
        validate(&task.source, false)?;
    }
    task.options.validate()?;
    if let Operation::Archive { edit } = &task.options.operation {
        if edit.action == "extract" {
            return edit.extract(task, ctx);
        }
    }
    if let Operation::Document { edit } = &task.options.operation {
        if edit.multiple() {
            return crate::documents::multiple(task, edit, ctx);
        }
    }
    if let Operation::Pdf { edit } = &task.options.operation {
        if edit.multiple() {
            return crate::pdf::multiple(task, edit, ctx);
        }
    }
    if let Operation::Media { edit } = &task.options.operation {
        if edit.parts > 1 {
            return crate::media::split(task, edit, ctx);
        }
    }
    let tool = registry(&task.options.operation)?;
    let extension = match &task.options.operation {
        Operation::Metadata { edit } if edit.action != "json" => {
            crate::metadata::extension(&task.source)
        }
        _ => tool.extension(),
    };
    let dir = task
        .options
        .directory
        .as_deref()
        .unwrap_or(task.source.parent().context("Invalid input")?);
    let mut output_dir = dir.to_path_buf();
    if let Operation::Image { edit } = &task.options.operation {
        if task.options.directory.is_some() && edit.keep_folders {
            for part in edit.relative.components() {
                ensure!(
                    matches!(part, std::path::Component::Normal(_)),
                    "Invalid folder name"
                );
                output_dir.push(part);
                match fs::create_dir(&output_dir) {
                    Ok(()) => {}
                    Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
                    Err(e) => return Err(e.into()),
                }
                validate(&output_dir, true)?;
            }
        }
    }
    let dir = output_dir.as_path();
    let ext = extension.or({
        if task.options.report {
            Some(match task.options.operation {
                Operation::Info => "info.json",
                _ => "checksum.txt",
            })
        } else {
            None
        }
    });
    let mut stage = ext
        .map(|_| NamedTempFile::new_in(dir))
        .transpose()
        .context("Cannot create output in this folder")?;
    let value = tool.run(&task.source, ctx, stage.as_mut())?;
    ctx.step(96)?;
    let path = if let (Some(mut file), Some(ext)) = (stage, ext) {
        if extension.is_none() {
            writeln!(file, "{value}")?;
        }
        file.as_file().sync_all()?;
        ctx.step(99)?;
        Some(publish(task, dir, ext, file)?)
    } else {
        None
    };
    let mut input_bytes = task.source.metadata().map_or(0, |m| m.len());
    if let Operation::Media { edit } = &task.options.operation {
        for source in &edit.extra {
            input_bytes += source.metadata().map_or(0, |m| m.len());
        }
    }
    if let Operation::Pdf { edit } = &task.options.operation {
        for p in &edit.extra {
            input_bytes += p.metadata()?.len();
        }
    }
    if let Operation::Archive { edit } = &task.options.operation {
        if edit.action == "create" {
            input_bytes = edit
                .members
                .iter()
                .filter_map(|(p, _)| p.metadata().ok())
                .map(|m| m.len())
                .sum();
        }
    }
    let output_bytes = path
        .as_ref()
        .and_then(|p| p.metadata().ok())
        .map_or(0, |m| m.len());
    Ok(Output {
        value,
        path,
        input_bytes,
        output_bytes,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_unknown_operations_and_formats() {
        for input in [
            r#"{"tool":"shell"}"#,
            r#"{"tool":"convert","format":"exe"}"#,
            r#"{"tool":"checksum","algorithm":"invalid"}"#,
        ] {
            assert!(serde_json::from_str::<Operation>(input).is_err());
        }
    }
    #[test]
    fn rejects_unsafe_suffixes() {
        let mut opts = Options {
            operation: Operation::Info,
            directory: None,
            suffix: String::new(),
            overwrite: false,
            report: false,
        };
        for suffix in [
            "../test",
            "a\\b",
            ":stream",
            " ",
            "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
        ] {
            opts.suffix = suffix.to_string();
            assert!(opts.validate().is_err());
        }
    }
}
