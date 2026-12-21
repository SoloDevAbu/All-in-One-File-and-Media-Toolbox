# Working with local files

Choose files with Ctrl/Cmd+O or a recursive folder with Ctrl/Cmd+Shift+O. Drop files or folders to append them. Folder selection includes regular files, without empty directories or link targets. A dropped folder includes its own name. The folder picker uses paths relative to the selected root. Deselect files to exclude them. Ctrl/Cmd+F focuses the workspace search where available. Progress and errors appear in Processing Queue. Reopen the relevant workspace to review grouped jobs and enter private settings again.

## Archives

| Container | Creation and reading | Password on creation |
| --- | --- | --- |
| ZIP / ZIP64 | Deflate levels 1–9, reads stored and deflated entries | AES-256, filenames visible |
| TAR | Regular files and directories, bounded GNU long names and common local PAX fields | None |
| TAR.GZ / TGZ | GZIP compressed TAR, levels 1–9 | None |
| GZIP | **One file** per creation. Concatenated members decode to one stream named from the outer stem. | None |
| 7z | LZMA2 levels 1–5, supported Rust decoder methods only | AES-256 and encrypted header |

Select one archive for Browse, Extract or Test. Search paths and select entries or parent folders. Empty selection extracts everything. Test reads through the data without exporting. TAR has no content checksum. Passing Test indicates readable structure and available checksum checks, never authenticity. Unsupported compression, split volumes, links, sparse records and special files are outside this profile. Use a password manager. Do not assume every operating system's built-in extractor supports AES.

Extraction always stages a new folder next to the destination. It checks all names and streamed bytes, including skipped entries. Default ceilings are 20,000 entries and 32,768 MiB, adjustable to 100,000 and 1,048,576 MiB. A separate expansion guard is 2,000 times the packed size plus 64 MiB. Additional decoder and index bounds apply. Highly repetitive legitimate data can hit these limits. Use a trusted local folder with sufficient free space. Files are never launched. Owners, modes, streams, timestamps and ACLs are not restored.

## Rename

1. Select inputs and order by name, reverse name or path. Deselect exclusions before numbering.
2. Stack and reorder up to 32 rules. Prefix, suffix, replacement, character removal, case, numbering, date, timestamp and template rules operate on the stem. Use the extension rule separately. The regex engine uses regex-lite syntax and capture replacements such as `$1`. Patterns and replacements are bounded.
3. Templates accept `{original}`, `{name}` (current stem), `{n}`, `{date}` and `{time}` (file modification time, UTC). Example `{date}-{n}-{name}`. Changing an extension leaves the file bytes unchanged.
4. Check the preview, search or show only conflicts. Resolve every error and review the count before confirming. The portable name policy conservatively rejects Windows device names, case and normalization conflicts even on case-sensitive volumes.
5. Undo in the rule editor reverses a rule change. **Undo last rename** restores the last committed batch. **Recover interrupted rename** uses the same journal after an interruption. A new transaction replaces the previous undo record. Keep application data and any hidden staging names intact during recovery. If a file changed, disappeared or is locked, stop and inspect the folder and journal before acting. The tool refuses ambiguous recovery.

The private application configuration folder holds `rename-v1.json` with absolute paths, file identities, lengths and modification times. It contains no file contents. Keep backups. Identity checks cannot detect an adversary restoring the same length and timestamp on the same file. Avoid concurrently changing directories, cloud sync conflicts and untrusted writable locations.

## Metadata

Select a file to inspect categories, search names and values, or export JSON. Compare the proposed fields before saving. One recipe applies to all checked inputs. Unsupported combinations fail individually. Review the per-file result and reopen a copy before sharing. JSON reports themselves may contain sensitive locations and names.

| Inputs | Inspect | Edit and clean on copies |
| --- | --- | --- |
| JPEG, PNG | Dimensions, orientation, ICC presence, readable EXIF including camera, lens, exposure and GPS, supported JPEG IPTC and XMP, text descriptors | XMP title, creator, description, rights, keywords, date and a decimal GPS pair. Cleanup rebuilds mapped metadata, preserves EXIF orientation, color profile and encoded pixels. |
| MP3, FLAC, MP4, M4A, MOV, MKV, WebM | FFprobe streams, codec and technical properties, container and stream tags | Title, description, artist, album, track, copyright and date where the muxer round-trips them. Stream copy only. |
| WAV, OGG, Opus | As above | Inspect and JSON only |
| PDF | Page count and supported Info fields | Title, subject, author and keywords via the existing PDF adapter. Protected or signed files cannot be edited here. |
| DOCX, PPTX, XLSX | Core and application properties | Title, description, author, keywords, creation timestamp with zone. Requires existing core properties and an unsigned package accepted by the document worker. |

Removal presets target mapped personal fields and, for pictures, GPS and camera information. Removing even one field may discard additional EXIF, IPTC, text, XMP, media or Office properties. Edits rebuild standard metadata and may flatten multilingual or repeated fields. PDF changes remove linked XMP. Technical tags can be regenerated. Inspection caps groups at 128 values of 1,024 characters each and the report at 512 KiB. Image metadata has an 8 MiB budget. Office inspection allows 256 MiB input, 10,000 parts and 1 MiB per properties part.

A reopened output must match mapped edits and removals before publication. Remaining groups are reported. This is **not a guarantee of anonymity**. Unmapped tags, thumbnails, proprietary data, comments, revisions, embedded files, content, filesystem metadata and filenames can still reveal information. No forensic erasure or full content redaction is attempted.
