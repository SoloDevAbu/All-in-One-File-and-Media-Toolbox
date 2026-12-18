use super::runner::*;
use crate::{files::validate, processing::JobContext};
use anyhow::{ensure, Context, Result};
use serde::Serialize;
use std::path::Path;
#[derive(Serialize, Clone, Debug, Default)]
pub struct Metadata {
    pub duration: f64,
    pub width: u32,
    pub height: u32,
    pub fps: f64,
    pub video: String,
    pub audio: Vec<String>,
    pub subtitles: Vec<String>,
    pub format: String,
    pub rate: u32,
}
pub fn probe(path: &Path, ctx: &JobContext) -> Result<Metadata> {
    validate(path, false)?;
    // FFmpeg's image2 demuxer can interpret numbered paths as sequences.
    ensure!(
        !path.to_string_lossy().contains('%'),
        "Rename media paths containing a percent sign before processing"
    );
    let mut cmd = command(true);
    cmd.args(["-show_entries","format=duration,format_name:stream=codec_type,codec_name,width,height,avg_frame_rate,duration,sample_rate:stream_disposition=attached_pic:stream_side_data=rotation","-of","json"]);
    input(&mut cmd, path, 1);
    let json: serde_json::Value = serde_json::from_slice(&run(cmd, ctx, 0., 25)?)?;
    let mut m = Metadata::default();
    let parse =
        |v: &serde_json::Value| v.as_str().and_then(|s| s.parse::<f64>().ok()).unwrap_or(0.);
    m.duration = parse(&json["format"]["duration"]);
    m.format = json["format"]["format_name"]
        .as_str()
        .unwrap_or_default()
        .to_string();
    for s in json["streams"].as_array().context("No media streams")? {
        let codec = s["codec_name"].as_str().unwrap_or("unknown").to_string();
        m.duration = m.duration.max(parse(&s["duration"]));
        match s["codec_type"].as_str() {
            Some("video") if m.video.is_empty() && s["disposition"]["attached_pic"] != 1 => {
                m.video = codec;
                m.width = s["width"].as_u64().unwrap_or(0) as u32;
                m.height = s["height"].as_u64().unwrap_or(0) as u32;
                if s["side_data_list"][0]["rotation"].as_i64().unwrap_or(0) % 180 != 0 {
                    std::mem::swap(&mut m.width, &mut m.height);
                }
                crate::imaging::bounds(m.width, m.height)?;
                if let Some((a, b)) = s["avg_frame_rate"].as_str().and_then(|r| r.split_once('/')) {
                    m.fps = a.parse::<f64>().unwrap_or(0.) / b.parse::<f64>().unwrap_or(1.).max(1.);
                }
            }
            Some("audio") => {
                if m.audio.is_empty() {
                    m.rate = parse(&s["sample_rate"]) as u32;
                }
                m.audio.push(codec);
            }
            Some("subtitle") => m.subtitles.push(codec),
            _ => {}
        }
    }
    ensure!(
        !m.video.is_empty() || !m.audio.is_empty(),
        "No playable video or audio"
    );
    ensure!(
        m.duration.is_finite() && (0.0..=604800.).contains(&m.duration),
        "Unsupported duration"
    );
    Ok(m)
}
