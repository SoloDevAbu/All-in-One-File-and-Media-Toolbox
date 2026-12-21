// Keep original PDF content streams, annotations and page tree. Map the three
// corners of each recognized word back through deskew, crop and PDF rotation.
use super::{
    structure::{self, bind, inherited, page_box},
    *,
};
use lopdf::{dictionary, Document, Object, ObjectId};

pub struct Pages(Reader);
impl Pages {
    pub fn new(path: &Path) -> Result<Self> {
        Ok(Self(open(path, "")?))
    }
    pub fn selected(&self, spec: &str) -> Result<Vec<i32>> {
        let pages: Vec<_> = ranges(spec, self.0.count())?
            .into_iter()
            .flatten()
            .collect();
        ensure!(
            pages.windows(2).all(|p| p[0] < p[1]),
            "Select unique pages in ascending order"
        );
        Ok(pages)
    }
    pub fn text(&self, page: i32) -> Result<String> {
        self.0.text(page - 1)
    }
    pub fn raster(&self, page: i32) -> Result<image::DynamicImage> {
        let (w, h) = self.0.size(page - 1)?;
        let ratio = (2800. / w.max(h)).min(4.);
        view::bitmap(
            &self.0,
            page - 1,
            (w * ratio).round() as i32,
            (h * ratio).round() as i32,
        )
    }
}
pub struct Layer {
    doc: Document,
    pages: std::collections::BTreeMap<u32, ObjectId>,
    font: ObjectId,
}
pub struct Word {
    pub value: String,
    pub corners: [[f32; 2]; 3],
}
impl Layer {
    pub fn open(path: &Path, pages: Option<&Pages>, ctx: &JobContext) -> Result<Self> {
        let image;
        let (source, count) = if let Some(p) = pages {
            ensure!(
                !p.0.encrypted() && !p.0.signed()?,
                "Signed or secured PDF. Export text instead."
            );
            (path, p.0.count() as usize)
        } else {
            image = tempfile::NamedTempFile::new()?;
            structure::images(
                &Edit {
                    paper: "original".into(),
                    margin: 0,
                    ..Default::default()
                },
                path,
                image.path(),
                ctx,
            )?;
            (image.path(), 1)
        };
        let mut opts = lopdf::LoadOptions::with_password("");
        opts.max_decompressed_size = Some(64 * 1024 * 1024);
        let mut doc = Document::load_with_options(source, opts)?;
        let pages = doc.get_pages();
        ensure!(
            !doc.is_encrypted() && pages.len() == count,
            "Unsafe PDF structure"
        );
        let font=doc.add_object(dictionary!{"Type"=>"Font","Subtype"=>"Type1","BaseFont"=>"Courier","Encoding"=>"WinAnsiEncoding"});
        Ok(Self { doc, pages, font })
    }
    pub fn add(&mut self, page: i32, words: Vec<Word>) -> Result<()> {
        if words.is_empty() {
            return Ok(());
        }
        let id = *self.pages.get(&(page as u32)).context("Missing PDF page")?;
        let d = &mut self.doc;
        let [l, b, r, t] = page_box(d, id)?;
        let angle = inherited(d, id, b"Rotate")
            .ok()
            .and_then(|o| o.as_i64().ok())
            .unwrap_or(0)
            .rem_euclid(360);
        ensure!(angle % 90 == 0 && r > l && t > b, "Invalid page geometry");
        let point = |[x, y]: [f32; 2]| {
            let (u, v) = match angle {
                90 => (y, x),
                180 => (1. - x, y),
                270 => (1. - y, 1. - x),
                _ => (x, 1. - y),
            };
            (l + u * (r - l), b + v * (t - b))
        };
        let mut res = inherited(d, id, b"Resources")
            .and_then(|o| Ok(o.as_dict()?.clone()))
            .unwrap_or_default();
        let key = bind(d, &mut res, "Font", self.font);
        let mut stream = format!("q BT /{key} 1 Tf 3 Tr\n");
        use std::fmt::Write;
        for Word { value, corners } in words {
            let (x, y) = point(corners[0]);
            let (end_x, end_y) = point(corners[1]);
            let (top_x, top_y) = point(corners[2]);
            let text: Vec<u8> = value
                .chars()
                .map(|c| match c {
                    '’' | '‘' => 39,
                    '“' | '”' => 34,
                    '–' | '—' => 45,
                    _ => u8::try_from(c).unwrap_or(b'?'),
                })
                .collect();
            let advance = 0.6 * text.len().max(1) as f32;
            let (a, b, c, d) = (
                (end_x - x) / advance,
                (end_y - y) / advance,
                (top_x - x) / 0.8,
                (top_y - y) / 0.8,
            );
            write!(
                stream,
                "{a:.5} {b:.5} {c:.5} {d:.5} {:.5} {:.5} Tm <",
                x + c * 0.16,
                y + d * 0.16
            )?;
            for ch in text {
                write!(stream, "{ch:02X}")?;
            }
            stream.push_str("> Tj\n");
        }
        stream.push_str("ET Q\n");
        // Prepend an isolated graphics state, preserving all original streams.
        let content = d.add_object(lopdf::Stream::new(dictionary! {}, stream.into_bytes()));
        let mut contents = vec![Object::Reference(content)];
        contents.extend(d.get_page_contents(id).into_iter().map(Object::Reference));
        let page = d.get_dictionary_mut(id)?;
        page.set("Resources", res);
        page.set("Contents", contents);
        Ok(())
    }
    pub fn save(mut self, stage: &mut tempfile::NamedTempFile) -> Result<()> {
        self.doc.save_to(stage)?;
        Ok(())
    }
}
