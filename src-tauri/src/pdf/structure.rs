use super::*;
pub fn fixture(path: &Path, count: usize) -> Result<()> {
    let mut d = Document::with_version("1.7");
    let tree = d.new_object_id();
    let font =
        d.add_object(dictionary! {"Type"=>"Font","Subtype"=>"Type1","BaseFont"=>"Helvetica"});
    let resources = d.add_object(dictionary! {"Font"=>dictionary!{"Body"=>font}});
    let mut kids = Vec::new();
    for i in 1..=count {
        let sky = ["0.94 0.93 1", "0.89 0.97 0.95", "1 0.94 0.88"][(i - 1) % 3];
        let content = d.add_object(Stream::new(
            dictionary! {},
            format!("q
{sky} rg 0 262 612 530 re f
0.34 0.26 0.83 rg 48 707 27 27 re f
BT /Body 16 Tf 90 715 Td (FIELD NOTES     /     DESIGN SERIES) Tj ET
0.10 0.11 0.23 rg BT /Body 58 Tf 45 592 Td (Form and color) Tj ET
BT /Body 22 Tf 48 545 Td (A visual study in repetition) Tj ET
0.37 0.28 0.88 rg 48 270 m 255 505 l 462 270 l f
0.14 0.65 0.58 rg 230 270 m 452 471 l 564 370 l 564 270 l f
1 0.66 0.36 rg 478 482 53 53 re f
0.10 0.11 0.23 rg BT /Body 23 Tf 48 188 Td (Geometry in the landscape) Tj ET
BT /Body 16 Tf 48 144 Td (A few simple shapes suggest a mountain range. Each layer) Tj 0 -24 Td (changes how we read the distance between peaks.) Tj ET
0.34 0.26 0.83 rg 48 74 516 1 re f BT /Body 14 Tf 48 43 Td (Toolbox / {i}) Tj ET Q").into_bytes(),
        ));
        let page=d.add_object(dictionary!{"Type"=>"Page","Parent"=>tree,"MediaBox"=>vec![0.into(),0.into(),612.into(),792.into()],"Resources"=>resources,"Contents"=>content});
        kids.push(Object::Reference(page));
    }
    d.objects.insert(
        tree,
        dictionary! {"Type"=>"Pages","Count"=>count as i64,"Kids"=>kids}.into(),
    );
    let catalog = d.add_object(dictionary! {"Type"=>"Catalog","Pages"=>tree});
    d.trailer.set("Root", catalog);
    d.save(path)?;
    Ok(())
}
use image::RgbImage;
use lopdf::content::{Content, Operation};
use lopdf::{dictionary, Dictionary, Document, Object, ObjectId, Stream};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, HashMap},
    fs::File,
    sync::Arc,
};

fn protect(d: &mut Document, password: &str) -> Result<()> {
    use lopdf::encryption::crypt_filters::{Aes256CryptFilter, CryptFilter};
    use lopdf::{EncryptionState, EncryptionVersion, Permissions};
    let mut key = zeroize::Zeroizing::new([0u8; 32]);
    getrandom::fill(&mut *key).map_err(|_| anyhow::anyhow!("System randomness unavailable"))?;
    let filter: Arc<dyn CryptFilter> = Arc::new(Aes256CryptFilter);
    let state = EncryptionState::try_from(EncryptionVersion::V5 {
        encrypt_metadata: true,
        crypt_filters: BTreeMap::from([(b"StdCF".to_vec(), filter)]),
        file_encryption_key: &key[..],
        stream_filter: b"StdCF".to_vec(),
        string_filter: b"StdCF".to_vec(),
        owner_password: password,
        user_password: password,
        permissions: Permissions::all(),
    })?;
    d.version = "1.7".into();
    d.encrypt(&state)?;
    Ok(())
}
fn jpeg(img: &RgbImage, q: u8) -> Result<Vec<u8>> {
    let mut bytes = vec![];
    toolbox_jpeg::rgb(&mut bytes, img, q)?;
    Ok(bytes)
}
fn rgb_stream(img: &RgbImage, quality: Option<u8>) -> Result<Stream> {
    let mut dict = dictionary! {"Type"=>"XObject","Subtype"=>"Image","Width"=>img.width(),"Height"=>img.height(),"ColorSpace"=>"DeviceRGB","BitsPerComponent"=>8};
    let data = if let Some(q) = quality {
        dict.set("Filter", "DCTDecode");
        jpeg(img, q)?
    } else {
        img.as_raw().clone()
    };
    let mut stream = Stream::new(dict, data);
    if quality.is_none() {
        stream.compress()?;
    }
    Ok(stream)
}
fn place_image(d: &mut Document, path: &Path, quality: Option<u8>) -> Result<(ObjectId, f32, f32)> {
    let frame = crate::imaging::read_image(path, false)?.pixels;
    let (w, h) = (frame.width(), frame.height());
    let mut s = rgb_stream(&frame.to_rgb8(), quality)?;
    if frame.color().has_alpha() {
        let alpha = frame
            .into_rgba8()
            .pixels()
            .map(|p| p.0[3])
            .collect::<Vec<_>>();
        if alpha.iter().any(|a| *a != 255) {
            let mut mask = Stream::new(
                dictionary! {"Type"=>"XObject","Subtype"=>"Image","Width"=>w,"Height"=>h,"ColorSpace"=>"DeviceGray","BitsPerComponent"=>8},
                alpha,
            );
            mask.compress()?;
            s.dict.set("SMask", d.add_object(mask));
        }
    }
    Ok((d.add_object(s), w as f32, h as f32))
}
pub fn images(edit: &Edit, path: &Path, out: &Path, ctx: &JobContext) -> Result<usize> {
    let mut d = Document::with_version("1.7");
    let pages = d.new_object_id();
    let mut kids = vec![];
    let mut bytes = 0;
    for (i, p) in std::iter::once(path)
        .chain(edit.extra.iter().map(PathBuf::as_path))
        .enumerate()
    {
        ctx.step(4 + (85 * i / (edit.extra.len() + 1)) as u8)?;
        ensure!(
            matches!(
                p.extension()
                    .and_then(|v| v.to_str())
                    .unwrap_or("")
                    .to_lowercase()
                    .as_str(),
                "jpg" | "jpeg" | "webp" | "png"
            ),
            "Choose JPG, PNG or WebP"
        );
        let (id, iw, ih) = place_image(&mut d, p, edit.lossy.then_some(edit.quality))?;
        bytes += d.get_object(id)?.as_stream()?.content.len();
        ensure!(bytes < 180 * 1024 * 1024, "Image data exceeds 180 MiB");
        let margin = edit.margin as f32;
        let (w, h) = if edit.paper == "original" {
            (
                iw * 72. / edit.dpi as f32 + margin * 2.,
                ih * 72. / edit.dpi as f32 + margin * 2.,
            )
        } else {
            edit.size()
        };
        ensure!(w <= 14400. && h <= 14400., "Page is too large");
        let scale = ((w - margin * 2.) / iw).min((h - margin * 2.) / ih);
        let (x, y) = (iw * scale, ih * scale);
        let stream = d.add_object(Stream::new(
            dictionary! {},
            format!(
                "q {x:.4} 0 0 {y:.4} {:.4} {:.4} cm /Photo Do Q",
                (w - x) / 2.,
                (h - y) / 2.
            )
            .into_bytes(),
        ));
        let page=d.add_object(dictionary!{"Type"=>"Page","Parent"=>pages,"MediaBox"=>vec![0.into(),0.into(),w.into(),h.into()],"Contents"=>stream,"Resources"=>dictionary!{"XObject"=>dictionary!{"Photo"=>id}}});
        kids.push(Object::Reference(page));
    }
    let count = kids.len();
    d.objects.insert(
        pages,
        dictionary! {"Type"=>"Pages","Kids"=>kids,"Count"=>count as i64}.into(),
    );
    let root = d.add_object(dictionary! {"Type"=>"Catalog","Pages"=>pages});
    d.trailer.set("Root", root);
    d.save(out)?;
    Ok(count)
}
pub(super) fn inherited<'a>(d: &'a Document, mut id: ObjectId, key: &[u8]) -> Result<&'a Object> {
    for _ in 0..64 {
        let dict = d.get_dictionary(id)?;
        if let Ok(o) = dict.get_deref(key, d) {
            return Ok(o);
        }
        id = dict.get(b"Parent")?.as_reference()?;
    }
    bail!("Excessive page tree depth")
}
pub(super) fn page_box(d: &Document, id: ObjectId) -> Result<[f32; 4]> {
    let arr = inherited(d, id, b"CropBox")
        .or_else(|_| inherited(d, id, b"MediaBox"))?
        .as_array()?;
    ensure!(arr.len() == 4, "Invalid page box");
    Ok([
        arr[0].as_float()?,
        arr[1].as_float()?,
        arr[2].as_float()?,
        arr[3].as_float()?,
    ])
}
pub(super) fn bind(d: &Document, resources: &mut Dictionary, kind: &str, id: ObjectId) -> String {
    let mut entries = resources
        .get_deref(kind.as_bytes(), d)
        .and_then(Object::as_dict)
        .cloned()
        .unwrap_or_default();
    let mut name = format!("Toolbox{}", id.0);
    while entries.has(name.as_bytes()) {
        name.push('x');
    }
    entries.set(name.as_bytes(), id);
    resources.set(kind, entries);
    name
}
fn annotate(edit: &Edit, d: &mut Document, ctx: &JobContext) -> Result<()> {
    let all = d.get_pages();
    let selected: std::collections::HashSet<_> = ranges(&edit.ranges, all.len() as i32)?
        .into_iter()
        .flatten()
        .collect();
    let font =
        d.add_object(dictionary! {"Type"=>"Font","Subtype"=>"Type1","BaseFont"=>"Helvetica"});
    let opacity = d.add_object(dictionary! {"Type"=>"ExtGState","ca"=>0.26f32,"CA"=>0.26f32});
    let logo = edit
        .logo
        .as_ref()
        .map(|p| place_image(d, p, None))
        .transpose()?;
    for (n, id) in all {
        if !selected.contains(&(n as i32)) {
            continue;
        }
        ctx.step(10 + (70 * n / selected.len().max(n as usize) as u32) as u8)?;
        let [l, b, r, t] = page_box(d, id)?;
        if edit.mode == "crop" {
            let [left, top, right, bottom] = edit.crop.map(|v| v as f32);
            ensure!(
                r - l > left + right && t - b > top + bottom,
                "Crop would remove an entire page"
            );
            d.get_dictionary_mut(id)?.set(
                "CropBox",
                vec![
                    (l + left).into(),
                    (b + bottom).into(),
                    (r - right).into(),
                    (t - top).into(),
                ],
            );
            continue;
        }
        let mut resources = inherited(d, id, b"Resources")
            .and_then(|v| Ok(v.as_dict()?.clone()))
            .unwrap_or_default();
        let key = bind(d, &mut resources, "Font", font);
        let alpha = bind(d, &mut resources, "ExtGState", opacity);
        let (w, h) = (r - l, t - b);
        let mut ops = vec![Operation::new("q", vec![])];
        for (s, size, x, y, fade) in [
            (edit.header.clone(), 12., l + 24., t - 24., false),
            (edit.footer.clone(), 12., l + 24., b + 18., false),
            (
                if edit.numbers {
                    n.to_string()
                } else {
                    String::new()
                },
                12.,
                r - 44.,
                b + 18.,
                false,
            ),
            (
                edit.text.clone(),
                32.,
                l + w / 2. - edit.text.len() as f32 * 8.,
                b + h / 2.,
                true,
            ),
        ] {
            if s.is_empty() {
                continue;
            }
            ensure!(
                s.is_ascii(),
                "Use ASCII overlay text or an image watermark for other scripts"
            );
            if fade {
                ops.push(Operation::new(
                    "gs",
                    vec![Object::Name(alpha.as_bytes().into())],
                ));
            }
            ops.extend([
                Operation::new("BT", vec![]),
                Operation::new("Tf", vec![Object::Name(key.as_bytes().into()), size.into()]),
                Operation::new("Td", vec![x.into(), y.into()]),
                Operation::new("Tj", vec![Object::string_literal(s)]),
                Operation::new("ET", vec![]),
            ]);
        }
        if let Some((image, iw, ih)) = logo {
            let name = bind(d, &mut resources, "XObject", image);
            let scale = (w / iw).min(h / ih) * 0.45;
            ops.extend([
                Operation::new("gs", vec![Object::Name(alpha.into_bytes())]),
                Operation::new(
                    "cm",
                    vec![
                        (iw * scale).into(),
                        0.into(),
                        0.into(),
                        (ih * scale).into(),
                        (l + (w - iw * scale) / 2.).into(),
                        (b + (h - ih * scale) / 2.).into(),
                    ],
                ),
                Operation::new("Do", vec![Object::Name(name.into_bytes())]),
            ]);
        }
        ops.push(Operation::new("Q", vec![]));
        d.get_dictionary_mut(id)?.set("Resources", resources);
        let before = d.add_object(Stream::new(dictionary! {}, b"q\n".to_vec()));
        let mut after = b"\nQ\n".to_vec();
        after.extend(Content { operations: ops }.encode()?);
        let after = d.add_object(Stream::new(dictionary! {}, after));
        let mut contents = vec![Object::Reference(before)];
        contents.extend(d.get_page_contents(id).into_iter().map(Object::Reference));
        contents.push(Object::Reference(after));
        d.get_dictionary_mut(id)?.set("Contents", contents);
    }
    Ok(())
}
fn optimize_image(s: &mut Stream, e: &Edit) -> Result<bool> {
    // Preserve image semantics when masks, decoding transforms or non-RGB spaces are involved.
    if [
        b"SMask".as_slice(),
        b"Mask",
        b"Decode",
        b"DecodeParms",
        b"ImageMask",
        b"OC",
        b"Alternates",
    ]
    .iter()
    .any(|k| s.dict.has(k))
        || s.dict.get(b"ColorSpace").and_then(Object::as_name).ok() != Some(b"DeviceRGB")
        || s.dict
            .get(b"BitsPerComponent")
            .and_then(Object::as_i64)
            .ok()
            != Some(8)
    {
        return Ok(false);
    }
    let w = u32::try_from(s.dict.get(b"Width")?.as_i64()?)?;
    let h = u32::try_from(s.dict.get(b"Height")?.as_i64()?)?;
    crate::imaging::bounds(w, h)?;
    let mut rgb = match s.dict.get(b"Filter").and_then(Object::as_name).ok() {
        Some(b"DCTDecode") => {
            use image::{codecs::jpeg::JpegDecoder, ImageDecoder};
            let decoder = JpegDecoder::new(std::io::Cursor::new(s.content.as_slice()))?;
            ensure!(decoder.dimensions() == (w, h), "Invalid JPEG dimensions");
            image::DynamicImage::from_decoder(decoder)?.into_rgb8()
        }
        Some(b"FlateDecode") | None
            if !s.dict.has(b"Filter") || s.dict.get(b"Filter")?.as_name().is_ok() =>
        {
            let bytes = s.get_plain_content_with_limit(w as usize * h as usize * 3)?;
            RgbImage::from_raw(w, h, bytes).context("Invalid embedded image")?
        }
        _ => return Ok(false),
    };
    let edge = e.downsample as u32;
    if edge > 0 && w.max(h) > edge {
        let longest = w.max(h);
        let scale = |n: u32| ((n * edge + longest / 2) / longest).max(1);
        rgb = image::imageops::resize(
            &rgb,
            scale(w),
            scale(h),
            image::imageops::FilterType::Triangle,
        );
    }
    let new = rgb_stream(&rgb, Some(e.quality))?;
    if new.content.len() >= s.content.len() {
        return Ok(false);
    }
    s.set_content(new.content);
    s.dict.set("Filter", "DCTDecode");
    s.dict.set("Width", rgb.width());
    s.dict.set("Height", rgb.height());
    Ok(true)
}
fn compress(d: &mut Document, e: &Edit, ctx: &JobContext) -> Result<String> {
    let mut seen = HashMap::new();
    let mut duplicates = HashMap::new();
    let mut changed = 0;
    let count = d.objects.len().max(1);
    for (n, (&id, obj)) in d.objects.iter_mut().enumerate() {
        ctx.step(10 + (n * 70 / count) as u8)?;
        let Object::Stream(s) = obj else { continue };
        if s.dict.get(b"Subtype").and_then(Object::as_name).ok() != Some(b"Image") {
            continue;
        }
        if e.lossy && optimize_image(s, e)? {
            changed += 1
        }
        let hash = Sha256::digest(&s.content);
        if let Some(original) = seen.insert(hash, id) {
            duplicates.insert(id, original);
        }
    }
    duplicates.retain(|id, prior| d.objects[id] == d.objects[prior]);
    if !duplicates.is_empty() {
        d.traverse_objects(|o| {
            if let Object::Reference(id) = o {
                while let Some(to) = duplicates.get(id) {
                    *id = *to
                }
            }
        });
    }
    Ok(format!(
        " · {changed} images recompressed · {} duplicates removed",
        duplicates.len()
    ))
}
pub fn edit(e: &Edit, path: &Path, out: &Path, count: usize, ctx: &JobContext) -> Result<String> {
    let mut opts = lopdf::LoadOptions::with_password(&e.password.0);
    opts.max_decompressed_size = Some(64 * 1024 * 1024);
    let mut d = Document::load_with_options(path, opts)
        .map_err(|_| anyhow::anyhow!("Cannot safely edit this PDF"))?;
    ensure!(
        !d.is_encrypted() && d.get_pages().len() == count,
        "Unsupported or damaged PDF structure"
    );
    if e.mode == "unlock" {
        ensure!(
            !e.password.0.is_empty() && open(path, "").is_err(),
            "A locked PDF and its current password are required"
        );
    }
    ctx.step(8)?;
    if e.strip || e.mode == "metadata" {
        if e.strip {
            d.trailer.remove(b"Info");
        }
        d.traverse_objects(|o| match o {
            Object::Dictionary(dict) => {
                dict.remove(b"Metadata");
            }
            Object::Stream(s) => {
                s.dict.remove(b"Metadata");
            }
            _ => {}
        });
        if !e.strip {
            let info=d.add_object(dictionary!{"Title"=>lopdf::text_string(&e.title),"Author"=>lopdf::text_string(&e.author),"Subject"=>lopdf::text_string(&e.subject),"Keywords"=>lopdf::text_string(&e.keywords)});
            d.trailer.set("Info", info);
        }
    }
    if matches!(e.mode.as_str(), "stamp" | "crop") {
        annotate(e, &mut d, ctx)?
    }
    let note = if e.mode == "compress" {
        compress(&mut d, e, ctx)?
    } else {
        String::new()
    };
    d.prune_objects();
    d.compress();
    ctx.step(86)?;
    if e.mode == "protect" {
        protect(&mut d, &e.new_password.0)?
    }
    let mut file = File::create(out)?;
    if e.mode == "compress" {
        d.save_modern(&mut file)?
    } else {
        d.save_to(&mut file)?
    }
    Ok(note)
}
