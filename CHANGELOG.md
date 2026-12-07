# Changelog

## [0.2.0] - Unreleased

### Security

- Upgrade `zip` from 8.1 to 9.1 (`Cargo.lock` resolves 9.9.0). `zip` releases
  before 9.0.5 are affected by CVE-2026-115905 (critical) and RUSTSEC-2026-0367,
  -0368, -0369, -0429 and -0545 to -0548.
- Opening a package is bounded by `PackageLimits` (20,000 entries, 512 MiB per
  part, 2 GiB in total by default), counted as bytes are inflated, so a ZIP bomb
  fails with `OpcError::LimitExceeded` instead of exhausting memory.
- A `presentation.xml` that lists one slide part more than once is refused, and
  pictures, layout placeholder boxes and theme colours shared by many slides are
  held once: a small package can no longer multiply one part per slide.
- `ImageSrc` data is embedded only when its content is a PNG or JPEG image; a
  file renamed to `.png` is refused rather than copied into the deck. An image
  path must name a regular file, so a FIFO or device cannot block or flood the read.
- `memmap2` 0.9.12 (through `fontdb`) closes RUSTSEC-2026-0186.

### Added

- `PackageLimits`, `OpcPackage::from_reader_with_limits`,
  `Presentation::open_with_limits` and
  `Presentation::open_from_bytes_with_limits`.
- `Slide::set_shape_hyperlink` and `Presentation::set_shape_jump`, which add the
  relationship their click action needs when the deck is saved.
- `Presentation::next_chart_index`, the `chart_index` for `Slide::add_chart`
  that no chart part or embedded workbook of the deck already uses.
- `Slide::shapes` and `SlideData::shapes` list every shape of a slide as
  `ShapeInfo` (shape index, kind, name, text, paragraphs with their runs and
  levels, bounds, table size, alt text), in the index every editing call takes.
- `Slide::not_drawn` / `SlideData::not_drawn` name the shapes a preview leaves
  out (groups, SmartArt, embedded objects, radar and bubble charts, linked
  pictures).
- `Presentation::set_chart_data`, addressed by the chart's shape index, for new
  and opened decks.
- `media_content_type`, the content type a picture part's extension takes, and
  `is_preset_geometry`.
- `OutlineElement::Chart` (kind, title, categories, series) and a `shape_idx`
  on every outline element; `SlideOutline::title_shape_idx`.
- `Item::Path` in `zavora-slide-layout`, drawn by `zavora-slide-render`, for
  chart lines, areas and pie slices.
- `SlideDom::append_shape_xml`, `set_background_xml`, `format_shape_runs`,
  `remove_links_to`, `next_shape_id` and `root`; `SHAPE_STYLE` and
  `CONNECTOR_STYLE`, the styles PowerPoint gives a new shape and connector.

### Fixed

- A JPEG picture was stored as `image…jpg` while `[Content_Types].xml`
  declared only the `jpeg` extension, so PowerPoint opened the deck through a
  repair prompt. Every picture part, background picture included, is declared
  for its own extension.
- Created and opened slides were held in two representations, so text,
  paragraph, run, shape, table, picture, footer and click-action edits refused
  a created slide ("requires an opened slide"), and reading or drawing an
  opened slide used a flattened copy of its text. Both now use the slide's own
  XML: every edit works on a new slide, and reading and drawing return what the
  file holds.
- Reading an opened slide merged all its text into one body shape and lost its
  title; `to_outline` and `to_markdown` now keep titles, shapes, tables and
  charts, each with its shape index.
- Rendering drew every chart as a grey box and, on an opened deck, dropped
  pictures and collapsed text. Charts are drawn from their own cached values
  (bar, column, line, area, pie, doughnut, scatter); pictures, backgrounds,
  tables, preset geometry, style fills, line breaks and paragraph spacing are
  drawn on new and opened decks alike.
- `Presentation::apply_theme`, `set_slide_size` and the first notes on an
  opened deck rebuilt the deck from its text, losing pictures, tables and
  charts; they now edit the theme, `presentation.xml` and the notes part in
  place.
- `Slide::add_image`, `set_background` and `add_table` on an opened slide
  replaced the slide or were lost on save.
- Text edits, shape edits and table edits addressed shapes in three different
  index spaces; one shape index now names one shape for every call.
- Notes slides were written without a notes master in `presentation.xml`'s
  `notesMasterIdLst`, which hung macOS Quick Look.
- A `sldId` whose relationship is missing opened as an extra empty slide.
- `set_footer_text` and `set_footer_visible` failed on every deck this library
  wrote; they now add a footer placeholder when the slide has none.
- `core_properties` on a new deck returned defaults after
  `set_core_properties`.
- Rotating a table wrote `p:spPr` inside `p:graphicFrame`; frames take their
  own `p:xfrm`, and picture rotation refuses a shape that is not a picture.
- A new autoshape or connector had no `p:style`, so PowerPoint drew it with no
  fill or line.
- Colours, bullet characters, language tags, underline, dash and pattern names
  are escaped or validated before they are written.
- `to_markdown` broke a bullet at a line break, a blockquote at a notes line
  break, and a table at a `|` or at a scatter chart's missing categories.
- A text box's text with line feeds is written as one paragraph per line; a
  line feed inside `a:t` is not a line break in PowerPoint.

- `Slide::set_run_hyperlink` discarded its URL: the run pointed at a
  relationship id that the saved slide did not define, and PowerPoint offered to
  repair the file. The external relationship is now written, under an id no
  existing relationship of the slide uses.
- `qa::compute_render_diff` panicked on 1-, 2- and 4-bit greyscale PNGs and
  misread 16-bit and palette images; every PNG is now normalised to 8 bits per
  channel before comparison.
- Rendering and PDF export scanned the system's fonts for every slide; the font
  database is now built once per process.
- Opening a package no longer holds a second copy of every part while it reads.

### Changed

- `OpcError::Zip` wraps `zip` 9's `ZipError`, and `OpcError` gains
  `LimitExceeded`; both are breaking for code that names `zip` 8 types or
  matches `OpcError` exhaustively.
- `zip` 9 made `ZipFile::name` fallible. Opening a package now returns
  `OpcError::Zip` when an entry's name cannot be decoded.
- **Breaking:** `SlideData` no longer exposes `shapes`, `images`, `tables` and
  `background`, and `Table`, `ImageMedia`, `MediaEntry` and `ChartPlaceholder`
  are removed: a slide is its XML. Use `Slide::shapes` to read it.
- **Breaking:** `Slide::add_text_box` and `add_shape` return `ShapeMut`
  (`bold`, `italic`, `underline`, `size`, `color`, `font`, `align`,
  `set_fill`, `set_outline`, `index`) instead of `&mut Shape`;
  `add_image`, `add_autoshape_preset`, `add_connector`, `add_freeform` and
  `add_chart` return the new shape's index.
- **Breaking:** `Presentation::apply_theme` returns `Result<()>`, refusing a
  colour that is not six hex digits.
- **Breaking:** `OutlineElement` variants carry `shape_idx` (and
  `Paragraph` a `para_idx`), and `OutlineElement::Chart` is new.
- `Presentation::update_chart_data`'s `chart_idx` counts the slide's charts in
  drawing order on new and opened decks alike.
- Saving an opened deck replaces only the slide, notes, theme and
  `presentation.xml` parts that changed; every other part is written as read.
- `quick-xml` stays on 0.41 and `resvg`/`usvg` on 0.45 with `fontdb` 0.23 and
  `pdf-writer` 0.12: `quick-xml` 0.42 changes every event type from bytes to
  `str`, and `svg2pdf` 0.13, the current release, requires the 0.45 SVG stack.

## [0.1.1] - 2026-08-25

### Security

- Upgraded `quick-xml` to 0.41 to close the namespace-allocation and duplicate-
  attribute denial-of-service advisories.
- Preserved entity references in DrawingML text under the parser's hardened
  event model.

## [0.1.0] - 2026-08-14

### Added
- Initial coordinated release of the complete PresentationML engine: faithful
  package I/O, surgical editing, rendering, PDF/Markdown export, charts,
  embedded workbooks, design QA, CLI, and WebAssembly bindings.

### Changed
- Raised the workspace and WASM MSRV to Rust 1.94.1.
- Replaced the obsolete Phase 0 documentation with the implemented capability
  inventory and release architecture.
