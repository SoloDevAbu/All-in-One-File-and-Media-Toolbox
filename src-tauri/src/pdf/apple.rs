//! macOS PDFKit/Core Graphics. All native calls are synchronous on the worker
//! that created the reader. No document handle is Send or Sync.
use super::*;
use image::{DynamicImage, RgbaImage};
use std::{
    collections::BTreeMap,
    ffi::{c_char, c_void, CStr, CString},
    ptr::NonNull,
};

type Handle = *mut c_void;
extern "C" {
    fn tb_pdf_open(path: *const c_char, password: *const u8, length: usize) -> Handle;
    fn tb_pdf_release(doc: Handle);
    fn tb_pdf_count(doc: Handle) -> i32;
    fn tb_pdf_signed(doc: Handle) -> bool;
    fn tb_pdf_encrypted(doc: Handle) -> bool;
    fn tb_pdf_size(doc: Handle, index: i32, width: *mut f64, height: *mut f64) -> bool;
    fn tb_pdf_string(doc: Handle, index: i32, key: *const c_char) -> *mut c_char;
    fn tb_pdf_free(s: *mut c_char);
    fn tb_pdf_draw(doc: Handle, index: i32, pixels: *mut u8, width: i32, height: i32) -> bool;
    fn tb_pdf_image(
        bytes: *const u8,
        length: usize,
        pixels: *mut u8,
        width: i32,
        height: i32,
    ) -> bool;
}

pub(super) struct Reader(NonNull<c_void>);
impl Drop for Reader {
    fn drop(&mut self) {
        // One release for each retained handle from open.
        unsafe { tb_pdf_release(self.handle()) }
    }
}

fn filename(path: &Path) -> Result<CString> {
    Ok(CString::new(path.to_str().context("Invalid PDF path")?)?)
}
impl Reader {
    fn handle(&self) -> Handle {
        self.0.as_ptr()
    }
    pub fn load(path: &Path, password: &str) -> Result<Self> {
        let path = filename(path)?;
        // Neither borrowed buffer escapes this call. The bridge owns the returned document.
        let ptr = unsafe { tb_pdf_open(path.as_ptr(), password.as_ptr(), password.len()) };
        Ok(Self(NonNull::new(ptr).context(
            "Cannot open PDF. Check its password and file integrity.",
        )?))
    }
    pub fn count(&self) -> i32 {
        unsafe { tb_pdf_count(self.handle()) }
    }
    pub fn signed(&self) -> Result<bool> {
        Ok(unsafe { tb_pdf_signed(self.handle()) })
    }
    pub fn encrypted(&self) -> bool {
        unsafe { tb_pdf_encrypted(self.handle()) }
    }
    pub fn size(&self, index: i32) -> Result<(f32, f32)> {
        let (mut w, mut h) = (0., 0.);
        ensure!(
            (0..self.count()).contains(&index)
                && unsafe { tb_pdf_size(self.handle(), index, &mut w, &mut h) }
                && w.is_finite()
                && h.is_finite()
                && w > 0.
                && h > 0.,
            "Invalid PDF page"
        );
        Ok((w as f32, h as f32))
    }
    fn string(&self, index: i32, key: Option<&CStr>) -> Result<String> {
        // The bridge returns an owned NUL-terminated copy or NULL on failure.
        unsafe {
            let value = tb_pdf_string(
                self.handle(),
                index,
                key.map_or(std::ptr::null(), CStr::as_ptr),
            );
            ensure!(
                !value.is_null(),
                "Cannot read PDF text or text exceeds limits"
            );
            let text = CStr::from_ptr(value).to_string_lossy().into_owned();
            tb_pdf_free(value);
            Ok(text)
        }
    }
    pub fn text(&self, index: i32) -> Result<String> {
        self.string(index, None)
    }
    pub fn metadata(&self) -> Result<BTreeMap<String, String>> {
        let mut result = BTreeMap::new();
        for key in [
            "Title",
            "Author",
            "Subject",
            "Keywords",
            "Creator",
            "Producer",
            "CreationDate",
            "ModDate",
        ] {
            let value = self.string(0, Some(&CString::new(key)?))?;
            if !value.is_empty() {
                let name = if key == "ModDate" {
                    "ModificationDate"
                } else {
                    key
                };
                result.insert(name.into(), value);
            }
        }
        Ok(result)
    }
    pub fn bitmap(&self, index: i32, width: i32, height: i32) -> Result<DynamicImage> {
        // view::bitmap checked dimensions. CGContext writes only width*height RGBA pixels.
        let mut img = RgbaImage::new(width as u32, height as u32);
        ensure!(
            unsafe { tb_pdf_draw(self.handle(), index, img.as_mut_ptr(), width, height) },
            "Unable to render PDF page"
        );
        Ok(img.into())
    }
}

pub(super) fn image(bytes: &[u8], width: i32, height: i32) -> Result<DynamicImage> {
    // embedded::extract checks the same pixel and axis bounds as page rendering.
    let mut img = RgbaImage::new(width as u32, height as u32);
    ensure!(
        unsafe { tb_pdf_image(bytes.as_ptr(), bytes.len(), img.as_mut_ptr(), width, height) },
        "Unable to decode embedded image"
    );
    Ok(img.into())
}
