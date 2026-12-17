use anyhow::{ensure, Context, Result};
use base64::{engine::general_purpose::STANDARD, Engine};
use image::{DynamicImage, ImageFormat};
use serde::Serialize;
use std::{
    fs::{self, File},
    io::{BufReader, Cursor, Read, Seek},
    path::{Path, PathBuf},
    time::UNIX_EPOCH,
};

pub const MAX_BATCH: usize = 16_384;
pub const IMAGE_BYTES: u64 = 64 * 1024 * 1024;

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

pub fn selected(path: &Path, directory: bool) -> Result<PathBuf> {
    ensure!(!path.is_symlink(), "Symbolic links are unsupported");
    let canonical = path.canonicalize()?;
    let meta = canonical.metadata()?;
    ensure!(
        if directory {
            meta.is_dir()
        } else {
            meta.is_file()
        },
        "Choose regular files or directories"
    );
    #[cfg(windows)]
    validate(&canonical, directory)?;
    ensure!(
        canonical.to_str().is_some(),
        "File name is not valid Unicode"
    );
    Ok(canonical)
}

#[derive(Clone, Serialize, Debug)]
pub struct Info {
    pub path: PathBuf,
    pub name: String,
    pub size: u64,
    pub format: String,
    pub modified: Option<u64>,
    pub dimensions: Option<(u32, u32)>,
    pub image: bool,
    pub readonly: bool,
}

pub fn inspect(path: &Path) -> Result<Info> {
    validate(path, false)?;
    inspect_selected(path)
}

pub fn inspect_selected(path: &Path) -> Result<Info> {
    let mut file = File::open(path)?;
    let meta = file.metadata()?;
    let mut bytes = Vec::new();
    (&mut file).take(32).read_to_end(&mut bytes)?;
    let detected = image::guess_format(&bytes).ok();
    let svg = crate::imaging::svg_hint(path, &bytes);
    let avif = crate::imaging::avif_hint(&bytes);

    let image = svg
        || avif
        || matches!(
            detected,
            Some(
                ImageFormat::Jpeg
                    | ImageFormat::Png
                    | ImageFormat::WebP
                    | ImageFormat::Tiff
                    | ImageFormat::Ico
                    | ImageFormat::Bmp
                    | ImageFormat::Avif
            )
        );
    let format = match detected {
        _ if svg => "SVG".into(),
        _ if avif => "AVIF".into(),
        Some(f) => f
            .extensions_str()
            .first()
            .unwrap_or(&"unknown")
            .to_ascii_uppercase(),
        None if bytes.starts_with(b"%PDF-") => "PDF".into(),
        None if bytes.starts_with(b"PK\x03\x04") => "ZIP container".into(),
        None => path
            .extension()
            .and_then(|s| s.to_str())
            .map(|s| format!("{} (extension)", s.to_uppercase()))
            .unwrap_or_else(|| "Unknown".into()),
    };
    let dimensions = if image && meta.len() <= IMAGE_BYTES {
        file.rewind()?;
        if avif {
            heifer::read_info_reader(BufReader::new(file))
                .ok()
                .map(|i| (i.width, i.height))
        } else if svg {
            None
        } else {
            imagesize::reader_size(BufReader::new(file))
                .ok()
                .map(|size| (size.width as u32, size.height as u32))
        }
    } else {
        None
    };
    Ok(Info {
        path: path.to_owned(),
        name: path
            .file_name()
            .context("Missing filename")?
            .to_string_lossy()
            .into(),
        size: meta.len(),
        format,
        image,
        dimensions,
        readonly: meta.permissions().readonly(),
        modified: meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map(|d| d.as_secs()),
    })
}

pub fn decode(path: &Path) -> Result<DynamicImage> {
    Ok(crate::imaging::read_image(path, false)?.pixels)
}

pub fn thumbnail(path: &Path) -> Result<String> {
    let preview = decode(path)?.thumbnail(128, 128);
    let mut data = Cursor::new(Vec::new());
    preview.write_to(&mut data, ImageFormat::Png)?;
    Ok(format!(
        "data:image/png;base64,{}",
        STANDARD.encode(data.into_inner())
    ))
}
