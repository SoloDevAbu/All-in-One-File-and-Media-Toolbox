use media_toolbox::{
    pdf::{self, Edit, Page, Secret},
    processing::{process, JobContext, Operation, Options, Task},
};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::{atomic::AtomicBool, Arc},
};
fn job(path: &Path, edit: Edit) -> Task {
    Task {
        source: path.into(),
        protected: Arc::new(vec![path.into()]),
        options: Options {
            operation: Operation::Pdf {
                edit: Box::new(edit),
            },
            suffix: "-export".into(),
            directory: None,
            overwrite: false,
            report: false,
        },
    }
}
fn export(path: &Path, edit: Edit) -> anyhow::Result<PathBuf> {
    let result = process(
        &job(path, edit),
        &JobContext {
            cancel: &AtomicBool::new(false),
            progress: &|_| {},
        },
    )?;
    assert!(result.output_bytes > 0);
    Ok(result.path.unwrap())
}
fn fixture() -> (tempfile::TempDir, PathBuf) {
    let temp = tempfile::tempdir().unwrap();
    let path = temp
        .path()
        .canonicalize()
        .unwrap()
        .join("文件 – résumé.pdf");
    pdf::fixture(&path, 4).unwrap();
    (temp, path)
}
fn edit(mode: &str) -> Edit {
    Edit {
        mode: mode.into(),
        ..Default::default()
    }
}
#[test]
fn bundled_engine_works_offline() {
    pdf::self_check().unwrap();
}
#[test]
fn composition_and_ranges() {
    let (_dir, path) = fixture();
    let original = fs::read(&path).unwrap();
    let other = path.with_file_name("other.pdf");
    pdf::fixture(&other, 2).unwrap();
    let result = export(
        &path,
        Edit {
            extra: vec![other],
            pages: vec![
                Page {
                    file: 0,
                    page: 4,
                    turn: 90,
                },
                Page {
                    file: 1,
                    page: 2,
                    turn: 0,
                },
                Page {
                    file: 0,
                    page: 0,
                    turn: 0,
                },
                Page {
                    file: 0,
                    page: 4,
                    turn: 0,
                },
            ],
            ..edit("merge")
        },
    )
    .unwrap();
    assert_eq!(
        pdf::search(&result, "", "Toolbox / 4", 1).unwrap(),
        vec![1, 4]
    );
    let doc = lopdf::Document::load(&result).unwrap();
    let pages = doc.get_pages();
    assert_eq!(pages.len(), 4);
    assert_eq!(
        doc.get_dictionary(pages[&1])
            .unwrap()
            .get(b"Rotate")
            .unwrap()
            .as_i64()
            .unwrap(),
        90
    );
    for individual in [false, true] {
        let dir = export(
            &path,
            Edit {
                ranges: "1-2,4".into(),
                individual,
                ..edit("split")
            },
        )
        .unwrap();
        assert_eq!(
            fs::read_dir(&dir).unwrap().count(),
            if individual { 3 } else { 2 }
        );
        assert_eq!(
            pdf::inspect(&dir.join("00001.pdf"), "").unwrap().pages,
            if individual { 1 } else { 2 }
        );
    }
    assert_eq!(fs::read(path).unwrap(), original);
}
#[test]
fn passwords_are_ephemeral() {
    let (_dir, path) = fixture();
    let password = "secret-passphrase";
    let recipe = Edit {
        new_password: Secret(password.into()),
        ..edit("protect")
    };
    assert!(!serde_json::to_string(&recipe).unwrap().contains(password));
    assert!(!format!("{recipe:?}").contains(password));
    let locked = export(&path, recipe).unwrap();
    assert!(pdf::inspect(&locked, "").is_err());
    assert!(export(
        &locked,
        Edit {
            password: Secret("wrong".into()),
            ..edit("unlock")
        }
    )
    .is_err());
    assert!(pdf::inspect(&locked, password).unwrap().encrypted);
    let unlocked = export(
        &locked,
        Edit {
            password: Secret(password.into()),
            ..edit("unlock")
        },
    )
    .unwrap();
    assert_eq!(pdf::inspect(&unlocked, "").unwrap().pages, 4);
}
#[test]
fn searchable_vector_output_and_metadata() {
    let (_dir, path) = fixture();
    let compressed = export(&path, edit("compress")).unwrap();
    assert_eq!(
        pdf::render(&path, "", 1, 500).unwrap(),
        pdf::render(&compressed, "", 1, 500).unwrap()
    );
    let tagged = export(
        &compressed,
        Edit {
            title: "地域 – résumé".into(),
            ..edit("metadata")
        },
    )
    .unwrap();
    assert_eq!(
        pdf::inspect(&tagged, "").unwrap().metadata["Title"],
        "地域 – résumé"
    );
    let clean = export(
        &tagged,
        Edit {
            strip: true,
            ..edit("metadata")
        },
    )
    .unwrap();
    assert!(!pdf::inspect(&clean, "")
        .unwrap()
        .metadata
        .contains_key("Title"));
    let stamped = export(
        &clean,
        Edit {
            numbers: true,
            text: "Internal".into(),
            ranges: "1-2".into(),
            ..edit("stamp")
        },
    )
    .unwrap();
    assert_eq!(
        pdf::search(&stamped, "", "internal", 1).unwrap(),
        vec![1, 2]
    );
    let cropped = export(
        &stamped,
        Edit {
            crop: [10, 20, 10, 20],
            ..edit("crop")
        },
    )
    .unwrap();
    assert_eq!(pdf::inspect(&cropped, "").unwrap().width, 592.);
    let txt = export(&cropped, edit("text")).unwrap();
    assert!(fs::read_to_string(txt).unwrap().contains("Toolbox / 4"));
}
#[test]
fn raster_and_photos() {
    let (_dir, path) = fixture();
    for format in ["jpg", "png", "webp"] {
        let dir = export(
            &path,
            Edit {
                ranges: "1".into(),
                format: format.into(),
                dpi: 72,
                ..edit("raster")
            },
        )
        .unwrap();
        let img = dir.join(format!("00001.{format}"));
        assert_eq!(image::image_dimensions(&img).unwrap(), (612, 792));
        let album = export(
            &img,
            Edit {
                extra: vec![img.clone()],
                ..edit("images")
            },
        )
        .unwrap();
        assert!(pdf::inspect(&album, "").unwrap().scanned);
        let optimized = export(
            &album,
            Edit {
                lossy: true,
                downsample: 512,
                ..edit("compress")
            },
        )
        .unwrap();
        let files = export(&optimized, edit("embedded")).unwrap();
        assert_eq!(fs::read_dir(files).unwrap().count(), 2);
        let watermark = export(
            &path,
            Edit {
                logo: Some(img),
                ..edit("stamp")
            },
        )
        .unwrap();
        assert_ne!(
            pdf::render(&path, "", 1, 360).unwrap(),
            pdf::render(&watermark, "", 1, 360).unwrap()
        );
    }
}
#[test]
fn invalid_limits_and_cleanup() {
    let (dir, path) = fixture();
    assert!(export(
        &path,
        Edit {
            ranges: "2-5".into(),
            ..edit("split")
        }
    )
    .is_err());
    assert!(export(&path, edit("embedded")).is_err());
    let cancel = AtomicBool::new(false);
    let result = process(
        &job(
            &path,
            Edit {
                individual: true,
                ..edit("split")
            },
        ),
        &JobContext {
            cancel: &cancel,
            progress: &|n| {
                if n > 10 {
                    cancel.store(true, std::sync::atomic::Ordering::Release)
                }
            },
        },
    );
    assert!(result.is_err());
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
    fs::write(&path, b"broken pdf").unwrap();
    assert!(pdf::inspect(&path, "").is_err());
    fs::File::create(&path)
        .unwrap()
        .set_len(300 * 1024 * 1024)
        .unwrap();
    assert!(pdf::inspect(&path, "").is_err());
}

#[test]
fn signed_documents_require_confirmation() {
    use lopdf::{dictionary, Object};
    let (_dir, path) = fixture();
    let mut doc = lopdf::Document::load(&path).unwrap();
    let signature=doc.add_object(dictionary!{"Type"=>"Sig","Filter"=>"Adobe.PPKLite","SubFilter"=>"adbe.pkcs7.detached","Contents"=>Object::string_literal("fixture"),"ByteRange"=>vec![0.into(),12.into(),15.into(),21.into()]});
    let field=doc.add_object(dictionary!{"Type"=>"Annot","Subtype"=>"Widget","FT"=>"Sig","T"=>Object::string_literal("Approval"),"V"=>signature});
    doc.catalog_mut().unwrap().set(
        "AcroForm",
        dictionary! {"Fields"=>vec![field.into()],"SigFlags"=>3},
    );
    doc.save(&path).unwrap();
    assert!(pdf::inspect(&path, "").unwrap().signed);
    assert!(export(&path, edit("compress")).is_err());
    let mut e = edit("compress");
    e.acknowledge = true;
    export(&path, e).unwrap();
}
#[test]
fn extract_order_and_size_trial() {
    let (_dir, path) = fixture();
    let e = edit("compress");
    let estimate = pdf::estimate(&path, &e, || true).unwrap();
    let out = export(&path, e).unwrap();
    assert_eq!(estimate, out.metadata().unwrap().len());
    let exported = export(
        &out,
        Edit {
            ranges: "4,1-2".into(),
            ..edit("extract")
        },
    )
    .unwrap();
    assert_eq!(pdf::search(&exported, "", "Toolbox / 4", 1).unwrap(), [1]);
    assert_eq!(pdf::search(&exported, "", "Toolbox / 1", 1).unwrap(), [2]);
    let report = export(&exported, edit("info")).unwrap();
    let info: serde_json::Value = serde_json::from_slice(&fs::read(report).unwrap()).unwrap();
    assert_eq!(info["pages"], 3);
    #[cfg(target_os = "linux")]
    if let Ok(output) = std::process::Command::new("pdftotext")
        .arg(&exported)
        .arg("-")
        .output()
    {
        assert!(output.status.success());
        let text = String::from_utf8(output.stdout).unwrap();
        assert!(text.find("Toolbox / 4").unwrap() < text.find("Toolbox / 1").unwrap());
    }
}

#[test]
fn preview_tracks_page_coordinates_at_both_thumbnail_and_ocr_sizes() -> anyhow::Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().canonicalize()?.join("registration.pdf");
    pdf::fixture(&path, 1)?;
    for edge in [396, 1200] {
        let image = image::load_from_memory(&pdf::render(&path, "", 1, edge)?)?.to_rgb8();
        // Center of the purple square at (61.5, 720.5) on the 612 x 792 page.
        let [r, g, b] = image
            .get_pixel(image.width() * 123 / 1224, image.height() * 143 / 1584)
            .0;
        assert!(
            b > 160 && r < 135 && g < 135,
            "registration at {edge}: {r} {g} {b}"
        );
    }
    Ok(())
}
