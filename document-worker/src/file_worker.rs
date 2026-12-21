use crate::{archive::Limited, file_protocol::*, portable};
use anyhow::{ensure, Context, Result};
use std::{
    cell::Cell,
    fs::File,
    io::{self, BufReader, Read, Write},
    path::Path,
};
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

#[derive(Default)]
pub(crate) struct Progress(Cell<u8>);
impl Progress {
    pub(crate) fn step(&self, v: u8) -> Result<()> {
        if v > self.0.get() {
            self.0.set(v);
            emit(&Message::Progress(v))?;
        }
        Ok(())
    }
}
fn emit(m: &Message) -> Result<()> {
    let mut pipe = io::stdout().lock();
    serde_json::to_writer(&mut pipe, m)?;
    pipe.write_all(b"\n")?;
    pipe.flush()?;
    Ok(())
}
fn output(dest: Option<&Path>) -> Result<File> {
    let path = dest.context("Missing output")?;
    portable::validate(path, false)?;
    ensure!(path.metadata()?.len() == 0, "Staging file changed");
    Ok(File::options().write(true).open(path)?)
}
fn execute() -> Result<ResultData> {
    let task: Call = serde_json::from_reader(io::stdin().lock().take(128 << 20))?;
    let p = &task.source;
    portable::validate(p, false)?;
    let dest = task.destination.as_deref();
    let ctx = Progress::default();
    let mut result = ResultData::default();
    match task.request {
        Request::Archive {
            mut edit,
            password,
            members,
            browse,
        } => {
            edit.members = members;
            edit.password = password;
            edit.validate()?;
            if !browse && edit.action == "create" {
                edit.create(&ctx, &mut output(dest)?)?;
                result.count = edit.members.len();
            } else {
                if let Some(path) = dest {
                    portable::validate(path, true)?;
                }
                let (entries, bytes) = edit.scan(p, &ctx, dest, browse)?;
                result.count = entries.len();
                result.bytes = bytes;
                if browse {
                    result.entries = entries;
                }
            }
        }
        Request::Office {
            ext,
            properties,
            clean,
        } => {
            ensure!(
                matches!(ext.as_str(), "docx" | "pptx" | "xlsx"),
                "Unsupported Office file"
            );
            let ext = ext.as_str();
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

            result.protected = protected;
            if let Some(properties) = properties {
                ensure!(!protected, "Signed Office file");
                crate::package::check(p, ext)?;
                let mut out = ZipWriter::new(output(dest)?);
                for i in 0..z.len() {
                    ctx.step(15 + (70 * i / z.len()) as u8)?;
                    let entry = z.by_index_raw(i)?;
                    let name = entry.name()?.into_owned();
                    if name == CORE || name == APP && clean {
                        out.start_file(&name, zip::write::SimpleFileOptions::default())?;
                        if name == CORE {
                            out.write_all(properties.as_bytes())?;
                        } else {
                            out.write_all(br#"<Properties xmlns="http://schemas.openxmlformats.org/officeDocument/2006/extended-properties"/>"#)?;
                        }
                    } else {
                        out.raw_copy_file(entry)?;
                    }
                }
                out.finish()?;

                crate::package::check(dest.unwrap(), ext)?;
            } else {
                for part in [CORE, APP] {
                    if !z.file_names_raw().any(|s| s == part.as_bytes()) {
                        continue;
                    }
                    let mut text = String::new();
                    z.by_name(part)?.take(1_048_577).read_to_string(&mut text)?;
                    ensure!(text.len() <= 1_048_576, "Oversized Office properties");

                    result.properties.push((part.to_owned(), text));
                }
            }
        }
    }
    Ok(result)
}
pub fn main() {
    let response = match execute() {
        Ok(data) => Message::Done(data),
        Err(e) => Message::Error(e.to_string().chars().take(400).collect()),
    };
    if emit(&response).is_err() {
        std::process::exit(1);
    }
}
