use image::{ImageEncoder, Rgba, RgbaImage};
use media_toolbox::{
    files,
    imaging::{read_image, Codec, Crop, Mode, PreviewCache, Recipe, Resize},
    processing::{process, JobContext, Operation, Options, Task},
};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
};
const CODECS: [Codec; 7] = [
    Codec::Jpg,
    Codec::Png,
    Codec::Webp,
    Codec::Avif,
    Codec::Bmp,
    Codec::Tiff,
    Codec::Ico,
];
fn frame(w: u32, h: u32) -> RgbaImage {
    RgbaImage::from_fn(w, h, |x, y| {
        Rgba([
            (x * 7) as u8,
            (y * 11) as u8,
            (x * y) as u8,
            if x == 0 { 80 } else { 255 },
        ])
    })
}
fn options(format: Codec) -> Recipe {
    Recipe {
        format,
        background: (format == Codec::Jpg).then_some([255; 3]),
        lossless: format == Codec::Webp,
        ..Default::default()
    }
}
fn run(src: &Path, edit: &Recipe) -> anyhow::Result<Vec<u8>> {
    edit.render(
        &src.canonicalize()?,
        &JobContext {
            cancel: &AtomicBool::new(false),
            progress: &|_| {},
        },
    )
    .map(|r| r.0)
}
fn write(src: &Path, edit: &Recipe, dst: &Path) -> PathBuf {
    let bytes = run(src, edit).unwrap_or_else(|e| panic!("{src:?} to {:?}: {e:#}", edit.format));
    fs::write(dst, bytes).unwrap();
    dst.canonicalize().unwrap()
}
#[test]
fn all_static_pairs_and_svg_rasterization() {
    let folder = tempfile::tempdir().unwrap();
    let root = folder.path();
    let svg = root.join("图像.svg");
    fs::write(&svg,r#"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="24"><rect width="32" height="24" fill="red" opacity="0.5"/></svg>"#).unwrap();
    let mut sources = vec![svg.clone()];
    for codec in CODECS {
        sources.push(write(
            &svg,
            &options(codec),
            &root.join(format!("in.{}", codec.extension())),
        ));
    }
    for src in sources {
        for codec in CODECS {
            let dest = write(
                &src,
                &options(codec),
                &root.join(format!("out.{}", codec.extension())),
            );
            let output = files::decode(&dest)
                .unwrap_or_else(|e| panic!("{src:?} to {codec:?}: {e:#}"))
                .into_rgba8();
            assert_eq!(output.dimensions(), (32, 24));
            let pixel = output.get_pixel(8, 8);
            assert!(pixel[0] > 200, "{src:?} to {codec:?}: {pixel:?}");
            if codec != Codec::Jpg && src.extension().unwrap() != "jpg" {
                assert!(
                    (110..=145).contains(&pixel[3]),
                    "{src:?} to {codec:?}: {pixel:?}"
                );
            }
        }
    }
}
#[test]
fn compression_quality_lossless_and_target() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("texture.png");
    let original = frame(160, 112);
    original.save(&path).unwrap();
    for format in [Codec::Jpg, Codec::Webp, Codec::Avif] {
        let mut edit = options(format);
        edit.lossless = false;
        edit.quality = 25;
        let low = run(&path, &edit).unwrap();
        edit.quality = 95;
        let high = run(&path, &edit).unwrap();
        assert!(high.len() > low.len(), "{format:?}");
        if format != Codec::Avif {
            edit.target_kb = Some(low.len().div_ceil(1024) as u64);
            assert!(run(&path, &edit).unwrap().len() <= edit.target_kb.unwrap() as usize * 1024);
        }
    }
    let mut opts = options(Codec::Png);
    opts.target_kb = Some(1);
    assert!(run(&path, &opts).unwrap_err().to_string().contains("size"));
    for codec in [
        Codec::Png,
        Codec::Webp,
        Codec::Avif,
        Codec::Tiff,
        Codec::Bmp,
        Codec::Ico,
    ] {
        let edit = Recipe {
            lossless: true,
            ..options(codec)
        };
        let dst = write(&path, &edit, &folder.path().join("out.bin"));
        let out = files::decode(&dst).unwrap().into_rgba8();
        assert!(out == original, "lossless {codec:?}");
    }
    assert!(run(
        &path,
        &Recipe {
            format: Codec::Jpg,
            ..Default::default()
        }
    )
    .is_err());
}
#[test]
fn crop_rotate_flip_resize_and_preview() {
    let folder = tempfile::tempdir().unwrap();
    let src = folder.path().join("pixels.png");
    let original = frame(80, 60);
    original.save(&src).unwrap();
    let path = src.canonicalize().unwrap();
    let mut edit = Recipe {
        crop: Some(Crop {
            x: 5,
            y: 2,
            width: 40,
            height: 20,
        }),
        angle: 90.,
        flip_x: true,
        ..Default::default()
    };
    let out = image::load_from_memory(&run(&src, &edit).unwrap())
        .unwrap()
        .into_rgba8();
    assert_eq!(out.dimensions(), (20, 40));
    assert_eq!(out.get_pixel(19, 0), original.get_pixel(44, 2));
    for (mode, dims) in [
        (Mode::Percent, (10, 20)),
        (Mode::Fit, (5, 10)),
        (Mode::Fill, (10, 10)),
        (Mode::Exact, (10, 10)),
    ] {
        edit.resize = Some(Resize {
            width: 10,
            height: 10,
            mode,
            percent: 50.,
            no_upscale: true,
        });
        let mut cache = PreviewCache::default();
        let view = cache
            .preview(
                &path,
                &edit,
                &JobContext {
                    cancel: &AtomicBool::new(false),
                    progress: &|_| {},
                },
            )
            .unwrap();
        assert_eq!(view.result, dims);
        assert_eq!(
            image::load_from_memory(&run(&src, &edit).unwrap())
                .unwrap()
                .into_rgba8()
                .dimensions(),
            dims
        );
    }
    edit.resize = None;
    edit.angle = 45.;
    assert_eq!(
        image::load_from_memory(&run(&src, &edit).unwrap())
            .unwrap()
            .width(),
        43
    );
    edit.crop.as_mut().unwrap().width = u32::MAX;
    assert!(run(&src, &edit).is_err());
}
#[test]
fn orientation_and_profile_policy() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("tagged.png");
    let mut enc = image::codecs::png::PngEncoder::new(fs::File::create(&path).unwrap());
    let exif = b"II*\0\x08\0\0\0\x01\0\x12\x01\x03\0\x01\0\0\0\x06\0\0\0\0\0\0\0";
    enc.set_exif_metadata(exif.to_vec()).unwrap();
    let profile = vec![3; 132];
    enc.set_icc_profile(profile.clone()).unwrap();
    enc.write_image(&frame(8, 4), 8, 4, image::ExtendedColorType::Rgba8)
        .unwrap();
    for keep in [true, false] {
        let edit = Recipe {
            keep_exif: keep,
            keep_profile: keep,
            ..Default::default()
        };
        let out = read_image(&write(&path, &edit, &folder.path().join("out.png")), true).unwrap();
        assert_eq!(out.pixels.width(), 4);
        assert_eq!(out.exif.is_some(), keep);
        assert_eq!(out.icc, keep.then_some(profile.clone()));
    }
}
#[test]
fn invalid_and_layered_images_are_rejected() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("input.svg");
    for bytes in [
        b"bad".as_slice(),
        b"\0\0\x01\0\x02\0abcdef",
        b"<svg><animate/></svg>",
        b"<svg><image href='path'/></svg>",
        b"<svg width='99999' height='99999'></svg>",
        b"\0\0\0\x18ftypavis",
    ] {
        fs::write(&path, bytes).unwrap();
        assert!(run(&path, &options(Codec::Png)).is_err())
    }
    let mut stream = std::io::Cursor::new(Vec::new());
    {
        let mut tiff = tiff::encoder::TiffEncoder::new(&mut stream).unwrap();
        for _ in 0..2 {
            tiff.write_image::<tiff::encoder::colortype::RGB8>(2, 1, &[0; 6])
                .unwrap();
        }
    }
    fs::write(&path, stream.into_inner()).unwrap();
    assert!(run(&path, &options(Codec::Png))
        .unwrap_err()
        .to_string()
        .contains("page"));
}
#[test]
fn staged_batch_cancellation_structure_and_retry() {
    let folder = tempfile::tempdir().unwrap();
    let root = folder.path().canonicalize().unwrap();
    let src = root.join("测试 📷.png");
    frame(100, 100).save(&src).unwrap();
    let mut edit = options(Codec::Webp);
    edit.pattern = "{name}-{n}".into();
    edit.keep_folders = true;
    edit.index = 42;
    edit.relative = PathBuf::from("pictures").join("long".repeat(24));
    let task = Task {
        source: src.clone(),
        protected: Default::default(),
        options: Options {
            operation: Operation::Image {
                edit: Box::new(edit.clone()),
            },
            directory: Some(root.clone()),
            report: false,
            overwrite: false,
            suffix: String::new(),
        },
    };
    let flag = AtomicBool::new(false);
    assert!(process(
        &task,
        &JobContext {
            cancel: &flag,
            progress: &|p| {
                if p == 60 {
                    flag.store(true, Ordering::Release)
                }
            }
        }
    )
    .is_err());
    let output = root.join(&edit.relative);
    assert_eq!(fs::read_dir(&output).unwrap().count(), 0);
    flag.store(false, Ordering::Release);
    let result = process(
        &task,
        &JobContext {
            cancel: &flag,
            progress: &|_| {},
        },
    )
    .unwrap();
    assert_eq!(result.path.unwrap(), output.join("测试 📷-0042.webp"));
    assert!(result.output_bytes > 0);
    edit.pattern = "../bad".into();
    assert!(edit.validate().is_err());
}

#[test]
fn rejects_real_animation_and_late_mpf() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("animated.png");
    {
        let mut encoder = png::Encoder::new(fs::File::create(&path).unwrap(), 2, 2);
        encoder.set_animated(2, 0).unwrap();
        let mut writer = encoder.write_header().unwrap();
        writer.write_image_data(&[0; 4]).unwrap();
        writer.write_image_data(&[255; 4]).unwrap();
        writer.finish().unwrap();
    }
    assert!(run(&path, &options(Codec::Png))
        .unwrap_err()
        .to_string()
        .contains("Animated"));
    let mut bytes = vec![0xff, 0xd8, 0xff, 0xe1, 0xff, 0xff];
    bytes.extend(vec![0; 65533]);
    bytes.extend_from_slice(b"\xff\xe2\0\x06MPF\0");
    fs::write(&path, bytes).unwrap();
    assert!(run(&path, &options(Codec::Png))
        .unwrap_err()
        .to_string()
        .contains("Multi-picture"));
}

#[test]
fn guard_upscaling_and_discard_obsolete_preview() {
    let dir = tempfile::tempdir().unwrap();
    let src = dir.path().canonicalize().unwrap().join("source.png");
    frame(64, 32).save(&src).unwrap();
    let mut edit = Recipe {
        resize: Some(Resize {
            width: 3840,
            height: 2160,
            mode: Mode::Fit,
            percent: 100.,
            no_upscale: true,
        }),
        ..Default::default()
    };
    assert_eq!(
        image::load_from_memory(&run(&src, &edit).unwrap())
            .unwrap()
            .width(),
        64
    );
    edit.resize.as_mut().unwrap().mode = Mode::Percent;
    edit.resize.as_mut().unwrap().percent = 200.;
    edit.resize.as_mut().unwrap().no_upscale = false;
    let flag = AtomicBool::new(false);
    let mut cache = PreviewCache::default();
    let cancel = |step| {
        if step == 45 {
            flag.store(true, Ordering::Release);
        }
    };
    assert!(cache
        .preview(
            &src,
            &edit,
            &JobContext {
                cancel: &flag,
                progress: &cancel
            }
        )
        .is_err());
    flag.store(false, Ordering::Release);
    let view = cache
        .preview(
            &src,
            &edit,
            &JobContext {
                cancel: &flag,
                progress: &|_| {},
            },
        )
        .unwrap();
    assert_eq!(view.result, (128, 64));
    edit.resize = Some(Resize {
        width: 10000,
        height: 10000,
        mode: Mode::Exact,
        percent: 100.,
        no_upscale: false,
    });
    assert!(run(&src, &edit)
        .unwrap_err()
        .to_string()
        .contains("megapixels"));
}

#[test]
fn avif_orientation_metadata_and_alpha() {
    use gamut_avif::{AvifEncoder, Mirror, Rotation};
    use gamut_core::{Dimensions, EncodeImage, ImageRef, Rgba8};
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("oriented.avif");
    let source = frame(24, 16);
    let icc = vec![13; 144];
    let exif = b"II\x2a\0\x08\0\0\0\0\0\0\0\0\0";
    for (encoder, expected) in [
        (
            AvifEncoder::new().with_rotation(Rotation::Ccw90),
            image::imageops::rotate270(&source),
        ),
        (
            AvifEncoder::new().with_mirror(Mirror::LeftRight),
            image::imageops::flip_horizontal(&source),
        ),
        (
            AvifEncoder::new().with_mirror(Mirror::TopBottom),
            image::imageops::flip_vertical(&source),
        ),
    ] {
        let input = ImageRef::<Rgba8>::new(
            &source,
            Dimensions {
                width: 24,
                height: 16,
            },
        )
        .unwrap();
        let bytes = encoder
            .with_icc_profile(&icc)
            .with_exif(exif)
            .encode_to_vec(input)
            .unwrap();
        fs::write(&path, bytes).unwrap();
        let out = read_image(&path.canonicalize().unwrap(), true).unwrap();
        assert_eq!(out.pixels.into_rgba8(), expected);
        assert_eq!(out.icc.as_deref(), Some(icc.as_slice()));
        assert_eq!(out.exif.as_deref(), Some(exif.as_slice()));
    }
}
