# Offline vision

Open **OCR & AI Tools** or search for **Text Recognition** or **Background Remover**. Both use the desktop file list, folder discovery and queue. Select a destination to keep outputs together. Exports always keep originals and resolve conflicts with new names.

## Text Recognition

Add a screenshot, static image or unlocked PDF. You can also paste a PNG screenshot with Ctrl or Command + V. Choose an output folder for pasted images. The temporary source is removed on deselection from the file list or normal exit. Keep it in the list until processing finishes. The app accepts up to eight pastes of 16 MiB each.

Drag to read a region, or choose Full page. Use the thumbnail strip to inspect a page. The page range controls which pages are processed, for example `1-3,5`. The same relative crop applies to each. Straightening and automatic orientation are enabled by default. Noise filtering may remove fine punctuation. Check low-confidence words manually.

**Recognize text** opens an editable preview of the focused file. Search, copy or export to TXT, Markdown, JSON or editable DOCX paragraphs. The preview allows 256 KiB of text. For larger documents export directly, up to 16 MiB of text per input. Direct JSON includes page numbers, mean word confidence and rotation. Edits create a single transcript without scores and apply only to the focused file. Layout, typefaces and tables are not reconstructed.

**Searchable PDF** keeps all original pages and adds positioned invisible words to scans in the requested range. It uses fresh recognition geometry, so text edits do not affect the layer. Already searchable pages are preserved, even when only part of a page contains text. Use a region with a text export to read the scanned part. The existing image-to-PDF adapter accepts JPG, PNG and WebP. Signed and protected documents cannot receive new text layers. Export text separately for signed files. Check spelling, layout and selection order before relying on OCR. English only. Handwriting and complex layouts may give poor results.

## Background Remover

Choose a still image. Click **Remove background** for a local preview. Compare the source with the result, zoom or pan, and use Erase and Restore to paint on the mask. Undo, redo and reset affect brush strokes. Mask adjustment shifts coverage, smoothing modifies the boundary and feathering softens it. Choose transparent, solid, blurred or another added image. A replacement image is cropped to fill and excluded from the batch.

Export a lossless PNG or WebP at the original oriented pixel dimensions, within the existing static image limits of 36 megapixels, 16,384 per side and 64 MiB encoded. Source alpha limits the restored foreground. Preview pixels are reduced, so inspect fine detail at export resolution. This is general salient-object segmentation. Hair, glass, shadows, multiple subjects and similar foreground and background colors can require manual correction. Shared settings apply to selected inputs. Manual strokes apply only to the focused input.

## Optional packs

No network request is made by the app. In **Manage local models**, install the matching raw file from trusted local storage. Verify the SHA-256 shown against the [compiled manifest](../src-tauri/src/vision/models.rs). Only these exact files are accepted, regardless of their local name.

- [English best](https://github.com/tesseract-ocr/tessdata_best/blob/main/eng.traineddata) uses more memory and can help with difficult text.
- [Full U²-Net](https://github.com/danielgatis/rembg/releases/tag/v0.0.0) uses the u2net.onnx conversion. It may be less accurate on some subjects.

Select Quality after installation. Remove an optional pack to free space. The standard pair remains bundled. An in-flight batch can finish with already loaded weights. Software upgrades are required to change the trusted set. See [redistribution notes](../DEPENDENCIES.md).
