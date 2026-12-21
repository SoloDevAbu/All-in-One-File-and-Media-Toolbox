use image::{Rgba, RgbaImage};
use media_toolbox::{
    pdf,
    processing::{process, JobContext, Operation, Options, Task},
    vision::{models, Edit},
};
use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
    sync::{atomic::AtomicBool, Arc},
};

fn edit(model: &str, format: &str) -> Edit {
    Edit {
        model: model.into(),
        format: format.into(),
        flags: 12,
        background: "transparent".into(),
        ..Default::default()
    }
}
fn export(path: &Path, e: &Edit, cancel: bool) -> anyhow::Result<PathBuf> {
    let task = Task {
        source: path.into(),
        options: Options {
            operation: Operation::Vision {
                edit: Box::new(e.clone()),
            },
            directory: None,
            report: false,
            overwrite: false,
            suffix: "-vision".into(),
        },
        protected: Arc::default(),
    };
    let flag = AtomicBool::new(false);
    let out = process(
        &task,
        &JobContext {
            cancel: &flag,
            progress: &|n| {
                if cancel && n >= 10 {
                    flag.store(true, std::sync::atomic::Ordering::Release)
                }
            },
        },
    )?;
    Ok(out.path.unwrap())
}
#[test]
fn real_scan_layer_docx_and_existing_text() -> anyhow::Result<()> {
    let temp = tempfile::tempdir()?;
    let root = temp.path().canonicalize()?;
    let original = root.join("source.pdf");
    pdf::fixture(&original, 2)?;
    let photo = root.join("page.jpg");
    fs::write(&photo, pdf::render(&original, "", 1, 1200)?)?;
    let pdf_edit = edit("fast", "pdf");
    let output = export(&photo, &pdf_edit, false)?;
    let doc = lopdf::Document::load(&output)?;
    let layer = String::from_utf8(doc.get_page_content(doc.get_pages()[&1]))?;
    assert!(layer.contains("3 Tr") && layer.contains(" Tm <"), "{layer}");
    // The source heading starts at (45,592) on a 612×792 page. Check the
    // actual baseline in the extracted stream, allowing raster font bearings.
    let form = layer
        .lines()
        .find(|line| line.to_lowercase().contains("tm <466f726d>"))
        .expect("Form heading");
    let transform: Vec<f32> = form
        .split_whitespace()
        .take(6)
        .map(|n| n.parse().unwrap())
        .collect();
    assert!(
        (transform[4] - 45. * 600. / 792.).abs() < 12.
            && (transform[5] - 592. * 600. / 792.).abs() < 12.,
        "{form}"
    );
    assert!(!pdf::inspect(&output, "")?.scanned);
    let editable = export(&photo, &edit("fast", "docx"), false)?;
    let mut xml = String::new();
    zip::ZipArchive::new(fs::File::open(editable)?)?
        .by_name("word/document.xml")?
        .read_to_string(&mut xml)?;
    assert!(xml.to_lowercase().contains("color"), "{xml}");
    // Make a real two-page mixed PDF by removing the invisible layer from one page.
    let mut mixed = lopdf::Document::load(&output)?;
    let first = mixed.get_pages()[&1];
    let mut second = mixed.get_dictionary(first)?.clone();
    second.set("Contents", mixed.get_page_contents(first)[1]);
    let tree = second.get(b"Parent")?.as_reference()?;
    let id = mixed.add_object(second);
    let pages = mixed.get_dictionary_mut(tree)?;
    pages.set(
        "Kids",
        vec![
            lopdf::Object::Reference(first),
            lopdf::Object::Reference(id),
        ],
    );
    pages.set("Count", 2);
    let scan = root.join("mixed.pdf");
    mixed.save(&scan)?;
    let bytes = fs::read(&scan)?;
    let copy = export(&scan, &pdf_edit, false)?;
    let after = lopdf::Document::load(&copy)?;
    let map = after.get_pages();
    assert_eq!(after.get_page_contents(map[&1]).len(), 2);
    assert_eq!(after.get_page_contents(map[&2]).len(), 2);
    assert_eq!(
        pdf::render(&copy, "", 2, 450)?,
        pdf::render(&scan, "", 2, 450)?
    );
    let mut json = edit("fast", "json");
    json.pages = "2".into();
    let data: serde_json::Value = serde_json::from_slice(&fs::read(export(&scan, &json, false)?)?)?;
    assert_eq!(data[0]["page"], 2);
    assert!(data[0]["confidence"].as_u64().unwrap() > 30);
    assert_eq!(bytes, fs::read(scan)?);
    Ok(())
}
fn product(path: &Path, w: u32) {
    RgbaImage::from_fn(w, w, |x, y| {
        if x > w / 4 && x < w * 3 / 4 && y > w / 4 && y < w * 3 / 4 {
            Rgba([204, 15, 32, 182])
        } else {
            Rgba([255; 4])
        }
    })
    .save(path)
    .unwrap();
}
#[test]
fn batch_preserves_alpha_resolution_and_cancels() -> anyhow::Result<()> {
    let temp = tempfile::tempdir()?;
    let path = temp.path().canonicalize()?.join("product.png");
    product(&path, 512);
    let bytes = fs::read(&path)?;
    let mut e = edit("compact", "webp");
    assert!(export(&path, &e, true).is_err());
    assert_eq!(fs::read_dir(temp.path())?.count(), 1);
    for fmt in ["webp", "png"] {
        e.format = fmt.into();
        let result = image::open(export(&path, &e, false)?)?.into_rgba8();
        assert_eq!(result.dimensions(), (512, 512));
        assert!(result.get_pixel(256, 256)[3] > 140 && result.get_pixel(256, 256)[3] <= 182);
        assert!(result.get_pixel(0, 0)[3] < 10);
    }
    assert_eq!(bytes, fs::read(path)?);
    Ok(())
}
#[test]
fn rejects_unknown_corrupt_or_missing_models() -> anyhow::Result<()> {
    let temp = tempfile::tempdir()?;
    let root = temp.path();
    assert!(models::pack("../evil").is_err());
    let file = root.join("corrupt");
    fs::File::create(&file)?.set_len(models::pack("best")?.bytes)?;
    assert!(models::pack("fast")?.change(root, None).is_err());
    assert!(models::pack("best")?.change(root, Some(&file)).is_err());
    assert!(models::pack("full")?.change(root, Some(&file)).is_err());
    assert!(models::pack("best")?.change(root, None).is_err());
    assert!(edit("compact", "pdf").validate().is_err());
    assert!(edit("best", "webp").validate().is_err());
    Ok(())
}
#[test]
#[ignore = "Requires separately supplied, hash-pinned HQ model files"]
fn install_and_remove_local_packs() -> anyhow::Result<()> {
    let source = PathBuf::from(std::env::var_os("VISION_PACKS").unwrap());
    let temp = tempfile::tempdir()?;
    let root = temp.path().canonicalize()?;
    let path = root.join("image.png");
    product(&path, 512);
    for id in ["best", "full"] {
        let pack = models::pack(id)?;
        let mut e = edit(id, if id == "best" { "txt" } else { "png" });
        e.dir = root.clone();
        assert!(export(&path, &e, false).is_err());
        pack.change(&root, Some(&source.join(pack.file)))?;
        export(&path, &e, false)?;
        drop(e);
        pack.change(&root, None)?;
        assert!(!root.join(pack.file).exists());
    }
    Ok(())
}

#[test]
#[ignore = "Scheduled large image tier"]
fn high_resolution_brush_and_transparency() -> anyhow::Result<()> {
    let temp = tempfile::tempdir()?;
    let path = temp.path().canonicalize()?.join("product.png");
    product(&path, 3840);
    let mut e = edit("compact", "png");
    e.strokes = serde_json::from_str(
        r#"[{"restore":false,"radius":0.02,"points":[[0.4,0.5],[0.6,0.5]]},{"restore":true,"radius":0.01,"points":[[0.5,0.5]]}]"#,
    )?;
    let start = std::time::Instant::now();
    let out = export(&path, &e, false)?;
    println!(
        "3840² segmentation and encoding {:?} ({} output bytes)",
        start.elapsed(),
        out.metadata()?.len()
    );
    let pixels = image::open(out)?.into_rgba8();
    assert_eq!(pixels.dimensions(), (3840, 3840));
    assert_eq!(pixels.get_pixel(1920, 1920), &Rgba([204, 15, 32, 182]));
    assert_eq!(pixels.get_pixel(1800, 1920)[3], 0);
    Ok(())
}
