use anyhow::Result;
use media_toolbox::{
    media::runner,
    metadata::{extension, inspect, Edit},
    processing::{process, JobContext, Operation, Options, Task},
};
use std::{
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::atomic::AtomicBool,
};
fn ctx() -> JobContext<'static> {
    static FLAG: AtomicBool = AtomicBool::new(false);
    JobContext {
        cancel: &FLAG,
        progress: &|_| {},
    }
}
fn apply(p: &Path, action: &str, set: &[(&str, &str)], remove: &[&str]) -> Result<PathBuf> {
    let edit = Edit {
        action: action.into(),
        set: set
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect(),
        remove: remove.iter().map(|s| s.to_string()).collect(),
        ..Default::default()
    };
    let task = Task {
        source: p.into(),
        protected: Default::default(),
        options: Options {
            operation: Operation::Metadata {
                edit: Box::new(edit),
            },
            directory: None,
            suffix: "-copy".into(),
            report: false,
            overwrite: false,
        },
    };
    Ok(process(&task, &ctx())?.path.unwrap())
}
#[test]
fn lossless_gps_and_json() -> Result<()> {
    let d = tempfile::tempdir()?;
    let root = d.path().canonicalize()?;
    for ext in ["jpg", "png"] {
        let p = root.join(format!("photo.{ext}"));
        image::RgbImage::from_pixel(37, 12, image::Rgb([255, 34, 17])).save(&p)?;
        let original = fs::read(&p)?;
        let tagged = apply(
            &p,
            "edit",
            &[
                ("title", "Café & sea"),
                ("latitude", "46.7"),
                ("longitude", "-71.1"),
            ],
            &[],
        )?;
        let report = apply(&tagged, "json", &[], &[])?;
        let json: serde_json::Value = serde_json::from_slice(&fs::read(report)?)?;
        assert_eq!(json["fields"]["title"], "Café & sea");
        let clean = apply(&tagged, "edit", &[], &["gps"])?;
        let raw = fs::read(&clean)?;
        assert!(!raw.windows(3).any(|v| v == b"GPS"));
        assert_eq!(image::open(&clean)?.to_rgb8(), image::open(&p)?.to_rgb8());
        assert_eq!(inspect(&clean, ext, &ctx())?.fields["title"], "Café & sea");
        let stripped = apply(&tagged, "clear", &[], &[])?;
        assert_eq!(fs::read(stripped)?, original);
        assert_eq!(fs::read(&p)?, original);
    }
    Ok(())
}
#[test]
fn pdf_and_office_cleanup() -> Result<()> {
    let d = tempfile::tempdir()?;
    let root = d.path().canonicalize()?;
    let pdf = root.join("book.pdf");
    media_toolbox::pdf::fixture(&pdf, 2)?;
    let doc = root.join("note.docx");
    let mut z = zip::ZipWriter::new(fs::File::create(&doc)?);
    let main = b"<document><p>Sample content</p></document>";
    for (name, content) in [
        ("word/document.xml", &main[..]),
        (
            "docProps/core.xml",
            b"<properties><creator>Private</creator></properties>",
        ),
        (
            "docProps/app.xml",
            b"<Properties><Application>Local</Application></Properties>",
        ),
    ] {
        z.start_file(name, zip::write::SimpleFileOptions::default())?;
        z.write_all(content)?;
    }
    z.finish()?;
    for p in [doc, pdf] {
        let original = fs::read(&p)?;
        let tagged = apply(&p, "edit", &[("author", "Author"), ("title", "Work")], &[])?;
        let clean = apply(&tagged, "clear", &[], &[])?;
        assert_eq!(fs::read(p)?, original);
        let report = inspect(&clean, extension(&clean).unwrap(), &ctx())?;
        assert!(report.fields.is_empty());
        if extension(&clean) == Some("docx") {
            let mut bytes = vec![];
            zip::ZipArchive::new(fs::File::open(clean)?)?
                .by_name("word/document.xml")?
                .read_to_end(&mut bytes)?;
            assert_eq!(bytes, main)
        } else {
            assert_eq!(media_toolbox::pdf::inspect(&clean, "")?.pages, 2)
        }
    }
    Ok(())
}
#[test]
fn stream_copy_and_independent_decode() -> Result<()> {
    let d = tempfile::tempdir()?;
    let root = d.path().canonicalize()?;
    for ext in ["mp3", "mp4", "flac"] {
        let p = root.join(format!("song.{ext}"));
        let mut gen = runner::command(false);
        gen.args(["-f", "lavfi", "-i", "sine=frequency=440:sample_rate=48000"]);
        if ext == "mp4" {
            gen.args([
                "-f",
                "lavfi",
                "-i",
                "testsrc2=size=64x64:rate=25",
                "-c:v",
                "mpeg4",
                "-c:a",
                "aac",
            ]);
        }
        assert!(gen
            .args(["-t", "1", "-metadata", "artist=Private"])
            .arg(&p)
            .output()?
            .status
            .success());
        let tagged = apply(&p, "edit", &[("title", "Demo")], &[])?;
        let clean = apply(&tagged, "clear", &[], &[])?;
        let probe = runner::command(true)
            .args(["-show_format", "-show_streams"])
            .arg(&clean)
            .output()?;
        let tags = String::from_utf8(probe.stdout)?;
        assert!(probe.status.success() && !tags.contains("Private") && !tags.contains("Demo"));
        assert!(runner::command(false)
            .arg("-i")
            .arg(&clean)
            .args(["-map", "0", "-f", "null", "-"])
            .output()?
            .status
            .success());
    }
    Ok(())
}

#[test]
fn camera_cleanup_keeps_exif_orientation_and_profile() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let photo = temp.path().canonicalize()?.join("camera.jpg");
    image::RgbImage::new(12, 9).save(&photo)?;
    let jpeg = fs::read(&photo)?;
    let mut input = jpeg[..2].to_vec();
    let camera=b"Exif\0\0II*\0\x08\0\0\0\x02\0\x0f\x01\x02\0\x06\0\0\0\x26\0\0\0\x12\x01\x03\0\x01\0\0\0\x06\0\0\0\0\0\0\0Brand\0";
    let profile = b"ICC_PROFILE\0\x01\x01profile-bytes";
    for (tag, data) in [(225, &camera[..]), (226, &profile[..])] {
        input.extend([255, tag]);
        input.extend(((data.len() + 2) as u16).to_be_bytes());
        input.extend(data);
    }
    input.extend(&jpeg[2..]);
    fs::write(&photo, &input)?;
    let before = inspect(&photo, "jpg", &ctx())?;
    assert_eq!(before.groups["Image"]["Orientation"], "6");
    assert!(before.groups["EXIF"].contains_key("Make"));
    let cleaned = apply(&photo, "edit", &[], &["device"])?;
    let copy = fs::read(&cleaned)?;
    assert!(!copy.windows(5).any(|w| w == b"Brand"));
    assert!(copy.windows(profile.len()).any(|w| w == profile));
    assert_eq!(
        inspect(&cleaned, "jpg", &ctx())?.groups["Image"],
        before.groups["Image"]
    );
    assert_eq!(fs::read(&photo)?, input);
    Ok(())
}
