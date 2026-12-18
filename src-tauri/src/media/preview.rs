use super::{
    probe,
    runner::{command, input, run},
    Media, Metadata,
};
use crate::processing::JobContext;
use anyhow::{ensure, Result};
use base64::{engine::general_purpose::STANDARD, Engine};
use std::{fs, path::Path};
use tempfile::{Builder, NamedTempFile};

/// A single seekable source frame, never a full-resolution IPC buffer.
pub fn still(path: &Path, at: f64, size: u32, ctx: &JobContext) -> Result<String> {
    super::validate_path(path)?;
    ensure!(
        (0.0..=604800.).contains(&at) && (1..=896).contains(&size),
        "Invalid thumbnail request"
    );
    let temp = NamedTempFile::new()?;
    let mut cmd = command(false);
    if at > 0. {
        cmd.args(["-ss", &at.to_string()]);
    }
    input(&mut cmd, path, 1);
    cmd.args([
        "-map",
        "0:V:0",
        "-an",
        "-frames:v",
        "1",
        "-vf",
        &format!("scale={size}:{size}:force_original_aspect_ratio=decrease"),
        "-threads",
        "1",
        "-c:v",
        "mjpeg",
        "-q:v",
        "4",
        "-f",
        "image2",
        "-update",
        "1",
    ])
    .arg(temp.path());
    run(cmd, ctx, 1., 30)?;
    ensure!(
        (1..=2_000_000).contains(&temp.as_file().metadata()?.len()),
        "No preview frame"
    );
    Ok(format!(
        "data:image/jpeg;base64,{}",
        STANDARD.encode(fs::read(temp.path())?)
    ))
}
/// Overview of a bounded time window. Only peak amplitudes go to the renderer.
pub fn wave(path: &Path, at: f64, length: f64, track: usize, ctx: &JobContext) -> Result<Vec<u16>> {
    super::validate_path(path)?;
    ensure!(
        (0.0..=604800.).contains(&at) && (0.001..=120.).contains(&length) && track < 128,
        "Invalid waveform window"
    );
    let temp = NamedTempFile::new()?;
    let mut cmd = command(false);
    cmd.args(["-ss", &at.to_string()]);
    input(&mut cmd, path, 1);
    cmd.args([
        "-vn",
        "-map",
        &format!("0:a:{track}"),
        "-t",
        &length.to_string(),
        "-ac",
        "1",
        "-ar",
        "4000",
        "-c:a",
        "pcm_s16le",
        "-f",
        "s16le",
    ])
    .arg(temp.path());
    run(cmd, ctx, length, 60)?;
    ensure!(
        temp.as_file().metadata()?.len() <= 1_000_000,
        "Waveform limit exceeded"
    );
    let data = fs::read(temp.path())?;
    Ok(data
        .chunks(2 * data.len().div_ceil(1600).max(1))
        .map(|c| {
            c.as_chunks::<2>()
                .0
                .iter()
                .map(|s| i16::from_le_bytes([s[0], s[1]]).unsigned_abs())
                .max()
                .unwrap_or(0)
        })
        .collect())
}
pub fn clip(
    path: &Path,
    at: f64,
    dir: &Path,
    edit: Option<Media>,
    track: usize,
    ctx: &JobContext,
) -> Result<(NamedTempFile, String)> {
    ensure!(
        (0.0..=604800.).contains(&at) && track < 128,
        "Invalid preview range"
    );
    let info = probe(path, ctx)?;
    let mut sample = None;
    let mut summary = String::new();
    let mut start = at;
    let mut selected = track;
    if let Some(mut edit) = edit {
        edit.preview = true;
        edit.validate()?;
        ensure!(
            edit.extra.is_empty(),
            "Preview individual clips before merging"
        );
        let duration = edit.duration(&info)?;
        edit.end = (edit.start + 4.).min(if edit.end == 0. {
            info.duration
        } else {
            edit.end
        });
        let slice = edit.duration(&info)?;
        edit.fade_in = edit.fade_in.min(slice);
        edit.fade_out = edit.fade_out.min(slice);
        edit.target_mb *= slice / duration;
        let temp = Builder::new()
            .prefix("preview-")
            .suffix(&format!(".{}", edit.extension()?))
            .tempfile_in(dir)?;
        summary = edit.export(path, temp.path(), ctx)?;
        ensure!(
            temp.as_file().metadata()?.len() <= 128 * 1024 * 1024,
            "Preview exceeds 128 MiB"
        );
        if matches!(edit.format.as_str(), "gif" | "png") {
            return Ok((temp, summary));
        }
        sample = Some(temp);
        start = 0.;
        selected = 0;
    }
    let input_path = sample.as_ref().map_or(path, |s| s.path());
    let meta = if sample.is_some() {
        probe(input_path, ctx)?
    } else {
        info
    };
    let (temp, label) = proxy(input_path, &meta, dir, start, selected, ctx)?;
    Ok((temp, if summary.is_empty() { label } else { summary }))
}
fn proxy(
    path: &Path,
    m: &Metadata,
    dir: &Path,
    start: f64,
    track: usize,
    ctx: &JobContext,
) -> Result<(NamedTempFile, String)> {
    let visual = m.width != 0;
    let temp = Builder::new()
        .prefix("preview-")
        .suffix(if visual { ".webm" } else { ".wav" })
        .tempfile_in(dir)?;
    let mut cmd = command(false);
    if start > 0. {
        cmd.args(["-ss", &start.to_string()]);
    }
    input(&mut cmd, path, 1);
    cmd.args(["-t", "12", "-threads", "1", "-sn", "-fs", "12582913"]);
    if visual {
        cmd.args([
            "-map",
            "0:V:0",
            "-vf",
            "fps=20,scale=640:360:force_original_aspect_ratio=decrease:force_divisible_by=2",
            "-pix_fmt",
            "yuv420p",
            "-c:v",
            "libvpx",
            "-deadline",
            "realtime",
            "-cpu-used",
            "7",
            "-b:v",
            "650k",
            "-c:a",
            "libopus",
            "-b:a",
            "64k",
        ]);
    } else {
        cmd.args(["-c:a", "pcm_s16le", "-ar", "44100"]);
    }
    if !m.audio.is_empty() {
        cmd.args(["-map", &format!("0:a:{track}"), "-ac", "2"]);
    }
    cmd.arg(temp.path());
    run(cmd, ctx, 12., 90)?;
    ensure!(
        (100..=12 * 1024 * 1024).contains(&temp.as_file().metadata()?.len()),
        "Preview size out of range"
    );
    Ok((temp, "Source preview".into()))
}
