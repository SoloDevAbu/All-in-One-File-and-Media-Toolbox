//! Exercise the actual processors with a caller-owned temporary directory.
use anyhow::{ensure, Context, Result};
use media_toolbox::{
    archive, metadata,
    processing::{process, JobContext, Operation, Options, Task},
    rename,
};
use serde_json::json;
use std::{
    fs,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    time::Instant,
};

fn run(p: &Path, operation: Operation, ctx: &JobContext) -> Result<PathBuf> {
    let result = process(
        &Task {
            source: p.into(),
            protected: Default::default(),
            options: Options {
                operation,
                directory: None,
                suffix: "-bench".into(),
                overwrite: false,
                report: false,
            },
        },
        ctx,
    )?;
    Ok(result.path.unwrap_or_default())
}

fn main() -> Result<()> {
    let mut args = std::env::args().skip(1);
    let root = fs::canonicalize(args.next().context("temporary directory required")?)?;
    let count: usize = args.next().context("count required")?.parse()?;
    let large = count == 1;
    let files = root.join("data");
    fs::create_dir(&files)?;
    let paths: Vec<_> = (0..count)
        .map(|i| files.join(format!("sample{i:05}.png")))
        .collect();
    let p = &paths[0];
    if large {
        fs::File::create(p)?.set_len((2u64 << 30) + 1)?;
    } else {
        image::RgbImage::from_pixel(48, 32, image::Rgb([29, 110, 208])).save(p)?;
        let bytes = fs::read(p)?;
        for path in &paths[1..] {
            fs::write(path, &bytes)?;
        }
    }
    let bytes = p.metadata()?.len() * count as u64;
    let mut metrics = json!({"files":count,"bytes":bytes});
    let mut clock = Instant::now();
    let mut mark = |name: &str| {
        metrics[name] = json!(clock.elapsed().as_secs_f64() * 1000.);
        clock = Instant::now();
    };
    let flag = AtomicBool::new(false);
    let ctx = JobContext {
        cancel: &flag,
        progress: &|_| {},
    };
    let mut archive = archive::Edit {
        action: "create".into(),
        format: "zip".into(),
        level: 2,
        max_mib: 4096,
        max_entries: 10000,
        members: paths.iter().map(|p| (p.clone(), PathBuf::new())).collect(),
        ..Default::default()
    };
    let op = |e| Operation::Archive { edit: Box::new(e) };
    let zip = run(p, op(archive.clone()), &ctx)?;
    mark("createMs");
    archive.members.clear();
    archive.action = "extract".into();
    ensure!(archive.browse(&zip, &ctx)?.len() == count);
    mark("browseMs");
    let out = run(&zip, op(archive.clone()), &ctx)?;
    mark("extractMs");
    for item in &paths {
        let copy = out.join(item.file_name().unwrap());
        ensure!(copy.metadata()?.len() == item.metadata()?.len());
        if !large {
            ensure!(fs::read(copy)? == fs::read(item)?);
        }
    }
    fs::remove_dir_all(out)?;
    let cancel = |v| {
        if v >= 5 {
            flag.store(true, Ordering::Release)
        }
    };
    let interrupted = JobContext {
        cancel: &flag,
        progress: &cancel,
    };
    let before = fs::read_dir(&files)?.count();
    mark("checkMs");
    // Bound the cancellation threshold by the known uncompressed size.
    archive.max_mib = bytes.div_ceil(1 << 20);
    if large || count >= 1000 {
        ensure!(
            run(&zip, op(archive), &interrupted).is_err() && flag.swap(false, Ordering::AcqRel)
        );
        ensure!(fs::read_dir(&files)?.count() == before);
        mark("cancelExtractMs");
    }
    if !large {
        let rules = [rename::Rule {
            kind: "prefix".into(),
            text: "updated-".into(),
            ..Default::default()
        }];
        let plan = rename::preview(paths.clone(), &rules, "name", &ctx)?;
        ensure!(plan.conflicts == 0 && plan.journal.count() == count);
        mark("previewMs");
        let journal = root.join("rename.json");
        let transaction = |undo| Operation::Rename {
            edit: Box::new(rename::Transaction {
                journal: Arc::new(plan.journal.clone()),
                path: journal.clone(),
                undo,
            }),
        };
        run(p, transaction(false), &ctx)?;
        ensure!(rename::Journal::load(&journal)?.unwrap().complete);
        mark("renameMs");
        run(p, transaction(true), &ctx)?;
        mark("undoMs");
        ensure!(
            run(p, transaction(false), &interrupted).is_err() && flag.swap(false, Ordering::AcqRel)
        );
        ensure!(!journal.exists() && paths.iter().all(|v| v.is_file()));
        mark("rollbackMs");
        for path in &paths {
            metadata::inspect(path, "png", &ctx)?;
        }
        mark("inspectMs");
        let mut tagged = vec![];
        for path in &paths {
            let edit = metadata::Edit {
                action: "edit".into(),
                set: [("title".into(), "Example".into())].into(),
                ..Default::default()
            };
            tagged.push(run(
                path,
                Operation::Metadata {
                    edit: Box::new(edit),
                },
                &ctx,
            )?);
        }
        mark("editMs");
        for path in &tagged {
            let edit = metadata::Edit {
                action: "clear".into(),
                ..Default::default()
            };
            let clean = run(
                path,
                Operation::Metadata {
                    edit: Box::new(edit),
                },
                &ctx,
            )?;
            ensure!(metadata::inspect(&clean, "png", &ctx)?.fields.is_empty());
        }
        mark("clearAndVerifyMs");
    }
    metrics["packed"] = json!(zip.metadata()?.len());
    println!("{metrics}");
    Ok(())
}
