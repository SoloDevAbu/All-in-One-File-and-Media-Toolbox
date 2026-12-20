//! Structural composition on Apple. Import the selected page dictionaries and
//! their reachable resources without round-tripping page content through PDFKit.
use super::*;
use embedded::Source;
use lopdf::{dictionary, Document, Object, ObjectId};
use std::collections::HashMap;

fn import(
    source: &Source,
    plan: &[(usize, &Page)],
    output: &mut Document,
    order: &mut [Object],
    parent: ObjectId,
    ctx: &JobContext,
) -> Result<()> {
    let doc = &source.doc;
    let mut part = Document::with_version("1.7");
    ensure!(
        doc.max_id <= u32::MAX - MAX_PAGES as u32,
        "Invalid PDF object numbers"
    );
    part.max_id = doc.max_id;
    let mut refs = Vec::<Object>::new();
    let mut originals = HashMap::new();
    for (_, entry) in plan {
        ensure!(
            !ctx.cancel.load(std::sync::atomic::Ordering::Relaxed),
            "Cancelled"
        );
        let id = *source
            .pages
            .get((entry.page - 1) as usize)
            .context("Source page no longer exists")?;
        let mut page = doc.get_dictionary(id)?.clone();
        page.remove(b"Parent");
        for key in ["Resources", "MediaBox", "CropBox"] {
            if !page.has(key.as_bytes()) {
                if let Ok(value) = structure::inherited(doc, id, key.as_bytes()) {
                    page.set(key, value.clone());
                }
            }
        }
        let base = structure::inherited(doc, id, b"Rotate")
            .and_then(|n| Ok(n.as_i64()?))
            .unwrap_or(0);
        page.set(
            "Rotate",
            (base.rem_euclid(360) + i64::from(entry.turn)) % 360,
        );
        let copy = part.add_object(page);
        originals.entry(id).or_insert(copy);
        refs.push(copy.into());
    }
    // Use a temporary root for lopdf traversal and ID remapping. Annotation
    // back-references must never pull an unselected page or the old tree in.
    part.trailer.set("Selected", refs);
    source.dependencies(&mut part, &originals)?;
    part.renumber_objects_with(output.max_id + 1);
    for ((slot, _), obj) in plan
        .iter()
        .zip(part.trailer.get(b"Selected")?.as_array()?.clone())
    {
        let id = obj.as_reference()?;
        part.get_dictionary_mut(id)?.set("Parent", parent);
        order[*slot] = id.into();
    }
    output.max_id = part.max_id;
    output.objects.append(&mut part.objects);
    Ok(())
}

pub(super) fn write(
    input: &Path,
    edit: &Edit,
    cached: Option<&Source>,
    pages: &[Page],
    ctx: &JobContext,
    out: &Path,
) -> Result<()> {
    let mut output = Document::with_version("1.7");
    let parent = output.new_object_id();
    let mut order = vec![Object::Null; pages.len()];
    let mut groups = vec![Vec::new(); edit.extra.len() + 1];
    for (slot, p) in pages.iter().enumerate() {
        if p.page == 0 {
            let (w, h) = edit.size();
            order[slot]=output.add_object(dictionary!{
                "Type"=>"Page","Parent"=>parent,"MediaBox"=>vec![0.into(),0.into(),w.into(),h.into()],
                "Resources"=>dictionary!{},"Rotate"=>i64::from(p.turn)
            }).into();
        } else {
            groups[p.file].push((slot, p));
        }
    }
    // Import one file at a time and keep the split source parsed across outputs.
    let mut done = 0;
    for (path, plan) in std::iter::once(input)
        .chain(edit.extra.iter().map(PathBuf::as_path))
        .zip(groups)
    {
        if plan.is_empty() {
            continue;
        }
        ctx.step(5 + (done * 85 / pages.len()) as u8)?;
        let loaded;
        let source = match cached {
            Some(source) => source,
            None => {
                loaded = Source::load(path, &edit.password.0)?;
                &loaded
            }
        };
        import(source, &plan, &mut output, &mut order, parent, ctx)?;
        done += plan.len();
    }
    ctx.step(90)?;
    output.objects.insert(
        parent,
        dictionary! {"Type"=>"Pages","Count"=>pages.len() as i64,"Kids"=>order}.into(),
    );
    let root = output.add_object(dictionary! {"Type"=>"Catalog","Pages"=>parent});
    output.trailer.set("Root", root);
    output.save(out)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn compose_independent_rotations_order_and_blanks() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let root = dir.path().canonicalize()?;
        let (a, b, out) = (root.join("a.pdf"), root.join("b.pdf"), root.join("out.pdf"));
        fixture(&a, 4)?;
        fixture(&b, 2)?;
        let edit = Edit {
            extra: vec![b],
            ..Default::default()
        };
        let plan = [(0, 4, 90), (1, 2, 0), (0, 0, 0), (0, 4, 0)].map(|(file, page, turn)| Page {
            file,
            page,
            turn,
        });
        let ctx = JobContext {
            cancel: &std::sync::atomic::AtomicBool::new(false),
            progress: &|_| {},
        };
        write(&a, &edit, None, &plan, &ctx, &out)?;
        assert_eq!(search(&out, "", "Toolbox / 4", 1)?, [1, 4]);
        assert_eq!(search(&out, "", "Toolbox / 2", 1)?, [2]);
        assert!(search(&out, "", "Toolbox / 3", 1)?.is_empty());
        let doc = open(&out, "")?;
        assert_eq!(doc.size(0)?, (792., 612.));
        assert_eq!(doc.size(2)?, (595., 842.));
        assert_eq!(doc.size(3)?, (612., 792.));
        Ok(())
    }
}
