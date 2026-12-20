use media_toolbox::{
    archive::Edit,
    processing::{process, JobContext, Operation, Options, Task},
};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::atomic::AtomicBool,
};
fn config(f: &str) -> Edit {
    Edit {
        action: "create".into(),
        format: f.into(),
        level: 2,
        max_entries: 100,
        max_mib: 10,
        ..Default::default()
    }
}
fn run(p: &Path, e: Edit) -> anyhow::Result<PathBuf> {
    let task = Task {
        source: p.into(),
        protected: Default::default(),
        options: Options {
            operation: Operation::Archive { edit: Box::new(e) },
            directory: None,
            suffix: "-out".into(),
            overwrite: false,
            report: false,
        },
    };
    Ok(process(
        &task,
        &JobContext {
            cancel: &AtomicBool::new(false),
            progress: &|_| {},
        },
    )?
    .path
    .unwrap_or_default())
}
#[test]
fn all_formats_and_passwords() -> anyhow::Result<()> {
    for (fmt, password) in [
        ("zip", ""),
        ("tar", ""),
        ("tar.gz", ""),
        ("gz", ""),
        ("7z", ""),
        ("zip", "secret"),
        ("7z", "secret"),
    ] {
        let tmp = tempfile::tempdir()?;
        let root = tmp.path().canonicalize()?;
        let src = root.join("猫.txt");
        fs::write(&src, b"content")?;
        let mut e = config(fmt);
        e.members.push((src.clone(), "sub".into()));
        e.password.0 = password.into();
        if fmt != "gz" {
            let other = root.join("two");
            fs::write(&other, [])?;
            e.members.push((other, PathBuf::new()));
        }
        let path = run(&src, e.clone())?;
        e.members.clear();
        e.action = "test".into();
        assert!(!serde_json::to_string(&e)?.contains("secret"));
        if !password.is_empty() {
            let mut bad = e.clone();
            bad.password.0 = "wrong".into();
            assert!(run(&path, bad).is_err());
        }
        run(&path, e.clone())?;
        e.action = "extract".into();
        if fmt != "gz" {
            e.selected = vec!["sub".into()];
        }
        let target = run(&path, e.clone())?;
        assert_eq!(
            fs::read(if fmt == "gz" {
                target.join("猫-out")
            } else {
                target.join("sub").join("猫.txt")
            })?,
            b"content"
        );
        assert!(!target.join("two").exists());
        assert_ne!(run(&path, e.clone())?, target);
        fs::OpenOptions::new().write(true).open(&path)?.set_len(5)?;
        assert!(run(&path, e).is_err());
        assert_eq!(fs::read(src)?, b"content");
    }
    Ok(())
}
#[test]
fn hostile_and_oversized() -> anyhow::Result<()> {
    use std::io::Write;
    let tmp = tempfile::tempdir()?;
    let root = tmp.path().canonicalize()?;
    let path = root.join("input.zip");
    for n in [
        "../escape",
        "/abs",
        "dir/NUL.txt",
        "dir\\x",
        "C:/evil",
        "stream:evil",
        "big",
    ] {
        let mut z = zip::ZipWriter::new(fs::File::create(&path)?);
        z.start_file(n, zip::write::SimpleFileOptions::default())?;
        if n == "big" {
            z.write_all(&vec![0; 2 << 20])?
        }
        z.finish()?;
        let mut e = config("zip");
        e.max_mib = 1;
        e.action = "extract".into();
        assert!(run(&path, e).is_err(), "{n}");
        assert_eq!(root.read_dir()?.count(), 1);
    }
    Ok(())
}
#[test]
fn tar_rejects_special_entries_and_pax_escape() -> anyhow::Result<()> {
    let tmp = tempfile::tempdir()?;
    let root = tmp.path().canonicalize()?;
    let path = root.join("test.tar");
    for t in [
        tar::EntryType::Symlink,
        tar::EntryType::Link,
        tar::EntryType::Char,
        tar::EntryType::Regular,
    ] {
        let mut out = tar::Builder::new(fs::File::create(&path)?);
        if t.is_file() {
            out.append_pax_extensions([("path", &b"../outside"[..])])?;
        }
        let mut header = tar::Header::new_gnu();
        header.set_entry_type(t);
        header.set_size(0);
        if t.is_symlink() || t.is_hard_link() {
            header.set_link_name("elsewhere")?;
        }
        out.append_data(&mut header, "file", std::io::empty())?;
        out.finish()?;
        drop(out);
        let mut e = config("tar");
        e.action = "extract".into();
        assert!(run(&path, e).is_err());
        assert_eq!(root.read_dir()?.count(), 1);
    }
    Ok(())
}
