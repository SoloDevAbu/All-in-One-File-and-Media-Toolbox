//! Apple PDFKit has no raw image API. Isolate each directly painted XObject
//! on a single page at its native pixel dimensions. Core Graphics then handles
//! PDF filters, color spaces and transparency without rasterizing the source page.
use super::*;
use lopdf::{content::Content, dictionary, Document, Object, ObjectId, Stream};

pub(super) struct Source {
    pub(super) doc: Document,
    pub(super) pages: Vec<ObjectId>,
}

impl Source {
    pub fn load(path: &Path, password: &str) -> Result<Self> {
        let mut opts = lopdf::LoadOptions::with_password(password);
        opts.max_decompressed_size = Some(64 * 1024 * 1024);
        let doc = Document::load_with_options(path, opts).context("Cannot import PDF objects")?;
        ensure!(!doc.is_encrypted(), "Cannot read locked PDF objects");
        let pages = doc.get_pages().into_values().collect();
        Ok(Self { doc, pages })
    }
    pub(super) fn dependencies(
        &self,
        part: &mut Document,
        pages: &std::collections::HashMap<ObjectId, ObjectId>,
    ) -> Result<()> {
        for depth in 0..=64 {
            let refs = part.traverse_objects(|obj| {
                if let Object::Reference(id) = obj {
                    if let Some(copy) = pages.get(id) {
                        *id = *copy;
                    } else if id.0 <= self.doc.max_id
                        && self
                            .doc
                            .get_object(*id)
                            .ok()
                            .and_then(|v| v.type_name().ok())
                            .is_some_and(|v| matches!(v, b"Page" | b"Pages" | b"Catalog"))
                    {
                        *obj = Object::Null;
                    }
                }
            });
            let mut done = true;
            for next in refs {
                if let std::collections::btree_map::Entry::Vacant(slot) = part.objects.entry(next) {
                    ensure!(depth < 64, "PDF resource nesting exceeds limit");
                    slot.insert(self.doc.get_object(next)?.clone());
                    done = false;
                }
            }
            if done {
                break;
            }
        }
        Ok(())
    }
    pub fn extract(
        &self,
        index: i32,
        mut write: impl FnMut(&[u8], i32, i32) -> Result<()>,
    ) -> Result<()> {
        let page = *self.pages.get(index as usize).context("Invalid PDF page")?;
        let (direct, refs) = self.doc.get_page_resources(page)?;
        let resources = match direct {
            Some(v) => v,
            None => match refs.first() {
                Some(id) => self.doc.get_dictionary(*id)?,
                None => return Ok(()),
            },
        };
        let Ok(objects) = self.doc.get_dict_in_dict(resources, b"XObject") else {
            return Ok(());
        };
        let contents = self
            .doc
            .get_page_content_with_limit(page, 64 * 1024 * 1024)?;
        for op in Content::decode_iter(&contents) {
            let op = op?;
            if op.operator != "Do" {
                continue;
            }
            let name = op
                .operands
                .first()
                .context("Missing XObject name")?
                .as_name()?;
            let id = objects.get(name)?.as_reference()?;
            let dict = &self.doc.get_object(id)?.as_stream()?.dict;
            if dict.get(b"Subtype")?.as_name()? != b"Image" {
                continue;
            }
            let w = dict.get_deref(b"Width", &self.doc)?.as_i64()?;
            let h = dict.get_deref(b"Height", &self.doc)?.as_i64()?;
            ensure!(
                (1..=16384).contains(&w) && (1..=16384).contains(&h) && w * h <= 36_000_000,
                "Embedded image exceeds limits"
            );
            let mut isolated = Document::with_version("1.7");
            // Reserve fresh IDs above the original object graph. Import only
            // references reachable from this image, including soft masks.
            ensure!(self.doc.max_id < u32::MAX - 8, "Invalid PDF object numbers");
            isolated.max_id = self.doc.max_id;
            let parent = isolated.new_object_id();
            let mut res = dictionary! {"XObject"=>dictionary!{"Photo"=>id}};
            if let Ok(spaces) = resources.get(b"ColorSpace") {
                res.set("ColorSpace", spaces.clone());
            }
            let stream = isolated.add_object(Stream::new(
                dictionary! {},
                format!("q {w} 0 0 {h} 0 0 cm /Photo Do Q").into_bytes(),
            ));
            let child=isolated.add_object(dictionary!{"Type"=>"Page","Parent"=>parent,"MediaBox"=>vec![0.into(),0.into(),w.into(),h.into()],"Resources"=>res,"Contents"=>stream});
            isolated.objects.insert(
                parent,
                dictionary! {"Type"=>"Pages","Count"=>1,"Kids"=>vec![child.into()]}.into(),
            );
            let root = isolated.add_object(dictionary! {"Type"=>"Catalog","Pages"=>parent});
            isolated.trailer.set("Root", root);
            self.dependencies(&mut isolated, &Default::default())?;
            isolated.renumber_objects();
            let mut bytes = Vec::new();
            isolated.save_to(&mut bytes)?;
            write(&bytes, w as i32, h as i32)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn extract_painted_images_with_original_dimensions() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let src = dir.path().canonicalize()?.join("photo.png");
        image::RgbImage::from_pixel(40, 20, image::Rgb([55, 82, 123])).save(&src)?;
        let album = src.with_extension("pdf");
        let ctx = JobContext {
            cancel: &std::sync::atomic::AtomicBool::new(false),
            progress: &|_| {},
        };
        structure::images(&Edit::default(), &src, &album, &ctx)?;
        let images = Source::load(&album, "")?;
        let mut count = 0;
        images.extract(0, |data, w, h| {
            assert_eq!((w, h), (40, 20));
            let page = src.with_file_name("isolated.pdf");
            std::fs::write(&page, data)?;
            let doc = open(&page, "")?;
            assert_eq!(doc.size(0)?, (40., 20.));
            assert_eq!(
                doc.bitmap(0, w, h)?.to_rgb8().get_pixel(10, 10).0,
                [55, 82, 123]
            );
            count += 1;
            Ok(())
        })?;
        assert_eq!(count, 1);
        Ok(())
    }
}
