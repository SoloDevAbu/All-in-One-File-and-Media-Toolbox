//! Copy-only metadata processing. Verify the staged copy with the read path before publication.
mod office;
mod pictures;
mod tracks;
use crate::{
    files,
    media::runner,
    pdf,
    processing::{JobContext, Processor},
};
use anyhow::{bail, ensure, Context, Result};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    fs::File,
    io::{Read, Write},
    path::Path,
    time::UNIX_EPOCH,
};
use tempfile::NamedTempFile;

type Fields = BTreeMap<String, String>;
const COMMON: &[&str] = &["title", "description", "author", "keywords"];
const PICTURE: &[&str] = &[
    "title",
    "description",
    "author",
    "keywords",
    "copyright",
    "date",
    "latitude",
    "longitude",
];
const MEDIA: &[&str] = &[
    "title",
    "description",
    "artist",
    "album",
    "track",
    "copyright",
    "date",
];
const ALL: &[&str] = &[
    "title",
    "description",
    "author",
    "keywords",
    "copyright",
    "date",
    "latitude",
    "longitude",
    "artist",
    "album",
    "track",
    "device",
    "personal",
    "gps",
];
#[derive(Default, Debug, Serialize)]
pub struct Report {
    pub groups: BTreeMap<String, Fields>,
    pub fields: Fields,
    pub editable: &'static [&'static str],
    pub note: String,
}
impl Report {
    fn add(&mut self, group: &str, k: &str, v: &str) {
        if v.is_empty() {
            return;
        }
        let fields = self.groups.entry(group.into()).or_default();
        if fields.len() < 128 {
            fields.insert(k.chars().take(96).collect(), v.chars().take(1024).collect());
        }
    }
    fn field(&mut self, k: &str, v: &str) {
        if !v.is_empty() {
            self.fields
                .insert(k.to_owned(), v.chars().take(1024).collect());
        }
    }
}
pub fn extension(path: &Path) -> Option<&'static str> {
    let ext = path.extension()?.to_str()?.to_ascii_lowercase();
    [
        "jpg", "jpeg", "png", "mp4", "mov", "m4a", "mp3", "flac", "mkv", "webm", "wav", "ogg",
        "opus", "pdf", "docx", "pptx", "xlsx",
    ]
    .into_iter()
    .find(|v| *v == ext)
}
pub fn inspect(p: &Path, ext: &str, ctx: &JobContext) -> Result<Report> {
    files::validate(p, false)?;
    let mut r = Report::default();
    let m = p.metadata()?;
    r.add(
        "File",
        "Name",
        p.file_name().and_then(|n| n.to_str()).unwrap_or(""),
    );
    r.add("File", "Bytes", &m.len().to_string());
    for (key, value) in [("Created", m.created()), ("Modified", m.modified())] {
        if let Some(d) = value.ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()) {
            let dt = time::OffsetDateTime::from_unix_timestamp(d.as_secs() as i64)?;
            r.add(
                "File",
                key,
                &format!(
                    "{} {:02}:{:02}:{:02} UTC",
                    dt.date(),
                    dt.hour(),
                    dt.minute(),
                    dt.second()
                ),
            );
        }
    }
    match ext {
        "jpg" | "jpeg" | "png" => {
            r.editable = PICTURE;
            r.note="Writes XMP. Cleanup rebuilds descriptive blocks, retaining mapped fields, EXIF orientation, ICC and image data. Other EXIF, IPTC and text fields may be lost.".into();
            pictures::read(p, ext, &mut r, ctx)?;
        }
        "pdf" => {
            let info = pdf::inspect(p, "")?;
            r.add("Document", "Pages", &info.pages.to_string());
            for (name, v) in info.metadata {
                let key = name.to_lowercase();
                r.add("PDF", &name, &v);
                let key = if key == "subject" {
                    "description"
                } else {
                    &key
                };
                if COMMON.contains(&key) {
                    r.field(key, &v);
                }
            }
            if !info.signed && !info.encrypted {
                r.editable = COMMON;
            }
            r.note="Replaces PDF Info and removes linked XMP. Signed and protected PDFs cannot be edited here. Embedded content and annotations remain.".into();
        }
        "docx" | "xlsx" | "pptx" => office::read(p, ext, &mut r, ctx)?,
        "" => r.note = "Only file properties are available for this format.".into(),
        _ => tracks::read(p, &mut r, ctx, ext)?,
    }
    ctx.step(6)?;
    ensure!(
        serde_json::to_vec(&r)?.len() <= 512 * 1024,
        "Metadata exceeds the display limit"
    );
    Ok(r)
}
#[derive(Clone, Default, Debug, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Edit {
    pub action: String,
    #[serde(skip_serializing)]
    pub set: Fields,
    #[serde(skip_serializing)]
    pub remove: Vec<String>,
    #[serde(skip)]
    pub format: Option<&'static str>,
}
impl Edit {
    pub fn validate(&self) -> Result<()> {
        ensure!(
            matches!(self.action.as_str(), "json" | "edit" | "clear")
                && self.remove.len() <= ALL.len(),
            "Choose a metadata action"
        );
        ensure!(
            self.action != "edit" || !self.set.is_empty() || !self.remove.is_empty(),
            "Choose fields to change"
        );
        ensure!(
            self.remove.iter().all(|k| ALL.contains(&k.as_str())),
            "Unsupported removal field"
        );
        for (k, v) in &self.set {
            ensure!(
                ALL.contains(&k.as_str())
                    && !v.trim().is_empty()
                    && v.len() <= 512
                    && !v.chars().any(char::is_control),
                "Use a nonempty value up to 512 bytes"
            );
            if k == "latitude" || k == "longitude" {
                let max = if k == "latitude" { 90.0 } else { 180.0 };
                ensure!(v.parse::<f64>()?.abs() <= max, "Invalid coordinates");
            }
        }
        Ok(())
    }
    fn drops(&self, k: &str) -> bool {
        self.action == "clear"
            || self.remove.iter().any(|v| {
                v == k
                    || v == "personal" && matches!(k, "author" | "artist" | "copyright")
                    || v == "gps" && matches!(k, "latitude" | "longitude")
            })
    }
    fn target(&self, r: &Report) -> Result<Fields> {
        for k in &self.remove {
            ensure!(
                r.editable.contains(&k.as_str())
                    || k == "personal"
                    || (matches!(k.as_str(), "gps" | "device") && r.editable == PICTURE),
                "Unsupported removal field {k}"
            );
        }
        if let Some(date) = self
            .set
            .get("date")
            .filter(|_| r.groups.contains_key("Office"))
        {
            time::OffsetDateTime::parse(date, &time::format_description::well_known::Rfc3339)
                .context("Use an ISO timestamp with time zone for Office dates")?;
        }
        let mut fields = r.fields.clone();
        fields.retain(|k, _| !self.drops(k));
        for (k, v) in &self.set {
            ensure!(
                r.editable.contains(&k.as_str()) && !self.drops(k),
                "Unsupported or conflicting field {k}"
            );
            fields.insert(k.clone(), v.clone());
        }
        ensure!(
            fields.contains_key("latitude") == fields.contains_key("longitude"),
            "Set or remove both coordinates"
        );
        Ok(fields)
    }
}
impl Processor for Edit {
    fn extension(&self) -> Option<&'static str> {
        if self.action == "json" {
            Some("metadata.json")
        } else {
            self.format
        }
    }
    fn run(&self, p: &Path, ctx: &JobContext, stage: Option<&mut NamedTempFile>) -> Result<String> {
        self.validate()?;
        let ext = extension(p).unwrap_or("");
        let before = inspect(p, ext, ctx)?;
        let stage = stage.context("Format supports viewing only")?;
        if self.action == "json" {
            serde_json::to_writer_pretty(stage, &before)?;
            return Ok(
                "Exported metadata JSON. This file can contain personal information.".into(),
            );
        }
        ensure!(!before.editable.is_empty(), "Unsupported or protected file");
        let target = self.target(&before)?;
        ctx.step(10)?;
        let dest = stage.path().canonicalize()?;
        match ext {
            "jpg" | "jpeg" | "png" => pictures::rewrite(p, ext, stage, &target, self, ctx)?,
            "pdf" => {
                let field = |k: &str| target.get(k).cloned().unwrap_or_default();
                let edit = pdf::Edit {
                    mode: "metadata".into(),
                    strip: self.action == "clear",
                    title: field("title"),
                    subject: field("description"),
                    author: field("author"),
                    keywords: field("keywords"),
                    ..Default::default()
                };
                edit.validate()?;
                edit.run(p, ctx, Some(stage))?;
            }
            "docx" | "pptx" | "xlsx" => office::write(p, ext, stage, &target, self, ctx)?,
            _ => tracks::write(p, &dest, ext, &target, self, ctx)?,
        }
        stage.flush()?;
        ctx.step(94)?;
        let after = inspect(&dest, ext, ctx)?;
        for k in before.editable {
            let gps = matches!(*k, "latitude" | "longitude")
                && target
                    .get(*k)
                    .zip(after.fields.get(*k))
                    .is_some_and(|(a, b)| {
                        (a.parse::<f64>().unwrap_or(f64::NAN)
                            - b.parse::<f64>().unwrap_or(f64::NAN))
                        .abs()
                            < 1e-8
                    });
            ensure!(
                gps || target.get(*k) == after.fields.get(*k),
                "Could not verify {k} in the staged copy"
            );
        }
        if matches!(ext, "jpg" | "jpeg" | "png") {
            ensure!(
                before.groups.get("Image") == after.groups.get("Image"),
                "Image profile or orientation changed"
            );
        }
        if self.action == "clear" || !self.remove.is_empty() {
            for (group, tags) in &after.groups {
                for key in tags.keys() {
                    let name = key.rsplit(" · ").next().unwrap_or(key).to_ascii_lowercase();
                    let unwanted = match group.as_str() {
                        "EXIF" => name != "orientation",
                        "IPTC" | "JPEG" | "PNG" => true,
                        "XMP" | "Office" | "PDF" | "Tags" | "Stream tags" => match name.as_str() {
                            "gpslatitude" | "gpslongitude" | "location" | "location-eng" => {
                                self.drops("gps")
                            }
                            "author" | "creator" | "lastmodifiedby" | "artist" | "album_artist"
                            | "copyright" => self.drops("personal"),
                            "make" | "model" | "lensmodel" | "serialnumber" => self.drops("device"),
                            _ => false,
                        },
                        _ => false,
                    };
                    ensure!(!unwanted, "Removal could not be verified in {group}");
                }
            }
        }
        if before.groups.contains_key("Streams") {
            ensure!(
                before.groups.get("Streams") == after.groups.get("Streams"),
                "Media stream layout changed"
            );
        }
        let mut changes = Vec::new();
        for k in before.editable {
            if before.fields.get(*k) != after.fields.get(*k) {
                changes.push(format!(
                    "{k} {}",
                    if after.fields.contains_key(*k) {
                        "updated"
                    } else {
                        "removed"
                    }
                ));
            }
        }
        let mut residual = Vec::new();
        for (group, values) in &after.groups {
            if !matches!(group.as_str(), "File" | "Image" | "Streams" | "Document") {
                residual.push(format!("{group} ({})", values.len()));
            }
        }
        Ok(format!("Reopened and checked {} mapped fields. {}. Remaining tags: {}. Embedded or unmapped data may remain.",before.editable.len(),if changes.is_empty(){"No mapped differences".into()}else{changes.join(", ")},if residual.is_empty(){"none detected".into()}else{residual.join(", ")}))
    }
}
fn xml(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}
fn parse(text: &str) -> Result<roxmltree::Document<'_>> {
    Ok(roxmltree::Document::parse_with_options(
        text,
        roxmltree::ParsingOptions {
            nodes_limit: 16_384,
            ..Default::default()
        },
    )?)
}
