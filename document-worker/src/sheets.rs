use super::*;
use calamine::{Data, Reader, Sheets};
use package::{escape, part, Writer};
use serde_json::Value;
use std::{
    borrow::Cow,
    io::{BufReader, BufWriter, Write},
};

#[derive(Default)]
struct Cell {
    value: Value,
    formula: Option<String>,
}
impl Cell {
    fn new(value: Value) -> Self {
        Self {
            value,
            formula: None,
        }
    }
    fn excel(data: Data) -> Self {
        Self::new(match data {
            Data::Int(n) => n.into(),
            Data::Float(n) => json!(n),
            Data::Bool(b) => b.into(),
            Data::Empty => Value::Null,
            other => Value::String(other.to_string()),
        })
    }
    fn text(&self) -> String {
        match &self.value {
            Value::String(s) => s.clone(),
            Value::Null => self
                .formula
                .as_ref()
                .map(|f| format!("={f}"))
                .unwrap_or_default(),
            v => v.to_string(),
        }
    }
}

pub fn safe_csv(s: &str) -> Cow<'_, str> {
    if s.trim_start().starts_with(['=', '+', '-', '@']) || s.starts_with(['\r', '\t', '\n']) {
        Cow::Owned(format!("'{s}"))
    } else {
        Cow::Borrowed(s)
    }
}

type Book = Sheets<BufReader<fs::File>>;
fn read(
    req: &Request,
    book: &mut Option<Book>,
    name: &str,
    mut emit: impl FnMut(Vec<Cell>) -> Result<bool>,
) -> Result<()> {
    if let Some(book) = book {
        if let Sheets::Xlsx(x) = book {
            let mut reader = x.worksheet_cells_reader(name)?;
            let mut index = 0;
            let mut row = Vec::new();
            while let Some(c) = reader.next_cell_with_formula()? {
                let (r, col) = c.pos;
                ensure!(
                    (index..1_048_576).contains(&r) && col < 16384,
                    "Invalid worksheet coordinates"
                );
                while r > index {
                    if !emit(std::mem::take(&mut row))? {
                        return Ok(());
                    }
                    index += 1;
                }
                let mut cell = Cell::excel(c.value.into());
                cell.formula = c.formula;
                let col = col as usize;
                if row.len() <= col {
                    row.resize_with(col + 1, Cell::default);
                }
                row[col] = cell;
            }
            if !row.is_empty() {
                emit(row)?;
            }
        } else {
            let range = book.worksheet_range(name)?;
            for row in range.rows() {
                if !emit(row.iter().cloned().map(Cell::excel).collect())? {
                    break;
                }
            }
        }
    } else if req.kind == "json" {
        ensure!(
            req.source.metadata()?.len() <= 32 * MIB,
            "JSON input exceeds 32 MiB"
        );
        let value: Value = serde_json::from_reader(fs::File::open(&req.source)?)?;
        let rows = value
            .as_array()
            .context("Expected an array of objects or rows")?;
        if rows.first().is_some_and(Value::is_object) {
            let mut keys = Vec::new();
            let mut seen = std::collections::HashSet::new();
            for row in rows {
                for key in row
                    .as_object()
                    .context("Expected a consistent object array")?
                    .keys()
                {
                    if seen.insert(key) {
                        keys.push(key);
                        ensure!(keys.len() <= 4096, "Too many JSON keys");
                    }
                }
            }
            if !emit(keys.iter().map(|k| Cell::new(json!(k))).collect())? {
                return Ok(());
            }
            for row in rows {
                if !emit(keys.iter().map(|k| Cell::new(row[*k].clone())).collect())? {
                    break;
                }
            }
        } else {
            for row in rows {
                if !emit(
                    row.as_array()
                        .context("Expected an array of rows")?
                        .iter()
                        .cloned()
                        .map(Cell::new)
                        .collect(),
                )? {
                    break;
                }
            }
        }
    } else {
        let delim = if req.kind == "tsv" {
            b'\t'
        } else {
            req.edit.delimiter.as_bytes()[0]
        };
        let mut reader = csv::ReaderBuilder::new()
            .delimiter(delim)
            .has_headers(false)
            .flexible(true)
            .from_reader(decoded(&req.source, &req.edit.encoding)?);
        for r in reader.records() {
            let r = r?;
            ensure!(
                r.len() <= 16384 && r.as_slice().len() <= 8 * MIB as usize,
                "Delimited record exceeds limits"
            );
            if !emit(
                r.iter()
                    .map(|v| Cell::new(Value::String(v.into())))
                    .collect(),
            )? {
                break;
            }
        }
    }
    Ok(())
}

fn workbook(path: &Path, name: &str, ods: bool) -> Result<Writer> {
    let mut file = if ods {
        let mut zip = Writer::new(BufWriter::new(fs::File::create(path)?));
        zip.start_file(
            "mimetype",
            zip::write::SimpleFileOptions::default()
                .compression_method(zip::CompressionMethod::Stored),
        )?;
        zip.write_all(b"application/vnd.oasis.opendocument.spreadsheet")?;
        part(
            &mut zip,
            "META-INF/manifest.xml",
            r#"<manifest:manifest xmlns:manifest="urn:oasis:names:tc:opendocument:xmlns:manifest:1.0" manifest:version="1.2"><manifest:file-entry manifest:full-path="/" manifest:media-type="application/vnd.oasis.opendocument.spreadsheet"/><manifest:file-entry manifest:full-path="content.xml" manifest:media-type="text/xml"/></manifest:manifest>"#,
        )?;
        zip
    } else {
        package::create(path, false)?
    };
    let name = escape(name);
    if ods {
        part(
            &mut file,
            "content.xml",
            &format!(
                r#"<office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:table="urn:oasis:names:tc:opendocument:xmlns:table:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" office:version="1.2"><office:body><office:spreadsheet><table:table table:name="{name}">"#
            ),
        )?;
    } else {
        part(
            &mut file,
            "xl/workbook.xml",
            &format!(
                r#"<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheets><sheet name="{name}" sheetId="1" r:id="rId1"/></sheets></workbook>"#
            ),
        )?;
        part(
            &mut file,
            "xl/_rels/workbook.xml.rels",
            r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet1.xml"/></Relationships>"#,
        )?;
        part(
            &mut file,
            "xl/worksheets/sheet1.xml",
            r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetData>"#,
        )?;
    }
    Ok(file)
}

fn column(mut n: usize) -> String {
    let mut s = String::new();
    loop {
        s.insert(0, (b'A' + (n % 26) as u8) as char);
        if n < 26 {
            break;
        }
        n = n / 26 - 1;
    }
    s
}
fn xlsx_cell(w: &mut Writer, c: &Cell, key: &str, preserve: bool) -> Result<()> {
    let v = c.text();
    ensure!(v.chars().count() <= 32767, "Cell exceeds Excel text limit");
    if let Some(f) = c.formula.as_ref().filter(|f| {
        preserve
            && !f.is_empty()
            && f.len() < 8192
            && f.chars()
                .all(|ch| ch.is_ascii_alphanumeric() || "+-*/^.$: %".contains(ch))
    }) {
        // Only arithmetic and local cell references, no functions or links.
        write!(w, r#"<c r="{key}"><f>{}</f>"#, escape(f))?;
        if c.value.is_number() {
            write!(w, "<v>{v}</v>")?;
        }
        w.write_all(b"</c>")?;
    } else {
        match c.value {
            Value::Number(_) => write!(w, r#"<c r="{key}"><v>{v}</v></c>"#)?,
            Value::Bool(b) => write!(w, r#"<c r="{key}" t="b"><v>{}</v></c>"#, u8::from(b))?,
            _ => write!(
                w,
                r#"<c r="{key}" t="inlineStr"><is><t xml:space="preserve">{}</t></is></c>"#,
                escape(&v)
            )?,
        }
    }
    Ok(())
}

fn ods_cell(w: &mut Writer, c: &Cell) -> Result<()> {
    let value = escape(&c.text());
    let t = match c.value {
        Value::Number(_) => format!(r#"office:value-type="float" office:value="{value}""#),
        Value::Bool(_) => format!(r#"office:value-type="boolean" office:boolean-value="{value}""#),
        _ => r#"office:value-type="string""#.into(),
    };
    write!(
        w,
        "<table:table-cell {t}><text:p>{value}</text:p></table:table-cell>"
    )?;
    Ok(())
}

#[derive(Default)]
struct Record(std::cell::RefCell<Vec<u8>>);
impl Write for Record {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.0.get_mut().extend_from_slice(bytes);
        Ok(bytes.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}
fn export(req: &Request, book: &mut Option<Book>, name: &str, n: usize) -> Result<()> {
    let edit = &req.edit;
    let format = &*edit.format;
    let dest = output(n, format);
    let ods = format == "ods";
    let xml = matches!(format, "xlsx" | "ods");
    let pdf = format == "pdf";
    let intermediate = Path::new("sheet.html");
    let csv = matches!(format, "csv" | "tsv");
    let mut writer = if xml {
        Some(workbook(&dest, name, ods)?)
    } else {
        None
    };
    let mut flat = if xml {
        None
    } else {
        Some(BufWriter::new(fs::File::create(if pdf {
            intermediate
        } else {
            &dest
        })?))
    };
    let sep = if format == "tsv" {
        b'\t'
    } else {
        edit.delimiter.as_bytes()[0]
    };
    let mut buffer = csv::WriterBuilder::new()
        .flexible(true)
        .delimiter(sep)
        .from_writer(Record::default());
    let mut count = 0usize;
    let mut headers = vec![];
    let mut skipped = 0;
    if let Some(w) = flat.as_mut() {
        if pdf {
            w.write_all(br#"<!doctype html><html><head><meta charset="utf-8"></head><body><table border="1">"#)?;
        } else if !csv {
            w.write_all(b"[")?;
        } else if edit.encoding == "utf-16le" {
            w.write_all(&[255, 254])?;
        }
    }
    read(req, book, name, |row| {
        if skipped < edit.skip {
            skipped += 1;
            return Ok(true);
        }
        count += 1;
        ensure!(
            count <= 1_048_576 && row.len() <= 16384,
            "Worksheet exceeds row or column limits"
        );
        if let Some(w) = writer.as_mut() {
            if ods {
                w.write_all(b"<table:table-row>")?;
            } else {
                write!(w, r#"<row r="{count}">"#)?;
            }
            for (idx, cell) in row.iter().enumerate() {
                if ods {
                    ods_cell(w, cell)?;
                } else {
                    xlsx_cell(
                        w,
                        cell,
                        &format!("{}{count}", column(idx)),
                        edit.skip == 0 && format == "xlsx",
                    )?;
                }
            }
            w.write_all(if ods {
                b"</table:table-row>"
            } else {
                b"</row>"
            })?;
        } else if let Some(w) = flat.as_mut() {
            if pdf {
                ensure!(row.len()<=32 && count<=10000,"PDF table limit is 32 columns and 10,000 rows. Choose a data format for larger sheets.");
                w.write_all(b"<tr>")?;
                for cell in &row {
                    write!(w, "<td>{}</td>", escape(&cell.text()))?;
                }
                w.write_all(b"</tr>")?;
            } else if csv {
                for cell in &row {
                    let s = cell.text();
                    if cell.value.is_number() {
                        buffer.write_field(s.as_bytes())?;
                    } else {
                        buffer.write_field(safe_csv(&s).as_bytes())?;
                    }
                }
                buffer.write_record(None::<&[u8]>)?;
                buffer.flush()?;
                let mut record = buffer.get_ref().0.borrow_mut();
                let bytes = &*record;
                match &*edit.encoding {
                    "utf-16le" => {
                        for c in std::str::from_utf8(bytes)?.encode_utf16() {
                            w.write_all(&c.to_le_bytes())?;
                        }
                    }
                    "windows-1252" => {
                        let (encoded, _, err) =
                            encoding_rs::WINDOWS_1252.encode(std::str::from_utf8(bytes)?);
                        ensure!(!err, "Characters cannot be represented in Windows-1252");
                        w.write_all(&encoded)?;
                    }
                    _ => w.write_all(bytes)?,
                }
                record.clear();
            } else if edit.headers && count == 1 {
                headers = row.iter().map(Cell::text).collect::<Vec<_>>();
                let unique: std::collections::HashSet<_> = headers.iter().collect();
                ensure!(
                    !headers.is_empty()
                        && !headers.iter().any(String::is_empty)
                        && unique.len() == headers.len(),
                    "JSON needs non-empty unique column names or disable headers"
                );
            } else {
                if count > 1 + usize::from(edit.headers) {
                    w.write_all(b",")?;
                }
                let record = if edit.headers {
                    ensure!(
                        row.len() <= headers.len(),
                        "More values than header columns"
                    );
                    Value::Object(
                        headers
                            .iter()
                            .enumerate()
                            .map(|(i, k)| {
                                (
                                    k.clone(),
                                    row.get(i).map(|c| c.value.clone()).unwrap_or_default(),
                                )
                            })
                            .collect(),
                    )
                } else {
                    Value::Array(row.into_iter().map(|c| c.value).collect())
                };
                serde_json::to_writer(w, &record)?;
            }
        }
        Ok(true)
    })?;
    ensure!(count > 0, "No rows after skipping");
    if let Some(mut w) = writer {
        w.write_all(if ods {
            b"</table:table></office:spreadsheet></office:body></office:document-content>"
        } else {
            b"</sheetData></worksheet>"
        })?;
        w.finish()?.flush()?;
    }
    if let Some(mut w) = flat {
        if pdf {
            w.write_all(b"</table></body></html>")?;
        } else if !csv {
            w.write_all(b"]")?;
        }
        w.flush()?;
    }
    if format == "pdf" {
        office::convert(req, intermediate, "html", &dest, "pdf")?;
    }
    Ok(())
}

pub fn run(req: &Request) -> Result<Preview> {
    let mut book = if matches!(&*req.kind, "xls" | "xlsx" | "ods") {
        Some(
            calamine::open_workbook_auto(&req.source)
                .context("Cannot open workbook. Check for encryption or corruption.")?,
        )
    } else {
        None
    };
    let mut p = Preview {
        sheets: book
            .as_ref()
            .map(|b| b.sheet_names())
            .unwrap_or_else(|| vec!["Sheet1".to_string()]),
        ..Default::default()
    };
    ensure!(
        !p.sheets.is_empty() && p.sheets.len() <= 128 && p.sheets.iter().all(|n| n.len() <= 256),
        "Workbook needs 1–128 worksheets"
    );
    if let Some(w) = &req.window {
        let query = w.query.to_lowercase();
        let mut skip = req.edit.skip;
        let mut offset = w.offset;
        let name = p.sheets.get(w.sheet).context("Missing worksheet")?.clone();
        read(req, &mut book, &name, |row| {
            if skip > 0 {
                skip -= 1;
                return Ok(true);
            }
            let cells: Vec<_> = row.iter().map(Cell::text).collect();
            if !query.is_empty() && !cells.iter().any(|s| s.to_lowercase().contains(&query)) {
                return Ok(true);
            }
            if offset > 0 {
                offset -= 1;
                return Ok(true);
            }
            Ok(p.push(&cells))
        })?;
    } else {
        let sheets = if req.edit.sheets.is_empty() {
            (0..p.sheets.len()).collect()
        } else {
            req.edit.sheets.clone()
        };
        for (index, sheet) in sheets.into_iter().enumerate() {
            let name = p.sheets.get(sheet).context("Missing worksheet")?;
            export(req, &mut book, name, index)?;
        }
    }
    Ok(p)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formula_prefixes_are_inert_on_delimited_export() {
        for text in ["=1+1", "  @SUM(B2)", "\t+cmd", "-1"] {
            assert!(safe_csv(text).starts_with('\''));
        }
        assert_eq!(safe_csv("বাংলা"), "বাংলা");
        assert_eq!(column(16383), "XFD");
    }
}
