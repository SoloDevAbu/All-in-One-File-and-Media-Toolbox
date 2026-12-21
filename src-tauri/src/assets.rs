//! The desktop bundle uses the same zlib decoder as PNG and PDF. HTML goes
//! through Tauri's normal nonce and CSP hash handling without transformation.
use std::{borrow::Cow, io::Read};
use tauri::{
    utils::assets::{AssetKey, AssetsIter, CspHash, EmbeddedAssets},
    Assets, Context, Wry,
};

struct Packed(Box<dyn Assets<Wry>>);

fn decode<'a>(key: &str, bytes: Cow<'a, [u8]>) -> Option<Cow<'a, [u8]>> {
    if !key.ends_with(".js") && !key.ends_with(".css") {
        return Some(bytes);
    }
    let len = u32::from_le_bytes(bytes.get(..4)?.try_into().ok()?) as usize;
    if len > 8 * 1024 * 1024 {
        return None;
    }
    let mut decoded = Vec::with_capacity(len);
    flate2::read::ZlibDecoder::new(&bytes[4..])
        .take(len as u64 + 1)
        .read_to_end(&mut decoded)
        .ok()?;
    (decoded.len() == len).then_some(Cow::Owned(decoded))
}
impl Assets<Wry> for Packed {
    fn get(&self, key: &AssetKey) -> Option<Cow<'_, [u8]>> {
        decode(key.as_ref(), self.0.get(key)?)
    }
    fn iter(&self) -> Box<AssetsIter<'_>> {
        Box::new(self.0.iter().filter_map(|(key, bytes)| {
            let data = decode(&key, bytes)?;
            Some((key, data))
        }))
    }
    fn csp_hashes(&self, html_path: &AssetKey) -> Box<dyn Iterator<Item = CspHash<'_>> + '_> {
        self.0.csp_hashes(html_path)
    }
}
pub fn install(context: &mut Context<Wry>) {
    // Match the platform switch in vite.config.ts. The DMG handles compression.
    if cfg!(target_os = "macos") {
        return;
    }
    let empty = EmbeddedAssets::new(Default::default(), &[], Default::default());
    let original = context.set_assets(Box::new(empty));
    context.set_assets(Box::new(Packed(original)));
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bounded_text_assets_only() {
        use flate2::{write::ZlibEncoder, Compression};
        use std::io::Write;
        let source = b"export const name='Archive'";
        let mut bytes = (source.len() as u32).to_le_bytes().to_vec();
        let mut stream = ZlibEncoder::new(&mut bytes, Compression::default());
        stream.write_all(source).unwrap();
        stream.finish().unwrap();
        assert_eq!(
            decode("app.js", Cow::Borrowed(&bytes)).unwrap().as_ref(),
            source
        );
        bytes[0] = 1;
        assert!(decode("app.css", Cow::Borrowed(&bytes)).is_none());
        assert!(decode("app.js", Cow::Borrowed(&[255; 4])).is_none());
        assert_eq!(
            decode("index.html", Cow::Borrowed(&bytes))
                .unwrap()
                .as_ref(),
            bytes
        );
    }
}
