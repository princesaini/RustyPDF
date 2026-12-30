# Third-Party Notices

RustyPDF portable release packages include the following third-party software:

## PDFium (`pdfium.dll`)

- Source: [PDFium](https://pdfium.googlesource.com/pdfium/) (prebuilt Windows x64 binaries from [bblanchon/pdfium-binaries](https://github.com/bblanchon/pdfium-binaries))
- Copyright: Copyright 2026 PDFium Authors. All rights reserved.
- License: BSD 3-Clause / Apache 2.0 (see `PDFIUM-LICENSE` included alongside `pdfium.dll` in release zips, or upstream `LICENSE` in the PDFium repository).

## Rust crates

RustyPDF links statically against the Windows API projection crates:
- `windows` and `windows-numerics` (MIT OR Apache-2.0)
