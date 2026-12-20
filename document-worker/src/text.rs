use super::*;
use quick_xml::{events::Event, Reader};
use std::io::BufReader;

#[derive(Default)]
pub struct Content {
    pub text: String,
    pub tables: Vec<Vec<String>>,
    pub pages: Option<usize>,
}

impl Content {
    pub fn preview(&self, p: &mut Preview, w: &Window) {
        p.words = self.text.split_whitespace().count();
        p.characters = self.text.chars().count();
        p.paragraphs = self.text.lines().filter(|s| !s.trim().is_empty()).count();
        p.pages = self.pages;
        p.tables = self.tables.len();
        let query = w.query.to_lowercase();
        for line in self
            .text
            .lines()
            .filter(|s| query.is_empty() || s.to_lowercase().contains(&query))
            .skip(w.offset)
        {
            if !p.push(&[line.chars().take(1025).collect()]) {
                break;
            }
        }
    }
}

fn xml(stream: impl Read, odf: bool, content: &mut Content) -> Result<()> {
    let mut reader = Reader::from_reader(BufReader::new(stream));
    reader.config_mut().expand_empty_elements = true;
    let mut buf = vec![];
    let mut paragraph = false;
    let mut in_text = false;
    let mut cell = None;
    let mut row = vec![];
    let mut end = false;
    loop {
        let text = &mut content.text;
        ensure!(
            text.len() <= 32 * MIB as usize && content.tables.len() <= 100_000,
            "Document text exceeds limits"
        );
        match reader.read_event_into(&mut buf)? {
            Event::Start(e) => match e.local_name().as_ref() {
                "p" | "h" => {
                    paragraph = true;
                    end = false;
                }
                "t" => in_text = true,
                "tab" => text.push('\t'),
                "br" | "line-break" => text.push('\n'),
                "s" if odf => text.push(' '),
                "tc" | "table-cell" => cell = Some(text.len()),
                "page" if odf => content.pages = Some(content.pages.unwrap_or_default() + 1),
                _ => (),
            },
            Event::Text(t) if in_text || (odf && paragraph) => text.push_str(&t.xml10_content()),
            Event::CData(t) if in_text || (odf && paragraph) => text.push_str(&t.xml10_content()),
            Event::GeneralRef(t) if in_text || (odf && paragraph) => {
                if let Some(c) = t.resolve_char_ref()? {
                    text.push(c);
                } else {
                    text.push_str(&quick_xml::escape::unescape(&format!(
                        "&{};",
                        t.xml10_content()
                    ))?);
                }
            }
            Event::End(e) => match e.local_name().as_ref() {
                "t" => in_text = false,
                "p" | "h" => {
                    paragraph = false;
                    if !end {
                        text.push('\n');
                    }
                    end = true;
                }
                "tc" | "table-cell" => {
                    if let Some(start) = cell.take() {
                        row.push(text[start..].trim().to_string());
                        ensure!(row.len() <= 4096, "Too many table columns");
                    }
                }
                "tr" | "table-row" if !row.is_empty() => {
                    content.tables.push(std::mem::take(&mut row))
                }
                _ => (),
            },
            Event::Eof => break,
            _ => (),
        }
        buf.clear();
    }
    Ok(())
}
fn slide(name: &str) -> Option<usize> {
    name.strip_prefix("ppt/slides/slide")?
        .strip_suffix(".xml")?
        .parse()
        .ok()
}
fn office_content(path: &Path, kind: &str) -> Result<Content> {
    let mut zip = package::archive(path)?;
    let mut body = Content::default();
    if kind == "pptx" {
        let mut slides = Vec::new();
        for i in 0..zip.len() {
            let f = zip.by_index(i)?;
            let name = f.name()?;
            if let Some(n) = slide(&name) {
                slides.push((n, name.into_owned()));
            }
        }
        slides.sort();
        body.pages = Some(slides.len());
        for (_, name) in slides {
            xml(zip.by_name(&name)?, false, &mut body)?;
            body.text.push('\n');
        }
    } else {
        let odf = kind != "docx";
        xml(
            zip.by_name(if odf {
                "content.xml"
            } else {
                "word/document.xml"
            })?,
            odf,
            &mut body,
        )?;
    }
    Ok(body)
}

// Parse markup without a browser. Only structural elements and escaped text
// survive. In particular, never give a source URL, CSS, script or image to Writer.
fn element(
    el: scraper::ElementRef,
    html: &mut String,
    text: &mut String,
    depth: usize,
) -> Result<()> {
    ensure!(depth < 128, "Markup nesting exceeds limit");
    let tag = el.value().name();
    if matches!(
        tag,
        "script"
            | "style"
            | "head"
            | "object"
            | "embed"
            | "iframe"
            | "svg"
            | "math"
            | "template"
            | "form"
    ) {
        return Ok(());
    }
    let allowed = matches!(
        tag,
        "p" | "br"
            | "div"
            | "b"
            | "strong"
            | "i"
            | "em"
            | "h1"
            | "h2"
            | "h3"
            | "h4"
            | "h5"
            | "h6"
            | "ol"
            | "ul"
            | "li"
            | "code"
            | "pre"
            | "blockquote"
            | "table"
            | "tbody"
            | "thead"
            | "th"
            | "td"
            | "tr"
            | "hr"
            | "s"
            | "del"
            | "u"
    );
    if allowed {
        html.push_str(&format!("<{tag}>"));
    }
    for child in el.children() {
        if let Some(node) = child.value().as_text() {
            html.push_str(&package::escape(node));
            text.push_str(node);
        } else if let Some(next) = scraper::ElementRef::wrap(child) {
            element(next, html, text, depth + 1)?;
        }
    }
    if allowed && !matches!(tag, "br" | "hr") {
        html.push_str(&format!("</{tag}>"));
    }
    match tag {
        "p" | "div" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6" | "li" | "br" | "tr" | "pre" => {
            text.push('\n')
        }
        "th" | "td" => text.push('\t'),
        _ => (),
    }
    Ok(())
}

fn read(req: &Request, path: &Path, kind: &str) -> Result<(Content, Option<String>)> {
    if matches!(kind, "pptx" | "docx" | "odt" | "odp") {
        return Ok((office_content(path, kind)?, None));
    }
    let mut s = String::new();
    decoded(path, &req.edit.encoding)?
        .take(32 * MIB + 1)
        .read_to_string(&mut s)?;
    ensure!(
        s.len() <= 32 * MIB as usize && !s.contains('\0'),
        "Text is too large or has the wrong encoding"
    );
    let mut body = Content::default();
    if matches!(kind, "md" | "html") {
        ensure!(s.len() <= 8 * MIB as usize, "Markup exceeds 8 MiB");
        if kind == "md" {
            let mut out = String::new();
            let parser = pulldown_cmark::Parser::new_ext(
                &s,
                pulldown_cmark::Options::ENABLE_TABLES
                    | pulldown_cmark::Options::ENABLE_STRIKETHROUGH,
            );
            pulldown_cmark::html::push_html(&mut out, parser);
            s = out;
        }
        let tree = scraper::Html::parse_document(&s);
        let mut html =
            String::from("<!doctype html><html><head><meta charset=\"utf-8\"></head><body>");
        element(tree.root_element(), &mut html, &mut body.text, 0)?;
        html.push_str("</body></html>");
        return Ok((body, Some(html)));
    }
    body.text = s;
    Ok((body, None))
}

pub fn run(req: &Request, path: &Path, kind: &str, images: &[String]) -> Result<Preview> {
    let mut result = Preview {
        images: images.len(),
        ..Default::default()
    };
    let fmt = req.edit.format.as_str();
    if req.window.is_none() {
        match fmt {
            "images" => {
                package::extract(path, images)?;
                return Ok(result);
            }
            "pdf" | "jpg" | "png" if !matches!(kind, "md" | "html" | "txt") => {
                office::convert(req, path, kind, &output(0, "pdf"), "pdf")?;
                return Ok(result);
            }
            "docx" if matches!(kind, "odt" | "doc" | "rtf") => {
                office::convert(req, path, kind, &output(0, "docx"), "docx")?;
                return Ok(result);
            }
            _ => (),
        }
    }
    let (body, html) = read(req, path, kind)?;
    if let Some(w) = &req.window {
        body.preview(&mut result, w);
        return Ok(result);
    }
    let dest = output(0, fmt);
    match fmt {
        "txt" | "md" => {
            ensure!(
                !body.text.trim().is_empty(),
                "No selectable text. Scans require OCR."
            );
            let text = if fmt == "md" {
                body.text
                    .lines()
                    .map(|l| format!("{}\n\n", package::escape(l)))
                    .collect::<String>()
            } else {
                body.text
            };
            fs::write(dest, text)?;
        }
        "json" => serde_json::to_writer(
            fs::File::create(dest)?,
            &json!({"text":body.text,"tables":body.tables,"pages":body.pages}),
        )?,
        "tables" => {
            ensure!(!body.tables.is_empty(), "No readable table rows");
            let mut csv = csv::WriterBuilder::new()
                .flexible(true)
                .delimiter(req.edit.delimiter.as_bytes()[0])
                .from_path(output(0, "csv"))?;
            for row in body.tables {
                csv.write_record(row.iter().map(|v| sheets::safe_csv(v).into_owned()))?;
            }
            csv.flush()?;
        }
        "html" => fs::write(dest, html.context("Expected markup")?)?,
        "docx" => package::word(&dest, &body.text)?,
        "pdf" => {
            let (input, ext) = if let Some(html) = html {
                fs::write("safe.html", html)?;
                (Path::new("safe.html"), "html")
            } else {
                package::word(Path::new("text.docx"), &body.text)?;
                (Path::new("text.docx"), "docx")
            };
            office::convert(req, input, ext, &dest, "pdf")?;
        }
        _ => bail!("Unsupported text output"),
    }
    Ok(result)
}
