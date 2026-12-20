use super::*;
use crate::{archive::Limited, documents::verify_package};
use std::io::BufReader;
use zip::{ZipArchive, ZipWriter};
const CORE: &str = "docProps/core.xml";
const APP: &str = "docProps/app.xml";
fn package(p: &Path) -> Result<ZipArchive<Limited<BufReader<File>>>> {
    ensure!(
        p.metadata()?.len() <= 256 << 20,
        "Office input exceeds 256 MiB"
    );
    let budget = std::rc::Rc::new(std::cell::Cell::new(16 << 20));
    let zip = ZipArchive::new(Limited {
        inner: BufReader::new(File::open(p)?),
        budget: budget.clone(),
    })?;
    ensure!(zip.len() <= 10000, "Too many package parts");
    budget.set(512 << 20);
    Ok(zip)
}
pub(super) fn read(p: &Path, ext: &str, r: &mut Report) -> Result<()> {
    let mut z = package(p)?;
    let body = match ext {
        "docx" => "word/document.xml",
        "xlsx" => "xl/workbook.xml",
        _ => "ppt/presentation.xml",
    };
    ensure!(
        z.file_names_raw().any(|s| s == body.as_bytes()),
        "Mismatched Office package"
    );
    let protected = z.file_names_raw().any(|s| {
        String::from_utf8_lossy(s)
            .to_ascii_lowercase()
            .contains("_xmlsignatures/")
    });
    r.add("Document", "Main part", body);
    r.note="Edits standard Office core properties. Cleanup also resets application properties. Comments, custom properties, revisions and embedded data may remain.".into();
    for part in [CORE, APP] {
        if !z.file_names_raw().any(|s| s == part.as_bytes()) {
            continue;
        }
        let mut text = String::new();
        z.by_name(part)?.take(1_048_577).read_to_string(&mut text)?;
        ensure!(text.len() <= 1_048_576, "Oversized Office properties");
        let doc = parse(&text)?;
        for node in doc.root_element().children().filter(|n| n.is_element()) {
            let name = node.tag_name().name();
            let v = node.text().unwrap_or("").trim();
            r.add("Office", name, v);
            if part == CORE {
                let k = match name {
                    "creator" => "author",
                    "created" => "date",
                    x => x,
                };
                if COMMON.contains(&k) || k == "date" {
                    r.field(k, v)
                }
            }
        }
        if part == CORE && !protected {
            r.editable = &["title", "description", "author", "keywords", "date"];
        }
    }
    if r.editable.is_empty() {
        r.note = "Read only. Missing core properties or digitally signed package.".into();
    }
    Ok(())
}
fn core(fields: &Fields) -> Result<String> {
    let mut text=r#"<?xml version="1.0" encoding="UTF-8"?><cp:coreProperties xmlns:cp="http://schemas.openxmlformats.org/package/2006/metadata/core-properties" xmlns:dc="http://purl.org/dc/elements/1.1/" xmlns:dcterms="http://purl.org/dc/terms/" xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance">"#.to_owned();
    for (k, v) in fields {
        let tag = match k.as_str() {
            "author" => "dc:creator",
            "description" => "dc:description",
            "title" => "dc:title",
            "keywords" => "cp:keywords",
            "date" => "dcterms:created",
            _ => bail!("Unsupported property"),
        };
        let attr = if k == "date" {
            r#" xsi:type="dcterms:W3CDTF""#
        } else {
            ""
        };
        text += &format!("<{tag}{attr}>{}</{tag}>", xml(v));
    }
    Ok(text + "</cp:coreProperties>")
}
pub(super) fn write(
    p: &Path,
    ext: &str,
    stage: &mut NamedTempFile,
    fields: &Fields,
    edit: &Edit,
    ctx: &JobContext,
) -> Result<()> {
    verify_package(p, ext, ctx)?;
    let mut z = package(p)?;
    let mut out = ZipWriter::new(stage.as_file_mut());
    for i in 0..z.len() {
        ctx.step(15 + (70 * i / z.len()) as u8)?;
        let entry = z.by_index_raw(i)?;
        let name = entry.name()?.into_owned();
        if name == CORE || name == APP && (edit.action == "clear" || !edit.remove.is_empty()) {
            out.start_file(&name, zip::write::SimpleFileOptions::default())?;
            if name == CORE {
                out.write_all(core(fields)?.as_bytes())?;
            } else {
                out.write_all(br#"<Properties xmlns="http://schemas.openxmlformats.org/officeDocument/2006/extended-properties"/>"#)?;
            }
        } else {
            out.raw_copy_file(entry)?;
        }
    }
    out.finish()?;
    verify_package(&stage.path().canonicalize()?, ext, ctx)
}
