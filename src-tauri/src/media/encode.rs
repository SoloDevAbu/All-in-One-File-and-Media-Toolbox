use super::{
    runner::{command, input, run_guarded},
    Media, Metadata,
};
use crate::processing::JobContext;
use anyhow::{ensure, Result};
use font8x8::UnicodeFonts;
use std::{path::Path, process::Command};

// Realtime-only libvpx rejects FFmpeg's default frame lookahead. Exports
// and playback proxies must request zero lookahead on every platform.
pub(super) const VPX_REALTIME: [&str; 4] = ["-deadline", "realtime", "-lag-in-frames", "0"];

pub struct Plan<'a> {
    pub m: &'a Metadata,
    pub sound: bool,
    pub duration: f64,
    pub rate: u32,
    pub hw: bool,
}
fn title(text: &str) -> Result<tempfile::NamedTempFile> {
    let mut image =
        image::RgbaImage::from_pixel(text.len() as u32 * 8 + 4, 12, image::Rgba([0, 0, 0, 125]));
    for (i, c) in text.chars().enumerate() {
        if let Some(rows) = font8x8::BASIC_FONTS.get(c) {
            for (y, row) in rows.iter().enumerate() {
                for x in 0..8 {
                    if row & (1 << x) != 0 {
                        image.put_pixel(i as u32 * 8 + x + 2, y as u32 + 2, image::Rgba([255; 4]));
                    }
                }
            }
        }
    }
    let file = tempfile::Builder::new().suffix(".png").tempfile()?;
    crate::files::write_png(&image.into(), &mut file.as_file())?;
    Ok(file)
}
impl Media {
    fn video_encoder(&self, hw: bool) -> &str {
        match self.video.as_str() {
            "auto" | "h264" | "hevc" if !hw => "mpeg4",
            "hevc" if cfg!(windows) => "hevc_mf",
            "hevc" => "hevc_videotoolbox",
            "auto" | "h264" if cfg!(windows) => "h264_mf",
            "auto" | "h264" => "h264_videotoolbox",
            "vp8" => "libvpx",
            "vp9" => "libvpx-vp9",
            v => v,
        }
    }
    fn audio_filters(&self, duration: f64) -> String {
        let mut f = vec!["anull".to_owned()];
        if self.speed != 1. {
            f.push(format!("atempo={}", self.speed))
        }
        if self.normalize {
            f.push("loudnorm=I=-16:TP=-1.5:LRA=11".into())
        }
        if self.gain != 0. {
            f.push(format!("volume={}dB", self.gain))
        }
        if self.fade_in > 0. {
            f.push(format!("afade=t=in:d={}", self.fade_in))
        }
        if self.fade_out > 0. {
            f.push(format!(
                "afade=t=out:st={}:d={}",
                (duration - self.fade_out).max(0.),
                self.fade_out
            ))
        }
        f.join(",")
    }
    fn video_filters(&self, m: &Metadata) -> Result<String> {
        let mut f = vec!["null".to_owned()];
        if let Some(c) = &self.crop {
            ensure!(
                c.width >= 2
                    && c.height >= 2
                    && c.x.saturating_add(c.width) <= m.width
                    && c.y.saturating_add(c.height) <= m.height,
                "Crop outside source"
            );
            f.push(format!(
                "crop={}:{}:{}:{}:exact=1",
                c.width, c.height, c.x, c.y
            ));
        }
        match self.rotation {
            90 => f.push("transpose=clock".into()),
            180 => f.push("hflip,vflip".into()),
            270 => f.push("transpose=cclock".into()),
            _ => {}
        }
        if self.flip_x {
            f.push("hflip".into())
        }
        if self.flip_y {
            f.push("vflip".into())
        }
        if self.speed != 1. {
            f.push(format!("setpts=(PTS-STARTPTS)/{}", self.speed))
        }
        if self.fps > 0. && !self.sequence {
            f.push(format!("fps={}", self.fps))
        }
        if self.format == "mpeg" && self.fps == 0. {
            f.push("fps=25".into())
        }
        if self.width > 0 || self.height > 0 {
            let (mut w, mut h) = self
                .crop
                .as_ref()
                .map_or((m.width, m.height), |c| (c.width, c.height));
            if matches!(self.rotation, 90 | 270) {
                std::mem::swap(&mut w, &mut h)
            }
            let width = if self.width == 0 {
                (self.height as f64 * w as f64 / h as f64).round() as u32
            } else {
                self.width
            };
            let height = if self.height == 0 {
                (self.width as f64 * h as f64 / w as f64).round() as u32
            } else {
                self.height
            };
            crate::imaging::bounds(width, height)?;
            f.push(format!("scale={width}:{height}:flags=lanczos,setsar=1"));
        }
        if self.movie() {
            f.push("pad=ceil(iw/2)*2:ceil(ih/2)*2".into())
        }
        Ok(f.join(","))
    }
    fn graph(&self, cmd: &mut Command, plan: &Plan, mark: bool) -> Result<()> {
        let n = self.extra.len() + 1;
        let mut graph = vec![];
        let mut video = "[0:V:0]".to_owned();
        let mut audio = format!("[0:a:{}]", self.track);
        if n > 1 {
            let mut links = String::new();
            for i in 0..n {
                if self.visual() {
                    let (w, h) = (plan.m.width, plan.m.height);
                    graph.push(format!("[{i}:V:0]scale={w}:{h}:force_original_aspect_ratio=decrease,pad={w}:{h}:(ow-iw)/2:(oh-ih)/2:color=black@0,setsar=1,setpts=PTS-STARTPTS[v{i}]"));
                    links.push_str(&format!("[v{i}]"));
                }
                if plan.sound {
                    graph.push(format!("[{i}:a:{}]aresample=48000,aformat=channel_layouts=stereo,asetpts=PTS-STARTPTS[a{i}]",self.track));
                    links.push_str(&format!("[a{i}]"));
                }
            }
            video = if self.visual() {
                "[joinedv]".into()
            } else {
                String::new()
            };
            audio = if plan.sound {
                "[joineda]".into()
            } else {
                String::new()
            };
            let concat = format!(
                "{links}concat=n={n}:v={}:a={}",
                u8::from(self.visual()),
                u8::from(plan.sound)
            );
            graph.push(if self.sequence {
                format!("{concat},setpts=N/({}*TB){video}", self.fps)
            } else {
                format!("{concat}{video}{audio}")
            });
        }
        if self.visual() {
            if self.copy() {
                cmd.args(["-map", "0:V:0", "-c:v", "copy"]);
            } else {
                let mut chain = format!("{video}{}", self.video_filters(plan.m)?);
                if mark {
                    let width = (plan.m.width / 4).clamp(24, 512);
                    graph.push(format!("[{n}:v]scale={width}:-1[logo]"));
                    graph.push(format!("{chain}[canvas]"));
                    chain = "[canvas][logo]overlay=x=max(0\\,W-w-12):y=max(0\\,H-h-12):format=auto"
                        .into();
                }
                if self.format == "gif" {
                    let dither = if self.dither { "sierra2_4a" } else { "none" };
                    chain.push_str(&format!(",split[pix][sample];[sample]palettegen=stats_mode=single:reserve_transparent=1:max_colors={}[pal];[pix][pal]paletteuse=new=1:dither={dither}",self.colors));
                }
                graph.push(format!("{chain}[vout]"));
                cmd.args(["-map", "[vout]"]);
            }
        }
        if plan.sound {
            if self.audio == "copy" {
                cmd.args(["-map", &format!("0:a:{}", self.track), "-c:a", "copy"]);
            } else {
                graph.push(format!(
                    "{audio}{}[aout]",
                    self.audio_filters(plan.duration)
                ));
                cmd.args(["-map", "[aout]"]);
            }
        }
        if !graph.is_empty() {
            cmd.args(["-filter_complex", &graph.join(";")]);
        }
        Ok(())
    }
    pub(super) fn encode(
        &self,
        path: &Path,
        output: &Path,
        ctx: &JobContext,
        plan: Plan,
    ) -> Result<String> {
        let mut cmd = command(false);
        if self.start > 0. {
            cmd.args(["-ss", &self.start.to_string()]);
        }
        if self.end > 0. {
            cmd.args(["-t", &(self.end - self.start).to_string()]);
        }
        let threads = self.threads();
        for src in std::iter::once(path).chain(self.extra.iter().map(|p| p.as_path())) {
            input(&mut cmd, src, 1);
        }
        let title = if !self.text.is_empty() {
            Some(title(&self.text)?)
        } else {
            None
        };
        let mark = self
            .logo
            .as_deref()
            .or_else(|| title.as_ref().map(|t| t.path()));
        if let Some(p) = mark {
            input(&mut cmd, p, 1);
        }
        self.graph(&mut cmd, &plan, mark.is_some())?;
        let mut label = vec![];
        if self.movie() && !self.copy() {
            let codec = self.video_encoder(plan.hw);
            label.push(codec);
            cmd.args([
                "-c:v",
                codec,
                "-pix_fmt",
                if cfg!(windows) && plan.hw {
                    "nv12"
                } else {
                    "yuv420p"
                },
                "-b:v",
                &format!("{}k", plan.rate),
            ]);
            if plan.hw {
                if cfg!(windows) {
                    cmd.args(["-hw_encoding", "1"]);
                } else {
                    cmd.args(["-allow_sw", "0"]);
                }
                if self.video == "hevc" && self.format != "mkv" {
                    cmd.args(["-tag:v", "hvc1"]);
                }
            }
            if codec.starts_with("libvpx") {
                cmd.args(VPX_REALTIME).args(["-cpu-used", "5"]);
            }
            if codec == "mpeg4" {
                cmd.args(["-enc_time_base", "1:60000"]);
            }
        } else if self.copy() {
            label.push("Stream copy");
        } else if self.format == "png" {
            cmd.args(["-frames:v", "1", "-c:v", "png", "-update", "1"]);
            label.push("Frame");
        } else if self.format == "gif" {
            cmd.args([
                "-c:v",
                "gif",
                "-loop",
                &self.loops.to_string(),
                "-fps_mode",
                "passthrough",
            ]);
            label.push("Palette GIF");
        }
        if plan.sound && self.audio != "copy" {
            let codec = match self.audio.as_str() {
                "mp3" => "libmp3lame",
                "opus" => "libopus",
                c => c,
            };
            label.push(codec);
            cmd.args(["-c:a", codec]);
            if matches!(codec, "aac" | "libopus" | "libmp3lame" | "mp2") {
                cmd.args(["-b:a", &format!("{}k", self.audio_rate)]);
            }
            if self.channels > 0 {
                cmd.args(["-ac", &self.channels.to_string()]);
            }
            if self.sample_rate > 0 || self.normalize || codec == "libopus" {
                cmd.args([
                    "-ar",
                    &if self.sample_rate > 0 {
                        self.sample_rate
                    } else {
                        48000
                    }
                    .to_string(),
                ]);
            }
        }
        if self.subtitles {
            ensure!(
                !plan.m.subtitles.is_empty(),
                "No subtitle tracks to preserve"
            );
            cmd.args(["-map", "0:s", "-c:s", "copy"]);
        }
        if self.preview {
            // Bound disk use before the post-encode check rejects oversize samples.
            cmd.args(["-fs", "134217729"]);
        }
        cmd.args([
            "-map_metadata",
            "-1",
            "-threads",
            &threads.to_string(),
            "-f",
            self.mux(),
        ])
        .arg(output);
        run_guarded(cmd, ctx, plan.duration, 86400, output.parent())?;
        Ok(label.join(" + "))
    }
}
