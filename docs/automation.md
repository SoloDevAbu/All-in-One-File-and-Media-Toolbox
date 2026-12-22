# Batch Processing and Workflow Builder

Open **Automation** in the sidebar, search by workspace name, or press Ctrl/Command + Shift + B for Batch Processing. Ctrl/Command + Shift + Q opens the global queue. Jobs continue while you change workspaces.

## Running a batch

1. Drop files or folders or choose Add folder. Folder discovery includes subfolders. Up to 16,384 files can be active. Set type, extensions (comma or space separated) and minimum or maximum size in MiB. Select all applies to visible files only. Hidden files retain their checkboxes but are excluded from this run.
2. Use the operation selector for the first step. Add another step, duplicate it, drag the handle or use the arrows to change order. The Batch and Workflow tabs share the recipe. Switching tabs resets the input filters. Check the selected count before running.
3. Choose a destination or leave it next to the input. Use `{name}` for the staged filename stem and `{n}` for numbering from 1. Preserve folders uses the relative parents granted during folder discovery. Conflicts get a numbered alternative. Grouped jobs use the first input as the naming and destination anchor.
4. Review format hints and any incompatible step. **Run batch** or Ctrl/Command + Enter with focus in the builder submits to the desktop queue. The browser preview edits recipes but cannot process files. Preflight checks file extensions and settings. Actual decoders enforce signatures, stream availability, limits and permissions. Unsupported combinations, locked or signed documents and failed exports are reported by the job.
5. Drag a queued job onto another or use Prioritize. The newest job is displayed first, the oldest is scheduled first. Pause blocks new dispatch. Active jobs finish unless cancelled. Cancel stops the current step and discards its unpublished work. Review failed batch loads failed inputs from a workflow group for review. Leave review to return to all files. The stop-on-error policy blocks subsequent tasks in the same run. Already running siblings can finish. Serial ETA uses mean elapsed worker time. It is approximate for parallel and mixed workloads.

## Compatible steps

| Step | Behavior |
| --- | --- |
| Image | Resize, compression, conversion, rotation and flip share one image recipe. Choose PNG, JPEG, WebP, AVIF, TIFF, BMP or ICO. Clear immediately after an image export that already drops metadata is folded into that export. |
| Media | Export video, audio, frames or GIF. Select dimensions, quality, timing, segmentation and merge. Use the text watermark field for this run. Configure compression, watermark and MP4 in one step for a single encoding pass. Media merge follows selection order and existing limits. |
| Document | Use the existing Office, text, spreadsheet and slide adapters. The source/output matrix and optional local LibreOffice requirement still apply. |
| PDF | Compress, merge, split, extract, rasterize, assemble images, extract embedded files, text or information. The full PDF studio remains necessary for passwords, signature acknowledgement and manual page maps. |
| Archive | Group inputs for ZIP, TAR, TAR.GZ and 7z. GZIP compresses one file per job. Extract detects the container. Limit expanded size in MiB. Use Filter outputs with space-separated extensions before an image step on mixed archives. |
| Rename copies | Apply a filename template to private copies. Original names never change. Use Bulk File Renamer for confirmed in-place transactions and its independent recovery journal. |
| Metadata | Clear supported fields, remove GPS or personal tags or write JSON. Inspect results for residual information. No private field values are serialized into presets. |
| Vision | English OCR with page ranges and preprocessing, including searchable PDF. Transparent PNG/WebP background removal supports smoothing and feathering. Quality packs require local installation. Use the original studios for clipboard, region, brush, backdrop and transcript edits. |
| Reports | File information and checksums produce JSON or text files. |

A merge or archive step creates a single transaction for its input set. Other inputs normally run independently. Intermediate outputs stay inside a private folder on the destination volume. Multi-file results publish together in a new folder. Expanded lists are bounded to 16,384 files. Leave enough space for consecutive stages. A new batch cannot modify originals or silently replace an existing destination.

## Presets and history

Save a tool's portable settings, or save up to 12 ordered steps in the builder. The library supports 500 presets including the built-ins. Apply loads settings into the builder for the current selection. Use Update to rename or edit, Save copy to duplicate, or the star for favorites. Restore built-ins replaces only built-in IDs. A preset contains versioned JSON, a name, output naming and folder policy, error policy and step configuration. Only version 1 is supported. Unknown fields and incompatible versions are rejected. Paths, permissions, private metadata, credentials, watermarks and source data are excluded. Choose a new JSON filename for desktop export. Never put private information in a preset name or template.

History is local to this WebView profile. Search whole words or extensions, select a status, reverse the sort order or show a batch. Reuse loads supported settings into Workflow Builder. Select the inputs again if needed. A grouped result has a single history entry anchored to its first source. The output path and input names can be private. Clearing records never deletes files or presets. History off stops recording future activity. Clear history separately to erase old rows. The default cap is 100,000, with lower 10,000 and 1,000 options. Entries are not encrypted separately from the user profile. WebView quota, private mode and profile resets can limit persistence.

## Recovery

Open Batch Processing after an interruption. Review the pending files, reselect the same inputs with their original folder layout and destination, and supply any session watermark again. Only unchanged files are eligible. Publication intent is recorded before the final move. Files that may already have been published are excluded even if the process stopped between those two operations. Inspect the destination before starting a new run. Discard removes the checkpoint only. Resumption cleans matching unfinished work directories for pending inputs. A crash after publication, a missing marker or a discarded checkpoint can leave an orphan. Inspect hidden `.toolbox-` directories before manual cleanup. Never delete a directory belonging to an active job.

Recovery is for submitted Batch Processing and Workflow Builder runs. It resumes at the eligible job boundary and may repeat private intermediate steps. It never reruns in-place changes. The separate Bulk File Renamer journal still governs undo and rollback. Temporary checkpoints remain necessary even with history turned off. They contain file identities, paths and portable settings until normal completion or discard.

## Native workspace screenshots

[Batch Processing](images/batch.png) · [Workflow Builder](images/workflow.png) · [Preset Library](images/presets.png) · [History](images/history.png)
