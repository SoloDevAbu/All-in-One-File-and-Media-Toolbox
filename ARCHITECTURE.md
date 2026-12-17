# Architecture

## Trust boundary

The React catalog advertises file information, checksums and four image workspaces. Future category cards are inert. Rust handles the native dialog and drop events. Only regular files admitted in this process may be previewed or submitted. The window receives event subscribe/unsubscribe permissions. It has no general filesystem, shell, network or external navigation plugin. The packaged CSP permits local assets, inline styling, data previews and Tauri IPC.

Removing files releases selection grants. A bounded record of the last 16,384 failed or cancelled job IDs and paths permits session retries without overwrite after selection changes. Paths identify files by name, not an immutable snapshot of bytes. Use trusted local directories. Selection rejects final symlinks and validates canonical paths again during processing. A storage provider can synchronize a folder independently of the application.

## Data flow

1. Native selection or drop starts discovery. React pulls up to 256 entries per request. Rust checks metadata on blocking workers. It checks file signatures and distinguishes extension guesses. Preview requests use a separate serialized blocking decoder. Neither full input buffers nor full resolution images travel through IPC.
2. App.tsx sends paths and typed Options. The submit command checks admission, batch limits and destination. queue::Queue holds a FIFO backlog, a running set and per-job cancellation flags. It reuses up to four blocking workers during a batch. The user preference defaults to two. CPU capacity and available memory further limit work. Reducing capacity lets existing jobs finish before dispatching more.
3. processing::registry resolves a tagged Operation to a Processor. Implementations receive a path, a JobContext and an optional staging handle. The engine coalesces snapshots by job ID and wakes the webview when a previously empty buffer gains updates. The webview pulls pages of up to 256 and notifies subscribers once per page. Digests report byte progress, image codecs report stages. Terminal events carry output details or errors. JSON status logs omit paths and content.
4. Files are staged in the selected directory so publication stays on the same filesystem. Default publication reserves a free name without clobbering. When explicitly enabled, single-file operations can replace a matching regular file except protected originals. Batch submissions and retries use collision numbering. Errors and cooperative cancellation drop the temporary file. Once final publication begins, successful output takes precedence over a late cancellation.
5. Versioned local storage keys hold preferences and the last 50 finished job records, including paths, errors and results. Clear history removes those records from the UI store. Rust persists the chosen destination separately via temporary-file replacement. Active jobs are session-only. Closing a busy window prompts users to finish or cancel work.

## Image pipeline

The dashboard, sidebar and search load the same editor on demand. React owns the selection, viewport, draft drag rectangle and a 50-step undo history. The filmstrip virtualizes columns. All four entry points submit a typed `Operation::Image` with a shared recipe. The earlier `Convert` adapter stays available to the original regression workloads. Folder selection uses a paged walk without following symlinks. Rust records the relative parent alongside the selection grant and supplies the batch index itself. Neither field is deserialized from the webview. Creation validates each nested folder before continuing. Retries retain the relative parent and sequence.

- **Decode** validates the file and header, checks for animation and additional images, bounds dimensions, applies orientation and optionally reads metadata. SVG parsing disables resource loading and rejects unsupported constructs. AVIF uses one decoder thread. No external processes are launched.
- **Geometry** works in oriented source pixels. Crop precedes flips, rotation, resize and matte. Quarter turns use integer pixel operations. Other angles use premultiplied bicubic rendering to an expanded canvas. The resizer uses alpha-aware Lanczos3 with CPU dispatch. Dimensions are checked before allocation.
- **Encode** uses one final frame. Size targeting tries the quality ceiling, then at most seven further encodes with a bounded binary search. Codec sizes can be nonmonotonic. The best observed fitting trial wins. Lossless settings never fall back to lossy. Cancel flags are checked between stages and trials. Output bytes travel directly to the queue's staging file. Only job summaries, paths and byte counts return to React.
- **Preview** serializes blocking work with thumbnail decoding. The cache holds one oriented proxy keyed by path, length and modification time. A 180 ms debounce, cancellation flag and request sequence drop obsolete work and stale results. Proxies have an initial long side up to 896 px. Lossy AVIF previews use up to 224 px to bound encoding latency. Original and result previews can be compared locally. Exact measurement discards the full encode after counting bytes. The browser-only preview displays a local source object URL and disables desktop processing.

## Adding an adapter

Extend Operation and its exhaustive registry, then implement Processor and register the corresponding tool in src/catalog.ts. Validate options before scheduling. Check cancellation between bounded work units and return errors to the engine. For a future external codec, use a fixed trusted executable, typed arguments and explicit process lifecycle management. Keep final output publication inside the engine. Add malformed-input, progress, cancellation, collision, round-trip and native tests before activating a card.

Follow [the performance rules](PERFORMANCE.md) and extend the workload driver and native suite for every new adapter.

No external media, OCR, document or inference engines ship in this phase.
