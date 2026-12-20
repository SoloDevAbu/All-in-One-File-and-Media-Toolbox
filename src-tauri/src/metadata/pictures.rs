//! Walk container metadata without decoding pixels. Never copy a length from
//! an untrusted chunk into a buffer allocation without checking the cap.
use super::*;
use image::metadata::Orientation;
use std::io::{BufReader, BufWriter, Seek, SeekFrom};
const XMP: &[u8] = b"http://ns.adobe.com/xap/1.0/\0";
const PNG_XMP: &[u8] = b"XML:com.adobe.xmp\0\0\0\0\0";
const MAX: usize = 8 << 20;
fn packet(fields: &Fields) -> String {
    if fields.is_empty() {
        return String::new();
    }
    let mut s = String::from(
        r#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description rdf:about="" xmlns:dc="http://purl.org/dc/elements/1.1/" xmlns:xmp="http://ns.adobe.com/xap/1.0/" xmlns:exif="http://ns.adobe.com/exif/1.0/">"#,
    );
    for (key, v) in fields {
        let (tag, list) = match key.as_str() {
            "title" => ("dc:title", "Alt"),
            "author" => ("dc:creator", "Seq"),
            "description" => ("dc:description", "Alt"),
            "copyright" => ("dc:rights", "Alt"),
            "keywords" => ("dc:subject", "Bag"),
            "date" => ("xmp:CreateDate", ""),
            "latitude" => ("exif:GPSLatitude", ""),
            "longitude" => ("exif:GPSLongitude", ""),
            _ => continue,
        };
        let mut value = xml(v);
        if tag.starts_with("exif:") {
            if let Ok(n) = v.parse::<f64>() {
                let side = match (key.as_str(), n < 0.) {
                    ("latitude", false) => 'N',
                    ("latitude", true) => 'S',
                    (_, false) => 'E',
                    _ => 'W',
                };
                value = format!("{},{:.9}{side}", n.abs().trunc(), n.abs().fract() * 60.);
            }
        }
        if !list.is_empty() {
            let lang = if list == "Alt" {
                r#" xml:lang="x-default""#
            } else {
                ""
            };
            value = format!("<rdf:{list}><rdf:li{lang}>{value}</rdf:li></rdf:{list}>");
        }
        s += &format!("<{tag}>{value}</{tag}>");
    }
    s + "</rdf:Description></rdf:RDF></x:xmpmeta>"
}
fn xmp_value(r: &mut Report, name: &str, v: &str) {
    r.add("XMP", name, v);
    let k = match name {
        "title" => "title",
        "creator" => "author",
        "description" => "description",
        "rights" => "copyright",
        "subject" => "keywords",
        "CreateDate" => "date",
        "GPSLatitude" => "latitude",
        "GPSLongitude" => "longitude",
        _ => return,
    };
    if matches!(k, "latitude" | "longitude") {
        if let Some((d, m)) = v.split_once(',') {
            let sign = if m.ends_with(['S', 'W']) { -1. } else { 1. };
            if let (Ok(d), Ok(m)) = (
                d.parse::<f64>(),
                m.trim_end_matches(['N', 'W', 'S', 'E']).parse::<f64>(),
            ) {
                r.field(k, &(sign * (d + m / 60.)).to_string());
            }
        }
    } else {
        r.field(k, v);
    }
}
fn xmp(data: &[u8], r: &mut Report) -> Result<()> {
    let doc = parse(std::str::from_utf8(data)?.trim_matches('\0'))?;
    for n in doc.descendants().filter(|n| n.is_element()) {
        for a in n.attributes() {
            xmp_value(r, a.name(), a.value());
        }
        if let Some(t) = n.text().filter(|t| !t.trim().is_empty()) {
            let tag = if n.tag_name().name() == "li" {
                n.parent_element()
                    .and_then(|v| v.parent_element())
                    .unwrap_or(n)
            } else {
                n
            };
            xmp_value(r, tag.tag_name().name(), t);
        }
    }
    Ok(())
}
fn exif(data: &[u8], r: &mut Report) -> Result<()> {
    if let Some(value) = Orientation::from_exif_chunk(data) {
        r.add("Image", "Orientation", &value.to_exif().to_string());
    }
    let info = exif::Reader::new()
        .read_raw(data.to_vec())
        .context("Unsupported or damaged EXIF")?;
    for f in info.fields().take(128) {
        if matches!(f.tag, exif::Tag::MakerNote | exif::Tag::UserComment) {
            continue;
        }
        let value = f.display_value().with_unit(&info).to_string();
        r.add("EXIF", &f.tag.to_string(), &value);
    }
    Ok(())
}
fn iptc(data: &[u8], r: &mut Report) {
    let mut b = data;
    while b.len() >= 5 {
        if b[..2] != [0x1c, 2] {
            b = &b[1..];
            continue;
        }
        let n = u16::from_be_bytes([b[3], b[4]]) as usize;
        if n > b.len() - 5 {
            break;
        }
        let tag = match b[2] {
            5 => "Object name",
            25 => "Keywords",
            55 => "Date",
            80 => "Byline",
            90 => "City",
            116 => "Copyright",
            120 => "Caption",
            _ => "Other",
        };
        r.add("IPTC", tag, &String::from_utf8_lossy(&b[5..5 + n]));
        b = &b[5 + n..];
    }
}
fn orientation(data: &[u8]) -> Vec<u8> {
    if let Some(o) = Orientation::from_exif_chunk(data) {
        let mut t = b"II*\0\x08\0\0\0\x01\0\x12\x01\x03\0\x01\0\0\0\x01\0\0\0\0\0\0\0".to_vec();
        t[18] = o.to_exif();
        t
    } else {
        vec![]
    }
}
fn segment(out: &mut dyn Write, kind: u8, body: &[u8]) -> Result<()> {
    out.write_all(&[255, kind])?;
    out.write_all(&u16::try_from(body.len() + 2)?.to_be_bytes())?;
    out.write_all(body)?;
    Ok(())
}
fn chunk(out: &mut dyn Write, kind: &[u8; 4], body: &[u8]) -> Result<()> {
    out.write_all(&(body.len() as u32).to_be_bytes())?;
    out.write_all(kind)?;
    out.write_all(body)?;
    let mut crc = crc32fast::Hasher::new();
    crc.update(kind);
    crc.update(body);
    out.write_all(&crc.finalize().to_be_bytes())?;
    Ok(())
}
struct Picture<'a> {
    input: BufReader<File>,
    ctx: &'a JobContext<'a>,
    out: Option<BufWriter<&'a File>>,
    clean: bool,
    remaining: usize,
    xmp: String,
}
impl Picture<'_> {
    fn bytes<const N: usize>(&mut self) -> Result<[u8; N]> {
        let mut b = [0; N];
        self.input.read_exact(&mut b)?;
        Ok(b)
    }
    fn block(&mut self, n: usize) -> Result<Vec<u8>> {
        self.remaining = self
            .remaining
            .checked_sub(n)
            .context("Image metadata exceeds 8 MiB")?;
        let mut b = vec![0; n];
        self.input.read_exact(&mut b)?;
        Ok(b)
    }
    fn copy(&mut self, mut size: u64) -> Result<()> {
        if let Some(out) = &mut self.out {
            let mut buf = [0; 65536];
            while size > 0 {
                self.ctx.step(45)?;
                let n = size.min(buf.len() as u64) as usize;
                self.input.read_exact(&mut buf[..n])?;
                out.write_all(&buf[..n])?;
                size -= n as u64;
            }
        } else {
            self.input.seek(SeekFrom::Current(size.try_into()?))?;
        }
        Ok(())
    }
    fn jpeg(&mut self, r: &mut Report) -> Result<()> {
        ensure!(self.bytes::<2>()? == [255, 216], "Invalid JPEG");
        if let Some(out) = &mut self.out {
            out.write_all(&[255, 216])?;
        }
        for _ in 0..8192 {
            self.ctx.step(12)?;
            ensure!(self.bytes::<1>()? == [255], "Invalid JPEG marker");
            let mut k = self.bytes::<1>()?[0];
            while k == 255 {
                k = self.bytes::<1>()?[0];
            }
            if k == 0xda {
                if let Some(out) = &mut self.out {
                    if !self.xmp.is_empty() {
                        segment(out, 0xe1, &[XMP, self.xmp.as_bytes()].concat())?;
                    }
                    out.write_all(&[255, k])?;
                    let len = self.input.get_ref().metadata()?.len();
                    let offset = self.input.stream_position()?;
                    self.copy(len.checked_sub(offset).context("JPEG truncated")?)?;
                }
                return Ok(());
            }
            let len = u16::from_be_bytes(self.bytes()?)
                .checked_sub(2)
                .context("Invalid JPEG length")?;
            let mut data = self.block(len as usize)?;
            match k {
                0xe1 if data.starts_with(b"Exif\0\0") => {
                    exif(&data[6..], r)?;
                    if self.clean {
                        let t = orientation(&data[6..]);
                        if t.is_empty() {
                            continue;
                        }
                        data = [&b"Exif\0\0"[..], &t].concat();
                    }
                }
                0xe1 if data.starts_with(XMP) => {
                    xmp(&data[XMP.len()..], r)?;
                    continue;
                }
                0xe1 if self.clean => continue,
                0xed => {
                    iptc(&data, r);
                    if self.clean {
                        continue;
                    }
                }
                0xfe => {
                    r.add("JPEG", "Comment", &String::from_utf8_lossy(&data));
                    if self.clean {
                        continue;
                    }
                }
                0xe2 if data.starts_with(b"MPF\0") => {
                    ensure!(self.out.is_none(), "Multi-picture JPEG is view only")
                }
                0xe2 if data.starts_with(b"ICC_PROFILE") => {
                    r.add("Image", "ICC profile", "Present")
                }
                _ => (),
            }
            if let Some(out) = &mut self.out {
                segment(out, k, &data)?;
            }
        }
        bail!("Too many JPEG markers")
    }
    fn png(&mut self, r: &mut Report) -> Result<()> {
        let header = self.bytes::<8>()?;
        ensure!(&header == b"\x89PNG\r\n\x1a\n", "Invalid PNG");
        if let Some(out) = &mut self.out {
            out.write_all(&header)?;
        }
        let mut seen = false;
        for i in 0..100000 {
            self.ctx.step(12)?;
            let len = self.bytes::<4>()?;
            let n = u32::from_be_bytes(len);
            let kind = self.bytes::<4>()?;
            ensure!(i > 0 || &kind == b"IHDR", "Missing PNG header");
            if &kind == b"IDAT" {
                seen = true;
            }
            if &kind == b"iCCP" {
                r.add("Image", "ICC profile", "Present");
            }
            if matches!(&kind, b"iTXt" | b"tEXt" | b"zTXt" | b"eXIf" | b"tIME") {
                let mut data = self.block(n as usize)?;
                let _ = self.bytes::<4>()?;
                if &kind == b"eXIf" {
                    exif(&data, r)?;
                    if self.clean {
                        data = orientation(&data);
                        if data.is_empty() {
                            continue;
                        }
                    }
                } else if let Some(xml) = data.strip_prefix(PNG_XMP) {
                    xmp(xml, r)?;
                    continue;
                } else {
                    if let Some(i) = data.iter().position(|v| *v == 0) {
                        r.add(
                            "PNG",
                            &String::from_utf8_lossy(&data[..i]),
                            if &kind == b"tEXt" {
                                std::str::from_utf8(&data[i + 1..]).unwrap_or("Binary text")
                            } else {
                                "Additional text block"
                            },
                        );
                    }
                    if self.clean {
                        continue;
                    }
                }
                if let Some(out) = &mut self.out {
                    chunk(out, &kind, &data)?;
                }
            } else {
                if let Some(out) = &mut self.out {
                    if &kind == b"IEND" && !self.xmp.is_empty() {
                        chunk(out, b"iTXt", &[PNG_XMP, self.xmp.as_bytes()].concat())?;
                    }
                    out.write_all(&len)?;
                    out.write_all(&kind)?;
                }
                self.copy(n as u64 + 4)?;
            }
            if &kind == b"IEND" {
                ensure!(
                    seen && n == 0
                        && self.input.stream_position()? <= self.input.get_ref().metadata()?.len(),
                    "Invalid PNG"
                );
                return Ok(());
            }
        }
        bail!("Too many PNG chunks")
    }
}
pub(super) fn read(p: &Path, ext: &str, r: &mut Report, ctx: &JobContext) -> Result<()> {
    let imagesize::ImageSize { width, height } =
        imagesize::size(p).context("Cannot read dimensions")?;
    r.add("Image", "Dimensions", &format!("{width} × {height}"));
    let mut pic = Picture {
        input: BufReader::new(File::open(p)?),
        ctx,
        out: None,
        clean: false,
        remaining: MAX,
        xmp: String::new(),
    };
    if ext == "png" {
        pic.png(r)
    } else {
        pic.jpeg(r)
    }
}
pub(super) fn rewrite(
    p: &Path,
    ext: &str,
    stage: &mut NamedTempFile,
    fields: &Fields,
    edit: &Edit,
    ctx: &JobContext,
) -> Result<()> {
    let mut pic = Picture {
        input: BufReader::new(File::open(p)?),
        ctx,
        out: Some(BufWriter::new(stage.as_file())),
        clean: edit.action == "clear" || !edit.remove.is_empty() || fields.contains_key("latitude"),
        remaining: MAX,
        xmp: packet(fields),
    };
    let mut r = Report::default();
    if ext == "png" {
        pic.png(&mut r)?
    } else {
        pic.jpeg(&mut r)?
    }
    pic.out.unwrap().flush()?;
    Ok(())
}
