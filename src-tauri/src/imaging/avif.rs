//! Decode AVIF via the same dav1d library as video. Keep container policy in Rust.
use super::bounds;
use anyhow::{ensure, Context, Result};
use image::{imageops, RgbaImage};
use libloading::Library;
use std::sync::OnceLock;
type Decode = unsafe extern "C" fn(*const u8, usize, *mut u8, usize, *mut u32, u32) -> i32;

fn library() -> Result<&'static Library> {
    static LIB: OnceLock<Result<Library, String>> = OnceLock::new();
    LIB.get_or_init(|| {
        let path =
            crate::media::runner::runtime().join(libloading::library_filename("toolbox_avif"));
        // SAFETY: Only load the packaged adapter by absolute path. Resolve DLLs
        // next to it or in System32, never in the working directory or on PATH.
        #[cfg(windows)]
        let result = unsafe {
            use libloading::os::windows::{
                Library as Native, LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR, LOAD_LIBRARY_SEARCH_SYSTEM32,
            };
            Native::load_with_flags(
                path,
                LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_SYSTEM32,
            )
            .map(Library::from)
        };
        #[cfg(not(windows))]
        let result = unsafe { Library::new(path) };
        result.map_err(|err| format!("AVIF decoder unavailable: {err}"))
    })
    .as_ref()
    .map_err(|msg| anyhow::anyhow!("{msg}"))
}

pub(super) fn decode(bytes: &[u8], width: u32, height: u32, limit: u32) -> Result<RgbaImage> {
    bounds(width, height)?;
    // Retain the previous 320 MiB / three RGBA buffers policy.
    let limit = limit.min(320 * 1024 * 1024 / 12);
    ensure!(width * height <= limit, "AVIF exceeds pixel limit");
    let mut rgba = vec![0u8; (width * height * 4) as usize];
    let mut layout = [0u32; 4];
    // SAFETY: The ABI in scripts/avif.c borrows the input for this call only.
    // It checks capacity before writing RGBA and returns exactly four u32s.
    let ok = unsafe {
        let decode = library()?.get::<Decode>(b"toolbox_avif_decode\0")?;
        decode(
            bytes.as_ptr(),
            bytes.len(),
            rgba.as_mut_ptr(),
            rgba.len(),
            layout.as_mut_ptr(),
            limit,
        )
    };
    ensure!(ok == 1, "Invalid or unsupported AVIF data");
    let [w, h, angle, mirror] = layout;
    let image = RgbaImage::from_raw(w, h, rgba).context("Invalid AVIF dimensions")?;
    let mut image = match angle {
        1 => imageops::rotate270(&image),
        2 => imageops::rotate180(&image),
        3 => imageops::rotate90(&image),
        _ => image,
    };
    match mirror {
        1 => imageops::flip_vertical_in_place(&mut image),
        2 => imageops::flip_horizontal_in_place(&mut image),
        _ => {}
    }
    ensure!(
        image.dimensions() == (width, height),
        "AVIF dimensions changed during decode"
    );
    Ok(image)
}
