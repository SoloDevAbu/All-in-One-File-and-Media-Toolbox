use super::*;
use crate::processing::{process, JobContext, Output};
use std::{
    fs,
    io::{Read, Write},
    sync::atomic::Ordering,
};

#[derive(Clone)]
struct Item {
    path: PathBuf,
    folder: PathBuf,
    number: usize,
}
struct Stage(PathBuf);
impl Drop for Stage {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
fn mkdir(path: &Path) -> Result<()> {
    match fs::create_dir(path) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
        Err(e) => return Err(e.into()),
    }
    files::validate(path, true)
}
fn folder(base: &Path, relative: &Path) -> Result<PathBuf> {
    let mut dir = base.to_owned();
    for c in relative.components() {
        ensure!(
            matches!(c, std::path::Component::Normal(_)),
            "Invalid output folder"
        );
        portable::valid(c.as_os_str().to_str().context("Invalid name")?)?;
        dir.push(c);
        mkdir(&dir)?;
    }
    Ok(dir)
}
impl Stage {
    fn new(dir: &Path, id: &str, n: usize) -> Result<Self> {
        let path = dir.join(format!(".toolbox-{id}-{n}"));
        let marker = path.join(".owner");
        if path.try_exists()? {
            files::validate(&path, true)?;
            files::validate(&marker, false)?;
            ensure!(
                marker.metadata()?.len() == 32 && fs::read_to_string(&marker)? == id,
                "Cannot verify abandoned staging area"
            );
            fs::remove_dir_all(&path)?;
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            fs::DirBuilder::new().mode(0o700).create(&path)?;
        }
        #[cfg(not(unix))]
        fs::create_dir(&path)?;
        let stage = Self(path);
        fs::File::create_new(marker)?.write_all(id.as_bytes())?;
        Ok(stage)
    }
}
fn filename(pattern: &str, path: &Path, n: usize) -> Result<String> {
    let stem = path
        .file_stem()
        .and_then(|v| v.to_str())
        .context("Invalid input filename")?;
    let name = pattern
        .replace("{n}", &n.to_string())
        .replace("{name}", stem);
    portable::valid(&name)?;
    Ok(name)
}
fn place(src: &Path, dir: &Path, base: &str, ending: &str) -> Result<PathBuf> {
    for i in 0..10000 {
        let name = if i == 0 {
            format!("{base}{ending}")
        } else {
            format!("{base} ({i}){ending}")
        };
        portable::valid(&name)?;
        let dest = dir.join(name);
        match portable::move_new(src, &dest) {
            Ok(()) => return Ok(dest),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e.into()),
        }
    }
    bail!("Too many output collisions")
}
fn renamed(item: &Item, pattern: &str, dir: &Path, ctx: &JobContext, staged: bool) -> Result<()> {
    let mut name = filename(pattern, &item.path, item.number)?;
    if let Some(e) = item.path.extension() {
        name.push('.');
        name.push_str(&e.to_string_lossy())
    }
    portable::valid(&name)?;
    if staged {
        portable::move_new(&item.path, &dir.join(name))?;
        return Ok(());
    }
    let mut dst = fs::File::create_new(dir.join(name))?;
    let mut src = fs::File::open(&item.path)?;
    let mut buf = vec![0; 256 * 1024];
    let mut read = 0u64;
    let size = src.metadata()?.len();
    media::runner::check_space(fs2::available_space(dir)?, size)?;
    loop {
        let got = src.read(&mut buf)?;
        if got == 0 {
            break;
        }
        read += got as u64;
        ensure!(read <= size, "Source changed");
        ctx.step((read.saturating_mul(99) / size.max(1)) as u8)?;
        dst.write_all(&buf[..got])?;
    }
    ensure!(read == size, "Source changed");
    dst.sync_all()?;
    Ok(())
}
fn transform(
    action: &Action,
    items: &[Item],
    to: &Path,
    ctx: &JobContext,
    staged: bool,
) -> Result<()> {
    let first = &items[0];
    if let Action::Rename(p) = action {
        return renamed(first, p, to, ctx, staged);
    }
    let Action::Process(op, _) = action else {
        bail!("Expected processing step")
    };
    let mut op = op.clone();
    for item in items {
        files::validate(&item.path, false)?;
        ensure!(
            compatible(&op, &ext(&item.path)),
            "Incompatible file {}. Add a filter.",
            item.path.file_name().unwrap_or_default().to_string_lossy()
        );
    }
    match &mut op {
        Operation::Pdf { edit } => {
            edit.extra = items.iter().skip(1).map(|s| s.path.clone()).collect()
        }
        Operation::Media { edit } => {
            edit.extra = items.iter().skip(1).map(|s| s.path.clone()).collect()
        }
        Operation::Archive { edit } if edit.action == "create" => {
            edit.members = items
                .iter()
                .map(|s| (s.path.clone(), s.folder.clone()))
                .collect()
        }
        Operation::Archive { edit } => edit.format = archive_format(&first.path),
        _ => {}
    }
    let task = Task {
        options: options(op, Some(to.into())),
        source: first.path.clone(),
        protected: Arc::default(),
    };
    process(&task, ctx)?;
    Ok(())
}
fn collect(dir: &Path, source: &Item, out: &mut Vec<Item>, ctx: &JobContext) -> Result<()> {
    let mut found = vec![];
    for f in walkdir::WalkDir::new(dir).sort_by_file_name().max_open(8) {
        ctx.step(0)?;
        let f = f?;
        if f.file_type().is_dir() {
            continue;
        }
        ensure!(
            f.file_type().is_file() && out.len() + found.len() < files::MAX_BATCH,
            "Too many workflow outputs or unsafe entry"
        );
        found.push(f.into_path());
    }
    ensure!(!found.is_empty(), "Step produced no files");
    let multiple = found.len() > 1;
    for path in found {
        let rel = path.strip_prefix(dir)?.parent().unwrap_or(Path::new(""));
        let folder = if !rel.as_os_str().is_empty() {
            source.folder.join(rel)
        } else {
            source.folder.clone()
        };
        let number = if multiple {
            out.len() + 1
        } else {
            source.number
        };
        out.push(Item {
            path,
            folder,
            number,
        })
    }
    Ok(())
}
impl Ticket {
    pub(crate) fn exclusive(&self) -> bool {
        self.run.as_ref().is_none_or(|run| {
            run.actions.iter().any(|a| {
                matches!(
                    a,
                    Action::Process(
                        Operation::Media { .. }
                            | Operation::Vision { .. }
                            | Operation::Archive { .. }
                            | Operation::Pdf { .. }
                            | Operation::Metadata { .. }
                            | Operation::Document { .. },
                        _
                    )
                )
            })
        })
    }
    pub fn accepted(&self) {
        if let Some(run) = &self.run {
            run.journal.accepted()
        }
    }
    pub fn process(&self, task: &Task, ctx: &JobContext) -> Result<Output> {
        let run = self
            .run
            .as_ref()
            .context("Missing workflow authorization")?;
        if run.stopped.load(Ordering::Acquire) {
            bail!("Batch stopped after a failure. Review and retry.")
        }
        let result = run.process(self.index, task, ctx);
        if run.journal.plan.stop && result.is_err() && !ctx.cancel.load(Ordering::Acquire) {
            run.stopped.store(true, Ordering::Release)
        }
        result
    }
}
impl Run {
    fn process(&self, index: usize, task: &Task, ctx: &JobContext) -> Result<Output> {
        let plan = &self.journal.plan;
        let selected = if self.grouped {
            self.sources.as_slice()
        } else {
            &self.sources[index..=index]
        };
        let first = &selected[0];
        let mut items = Vec::with_capacity(selected.len());
        let mut input_bytes = 0u64;
        for s in selected {
            ctx.step(1)?;
            s.verify()?;
            input_bytes = input_bytes
                .checked_add(s.identity.bytes)
                .context("Batch too large")?;
            items.push(Item {
                path: s.path.clone(),
                folder: if plan.folders {
                    s.folder.clone()
                } else {
                    PathBuf::new()
                },
                number: s.number,
            })
        }
        let root = task
            .options
            .directory
            .as_deref()
            .unwrap_or(first.path.parent().context("Select a destination")?);
        files::validate(root, true)?;
        let dir = if !self.grouped && plan.folders && task.options.directory.is_some() {
            folder(root, &first.folder)?
        } else {
            root.into()
        };
        let stage = Stage::new(&dir, &self.journal.id, first.number)?;
        let mut previous = None::<PathBuf>;
        for (step, action) in self.actions.iter().enumerate() {
            ctx.step((step * 96 / self.actions.len()) as u8)?;
            if let Action::Filter(exts) = action {
                items.retain(|s| exts.contains(&ext(&s.path)));
                ensure!(!items.is_empty(), "Step {} matched no files", step + 1);
                continue;
            }
            let grouped = matches!(action, Action::Process(_, true));
            let round = stage.0.join(step.to_string());
            mkdir(&round)?;
            let mut next = vec![];
            let count = if grouped { 1 } else { items.len() };
            for i in 0..count {
                let out = round.join(i.to_string());
                mkdir(&out)?;
                let slice = if grouped {
                    items.as_slice()
                } else {
                    &items[i..=i]
                };
                let report = |p: u8| {
                    (ctx.progress)(
                        (((step * count + i) * 100 + p.min(100) as usize) * 96
                            / (self.actions.len() * count * 100)) as u8,
                    )
                };
                let child = JobContext {
                    cancel: ctx.cancel,
                    progress: &report,
                };
                child.step(0)?;
                transform(action, slice, &out, &child, previous.is_some()).with_context(|| {
                    format!(
                        "Step {} · {}",
                        step + 1,
                        slice[0]
                            .path
                            .file_name()
                            .unwrap_or_default()
                            .to_string_lossy()
                    )
                })?;
                collect(&out, &slice[0], &mut next, &child)?;
            }
            if let Some(p) = previous.replace(round) {
                fs::remove_dir_all(p)?
            }
            items = next;
        }
        ctx.step(97)?;
        let mut bytes = 0u64;
        for item in &items {
            bytes = bytes
                .checked_add(item.path.metadata()?.len())
                .context("Output too large")?;
        }
        let group =
            items.len() > 1 || items[0].folder != first.folder && plan.folders && !self.grouped;
        let (src, name, ending) = if group {
            let ready = stage.0.join("result");
            mkdir(&ready)?;
            for item in &items {
                ctx.step(98)?;
                let rel = if self.grouped {
                    item.folder.as_path()
                } else {
                    item.folder
                        .strip_prefix(&first.folder)
                        .unwrap_or(&item.folder)
                };
                let to = folder(&ready, rel)?;
                let stem = item.path.file_stem().unwrap_or_default().to_string_lossy();
                let end = item
                    .path
                    .extension()
                    .map(|s| format!(".{}", s.to_string_lossy()))
                    .unwrap_or_default();
                place(&item.path, &to, &stem, &end)?;
            }
            (
                ready,
                filename(&plan.pattern, &first.path, first.number)?,
                String::new(),
            )
        } else {
            let p = &items[0].path;
            let mut end = p
                .extension()
                .map(|s| format!(".{}", s.to_string_lossy()))
                .unwrap_or_default();
            let mut stem = p.clone();
            if archive_format(p) == "tar.gz" {
                end = ".tar.gz".into();
                stem = stem.with_extension("")
            }
            (
                p.clone(),
                filename(&plan.pattern, &stem, first.number)?,
                end,
            )
        };
        for s in selected {
            s.verify()?
        }
        files::validate(&dir, true)?;
        ctx.step(99)?;
        self.journal.claim(first.number)?;
        let path = place(&src, &dir, &name, &ending)?;
        Ok(Output {
            input_bytes,
            output_bytes: bytes,
            path: Some(path),
            value: format!(
                "{} input(s) · {} step(s) · {} output(s)",
                selected.len(),
                self.actions.len(),
                items.len()
            ),
        })
    }
}
