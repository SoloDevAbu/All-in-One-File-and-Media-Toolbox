# Phase 8.5 desktop UI review

The starting point was merged Phase 8.4 (`9e270a2`). The scope includes the 67 catalog entries, all 11 categories, search, file selection, queue, history, settings and the optional Drop Zone. No processing recipes, preset schemas, paths, updater policy, native permissions or release budgets changed.

## Using the revised catalog

- Star any tool and select **Favorites** on the dashboard to narrow the list. Clear the filter with the same button. Each card has two separate keyboard targets for opening and starring.
- Switch between the grid and a denser list using the controls beside the count. Only tool IDs and a layout choice are stored in `favoriteTools.v1` and `catalogLayout.v1`. Neither is written on a fresh launch. Tool favorites are separate from preset and Drop Zone favorites.
- Use Ctrl+K or ⌘K to search. Terms can occur in different parts of a title, description or category. Direct title phrases come first. Press Down to focus the first result or Enter to open it. Escape cancels search and returns to the draft. Opening a different tool still starts a new recipe.
- Use the arrow beside the workspace title to return to the source category, dashboard or search results. The card receives focus, including after resizing. The sidebar marks the category of the open tool.

## Findings and fixes

| Surface | Findings and changes |
| --- | --- |
| Shell and catalog | Uneven card baselines, hidden lower categories, repeated media icons and low contrast in the category label and shortcut badge. Aligned grid and list, counts, distinct operation icons, clearer active and focus states, responsive navigation and an original local folder illustration. |
| File selection, information and checksums (2) | Unified picker and drop targets, space before the controls, wrapping output preferences, and consistent disabled actions. File lists stay virtualized. Clear and reselect now waits for outstanding native input releases before the next picker can register files. |
| Images (4) | Added mixed-state selection, current preview state, more visible focus inside the thumbnail strip and a clearer separation between source requirements, settings and export. |
| Video (13), audio (11) and GIF (8) | Artwork obscured the picker in 31 layouts. Generic navigation styles could clip the inspector labels. Replaced the artwork in editors with an upload target and a tool-specific hint, scoped sidebar styles, and reserved space for tabs and export. Long names can no longer push reorder buttons offscreen. |
| PDF (15) and documents (4) | Added input guidance for PDF, image and Office sources. Moved the OCR shortcut inside the preview column so it cannot take the position of a workspace panel. Protected editor shortcuts while global search is active. |
| Archives (2), bulk rename (1), metadata (2), OCR and background removal (2) | Reviewed shared source, summary, selection, preview and options layouts. Unified the drop area and contrast, kept local processing guidance and isolated file shortcuts from shell controls. |
| Batch, workflow and presets (3) | Corrected singular input and step counts. Added a direct way to clear empty preset results. Retained sticky run controls, preflight, private preset filtering and virtual lists. |
| Queue and history | An empty queue links back to tools. Empty history explains retention and provides a filter reset. Hide inactive pagination on a single page. Distinguish job status with text and color, expose the full source on hover and name password retry fields. |
| Settings, updates and licenses | Grouped general settings, labeled the appearance choices with icons and text, allowed long descriptions to wrap, and made the expandable notice reader and focus state easier to locate. The reader still opens on demand. |
| Floating Drop Zone | Improved keyboard outlines, compact spacing, tooltips for truncated values and error contrast. Removed reliance on a missing diagonal-arrow font glyph. No extra panel or background process starts with the main window. |

## Coverage and reproduction

1. Follow the [verification setup](../README.md#verification). After building, set `REVIEW_SHOTS` to a private scratch directory and run `pnpm test:e2e tests/readiness.spec.ts`. The compact pass waits for the actual workspace controls after lazy loading. It checks every tool offline, the title, horizontal layout, external requests and errors. Other cases cover navigation, saved choices across remounts, combined search terms, focus return, partial selection and long media names.
2. Review the screenshots at the 720 × 540 minimum, repeat at 1200 × 820 and inspect the settings disclosures, grid, list, empty views and keyboard path at both sizes. The local review included light and dark captures, reduced motion, and an expanded-sidebar pass with seven long multilingual filenames. Synthetic filenames exercise layout only. Use the real processing tests for codec and export behavior.
3. A temporary external axe-core 4.11.1 harness checked the WCAG 2.0/2.1 A and AA rule tags against the loaded initial states of all 67 tools plus dashboard, queue, history and settings. The light baseline flagged the navigation label and shortcut hint at 3.14:1. The revised desktop light and compact dark passes reported no violations. Both light-theme labels now use `#656c82` on white. A separate panel harness exercised 300, 344 and 408 pixel widths in both themes with compact, empty, selected, running and error snapshots. No audit dependency is shipped.
4. Run the native smoke and [performance checks](../PERFORMANCE.md) on the embedded build. The native capture driver exercises 23 workspaces. The first pass caught the archive, rename and image converter views while WebKit was still painting. Sampling midway through the existing screenshot hold confirmed the completed states. This delay is exclusive to the optional Linux screenshot script. Keep generated screenshots and local file data out of version control.

Automated checks cover discrete states. Screen-reader announcements, high-contrast OS settings, display scaling, physical drag across monitors, system file dialogs, tray behavior and shortcut delivery still need hands-on Windows and Apple Silicon review. The optional update and notice components have isolated tests. No live production update or credential was used.
