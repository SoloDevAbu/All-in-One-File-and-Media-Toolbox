//! Static argument plans for a local, network-disabled FFmpeg build.
mod encode;
mod probe;

pub mod preview;
pub mod runner;
use crate::{imaging::Crop, processing::JobContext};
use anyhow::{bail, ensure, Result};
pub use probe::{probe, Metadata};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

pub(crate) fn validate_path(path: &Path) -> Result<()> {
    crate::files::validate(path, false)?;
    // FFmpeg's image2 demuxer can interpret numbered paths as sequences.
    ensure!(
        !path.to_string_lossy().contains('%'),
        "Rename media paths containing a percent sign before processing"
    );
    Ok(())
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase", deny_unknown_fields)]
pub struct Media {
    pub format: String,
    pub video: String,
    pub audio: String,
    pub mode: String,
    pub quality: u8,
    pub bitrate: u32,
    pub audio_rate: u32,
    pub target_mb: f64,
    pub width: u32,
    pub height: u32,
    pub fps: f64,
    pub track: usize,
    pub subtitles: bool,
    pub start: f64,
    pub end: f64,
    pub speed: f64,
    pub crop: Option<Crop>,
    pub rotation: u16,
    pub flip_x: bool,
    pub flip_y: bool,
    pub gain: f64,
    pub normalize: bool,
    pub fade_in: f64,
    pub fade_out: f64,
    pub sample_rate: u32,
    pub channels: u8,
    pub colors: u16,
    pub loops: i32,
    pub dither: bool,
    pub sequence: bool,
    pub extra: Vec<PathBuf>,
    pub text: String,
    pub logo: Option<PathBuf>,
    pub pattern: String,
    pub parts: u8,
    #[serde(skip)]
    pub index: usize,
    #[serde(skip)]
    pub preview: bool,
}
impl Default for Media {
    fn default() -> Self {
        Self {
            format: "mp4".into(),
            video: "auto".into(),
            audio: "aac".into(),
            mode: "balanced".into(),
            quality: 75,
            bitrate: 0,
            audio_rate: 128,
            target_mb: 0.,
            width: 0,
            height: 0,
            fps: 0.,
            track: 0,
            subtitles: false,
            start: 0.,
            end: 0.,
            speed: 1.,
            crop: None,
            rotation: 0,
            flip_x: false,
            flip_y: false,
            gain: 0.,
            normalize: false,
            fade_in: 0.,
            fade_out: 0.,
            sample_rate: 0,
            channels: 0,
            colors: 256,
            loops: 0,
            dither: true,
            sequence: false,
            extra: vec![],
            text: String::new(),
            logo: None,
            pattern: "{name}{suffix}".into(),
            parts: 1,
            index: 1,
            preview: false,
        }
    }
}
impl Media {
    pub fn extension(&self) -> Result<&'static str> {
        const TYPES: [&str; 17] = [
            "mp4", "mkv", "mov", "webm", "avi", "mpeg", "m4v", "mp3", "wav", "flac", "aac", "m4a",
            "ogg", "opus", "aiff", "gif", "png",
        ];
        TYPES
            .into_iter()
            .find(|&f| f == self.format)
            .ok_or_else(|| anyhow::anyhow!("Invalid media container"))
    }
    pub fn mux(&self) -> &str {
        match self.format.as_str() {
            "mkv" => "matroska",
            "m4v" | "m4a" => "ipod",
            "mpeg" => "vob",
            "aac" => "adts",
            "png" => "image2",
            f => f,
        }
    }
    pub fn threads(&self) -> u8 {
        let budget = std::thread::available_parallelism()
            .map_or(1, usize::from)
            .saturating_sub(1)
            .clamp(1, 4) as u8;
        match self.mode.as_str() {
            "power" => 1,
            "performance"
                if self.extra.is_empty()
                    && !matches!(self.video.as_str(), "auto" | "h264" | "hevc") =>
            {
                budget.min(2)
            }
            "performance" => budget,
            _ => budget.min(2),
        }
    }
    pub fn movie(&self) -> bool {
        matches!(
            self.format.as_str(),
            "mp4" | "mkv" | "mov" | "m4v" | "webm" | "avi" | "mpeg"
        )
    }
    pub fn visual(&self) -> bool {
        self.movie() || matches!(self.format.as_str(), "gif" | "png")
    }
    pub fn copy(&self) -> bool {
        self.video == "copy" && self.movie()
    }
    pub fn stem(&self, name: &str, suffix: &str) -> Result<String> {
        let pattern = self.pattern.replace("{format}", self.extension()?);
        let temp = crate::imaging::Recipe {
            pattern,
            index: self.index,
            ..Default::default()
        };
        temp.validate()?;
        temp.stem(name, suffix)
    }
    pub fn validate(&self) -> Result<()> {
        let f = self.extension()?;
        self.stem("test", "")?;
        ensure!(
            matches!(self.mode.as_str(), "balanced" | "performance" | "power")
                && (1..=100).contains(&self.quality)
                && self.bitrate <= 200000
                && (32..=320).contains(&self.audio_rate)
                && (0.0..=100000.).contains(&self.target_mb),
            "Invalid resource or bitrate settings"
        );
        ensure!(
            self.width <= 8192
                && self.height <= 8192
                && self.width as u64 * self.height as u64 <= 36_000_000
                && (self.fps == 0. || (1.0..=120.).contains(&self.fps))
                && self.track < 128,
            "Invalid dimensions, fps or track"
        );
        ensure!(
            (0.0..=604800.).contains(&self.start)
                && (self.end == 0. || (self.end > self.start && self.end <= 604800.))
                && (0.5..=2.).contains(&self.speed)
                && matches!(self.rotation, 0 | 90 | 180 | 270),
            "Invalid time range or transform"
        );
        ensure!(
            (-60.0..=24.).contains(&self.gain)
                && (0.0..=600.).contains(&self.fade_in)
                && (0.0..=600.).contains(&self.fade_out)
                && matches!(
                    self.sample_rate,
                    0 | 8000 | 16000 | 22050 | 24000 | 32000 | 44100 | 48000 | 96000
                )
                && self.channels <= 2,
            "Invalid audio settings"
        );
        ensure!(
            (4..=256).contains(&self.colors)
                && (-1..=65535).contains(&self.loops)
                && (1..=64).contains(&self.parts)
                && self.extra.len() < if self.sequence { 64 } else { 16 },
            "Too many segments, images, inputs or colors"
        );
        ensure!(
            self.text.len() <= 80
                && self.text.bytes().all(|b| (32..127).contains(&b))
                && !(self.logo.is_some() && !self.text.is_empty()),
            "Use up to 80 printable ASCII characters or one image watermark"
        );
        let v = self.video.as_str();
        let a = self.audio.as_str();
        let compatible = match f {
            "mp4" | "m4v" | "mov" => {
                matches!(v, "auto" | "mpeg4" | "h264" | "hevc" | "copy")
                    && matches!(a, "aac" | "none" | "copy")
            }
            "webm" => matches!(v, "vp8" | "vp9" | "copy") && matches!(a, "opus" | "copy" | "none"),
            "mkv" => {
                matches!(
                    v,
                    "auto" | "mpeg4" | "vp8" | "vp9" | "h264" | "hevc" | "copy"
                ) && matches!(a, "aac" | "opus" | "mp3" | "flac" | "none" | "copy")
            }
            "avi" => {
                matches!(v, "mpeg4" | "copy") && matches!(a, "mp3" | "pcm_s16le" | "none" | "copy")
            }
            "mpeg" => matches!(v, "mpeg2video" | "copy") && matches!(a, "mp2" | "copy" | "none"),
            "mp3" => a == "mp3",
            "flac" => a == "flac",
            "ogg" | "opus" => a == "opus",
            "aac" | "m4a" => a == "aac",
            "wav" => a == "pcm_s16le",
            "aiff" => a == "pcm_s16be",
            "gif" | "png" => a == "none",
            _ => false,
        };
        ensure!(compatible, "Incompatible codec and container");
        ensure!(
            a != "copy" || self.copy(),
            "Copy audio only with fast remux"
        );
        ensure!(
            !self.copy()
                || (self.extra.is_empty()
                    && self.crop.is_none()
                    && self.width == 0
                    && self.height == 0
                    && self.fps == 0.
                    && self.speed == 1.
                    && self.rotation == 0
                    && !self.flip_x
                    && !self.flip_y
                    && self.text.is_empty()
                    && self.logo.is_none()
                    && self.target_mb == 0.
                    && self.bitrate == 0),
            "Stream copy cannot apply video edits"
        );
        ensure!(
            a != "copy"
                || (self.gain == 0.
                    && !self.normalize
                    && self.fade_in == 0.
                    && self.fade_out == 0.
                    && self.channels == 0
                    && self.sample_rate == 0),
            "Audio filters require encoding"
        );
        ensure!(
            !self.sequence || (f == "gif" && !self.extra.is_empty() && self.fps >= 1.),
            "Select 2–64 still images and a frame rate"
        );
        ensure!(
            self.extra.is_empty()
                || (self.start == 0. && self.end == 0. && self.parts == 1 && !self.subtitles),
            "Trim or split clips separately before joining"
        );
        ensure!(
            !self.subtitles
                || (matches!(f, "mkv" | "webm" | "mp4" | "m4v" | "mov") && self.speed == 1.),
            "Subtitle copy requires a compatible container and normal speed"
        );
        ensure!(
            self.target_mb == 0. || self.movie(),
            "Target size requires encoded video"
        );
        Ok(())
    }
    pub fn sources(&self) -> impl Iterator<Item = &PathBuf> {
        self.extra.iter().chain(self.logo.iter())
    }
    pub fn duration(&self, m: &Metadata) -> Result<f64> {
        let end = if self.end > 0. {
            self.end.min(m.duration)
        } else {
            m.duration
        };
        ensure!(
            end > self.start || self.sequence || self.format == "png",
            "Choose a start before the end of the file"
        );
        Ok((end - self.start).max(0.001) / self.speed)
    }
    pub fn export(&self, path: &Path, output: &Path, ctx: &JobContext) -> Result<String> {
        self.validate()?;
        let mut sources = vec![probe(path, ctx)?];
        for p in &self.extra {
            sources.push(probe(p, ctx)?);
        }
        let m = &sources[0];
        if self.sequence {
            ensure!(
                sources.iter().all(|s| matches!(
                    s.video.as_str(),
                    "png" | "mjpeg" | "bmp" | "webp"
                ) && s.audio.is_empty()
                    && s.duration <= 0.1),
                "Use individual PNG, JPEG, BMP or WebP images for a sequence"
            );
        }
        if self.subtitles {
            ensure!(
                !m.subtitles.is_empty()
                    && m.subtitles.iter().all(|s| match self.format.as_str() {
                        "mkv" => matches!(
                            s.as_str(),
                            "ass"
                                | "subrip"
                                | "webvtt"
                                | "ssa"
                                | "hdmv_pgs_subtitle"
                                | "dvd_subtitle"
                        ),
                        "webm" => s == "webvtt",
                        _ => s == "mov_text",
                    }),
                "Cannot copy these subtitles into the selected container"
            );
        }
        let duration = if self.sequence {
            sources.len() as f64 / self.fps / self.speed
        } else if sources.len() > 1 {
            sources.iter().map(|m| m.duration).sum::<f64>() / self.speed
        } else {
            self.duration(m)?
        };
        ensure!(
            duration > 0. && duration <= 604800.,
            "Unsupported combined duration"
        );
        let sound = self.audio != "none" && !m.audio.is_empty();
        ensure!(
            !self.visual() || sources.iter().all(|s| s.width > 0),
            "A video stream is required"
        );
        ensure!(self.visual() || sound, "No audio stream found");
        ensure!(
            !sound || sources.iter().all(|s| s.audio.len() > self.track),
            "Audio track is unavailable in one or more clips"
        );
        ensure!(
            self.audio == "none"
                || sources
                    .iter()
                    .all(|s| s.audio.is_empty() == m.audio.is_empty()),
            "Select clips with matching audio or mute the output"
        );
        ensure!(
            self.fade_in.max(self.fade_out) <= duration,
            "Fade exceeds the selected duration"
        );
        ensure!(
            self.format != "png" || self.parts == 1,
            "Extract one frame at a time"
        );
        if let Some(p) = &self.logo {
            let logo = probe(p, ctx)?;
            ensure!(
                matches!(logo.video.as_str(), "png" | "mjpeg" | "webp" | "bmp"),
                "Choose a PNG, JPEG, BMP or WebP watermark"
            );
        }
        if self.copy() {
            let v = m.video.as_str();
            let a = m.audio.get(self.track).map(String::as_str).unwrap_or("");
            let (video, audio) = match self.format.as_str() {
                "mkv" => (true, true),
                "webm" => (
                    matches!(v, "vp8" | "vp9" | "av1"),
                    matches!(a, "opus" | "vorbis"),
                ),
                "avi" => (
                    matches!(v, "mpeg4" | "mjpeg"),
                    matches!(a, "mp3" | "pcm_s16le"),
                ),
                "mpeg" => (matches!(v, "mpeg1video" | "mpeg2video"), a == "mp2"),
                _ => (
                    matches!(v, "h264" | "hevc" | "mpeg4" | "av1"),
                    matches!(a, "aac" | "mp3" | "alac"),
                ),
            };
            ensure!(
                video && (!sound || self.audio != "copy" || audio),
                "Streams are incompatible with this container. Select an encoder."
            );
        }
        let target = (self.target_mb * 1_000_000.) as u64;
        let audio = if sound { self.audio_rate } else { 0 };
        let mut rate = if target > 0 {
            ((target as f64 * 0.0076 / duration) as u32).saturating_sub(audio)
        } else if self.bitrate > 0 {
            self.bitrate
        } else {
            let w = if self.width > 0 { self.width } else { m.width };
            let h = if self.height > 0 {
                self.height
            } else {
                m.height
            };
            let fps = if self.fps > 0. {
                self.fps
            } else {
                m.fps.clamp(1., 60.)
            };
            (w as f64 * h as f64 * fps * (0.015 + 0.19 * (self.quality as f64 / 100.).powi(2))
                / 1000.)
                .clamp(128., 150000.) as u32
        };
        let budget = fs2::available_space(output.parent().unwrap())?;
        runner::check_space(budget, target)?;
        let mut hw = matches!(self.video.as_str(), "auto" | "h264" | "hevc")
            && self.movie()
            && (cfg!(target_os = "macos") || cfg!(windows));
        for pass in 0..4 {
            ensure!(
                rate >= 32 || !self.movie(),
                "Target is too small for this duration and audio bitrate"
            );
            let result = self.encode(
                path,
                output,
                ctx,
                encode::Plan {
                    m,
                    sound,
                    duration,
                    rate: rate.min(200000),
                    hw,
                },
            );
            if result.is_err() && hw {
                ctx.step(4)?;
                hw = false;
                continue;
            }
            let encoder = result?;
            let len = output.metadata()?.len();
            ensure!(
                !self.preview || len <= 128 * 1024 * 1024,
                "Preview exceeds 128 MiB"
            );
            ensure!(len > 0, "Empty export. Check your timeline and streams.");
            if target == 0 || len <= target {
                let check = probe(output, ctx)?;
                ensure!(
                    if self.visual() {
                        check.width > 0
                    } else {
                        !check.audio.is_empty()
                    },
                    "No playable stream was written"
                );
                let fallback =
                    if self.movie() && !hw && matches!(self.video.as_str(), "h264" | "hevc") {
                        " · Software fallback"
                    } else {
                        ""
                    };
                return Ok(format!(
                    "{} · {:.2} s · {encoder}{fallback}",
                    self.format.to_uppercase(),
                    check.duration
                ));
            }
            rate = (rate as f64 * target as f64 / len as f64 * 0.90) as u32;
            if pass == 3 {
                break;
            }
        }
        bail!("Target size could not be reached. Increase the target or reduce resolution.")
    }
}

use crate::processing::{process, Operation, Output, Processor, Task};
impl Processor for Media {
    fn extension(&self) -> Option<&'static str> {
        Media::extension(self).ok()
    }
    fn run(
        &self,
        source: &Path,
        ctx: &JobContext,
        file: Option<&mut tempfile::NamedTempFile>,
    ) -> Result<String> {
        self.export(
            source,
            file.ok_or_else(|| anyhow::anyhow!("Missing output"))?
                .path(),
            ctx,
        )
    }
}

pub fn split(task: &Task, edit: &Media, ctx: &JobContext) -> Result<Output> {
    let info = probe(&task.source, ctx)?;
    let slice = edit.duration(&info)? * edit.speed / f64::from(edit.parts);
    ensure!(slice >= 0.1, "Segments must be at least 100 ms");
    let mut out = Output {
        value: format!("{} segments", edit.parts),
        input_bytes: task.source.metadata()?.len(),
        ..Default::default()
    };
    for i in 0..edit.parts {
        let mut piece = edit.clone();
        piece.parts = 1;
        piece.start += slice * f64::from(i);
        piece.end = piece.start + slice;
        piece.pattern = format!("{}-{:02}", edit.pattern, i + 1);
        let mut job = task.clone();
        job.options.operation = Operation::Media {
            edit: Box::new(piece),
        };
        let progress = |p: u8| {
            (ctx.progress)(((u16::from(i) * 100 + u16::from(p)) / u16::from(edit.parts)) as u8)
        };
        let result = process(
            &job,
            &JobContext {
                cancel: ctx.cancel,
                progress: &progress,
            },
        )?;
        if i == 0 {
            out.path = result.path;
        }
        out.output_bytes += result.output_bytes;
    }
    Ok(out)
}

/// Exercise both bundled executables without relying on a shell or external files.
pub fn self_check() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let folder = dir.path().canonicalize()?;
    let path = folder.join("test.mp4");
    let ctx = JobContext {
        cancel: &std::sync::atomic::AtomicBool::new(false),
        progress: &|_| {},
    };
    // Exercise the installed AVIF bridge with exact pixels and partial alpha.
    let original = image::RgbaImage::from_pixel(16, 16, image::Rgba([32, 161, 220, 90]));
    let png = folder.join("input.png");
    crate::files::write_png(&original.clone().into(), &mut std::fs::File::create(&png)?)?;
    let avif = folder.join("output.avif");
    let recipe = crate::imaging::Recipe {
        format: crate::imaging::Codec::Avif,
        lossless: true,
        ..Default::default()
    };
    std::fs::write(&avif, recipe.render(&png, &ctx)?.0)?;
    ensure!(
        crate::files::decode(&avif)?.into_rgba8() == original,
        "Bundled AVIF round trip failed"
    );
    let mut cmd = runner::command(false);
    cmd.args([
        "-f",
        "lavfi",
        "-i",
        "testsrc2=size=128x72:rate=25",
        "-t",
        "0.5",
        "-threads",
        "1",
        "-c:v",
        "mpeg4",
    ])
    .arg(&path);
    runner::run(cmd, &ctx, 0.5, 30)?;
    ensure!(
        probe(&path, &ctx)?.width == 128,
        "Invalid installed test fixture"
    );
    let (proxy, _) = preview::clip(&path, 0., &folder, None, 0, &ctx)?;
    ensure!(
        probe(proxy.path(), &ctx)?.video == "vp8",
        "Invalid playback proxy"
    );
    for codec in ["vp8", "vp9"] {
        let out = path.with_file_name(format!("{codec}.webm"));
        Media {
            format: "webm".into(),
            video: codec.into(),
            audio: "none".into(),
            ..Default::default()
        }
        .export(&path, &out, &ctx)?;
        ensure!(
            probe(&out, &ctx)?.video == codec,
            "{codec} encoder unavailable"
        );
        let mut decode = runner::command(false);
        decode.arg("-xerror");
        runner::input(&mut decode, &out, 1);
        decode.args(["-f", "null", "-"]);
        runner::run(decode, &ctx, 0.5, 30)?;
    }
    Ok(())
}
