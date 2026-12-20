//! Shared wire types. The desktop owns all paths and publication.
use anyhow::{ensure, Result};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Edit {
    pub format: String,
    pub sheets: Vec<usize>, // empty selects every sheet
    pub delimiter: String,
    pub encoding: String,
    pub headers: bool,
    pub skip: usize,
    pub ranges: String,
    pub dpi: u16,
}
impl Default for Edit {
    fn default() -> Self {
        Self {
            format: "txt".into(),
            sheets: vec![0],
            delimiter: ",".into(),
            encoding: "utf-8".into(),
            headers: true,
            skip: 0,
            ranges: String::new(),
            dpi: 144,
        }
    }
}
impl Edit {
    pub fn validate(&self) -> Result<()> {
        ensure!(
            matches!(
                self.format.as_str(),
                "txt"
                    | "md"
                    | "docx"
                    | "pdf"
                    | "html"
                    | "png"
                    | "jpg"
                    | "csv"
                    | "tsv"
                    | "xlsx"
                    | "ods"
                    | "json"
                    | "images"
                    | "tables"
            ),
            "Unsupported document export"
        );
        ensure!(
            matches!(self.delimiter.as_str(), "," | ";" | "\t" | "|")
                && matches!(
                    self.encoding.as_str(),
                    "utf-8" | "utf-16le" | "windows-1252"
                ),
            "Invalid delimiter or character set"
        );
        ensure!(
            self.skip <= 10000
                && self.sheets.len() <= 128
                && self.sheets.iter().all(|n| *n < 128)
                && self.sheets.windows(2).all(|p| p[0] < p[1]),
            "Invalid worksheet selection"
        );
        ensure!(
            (72..=300).contains(&self.dpi)
                && self.ranges.len() < 2048
                && self
                    .ranges
                    .bytes()
                    .all(|b| b.is_ascii_digit() || matches!(b, b',' | b'-' | b' ')),
            "Invalid range or resolution"
        );
        Ok(())
    }
}
#[derive(Debug, Default, Clone, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Window {
    pub offset: usize,
    pub sheet: usize,
    pub query: String,
}
#[derive(Serialize, Deserialize)]
pub struct Request {
    #[serde(default)]
    pub verify_package: bool,
    pub source: PathBuf,
    pub kind: String,
    pub edit: Edit,
    pub window: Option<Window>,
    pub office: Option<PathBuf>,
}
#[derive(Default, Serialize, Deserialize)]
pub struct Preview {
    pub sheets: Vec<String>,
    pub rows: Vec<Vec<String>>,
    pub more: bool,
    pub words: usize,
    pub characters: usize,
    pub paragraphs: usize,
    pub pages: Option<usize>,
    pub images: usize,
    pub tables: usize,
    pub scanned: bool,
    pub truncated: bool,
}
#[allow(dead_code)]
impl Preview {
    pub fn push(&mut self, row: &[String]) -> bool {
        if self.rows.len() >= 80 {
            self.more = true;
            return false;
        }
        let mut left = 2048;
        let mut cells = Vec::new();
        for value in row.iter().take(24) {
            let part: String = value.chars().take(left.min(1024)).collect();
            self.truncated |= part.len() < value.len();
            left -= part.chars().count();
            cells.push(part);
        }
        self.truncated |= row.len() > 24;
        self.rows.push(cells);
        true
    }
}
pub fn formats(kind: &str, office: bool) -> Vec<&'static str> {
    let mut list = match kind {
        "doc" | "rtf" | "ppt" if !office => return vec![],
        "doc" | "rtf" | "odt" | "docx" => vec!["txt", "md", "json", "tables", "images"],
        "pptx" | "ppt" | "odp" => vec!["txt", "md", "json", "tables", "images"],
        "pdf" => return vec!["docx", "txt", "md", "json"],
        "txt" => vec!["docx", "md", "json"],
        "md" => vec!["html", "txt", "docx", "json"],
        "html" => vec!["txt", "docx", "md", "json"],
        "xls" | "xlsx" | "ods" | "csv" | "tsv" | "json" => {
            vec!["csv", "tsv", "json", "xlsx", "ods"]
        }
        _ => return vec![],
    };
    if office {
        list.insert(0, "pdf");
        match kind {
            "doc" | "rtf" | "odt" => list.insert(1, "docx"),
            "ppt" | "pptx" | "odp" => list.splice(1..1, ["png", "jpg"]).for_each(drop),
            _ => (),
        }
    }
    list
}
