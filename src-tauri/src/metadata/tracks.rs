use super::*;
fn mux(ext: &str) -> Option<&'static str> {
    Some(match ext {
        "m4a" | "mp4" => "mp4",
        "mov" => "mov",
        "mp3" => "mp3",
        "flac" => "flac",
        "mkv" => "matroska",
        "webm" => "webm",
        _ => return None,
    })
}
pub(super) fn read(path: &Path, r: &mut Report, ctx: &JobContext, ext: &str) -> Result<()> {
    crate::media::validate_path(path)?;
    let mut cmd = runner::command(true);
    cmd.args(["-show_entries","format=duration,bit_rate,format_name:format_tags:stream=codec_type,codec_name,width,height,sample_rate,channels:stream_tags","-of","json"]);
    runner::input(&mut cmd, path, 1);
    let data: serde_json::Value = serde_json::from_slice(&runner::run(cmd, ctx, 0., 25)?)?;
    let streams = data["streams"].as_array().context("Missing streams")?;
    ensure!(
        !streams.is_empty() && streams.len() <= 64,
        "Unsupported stream count"
    );
    for (i, s) in streams.iter().enumerate() {
        let mut tech = s.clone();
        tech.as_object_mut()
            .context("Invalid stream")?
            .remove("tags");
        r.add("Streams", &format!("Stream {}", i + 1), &tech.to_string());
        if let Some(tags) = s["tags"].as_object() {
            for (k, v) in tags {
                r.add(
                    "Stream tags",
                    &format!("{} · {k}", i + 1),
                    v.as_str().unwrap_or(""),
                );
            }
        }
    }
    let f = &data["format"];
    for k in ["duration", "bit_rate", "format_name"] {
        r.add("Container", k, f[k].as_str().unwrap_or(""));
    }
    if let Some(tags) = f["tags"].as_object() {
        for (k, v) in tags {
            let v = v.as_str().unwrap_or("");
            r.add("Tags", k, v);
            let k = k.to_lowercase();
            let key = if k == "comment" { "description" } else { &k };
            if MEDIA.contains(&key) {
                r.field(key, v);
            }
        }
    }
    if mux(ext).is_some() {
        r.editable = MEDIA;
    }
    r.note="Stream copy. Cleanup clears stream, chapter and container tags and restores supported fields. Format, encoder and other technical tags may remain.".into();
    Ok(())
}
pub(super) fn write(
    path: &Path,
    dest: &Path,
    ext: &str,
    fields: &Fields,
    edit: &Edit,
    ctx: &JobContext,
) -> Result<()> {
    let mux = mux(ext).context("Viewer only")?;
    runner::check_space(fs2::available_space(dest)?, path.metadata()?.len())?;
    let mut cmd = runner::command(false);
    runner::input(&mut cmd, path, 1);
    cmd.args(["-map", "0", "-c", "copy"]);
    if !edit.remove.is_empty() || edit.action == "clear" {
        cmd.args([
            "-map_metadata",
            "-1",
            "-map_metadata:s",
            "-1",
            "-map_metadata:c",
            "-1",
        ]);
    }
    for (k, v) in fields {
        let key = if k == "description" && ext == "mp3" {
            "comment"
        } else {
            k
        };
        cmd.args(["-metadata", &format!("{key}={v}")]);
    }
    if mux == "mp4" || mux == "mov" {
        cmd.args(["-movflags", "use_metadata_tags"]);
    }
    cmd.args(["-f", mux]).arg(dest);
    runner::run_guarded(cmd, ctx, 1., 86400, dest.parent()).map_err(|_| {
        anyhow::anyhow!("Cannot preserve the streams and requested tags in this container")
    })?;
    Ok(())
}
