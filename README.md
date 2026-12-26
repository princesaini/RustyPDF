# RustyPDF

A fast, lightweight, minimalist PDF reader for **Windows 11**, written in **Rust** using native Win32, Direct2D/DirectWrite, and dynamically loaded PDFium.

Designed strictly around **must-have** PDF reading features—no browser engine, no GUI framework bloat, zero idle CPU usage, and a tiny binary footprint.

<table>
  <tr>
    <th>Light Mode</th>
    <th>Dark Mode</th>
  </tr>
  <tr>
    <td><img width="830" alt="Light Mode" src="https://github.com/user-attachments/assets/e1ef0593-05ab-4193-97ec-2961a6f43543" /></td>
    <td><img width="830" alt="Dark Mode" src="https://github.com/user-attachments/assets/93722a6e-758e-4abc-b7a4-628d21e60692" /></td>
  </tr>
</table>
---

## Highlights

- **Tiny executable:** `RustyPDF.exe` is **337 KB** (`7.84 MB` total portable folder including `pdfium.dll`).
- **Low RAM usage:** Uses **software Direct2D** (`D2D1_RENDER_TARGET_TYPE_SOFTWARE`) to avoid loading ~72 MB of GPU driver and shader compiler DLLs, plus a strict **16 MB** LRU bitmap cache.
- **0.0% idle CPU:** Pure event-driven Win32 message loop (`GetMessageW`)—no spin loop, no background polling threads.
- **Minimal dependencies:** Only `windows` and `windows-numerics` (17 locked crates total). Zero extra PDF, image, async, serialization, or build-helper crates.
- **Full Dark & Light Mode:** Consistent theming across the titlebar, menu bar, dropdown popups, toolbar, Find bar, Contents sidebar, scrollbar, dialogs (About, Shortcuts, Properties, Error, Password), and soft-inverted PDF pages.
- **Windows 11 polish:** Per-Monitor V2 DPI awareness, rounded corners (`DWMWCP_ROUND`), `Segoe UI Variable Text`, multi-resolution app icon (`16–256 px`), and embedded `VERSIONINFO` metadata.

---

## Measured Performance

Measured on Windows 11 (`x64`, `1680×1225` high-DPI window, optimized release build with fat LTO and stripped symbols):

| State | Working Set | Private RAM | Idle CPU (1.5 s) |
|---|---:|---:|---:|
| Empty window | 42.3 MB | **28.4 MB** | **0.0 ms (0.00%)** |
| PDF open with Contents panel (Light) | 51.8 MB | **36.0 MB** | **0.0 ms (0.00%)** |
| PDF open (Light, 3-page test doc) | 56.6 MB | **40.3 MB** | **0.0 ms (0.00%)** |
| PDF open (Dark, 3-page test doc) | 68.7 MB | **52.4 MB** | — |
| After Rotate CCW + Select All | 69.3 MB | **53.3 MB** | — |
| Rapid 20 page flips | — | — | **46.9 ms total (~2.3 ms/flip)** |

| Artifact | Size |
|---|---:|
| `RustyPDF.exe` | **337.0 KB** (0.33 MB) |
| `pdfium.dll` | **7.51 MB** |
| **Portable app total** | **7.84 MB** |

> *Note:* Actual RAM usage varies with PDF resolution, zoom level, and Windows display scaling. Direct2D/PDFium retain internal heap arenas after closing a document to make reopening faster, rather than immediately returning pages to the OS.

---

## Features

### Opening & Managing Documents
- Open via native Windows file dialog (`Ctrl+O`), drag-and-drop onto the window, or command-line argument / Windows **"Open with"** (`RustyPDF.exe "path\to\file.pdf"`).
- **Open Recent (`File → Open Recent`):** Remembers up to 10 recent PDFs with last-read page badges (`p.N`) and a `Clear Recent Files` option.
- **Persistent state:** Remembers Dark Mode preference and last-read page per file in `%APPDATA%\RustyPDF\state.ini` (atomic temp-file write, saved only when dirty).
- **Password-protected PDFs:** Themed modal password prompt with retry handling and `Tab` navigation.
- **Reload (`F5` / `Ctrl+R`):** Preserves current page, zoom, fit mode, and rotation (only on successful reload).
- **Close Document (`Ctrl+W` / `File → Close`):** Saves last-read page, clears caches, and returns to the empty state.
- **Document Properties (`File → Properties...`):** Displays Title, Author, Subject, Creator, Page Count, Page Size (`pt` and `in`), File Size, and Location.
- **Print (`Ctrl+P`):** Native Windows print dialog rendering directly to the printer DC at full printer resolution with `FPDF_PRINTING`.
- **Windows 11 "Open with" & Default Apps (no admin required):**
  - `File → Add to Open With Menu` toggles per-user (`HKCU`) Explorer registration immediately via `SHChangeNotify(SHCNE_ASSOCCHANGED)`.
  - `File → Set as Default PDF App...` registers RustyPDF's ProgID/Capabilities and opens Windows 11 **Settings → Default Apps** straight to RustyPDF.
  - Also supports headless `--register` and `--unregister` CLI flags.

### Reading, Navigation & Layout
- Continuous vertical scrolling with smooth wheel/trackpad scrolling, horizontal scrolling (`Shift+Wheel` / trackpad), and themed native scrollbar.
- **Contents / Bookmarks Sidebar (`Ctrl+B`):** Opens automatically by default when a PDF contains bookmarks/outline entries (stays closed otherwise). Shows indented hierarchy, right-aligned page numbers, and highlights the active page.
- **Zoom controls:** `Ctrl + Mouse Wheel`, `Ctrl++` / `Ctrl+-`, Fit Width (`Ctrl+1`), Fit Page (`Ctrl+0`), and Actual Size 100% (`Ctrl+2`).
- **Rotate:** Clockwise (`Ctrl+Shift+R`) and Counter-Clockwise (`Ctrl+Shift+L`); immediately evicts stale-rotation bitmaps from cache.
- **Page Jump:** Click the page box in the toolbar, type a page number, and press `Enter` (`Esc` cancels).
- **Fullscreen (`F11`):** Hides titlebar, menu bar, toolbar, and sidebar (`Esc` exits).

### Search, Selection & Links
- **Find (`Ctrl+F`):** Live cooperative incremental search (16 pages per message step so large PDFs stay responsive), highlights all visible matches, outlines the active match, shows match count (`3/17`), and navigates with `Enter` / `F3` and `Shift+Enter` / `Shift+F3` (`Esc` closes).
- **Text Selection & Copy:** Click and drag to select text, double-click to select a word, `Ctrl+A` to select all text on the current page, and `Ctrl+C` to copy to the clipboard.
- **Clickable Links:** Supports internal page-jump destinations and external `http://`, `https://`, and `mailto:` links (cursor changes to a hand pointer).

### Menus & Theme
- **Themed Menu Bar (`File`, `Edit`, `View`, `Go`, `Help`):** Direct2D strip paired with owner-drawn native popup menus (`WM_MEASUREITEM`, `WM_DRAWITEM`, `MIM_BACKGROUND`). Supports **hover switching** between open menus via a thread-local `WH_MSGFILTER` hook, `←`/`→` arrow cycling, and `Alt+F/E/V/G/H` shortcuts.
- **Right-Click Context Menu:** Quick access to `Copy`, `Select All (Page)`, `Find...`, `Fit Width`, `Rotate Clockwise`, `Dark Mode`, `Properties...`, and `Print...`.
- **Dark Mode (`Ctrl+D`):** Soft eye-friendly PDF page inversion (`#1E1E22` dark paper, `#E4E4E8` soft light ink) plus full Dark Mode UI chrome and `SetWindowTheme("DarkMode_Explorer")` scrollbar.
- **Themed Dialogs:** Custom Light/Dark modal dialogs for **About**, **Keyboard Shortcuts**, **Document Properties**, **Errors**, and **Password Prompt**. *(Windows' native Open File and Print dialogs follow your OS theme setting.)*

---

## Keyboard Shortcuts

| Shortcut | Action |
|---|---|
| `Ctrl+O` | Open PDF |
| `Ctrl+W` | Close document |
| `F5` / `Ctrl+R` | Reload document |
| `Ctrl+P` | Print |
| `Ctrl+A` | Select all text on current page (or inside active input box) |
| `Ctrl+C` | Copy selected text |
| `Ctrl+F` | Open Find bar |
| `F3` / `Shift+F3` | Next / Previous search match |
| `Enter` / `Shift+Enter` | Next / Previous match (while Find bar is focused) |
| `Ctrl++` / `Ctrl+-` | Zoom in / out |
| `Ctrl+Mouse Wheel` | Smooth zoom |
| `Ctrl+1` | Fit width |
| `Ctrl+0` | Fit page |
| `Ctrl+2` | Actual size (100%) |
| `Ctrl+Shift+R` | Rotate clockwise |
| `Ctrl+Shift+L` | Rotate counter-clockwise |
| `Ctrl+B` | Toggle Contents / Bookmarks sidebar |
| `Ctrl+D` | Toggle Dark Mode |
| `F11` | Toggle Fullscreen |
| `Page Up` / `Page Down` / `Space` | Scroll page up / down |
| `Shift+Space` | Scroll page up |
| `Arrow Keys` | Scroll vertically / horizontally |
| `Home` / `End` | First / Last page |
| `Alt+F`, `E`, `V`, `G`, `H` | Open File, Edit, View, Go, Help menu |
| `Esc` | Close Find bar, exit Fullscreen, or clear selection |

---

## Running RustyPDF

Keep `pdfium.dll` in the same folder as `RustyPDF.exe`:

```powershell
# Launch empty window
.\target\release\RustyPDF.exe

# Open a specific PDF
.\target\release\RustyPDF.exe "C:\path\to\document.pdf"

# Register / unregister Windows 11 "Open with" & Default Apps entries (per-user, no admin)
.\target\release\RustyPDF.exe --register
.\target\release\RustyPDF.exe --unregister
```

You can also distribute a portable copy by placing just these two files together in any folder:
- `RustyPDF.exe` (337 KB)
- `pdfium.dll` (7.51 MB)

---

## Building from Source

### Prerequisites
- **Windows 10 / 11 (x64)**
- **Visual Studio Build Tools** with C++ x64 tools and **Windows 10/11 SDK** (provides `link.exe` and `rc.exe`)
- **Rust** (`x86_64-pc-windows-msvc`, minimal profile is sufficient):
  ```powershell
  rustup-init.exe -y --profile minimal --default-toolchain stable --default-host x86_64-pc-windows-msvc
  ```
- **PDFium Windows x64 binary (`pdfium.dll`):**
  Download `pdfium-win-x64.tgz` from [bblanchon/pdfium-binaries](https://github.com/bblanchon/pdfium-binaries/releases/latest) and place `bin\pdfium.dll` in the repository root and alongside the built executable.

### Build Command
```powershell
cargo build --release
Copy-Item .\pdfium.dll .\target\release\pdfium.dll -Force
```

The release profile in `Cargo.toml` enables:
- `opt-level = 3`
- `lto = "fat"`
- `codegen-units = 1`
- `panic = "abort"`
- `strip = "symbols"`

`build.rs` embeds `app.manifest` (Per-Monitor V2 DPI awareness, Common Controls v6, long path support) via MSVC linker flags and compiles `app.rc` (app icon + `VERSIONINFO`) using the Windows SDK's `rc.exe`—no extra build crates required.

---

## Project Structure

```text
RustyPDF/
├── Cargo.toml            # Minimal dependencies (windows, windows-numerics) + release LTO profile
├── build.rs              # Embeds app.manifest and compiles app.rc via rc.exe
├── app.manifest          # Windows 11 Per-Monitor V2 DPI & Common Controls v6 manifest
├── app.rc                # App icon resource + VERSIONINFO metadata
├── pdfium.dll            # Dynamically loaded PDFium x64 engine (kept beside exe at runtime)
├── assets/
│   └── rustypdf.ico      # Multi-resolution app icon (16, 24, 32, 48, 64, 256 px)
└── src/
    ├── main.rs           # Entry point, DPI/COM init, window icon, RefCell<App> & DeferredAction dispatch
    ├── app.rs            # Main App state, WndProc, Direct2D rendering, zoom/scroll/search/selection/shortcuts
    ├── assoc.rs          # Per-user (HKCU) Windows 11 "Open with" and Default Apps registration
    ├── pdfium.rs         # Thin, zero-dependency dynamic-loading FFI wrapper for PDFium
    ├── document.rs       # Document model, lazy text/link LRU caches, bookmarks, metadata, search
    ├── cache.rs          # Bounded 16 MB LRU Direct2D bitmap cache
    ├── config.rs         # Atomic plain-text persistence (%APPDATA%\RustyPDF\state.ini)
    ├── menu.rs           # Direct2D menu bar strip, hover-switch hook, owner-drawn popups & context menu
    ├── dialog.rs         # Native IFileOpenDialog + themed About, Shortcuts, Properties, Error & Password dialogs
    ├── print.rs          # Native PrintDlgW printing via PDFium FPDF_RenderPage
    ├── ui.rs             # Toolbar layout, Find bar layout, crisp Direct2D vector icons
    └── theme.rs          # Windows 11 Light/Dark color palettes & fast in-place soft dark-mode inversion
```

---

## Architecture Notes

- **Re-entrancy-safe Win32 event handling:** `App` is stored in `RefCell<App>`. Modal operations (menus, context menu, Open/Print/About/Shortcuts/Properties/Password/Error dialogs) are returned as `DeferredAction` values and executed only after releasing the `RefMut` borrow, preventing re-entrant `&mut App` aliasing UB during nested Win32 message loops.
- **Stable child subclass forwarding:** Original window procedures for the page-jump and Find `EDIT` controls are stored in `thread_local! Cell<WNDPROC>` so `CallWindowProcW` always forwards `WM_SETTEXT`, `WM_PAINT`, and editing messages safely even when `App` is borrowed.
- **Low-memory rendering pipeline:** PDFium renders only visible pages into temporary BGRx buffers, applies optional in-place soft dark-mode inversion, uploads to a **16 MB** LRU `ID2D1Bitmap` cache, and immediately drops the CPU pixel buffer. Text and link handles are capped at **2** and **4** pages respectively.
- **State persistence:** Only `dark_mode` and up to **10** recent file entries (`last_page|path`) are stored in `%APPDATA%\RustyPDF\state.ini`.

---

## Known Limitations

- Single document per window (open a second window to view two PDFs side by side).
- No annotation editing, form filling, digital signatures, or PDF editing/merging by design.
- Windows' native **Open File** (`IFileOpenDialog`) and **Print** (`PrintDlgW`) dialogs follow the operating system theme rather than the in-app Dark Mode toggle.
