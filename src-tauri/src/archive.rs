//! Never delegate path creation to the container decoder.
use crate::{
    files, portable,
    processing::{JobContext, Output, Processor, Task},
};
use anyhow::{bail, ensure, Context, Result};
use flate2::{read::MultiGzDecoder, write::GzEncoder, Compression};
use serde::{Deserialize, Serialize};
use sevenz_rust2::{
    encoder_options::{AesEncoderOptions, Lzma2Options},
    ArchiveEntry, ArchiveReader, ArchiveWriter, Password,
};
use std::{
    collections::HashSet,
    fs::{self, File},
    io::{self, BufReader, Read, Seek, Write},
    path::{Path, PathBuf},
};
use tempfile::NamedTempFile;

#[derive(Clone, Debug, Deserialize, Serialize, Default)]
#[serde(deny_unknown_fields)]
pub struct Edit {
    pub action: String,
    pub format: String,
    pub level: u32,
    pub max_mib: u64,
    pub max_entries: usize,
    pub selected: Vec<String>,
    #[serde(skip_serializing, default)]
    pub password: crate::pdf::Secret,
    // Filled from native selection grants, never from a renderer-supplied path.
    #[serde(skip)]
    pub members: Vec<(PathBuf, PathBuf)>,
}
#[derive(Serialize, Clone)]
pub struct Entry {
    pub name: String,
    pub size: u64,
    pub packed: Option<u64>,
    pub folder: bool,
}

fn safe(name: &str) -> Result<()> {
    ensure!(
        name.len() <= 1024 && name.split('/').count() <= 64,
        "Entry path too deep or long"
    );
    for segment in name.split('/') {
        portable::valid(segment)?;
    }
    Ok(())
}
impl Edit {
    pub fn validate(&self) -> Result<()> {
        ensure!(
            matches!(self.action.as_str(), "create" | "extract" | "test")
                && matches!(self.format.as_str(), "zip" | "tar" | "tar.gz" | "gz" | "7z")
                && (1..=9).contains(&self.level)
                && (1..=1_048_576).contains(&self.max_mib)
                && (1..=100_000).contains(&self.max_entries)
                && self.selected.len() <= self.max_entries,
            "Invalid archive options"
        );
        ensure!(
            self.password.0.len() <= 256
                && (self.password.0.is_empty() || matches!(self.format.as_str(), "zip" | "7z")),
            "Passwords require ZIP or 7z"
        );
        for s in &self.selected {
            safe(s)?;
        }
        Ok(())
    }
    fn create(&self, ctx: &JobContext, out: &mut File) -> Result<String> {
        ensure!(
            !self.members.is_empty() && self.members.len() <= files::MAX_BATCH,
            "Choose files to archive"
        );
        ensure!(
            self.format != "gz" || self.members.len() == 1,
            "GZIP takes one file. Use TAR.GZ for folders"
        );
        let mut names = HashSet::new();
        let mut sources = Vec::new();
        for (p, dir) in &self.members {
            ctx.step(1)?;
            files::validate(p, false)?;
            let name = dir
                .join(p.file_name().context("Invalid source")?)
                .to_str()
                .context("Unicode path required")?
                .replace(std::path::MAIN_SEPARATOR, "/");
            safe(&name)?;
            ensure!(
                names.insert(portable::key(&name)),
                "Duplicate member {name}"
            );
            sources.push((p, name, p.metadata()?.len()));
        }
        let pass = self.password.0.as_str();
        let level = Compression::new(self.level);
        let open = |i: usize| -> Result<_> {
            let (p, _, len) = &sources[i];
            files::validate(p, false)?;
            let f = File::open(p)?;
            ensure!(f.metadata()?.len() == *len, "Source changed");
            Ok(Checked {
                input: f,
                ctx,
                remaining: *len,
                start: 90 * i,
                total: sources.len(),
                size: *len,
            })
        };
        match self.format.as_str() {
            "zip" => {
                let mut writer = zip::ZipWriter::new(out);
                for (i, (_, name, len)) in sources.iter().enumerate() {
                    let opt = zip::write::SimpleFileOptions::default()
                        .compression_method(zip::CompressionMethod::Deflated)
                        .compression_level(Some(self.level.into()))
                        .large_file(*len >= 0xff00_0000);
                    if pass.is_empty() {
                        writer.start_file(name, opt)?
                    } else {
                        writer
                            .start_file(name, opt.with_aes_encryption(zip::AesMode::Aes256, pass))?
                    }
                    io::copy(&mut open(i)?, &mut writer)?;
                }
                writer.finish()?;
            }
            "7z" => {
                let mut writer = ArchiveWriter::new(out)?;
                let mut methods = vec![Lzma2Options::from_level(self.level.min(5)).into()];
                if !pass.is_empty() {
                    methods.insert(0, AesEncoderOptions::new(Password::from(pass)).into());
                    writer.set_encrypt_header(true);
                }
                writer.set_content_methods(methods);
                for (i, (_, name, _)) in sources.iter().enumerate() {
                    writer.push_archive_entry(ArchiveEntry::new_file(name), Some(open(i)?))?;
                }
                writer.finish()?;
            }
            "gz" => {
                let mut writer = GzEncoder::new(out, level);
                io::copy(&mut open(0)?, &mut writer)?;
                writer.finish()?;
            }
            "tar" | "tar.gz" => {
                let mut gz = None;
                let sink: &mut dyn Write = if self.format == "tar.gz" {
                    gz.insert(GzEncoder::new(out, level))
                } else {
                    out
                };
                {
                    let mut writer = tar::Builder::new(sink);
                    for (i, (_, name, len)) in sources.iter().enumerate() {
                        let mut h = tar::Header::new_gnu();
                        h.set_mode(0o600);
                        h.set_size(*len);
                        h.set_cksum();
                        writer.append_data(&mut h, name, open(i)?)?;
                    }
                    writer.finish()?;
                }
                if let Some(gz) = gz {
                    gz.finish()?;
                }
            }
            _ => bail!("Unsupported format"),
        }
        Ok(format!("{} files archived", sources.len()))
    }
}

struct Checked<'a> {
    input: File,
    ctx: &'a JobContext<'a>,
    remaining: u64,
    size: u64,
    start: usize,
    total: usize,
}
impl Read for Checked<'_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.ctx
            .step(
                (2 + (self.start
                    + ((self.size - self.remaining) as u128 * 90 / self.size.max(1) as u128)
                        as usize)
                    / self.total) as u8,
            )
            .map_err(io::Error::other)?;
        let n = self.input.read(buf)?;
        if n as u64 > self.remaining || (n == 0 && self.remaining != 0 && !buf.is_empty()) {
            return Err(io::Error::other("Input changed"));
        }
        self.remaining -= n as u64;
        Ok(n)
    }
}

impl Processor for Edit {
    fn extension(&self) -> Option<&'static str> {
        if self.action != "create" {
            return None;
        }
        Some(match self.format.as_str() {
            "tar" => "tar",
            "tar.gz" => "tar.gz",
            "gz" => "gz",
            "7z" => "7z",
            _ => "zip",
        })
    }
    fn run(&self, p: &Path, ctx: &JobContext, stage: Option<&mut NamedTempFile>) -> Result<String> {
        if self.action == "create" {
            return self.create(ctx, stage.context("Missing archive output")?.as_file_mut());
        }
        let (entries, bytes) = self.scan(p, ctx, None, false)?;
        Ok(format!(
            "{} entries verified · {bytes} bytes",
            entries.len()
        ))
    }
}

struct Scan<'a> {
    ctx: &'a JobContext<'a>,
    out: Option<&'a Path>,
    edit: &'a Edit,
    bytes: u64,
    limit: u64,
    matched: HashSet<String>,
    names: HashSet<String>,
    selected: HashSet<&'a str>,
    entries: Vec<Entry>,
    buffer: Vec<u8>,
    written: u64,
    count: usize,
}
impl Scan<'_> {
    fn add(
        &mut self,
        name: &str,
        len: Option<u64>,
        packed: Option<u64>,
        folder: bool,
        mut data: Option<&mut dyn Read>,
    ) -> Result<()> {
        let name = if folder {
            name.strip_suffix('/').unwrap_or(name)
        } else {
            name
        };
        safe(name)?;
        ensure!(
            self.entries.len() < self.edit.max_entries,
            "Entry limit exceeded"
        );
        ensure!(
            self.names.insert(portable::key(name)),
            "Duplicate archive path"
        );
        ensure!(
            len.unwrap_or(0) <= self.limit - self.bytes,
            "Expanded data limit exceeded"
        );
        ensure!(!folder || len == Some(0), "Directory contains data");
        let mut keep = self.selected.is_empty();
        if !keep {
            for part in name
                .match_indices('/')
                .map(|(i, _)| &name[..i])
                .chain([name])
            {
                if self.selected.contains(part) {
                    self.matched.insert(part.to_owned());
                    keep = true;
                }
            }
        }
        let mut output = None;
        if let Some(root) = self.out.filter(|_| keep) {
            let dest = name.split('/').fold(root.to_path_buf(), |p, c| p.join(c));
            let parent = if folder {
                dest.as_path()
            } else {
                dest.parent().unwrap()
            };
            let mut current = root.to_owned();
            for part in parent.strip_prefix(root)?.components() {
                current.push(part);
                if let Err(e) = fs::create_dir(&current) {
                    if e.kind() != io::ErrorKind::AlreadyExists {
                        return Err(e.into());
                    }
                }
                files::validate(&current, true)?;
            }
            if !folder {
                output = Some(File::create_new(dest)?)
            }
            self.count += 1;
        }
        let mut size = 0;
        self.ctx.step(2)?;
        if let Some(input) = data.as_mut() {
            loop {
                self.ctx
                    .step(2 + (self.bytes as u128 * 90 / self.limit as u128) as u8)?;
                let n = input.read(&mut self.buffer)?;
                if n == 0 {
                    break;
                }
                size += n as u64;
                self.bytes += n as u64;
                ensure!(
                    self.bytes <= self.limit && len.is_none_or(|v| size <= v),
                    "Expanded data exceeds limits or header"
                );
                if let Some(file) = &mut output {
                    file.write_all(&self.buffer[..n])?;
                    self.written += n as u64;
                }
            }
            ensure!(len.is_none_or(|v| size == v), "Truncated entry");
        } else {
            size = len.unwrap_or(0);
            self.bytes += size;
        }
        self.entries.push(Entry {
            name: name.to_owned(),
            size,
            packed,
            folder,
        });
        Ok(())
    }
}

pub(crate) struct Limited<R> {
    pub(crate) inner: R,
    pub(crate) budget: std::rc::Rc<std::cell::Cell<u64>>,
}
impl<R: Read> Read for Limited<R> {
    fn read(&mut self, b: &mut [u8]) -> io::Result<usize> {
        let n = self.inner.read(b)?;
        self.budget.set(
            self.budget
                .get()
                .checked_sub(n as u64)
                .ok_or_else(|| io::Error::other("Archive index or stream limit exceeded"))?,
        );
        Ok(n)
    }
}
impl<R: Seek> Seek for Limited<R> {
    fn seek(&mut self, pos: io::SeekFrom) -> io::Result<u64> {
        self.inner.seek(pos)
    }
}

fn regular(mode: u32, dir: bool) -> Result<()> {
    let kind = mode & 0o170000;
    ensure!(
        kind == 0 || kind == if dir { 0o040000 } else { 0o100000 },
        "Links and device entries are not permitted"
    );
    Ok(())
}
impl Edit {
    pub fn browse(&self, p: &Path, ctx: &JobContext) -> Result<Vec<Entry>> {
        Ok(self.scan(p, ctx, None, true)?.0)
    }
    pub fn extract(&self, task: &Task, ctx: &JobContext) -> Result<Output> {
        let parent = task
            .options
            .directory
            .as_deref()
            .unwrap_or(task.source.parent().context("Invalid path")?);
        files::validate(parent, true)?;
        let mut builder = tempfile::Builder::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            builder.permissions(fs::Permissions::from_mode(0o700));
        }
        let dir = builder.prefix(".toolbox-").tempdir_in(parent)?;
        let root = dir.path().canonicalize()?;
        let (rows, written) = self.scan(&task.source, ctx, Some(&root), false)?;
        let stem = task
            .source
            .file_stem()
            .context("Missing filename")?
            .to_string_lossy();
        let base = format!("{stem}-extracted");
        portable::valid(&base)?;
        ctx.step(98)?;
        for i in 0..10000 {
            let dest = parent.join(if i == 0 {
                base.clone()
            } else {
                format!("{base} ({i})")
            });
            if dest.try_exists()? {
                continue;
            }
            portable::move_new(&root, &dest)?;
            let _ = dir.keep();
            return Ok(Output {
                value: format!(
                    "Extracted into a new folder · {} entries checked",
                    rows.len()
                ),
                input_bytes: task.source.metadata()?.len(),
                output_bytes: written,
                path: Some(dest),
            });
        }
        bail!("No unused destination available")
    }
    fn scan(
        &self,
        p: &Path,
        ctx: &JobContext,
        out: Option<&Path>,
        list: bool,
    ) -> Result<(Vec<Entry>, u64)> {
        self.validate()?;
        files::validate(p, false)?;
        let file = File::open(p)?;
        let packed = file.metadata()?.len();
        let limit = (self.max_mib << 20).min(packed.saturating_mul(2000).saturating_add(64 << 20));
        let mut s = Scan {
            ctx,
            out,
            edit: self,
            bytes: 0,
            limit,
            matched: HashSet::new(),
            names: HashSet::new(),
            selected: self.selected.iter().map(String::as_str).collect(),
            entries: vec![],
            buffer: vec![0; 128 * 1024],
            written: 0,
            count: 0,
        };
        let pass = self.password.0.as_str();
        match self.format.as_str() {
            "zip" => {
                let budget = std::rc::Rc::new(std::cell::Cell::new(32 << 20));
                let mut z = zip::ZipArchive::new(Limited {
                    inner: BufReader::new(file),
                    budget: budget.clone(),
                })?;
                ensure!(z.len() <= self.max_entries, "Entry limit exceeded");
                budget.set(u64::MAX);
                for i in 0..z.len() {
                    ctx.step((2 + 90 * i / z.len()) as u8)?;
                    let mut f = if list {
                        z.by_index_raw(i)?
                    } else if pass.is_empty() {
                        z.by_index(i)?
                    } else {
                        z.by_index_decrypt(i, pass.as_bytes())?
                    };
                    regular(f.unix_mode().unwrap_or(0), f.is_dir())?;
                    let name = f.name()?.into_owned();
                    s.add(
                        &name,
                        Some(f.size()),
                        Some(f.compressed_size()),
                        f.is_dir(),
                        if list { None } else { Some(&mut f) },
                    )?;
                }
            }
            "7z" => {
                let mut z = ArchiveReader::new_with_memory_limit(
                    BufReader::new(file),
                    Password::from(pass),
                    128 * 1024,
                )?;
                z.set_thread_count(1);
                let entries = &z.archive().files;
                ensure!(entries.len() <= self.max_entries, "Entry limit exceeded");
                let mut total = 0;
                for e in entries {
                    ctx.step(2)?;
                    ensure!(
                        !e.is_anti_item
                            && e.windows_attributes & 0x400 == 0
                            && e.size <= limit - total,
                        "Unsupported entry or size limit"
                    );
                    regular(e.windows_attributes >> 16, e.is_directory)?;
                    total += e.size;
                    if list {
                        s.add(
                            &e.name,
                            Some(e.size),
                            Some(e.compressed_size),
                            e.is_directory,
                            None,
                        )?;
                    }
                }
                if !list {
                    s.limit = total.max(1);
                    z.for_each_entries(|e, r| {
                        s.add(
                            &e.name,
                            Some(e.size),
                            Some(e.compressed_size),
                            e.is_directory,
                            Some(r),
                        )
                        .map_err(|e| io::Error::other(e.to_string()))?;
                        Ok(true)
                    })?;
                }
            }
            "gz" => {
                let name = p
                    .file_stem()
                    .and_then(|v| v.to_str())
                    .context("Missing filename")?;
                s.add(
                    name,
                    None,
                    Some(packed),
                    false,
                    Some(&mut MultiGzDecoder::new(file)),
                )?;
            }
            "tar" | "tar.gz" => {
                let stream: Box<dyn Read> = if self.format == "tar" {
                    Box::new(file)
                } else {
                    Box::new(MultiGzDecoder::new(file))
                };
                let mut tar = tar::Archive::new(Limited {
                    inner: BufReader::new(stream),
                    budget: std::rc::Rc::new(std::cell::Cell::new(limit + 64 * 1024 * 1024)),
                });
                let mut long = None;
                let mut pax = false;
                for entry in tar.entries()?.raw(true) {
                    let mut entry = entry?;
                    let t = entry.header().entry_type();
                    ctx.step(2)?;
                    if t.is_pax_local_extensions() {
                        ensure!(
                            !pax && long.is_none() && entry.size() <= 65536,
                            "Invalid PAX header"
                        );
                        pax = true;
                        let mut block = Vec::new();
                        entry.read_to_end(&mut block)?;
                        for attr in tar::PaxExtensions::new(&block) {
                            let attr = attr?;
                            match attr.key()? {
                                "path" if long.is_none() => long = Some(attr.value()?.to_owned()),
                                "mtime" | "atime" | "ctime" | "uid" | "gid" | "uname" | "gname" => {
                                }
                                _ => bail!("Unsupported PAX field"),
                            }
                        }
                        continue;
                    }
                    if t.is_gnu_longname() {
                        ensure!(!pax, "Conflicting extended name");
                        ensure!(
                            entry.size() <= 1025 && long.is_none(),
                            "Invalid long filename"
                        );
                        let mut name = String::new();
                        entry.read_to_string(&mut name)?;
                        long = Some(name.trim_end_matches('\0').to_owned());
                        continue;
                    }
                    ensure!(
                        (t.is_dir() || t.is_file()) && entry.link_name_bytes().is_none(),
                        "Unsupported TAR entry. Links and special files are forbidden"
                    );
                    pax = false;
                    let name = match long.take() {
                        Some(n) => n,
                        None => String::from_utf8(entry.path_bytes().to_vec())?,
                    };
                    s.add(
                        &name,
                        Some(entry.size()),
                        None,
                        t.is_dir(),
                        Some(&mut entry),
                    )?;
                }
                ensure!(!pax && long.is_none(), "Incomplete TAR entry");
                let mut tail = tar.into_inner();
                let mut block = [0; 512];
                tail.read_exact(&mut block)
                    .context("Missing TAR end marker")?;
                loop {
                    ensure!(block.iter().all(|b| *b == 0), "Trailing TAR data");
                    ctx.step(95)?;
                    if tail.read(&mut block)? == 0 {
                        break;
                    }
                }
            }
            _ => bail!("Invalid archive format"),
        }
        ensure!(
            !s.entries.is_empty(),
            "Archive contains no supported entries"
        );
        if out.is_some() {
            ensure!(
                s.count > 0 && s.selected.iter().all(|n| s.matched.contains(*n)),
                "Selection changed. Browse again"
            );
        }
        Ok((s.entries, if out.is_some() { s.written } else { s.bytes }))
    }
}
