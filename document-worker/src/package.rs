use super::*;
use quick_xml::{events::Event, Reader};
use std::io::{BufReader, BufWriter, Write};
use zip::{write::SimpleFileOptions, ZipArchive, ZipWriter};

pub type Archive = ZipArchive<fs::File>;
pub fn archive(path: &Path) -> Result<Archive> {
    ZipArchive::new(fs::File::open(path)?).context("Invalid or password-protected Office package")
}

// Check actual expansion, not just the ZIP directory's size claims. Never
// unpack by member path. Only generated, numbered output filenames are used.
pub fn check(path: &Path, kind: &str) -> Result<Vec<String>> {
    let mut zip = archive(path)?;
    ensure!(zip.len() <= 10_000, "Too many package parts");
    let mut bytes = 0;
    let mut images = vec![];
    let mut names = std::collections::HashSet::new();
    let mut content = false;
    for i in 0..zip.len() {
        let mut entry = zip.by_index(i)?;
        let name = entry.name()?.into_owned();
        let lower = name.to_ascii_lowercase();
        ensure!(
            entry.enclosed_name().is_some()
                && !entry.encrypted()
                && !entry.is_symlink()
                && names.insert(name.clone()),
            "Unsafe or encrypted Office package"
        );
        ensure!(
            ![
                "vbaproject",
                "activex/",
                "embeddings/",
                "basic/",
                "scripts/",
                "externallinks/",
                "connections.xml",
                "querytables/"
            ]
            .iter()
            .any(|s| lower.contains(s)),
            "Active or linked Office content is unsupported"
        );
        content |= match kind {
            "docx" => name == "word/document.xml",
            "xlsx" => name == "xl/workbook.xml",
            "pptx" => name == "ppt/presentation.xml",
            _ => name == "content.xml",
        };
        let size = entry.size();
        bytes += size.min(512 * MIB);
        ensure!(
            size <= 256 * MIB
                && bytes <= 512 * MIB
                && size
                    <= entry
                        .compressed_size()
                        .saturating_mul(300)
                        .saturating_add(MIB),
            "Package expansion exceeds safety limits"
        );
        let mut limited = (&mut entry).take(size + 1);
        if lower.ends_with(".xml") || lower.ends_with(".rels") {
            guard_xml(&mut limited, kind == "ods")?;
        } else {
            std::io::copy(&mut limited, &mut std::io::sink())?;
        }
        ensure!(limited.limit() == 1, "Incorrect package size");
        if ["word/media/", "ppt/media/", "pictures/", "xl/media/"]
            .iter()
            .any(|p| lower.starts_with(p))
            && matches!(
                ext(Path::new(&name)).as_str(),
                "png" | "jpeg" | "jpg" | "gif" | "bmp" | "webp" | "tif" | "tiff"
            )
        {
            ensure!(size <= 64 * MIB, "Embedded image too large");
            images.push(name);
        }
    }
    ensure!(content, "Document type does not match the selected file");
    Ok(images)
}

fn guard_xml(stream: impl Read, spreadsheet: bool) -> Result<()> {
    let mut xml = Reader::from_reader(BufReader::new(stream));
    let mut buf = vec![];
    let mut depth = 0;
    // Field codes can span several runs and can reference external files
    // without a relationship in the package.
    let mut field = false;
    let mut instructions = String::new();
    let mut cells = 0u64;
    let mut repeat = 1u64;
    xml.config_mut().expand_empty_elements = true;
    loop {
        match xml.read_event_into(&mut buf)? {
            Event::Start(e) => {
                depth += 1;
                ensure!(depth <= 128, "XML nesting exceeds limit");
                let local = e.local_name();
                let tag = local.as_ref();
                ensure!(
                    !matches!(
                        tag,
                        "encryption-data"
                            | "script"
                            | "externalReference"
                            | "ddeLink"
                            | "altChunk"
                            | "oleObject"
                            | "mailMerge"
                            | "data-source"
                            | "section-source"
                            | "dde-connection"
                            | "event-listener"
                    ),
                    "Encrypted or active document content is unsupported"
                );
                ensure!(!field, "Invalid nested Word instruction");
                field = matches!(tag, "instrText" | "delInstrText");
                if tag == "table-row" {
                    repeat = 1;
                }
                let mut cols: u64 = 1;
                for attr in e.attributes() {
                    let a = attr?;
                    let key = a.key.local_name();
                    if matches!(
                        key.as_ref(),
                        "TargetMode"
                            | "instr"
                            | "href"
                            | "src"
                            | "Target"
                            | "number-columns-repeated"
                            | "number-rows-repeated"
                    ) {
                        let v = a.normalized_value(quick_xml::XmlVersion::Implicit1_0)?;
                        let val = v.trim().to_ascii_lowercase();
                        match key.as_ref() {
                            "instr" => instructions.push_str(&val),
                            "number-rows-repeated" => repeat = val.parse()?,
                            "number-columns-repeated" => cols = val.parse()?,
                            "TargetMode" => {
                                ensure!(val != "external", "External Office links are disabled")
                            }
                            _ => ensure!(
                                !val.contains(':')
                                    && !val.contains('\\')
                                    && !val.starts_with("//")
                                    && (key.as_ref() == "Target" || !val.starts_with('/'))
                                    && !(key.as_ref() == "href" && val.contains("../")),
                                "External Office resources are disabled"
                            ),
                        }
                    }
                }
                if spreadsheet && matches!(tag, "table-cell" | "covered-table-cell") {
                    cells = cells.saturating_add(cols.saturating_mul(repeat));
                    ensure!(
                        cells <= 5_000_000 && cols <= 16384 && repeat <= 1_048_576,
                        "Oversized repeated cells"
                    );
                }
            }
            Event::Text(t) if field => instructions.push_str(&t.xml10_content()),
            Event::CData(t) if field => instructions.push_str(&t.xml10_content()),
            Event::GeneralRef(t) if field => {
                instructions.push(
                    t.resolve_char_ref()?
                        .context("Unsupported Word field entity")?,
                );
            }
            Event::End(_) => {
                field = false;
                depth -= 1;
            }
            Event::DocType(_) => bail!("Document type declarations are disabled"),
            Event::Eof => break,
            _ => (),
        }
        ensure!(
            instructions.len() <= MIB as usize,
            "Oversized Word instructions"
        );
        ensure!(buf.len() <= 8 * MIB as usize, "Oversized XML token");
        buf.clear();
    }
    ensure!(depth == 0, "Damaged XML");
    instructions.retain(|c| !c.is_whitespace());
    instructions.make_ascii_lowercase();
    ensure!(
        ![
            "includepicture",
            "includetext",
            "dde",
            "link",
            "database",
            "import",
            "file:",
            "http:",
            "https:"
        ]
        .iter()
        .any(|term| instructions.contains(term)),
        "External Word fields are disabled"
    );
    Ok(())
}

pub fn extract(path: &Path, images: &[String]) -> Result<()> {
    ensure!(!images.is_empty(), "No supported embedded images");
    let mut zip = archive(path)?;
    for (i, name) in images.iter().enumerate() {
        let mut f = zip.by_name(name)?;
        let mut out = fs::File::create(output(i, &ext(Path::new(name))))?;
        std::io::copy(&mut f, &mut out)?;
    }
    Ok(())
}

pub fn escape(s: &str) -> String {
    quick_xml::escape::escape(s.replace(
        |c: char| c.is_control() && !matches!(c, '\n' | '\t' | '\r'),
        "",
    ))
    .into_owned()
}

pub type Writer = ZipWriter<BufWriter<fs::File>>;
pub fn part(out: &mut Writer, name: &str, content: &str) -> Result<()> {
    out.start_file(
        name,
        SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated),
    )?;
    out.write_all(content.as_bytes())?;
    Ok(())
}
pub fn create(path: &Path, word: bool) -> Result<Writer> {
    let mut out = ZipWriter::new(BufWriter::new(fs::File::create(path)?));
    let (target, mime, sheet) = if word {
        ("word/document.xml", "wordprocessingml.document", "")
    } else {
        (
            "xl/workbook.xml",
            "spreadsheetml.sheet",
            r#"<Override PartName="/xl/worksheets/sheet1.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/>"#,
        )
    };
    part(
        &mut out,
        "[Content_Types].xml",
        &format!(
            r#"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/{target}" ContentType="application/vnd.openxmlformats-officedocument.{mime}.main+xml"/>{sheet}</Types>"#
        ),
    )?;
    part(
        &mut out,
        "_rels/.rels",
        &format!(
            r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="{target}"/></Relationships>"#
        ),
    )?;
    Ok(out)
}

pub fn word(path: &Path, text: &str) -> Result<()> {
    let mut out = create(path, true)?;
    part(
        &mut out,
        "word/document.xml",
        r#"<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body>"#,
    )?;
    for (index, page) in text.split('\u{c}').enumerate() {
        if index > 0 {
            out.write_all(br#"<w:p><w:r><w:br w:type="page"/></w:r></w:p>"#)?;
        }
        for line in page.lines() {
            writeln!(
                out,
                r#"<w:p><w:r><w:t xml:space="preserve">{}</w:t></w:r></w:p>"#,
                escape(line)
            )?;
        }
    }
    out.write_all(b"<w:sectPr/></w:body></w:document>")?;
    out.finish()?.flush()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_active_content_and_oversized_sparse_rows() {
        for item in [
            "<r><script/></r>",
            r#"<fldSimple instr=" INCLUDETEXT example "/>"#,
            "<r><instrText>INCL</instrText><instrText>UDEPICT&#85;RE photo</instrText></r>",
            r#"<link href="https&#58;//example.invalid"/>"#,
            r#"<Relationship TargetMode="External"/>"#,
            r#"<table-row number-rows-repeated="500000"><table-cell number-columns-repeated="999"/></table-row>"#,
            "<!DOCTYPE a><a/>",
        ] {
            assert!(guard_xml(item.as_bytes(), true).is_err());
        }
        assert!(guard_xml(b"<r><instrText> PAGE </instrText></r>".as_slice(), false).is_ok());
        assert!(guard_xml(
            br#"<Relationship Target="/xl/worksheets/sheet1.xml"/>"#.as_slice(),
            false
        )
        .is_ok());
    }
}
