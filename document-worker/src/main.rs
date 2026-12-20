//! Short-lived offline document worker. Its parent owns the private working
//! directory, process deadline, cancellation, destination and publication.
mod office;
mod package;
mod protocol;
mod sheets;
mod text;
use anyhow::{bail, ensure, Context, Result};
use protocol::{Preview, Request, Window};
use serde_json::json;
use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
};
const MIB: u64 = 1024 * 1024;
fn ext(p: &Path) -> String {
    p.extension()
        .and_then(|x| x.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase()
}
fn output(index: usize, format: &str) -> PathBuf {
    PathBuf::from(format!("out/{:05}.{format}", index + 1))
}
fn decoded(path: &Path, encoding: &str) -> Result<impl Read> {
    let file = fs::File::open(path)?;
    let encoding =
        encoding_rs::Encoding::for_label(encoding.as_bytes()).context("Invalid encoding")?;
    Ok(encoding_rs_io::DecodeReaderBytesBuilder::new()
        .encoding(Some(encoding))
        .strip_bom(true)
        .build(file))
}

fn legacy(req: &Request) -> Result<()> {
    ensure!(
        req.source.metadata()?.len() <= 64 * MIB,
        "Legacy input exceeds 64 MiB"
    );
    let bytes = fs::read(&req.source)?;
    if req.kind == "rtf" {
        ensure!(bytes.starts_with(br"{\rtf"), "Invalid RTF");
    } else {
        ensure!(
            bytes.starts_with(&[208, 207, 17, 224, 161, 177, 26, 225]),
            "Invalid legacy Office file"
        );
    }
    let text: Vec<u8> = bytes
        .iter()
        .filter(|&&b| b != 0)
        .map(u8::to_ascii_lowercase)
        .collect();
    for term in [
        "_vba_project",
        "macros",
        "encryptedpackage",
        "includepicture",
        "includetext",
        "ddeauto",
        "file://",
        "https://",
        "http://",
        "\\object",
        "\\objdata",
        "\\field",
    ] {
        ensure!(
            !text.windows(term.len()).any(|s| s == term.as_bytes()),
            "Legacy document contains active, protected or external content"
        );
    }
    Ok(())
}

fn run(req: Request) -> Result<Preview> {
    req.edit.validate()?;
    ensure!(
        req.source.is_absolute()
            && req.source.is_file()
            && req.source.metadata()?.len() <= 256 * MIB,
        "Choose a local file up to 256 MiB"
    );
    if req.verify_package {
        ensure!(
            matches!(req.kind.as_str(), "docx" | "xlsx" | "pptx"),
            "Unsupported Office package"
        );
        package::check(&req.source, &req.kind)?;
        return Ok(Preview::default());
    }
    if let Some(w) = &req.window {
        ensure!(
            w.query.len() <= 256 && w.offset <= 1_048_576,
            "Invalid preview request"
        );
    }
    let kind = &*req.kind;
    let office = req.office.is_some();
    let formats = protocol::formats(kind, office);
    ensure!(
        !formats.is_empty(),
        "Unsupported document or missing LibreOffice component"
    );
    if req.window.is_none() {
        ensure!(
            formats.contains(&req.edit.format.as_str()),
            "Unsupported conversion or missing LibreOffice component"
        );
    }
    fs::create_dir("out")?;
    let images = if matches!(kind, "xlsx" | "docx" | "pptx" | "odt" | "ods" | "odp") {
        package::check(&req.source, kind)?
    } else {
        vec![]
    };
    if matches!(kind, "xlsx" | "xls" | "ods" | "csv" | "tsv" | "json") {
        return sheets::run(&req);
    }
    if matches!(kind, "doc" | "ppt" | "rtf") {
        legacy(&req)?;
        if req.window.is_some() || !matches!(&*req.edit.format, "docx" | "pdf" | "jpg" | "png") {
            let normalized = if kind == "ppt" { "pptx" } else { "docx" };
            let path = PathBuf::from(format!("normalized.{normalized}"));
            office::convert(&req, &req.source, kind, &path, normalized)?;
            let images = package::check(&path, normalized)?;
            return text::run(&req, &path, normalized, &images);
        }
    }
    text::run(&req, &req.source, kind, &images)
}

fn main() {
    #[cfg(target_os = "linux")]
    unsafe {
        let mut cap = libc::rlimit {
            rlim_cur: 0,
            rlim_max: 0,
        };
        if libc::getrlimit(libc::RLIMIT_AS, &mut cap) != 0 {
            std::process::exit(1);
        }
        cap.rlim_cur = cap.rlim_cur.min(2 * 1024 * 1024 * 1024);
        if libc::setrlimit(libc::RLIMIT_AS, &cap) != 0 {
            std::process::exit(1);
        }
    }
    let result = (|| -> Result<Preview> {
        let req = serde_json::from_reader(fs::File::open("request.json")?.take(64 * 1024))?;
        run(req)
    })();
    let response = match result {
        Ok(p) => json!({"preview":p}),
        Err(err) => json!({"error":err.to_string().chars().take(400).collect::<String>()}),
    };
    if fs::write("response.json", response.to_string()).is_err() {
        std::process::exit(1);
    }
}
