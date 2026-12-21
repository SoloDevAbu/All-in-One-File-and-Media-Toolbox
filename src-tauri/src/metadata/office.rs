use super::*;
use crate::file_worker::{call, Request};
const CORE: &str = "docProps/core.xml";
pub(super) fn read(p: &Path, ext: &str, r: &mut Report, ctx: &JobContext) -> Result<()> {
    let data = call(
        p,
        None,
        Request::Office {
            ext: ext.to_owned(),
            properties: None,
            clean: false,
        },
        ctx,
    )?;
    let protected = data.protected;
    let body = match ext {
        "docx" => "word/document.xml",
        "xlsx" => "xl/workbook.xml",
        _ => "ppt/presentation.xml",
    };
    r.add("Document", "Main part", body);
    r.note="Edits standard Office core properties. Cleanup also resets application properties. Comments, custom properties, revisions and embedded data may remain.".into();

    for (part, text) in data.properties {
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
    call(
        p,
        Some(&stage.path().canonicalize()?),
        Request::Office {
            ext: ext.to_owned(),
            properties: Some(core(fields)?),
            clean: edit.action == "clear" || !edit.remove.is_empty(),
        },
        ctx,
    )?;
    Ok(())
}
