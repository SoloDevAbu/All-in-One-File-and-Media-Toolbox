//! Desktop authorizes input and owns staging, cancellation and no-replace publication.
pub use crate::file_worker::{Edit, Entry, Secret};
use crate::{
    file_worker::{call, Request, ResultData},
    files, portable,
    processing::{JobContext, Output, Processor, Task},
};
use anyhow::{bail, Context, Result};
use std::{fs, path::Path};
use tempfile::NamedTempFile;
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
            let output = stage
                .context("Missing archive output")?
                .path()
                .canonicalize()?;
            let data = self.execute(p, ctx, Some(&output), false)?;
            return Ok(format!("{} files archived", data.count));
        }
        let data = self.execute(p, ctx, None, false)?;
        Ok(format!(
            "{} entries verified · {} bytes",
            data.count, data.bytes
        ))
    }
}

impl Edit {
    fn execute(
        &self,
        p: &Path,
        ctx: &JobContext,
        destination: Option<&Path>,
        browse: bool,
    ) -> Result<ResultData> {
        self.validate()?;
        let mut edit = Box::new(self.clone());
        let password = std::mem::take(&mut edit.password);
        let members = std::mem::take(&mut edit.members);
        call(
            p,
            destination,
            Request::Archive {
                edit,
                password,
                members,
                browse,
            },
            ctx,
        )
    }
    pub fn browse(&self, p: &Path, ctx: &JobContext) -> Result<Vec<Entry>> {
        Ok(self.execute(p, ctx, None, true)?.entries)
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
        let data = self.execute(&task.source, ctx, Some(&root), false)?;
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
                    data.count
                ),
                input_bytes: task.source.metadata()?.len(),
                output_bytes: data.bytes,
                path: Some(dest),
            });
        }
        bail!("No unused destination available")
    }
}
