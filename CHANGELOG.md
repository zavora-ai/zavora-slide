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

### Fixed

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
