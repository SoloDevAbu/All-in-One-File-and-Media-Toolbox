# Document tools

Use the desktop app. Choose files or a folder, then select files of a single input format. Input type comes from the extension, followed by content checks in the reader. Click a file in the strip to focus it. Changing focus resets the settings. Preview shows extracted content, which can differ from print layout. Search filters paragraphs or rows and Copy view copies the displayed block of up to 80 results to the system clipboard. Longer cells or rows and columns after the first 24 may be shortened in the view. Export uses the full selection, independent of the search.

The base package includes a small offline worker. For print layout and legacy formats, install the [official LibreOffice desktop distribution](https://www.libreoffice.org/download/download-libreoffice/) separately. Its offline installer can be transferred to a disconnected computer. Keep the standard location in Program Files on Windows or Applications on macOS, with Writer and Impress installed. Reopen the tool after installation. No Microsoft Office, service, account, configuration or PATH changes are needed. The application never downloads an engine.

| Input | Included outputs | Additional outputs with LibreOffice |
| --- | --- | --- |
| DOCX | Text, Markdown, JSON, table rows and embedded raster images | PDF |
| ODT | Same extraction | DOCX, PDF |
| DOC, RTF | Requires the optional component | DOCX, PDF and Word extraction |
| TXT | DOCX, Markdown, JSON | PDF |
| Markdown | HTML, TXT, DOCX, JSON | PDF |
| HTML | TXT, Markdown, DOCX, JSON | PDF |
| Searchable PDF | Editable text DOCX, TXT, Markdown, JSON | — |
| PPTX, ODP | TXT, Markdown, JSON, table rows, raster images | PDF, PNG, JPG |
| PPT | Requires the optional component | Same as PPTX |
| XLS, XLSX, ODS, CSV, TSV, JSON | CSV, TSV, JSON, XLSX, ODS | PDF data table |

- **[Document Converter](images/doc-text.png)** supports page ranges for PDF input or output. Use positive, one-based numbers like `1-3,7`. Layout conversion depends on local fonts and the installed import filters. Missing fonts can change spacing, page counts and glyphs. Check multilingual output on the target machine. Markdown and HTML conversion retains a safe subset of text structure. Stylesheets, scripts, links, remote images and embedded objects are excluded.
- **[Extract Document Text](images/doc-extract.png)** provides counts for the selected content. Paragraphs count non-empty lines. Pages are shown for PDF selections and slide decks. Text-only Word output has real paragraphs and explicit page breaks between selected PDF pages. PDF reading order, columns, headers, tables, images and styling are not reconstructed. A selection without readable PDF text is flagged as requiring OCR. Mixed scans may have missing text. No OCR runs. Password-protected input must be unlocked first. Use PDF Tools for embedded PDF images.
- **[Spreadsheet Converter](images/doc-sheet.png)** shows one sheet at a time. Choose output sheets independently by position. Multi-sheet export writes numbered files in source order. CSV uses the selected delimiter. TSV always uses tabs. Delimited input and output share the selected encoding. Other exports use Unicode. JSON accepts arrays of rows or objects. Object keys become a header. For JSON output choose a unique first row as keys or keep arrays. Skip leading rows before applying header rules. CSV text, including leading zeroes, stays text. Excel numbers and booleans are retained where available. Simple local arithmetic can survive XLSX to XLSX when no rows are skipped. Other formulas rely on cached values, which may be missing or stale. Dates can become serial values. Formula-like strings are prefixed with an apostrophe on delimited export. Formatting, charts, links, macros and cross-sheet references are lost. PDF uses a plain data table limited to 10,000 rows and 32 columns. Wide tables may wrap or clip.
- **[Presentation Converter](images/doc-slides.png)** uses Impress to print slides. PNG and JPG rasterize the intermediate PDF using the existing platform reader. These are flat images. Animations, media playback and speaker interactions are lost. Text extraction follows numeric PPTX part order or ODP XML order. Manually reordered slides may differ. Table extraction flattens supported cell rows. Merged cells, nested tables, hidden content, floating shapes, tracked changes and notes may be missing or out of order. Image extraction copies supported packaged raster assets, including unused ones. Treat extracted files as untrusted.

The worker rejects unsupported or active content, which can include otherwise legitimate external hyperlinks and linked templates. It limits input to 256 MiB, legacy Writer and Impress input to 64 MiB, expanded packages to 512 MiB and 10,000 parts, decoded text and JSON to 32 MiB, markup to 8 MiB and worksheets to 128. CSV and XLSX are read sequentially. XLS, ODS, JSON and shared strings may need substantially more memory than their file size. Keep the OS and LibreOffice updated. File validation and private profiles are defense in depth. These tools do not provide a hardened sandbox for malicious documents.

## Dependencies and redistribution

The worker is pinned in [its own lockfile](../document-worker/Cargo.lock). Building generates `runtime/document-NOTICES.txt` with crate names, exact versions, license expressions, repositories and available upstream notices. Ship the notices with the worker. Original crate sources are downloadable by version at `https://crates.io/api/v1/crates/NAME/VERSION/download`. Distribute corresponding sources or provide recipients access to them as required, including any changes to covered files.

| Purpose | Libraries | Terms |
| --- | --- | --- |
| Spreadsheet and delimited data | Calamine, csv | MIT, MIT or Unlicense |
| Package parts and XML | zip, quick-xml | MIT, MIT |
| Safe markup | pulldown-cmark, scraper | MIT, ISC |
| Decoding | encoding_rs, encoding_rs_io | Apache-2.0 or MIT, with additional Unicode and BSD notices for encoding_rs as specified by the inventory |
| Worker protocol and OS | serde, serde_json, anyhow, libc | MIT or Apache-2.0 |
| CSS and selectors in the HTML parser | cssparser, cssparser-macros, dtoa-short, selectors | MPL-2.0, retain notices and provide source for the covered files |
| Optional Writer and Impress | LibreOffice, supplied separately by its publisher | [MPL-2.0 and other upstream terms](https://www.libreoffice.org/about-us/licenses/). Review all component terms before redistributing it. |

The package uses the same ZIP and XML writers for editable paragraphs and worksheet parts. A second DOCX library would duplicate package processing without supplying a Word layout engine. Existing PDF and image dependencies retain their documented terms. Independent test readers are development-only and excluded from installers.
