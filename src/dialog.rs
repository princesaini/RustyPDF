use crate::document::DocProperties;
use crate::theme::Theme;
use std::path::PathBuf;
use windows::core::{w, PCWSTR, PWSTR};
use windows::Win32::Foundation::{COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{
    DwmSetWindowAttribute, DWMWA_USE_IMMERSIVE_DARK_MODE, DWMWA_WINDOW_CORNER_PREFERENCE,
    DWMWCP_ROUND,
};
use windows::Win32::Graphics::Gdi::{
    CreateFontW, CreatePen, CreateSolidBrush, DeleteObject, DrawTextW, FillRect, GetMonitorInfoW,
    GetStockObject, MonitorFromWindow, RoundRect, SelectObject, SetBkColor, SetBkMode,
    SetTextColor, DEFAULT_GUI_FONT, DT_CENTER, DT_LEFT, DT_NOPREFIX, DT_SINGLELINE, DT_VCENTER,
    DT_WORDBREAK, FONT_CHARSET, FONT_CLIP_PRECISION, FONT_OUTPUT_PRECISION, FONT_QUALITY, HBRUSH,
    HFONT, HGDIOBJ, MONITORINFO, MONITOR_DEFAULTTONEAREST, PS_SOLID, TRANSPARENT,
};
use windows::Win32::System::Com::{CoCreateInstance, CoTaskMemFree, CLSCTX_INPROC_SERVER};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::{DRAWITEMSTRUCT, ODS_FOCUS, ODS_NOFOCUSRECT, ODS_SELECTED};
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Input::KeyboardAndMouse::{EnableWindow, GetFocus, SetFocus};
use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
use windows::Win32::UI::Shell::{
    FileOpenDialog, IFileOpenDialog, FOS_FILEMUSTEXIST, FOS_FORCEFILESYSTEM, FOS_PATHMUSTEXIST,
    SIGDN_FILESYSPATH,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, DrawIconEx, GetMessageW,
    GetWindowLongPtrW, GetWindowRect, GetWindowTextLengthW, GetWindowTextW, IsDialogMessageW,
    LoadImageW, RegisterClassW, SendMessageW, SetWindowLongPtrW, ShowWindow, TranslateMessage,
    DI_NORMAL, ES_AUTOHSCROLL, ES_PASSWORD, GWLP_USERDATA, HICON, HMENU, IMAGE_ICON,
    LR_DEFAULTCOLOR, MSG, SW_SHOW, WM_CLOSE, WM_COMMAND, WM_CREATE, WM_CTLCOLOREDIT,
    WM_CTLCOLORSTATIC, WM_DESTROY, WM_DRAWITEM, WM_KEYDOWN, WM_SETFONT, WNDCLASSW, WS_CAPTION,
    WS_CHILD, WS_POPUP, WS_SYSMENU, WS_TABSTOP, WS_VISIBLE, WS_EX_DLGMODALFRAME,
};

const BS_OWNERDRAW: u32 = 0x0000000B;

pub fn to_wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

#[inline]
fn rgb_to_colorref(rgb: u32) -> COLORREF {
    let r = (rgb >> 16) & 0xFF;
    let g = (rgb >> 8) & 0xFF;
    let b = rgb & 0xFF;
    COLORREF(r | (g << 8) | (b << 16))
}

#[inline]
fn rgba_to_hex(r: f32, g: f32, b: f32) -> u32 {
    let ri = (r.clamp(0.0, 1.0) * 255.0).round() as u32;
    let gi = (g.clamp(0.0, 1.0) * 255.0).round() as u32;
    let bi = (b.clamp(0.0, 1.0) * 255.0).round() as u32;
    (ri << 16) | (gi << 8) | bi
}

struct DlgColors {
    bg: u32,
    text: u32,
    muted: u32,
    border: u32,
    input_bg: u32,
    input_text: u32,
    accent: u32,
    accent_text: u32,
    btn_bg: u32,
    btn_text: u32,
}

impl DlgColors {
    fn from_theme(t: &Theme) -> Self {
        Self {
            bg: rgba_to_hex(t.find_bg.r, t.find_bg.g, t.find_bg.b),
            text: t.menu_text_hex,
            muted: t.menu_muted_hex,
            border: t.menu_border_hex,
            input_bg: t.input_bg_hex,
            input_text: t.input_text_hex,
            accent: t.menu_accent_hex,
            accent_text: 0xFFFFFF,
            btn_bg: t.menu_hover_hex,
            btn_text: t.menu_text_hex,
        }
    }
}

fn apply_dlg_dwm(hwnd: HWND, dark: bool) {
    unsafe {
        let d: i32 = if dark { 1 } else { 0 };
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            &d as *const _ as *const _,
            std::mem::size_of::<i32>() as u32,
        );
        let corner = DWMWCP_ROUND.0;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            &corner as *const _ as *const _,
            std::mem::size_of::<i32>() as u32,
        );
    }
}

fn make_font(dpi_scale: f32, pt: f32, bold: bool) -> HFONT {
    let px = -(pt * dpi_scale).round() as i32;
    let weight = if bold { 600 } else { 400 };
    let f = unsafe {
        CreateFontW(
            px,
            0,
            0,
            0,
            weight,
            0,
            0,
            0,
            FONT_CHARSET(0),
            FONT_OUTPUT_PRECISION(0),
            FONT_CLIP_PRECISION(0),
            FONT_QUALITY(0),
            0,
            w!("Segoe UI"),
        )
    };
    if f.is_invalid() {
        unsafe { HFONT(GetStockObject(DEFAULT_GUI_FONT).0) }
    } else {
        f
    }
}

#[inline]
fn adjust_brightness(rgb: u32, delta: i32) -> u32 {
    let r = (((rgb >> 16) & 0xFF) as i32 + delta).clamp(0, 255) as u32;
    let g = (((rgb >> 8) & 0xFF) as i32 + delta).clamp(0, 255) as u32;
    let b = ((rgb & 0xFF) as i32 + delta).clamp(0, 255) as u32;
    (r << 16) | (g << 8) | b
}

unsafe fn draw_themed_button(dis: &DRAWITEMSTRUCT, label: &str, primary: bool, colors: &DlgColors, font: HFONT) {
    let hdc = dis.hDC;
    let rc = dis.rcItem;
    let state = dis.itemState.0;
    let pressed = (state & ODS_SELECTED.0) != 0;
    let focused = (state & ODS_FOCUS.0) != 0 && (state & ODS_NOFOCUSRECT.0) == 0;

    // Clear corners with dialog background
    let outer = CreateSolidBrush(rgb_to_colorref(colors.bg));
    FillRect(hdc, &rc, outer);
    let _ = DeleteObject(HGDIOBJ(outer.0));

    let base_fill = if primary {
        colors.accent
    } else {
        colors.btn_bg
    };
    let fill_hex = if pressed {
        adjust_brightness(base_fill, -18)
    } else {
        base_fill
    };
    let border_hex = if focused {
        colors.accent
    } else if primary {
        colors.accent
    } else {
        colors.border
    };
    let text_hex = if primary {
        colors.accent_text
    } else {
        colors.btn_text
    };

    let pen = CreatePen(PS_SOLID, if focused { 2 } else { 1 }, rgb_to_colorref(border_hex));
    let brush = CreateSolidBrush(rgb_to_colorref(fill_hex));
    let old_pen = SelectObject(hdc, HGDIOBJ(pen.0));
    let old_brush = SelectObject(hdc, HGDIOBJ(brush.0));
    let _ = RoundRect(hdc, rc.left, rc.top, rc.right, rc.bottom, 8, 8);
    let _ = SelectObject(hdc, old_pen);
    let _ = SelectObject(hdc, old_brush);
    let _ = DeleteObject(HGDIOBJ(pen.0));
    let _ = DeleteObject(HGDIOBJ(brush.0));

    // Inner contrasting focus ring on focused buttons (especially primary accent buttons).
    if focused {
        let ring_color = if primary {
            colors.accent_text
        } else {
            colors.accent
        };
        let rpen = CreatePen(PS_SOLID, 1, rgb_to_colorref(ring_color));
        let null_brush = GetStockObject(windows::Win32::Graphics::Gdi::NULL_BRUSH);
        let op = SelectObject(hdc, HGDIOBJ(rpen.0));
        let ob = SelectObject(hdc, null_brush);
        let _ = RoundRect(hdc, rc.left + 3, rc.top + 3, rc.right - 3, rc.bottom - 3, 5, 5);
        let _ = SelectObject(hdc, op);
        let _ = SelectObject(hdc, ob);
        let _ = DeleteObject(HGDIOBJ(rpen.0));
    }

    let old_font = SelectObject(hdc, HGDIOBJ(font.0));
    let _ = SetBkMode(hdc, TRANSPARENT);
    let _ = SetTextColor(hdc, rgb_to_colorref(text_hex));
    let mut txt: Vec<u16> = label.encode_utf16().collect();
    let mut tr = rc;
    let _ = DrawTextW(hdc, &mut txt, &mut tr, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
    let _ = SelectObject(hdc, old_font);
}

fn center_on_owner_monitor(owner: HWND, dlg_w: i32, dlg_h: i32) -> (i32, i32) {
    let mut ow = RECT::default();
    let _ = unsafe { GetWindowRect(owner, &mut ow) };
    let mut x = ow.left + ((ow.right - ow.left) - dlg_w) / 2;
    let mut y = ow.top + ((ow.bottom - ow.top) - dlg_h) / 2;
    let mon = unsafe { MonitorFromWindow(owner, MONITOR_DEFAULTTONEAREST) };
    let mut mi = MONITORINFO {
        cbSize: std::mem::size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    if unsafe { GetMonitorInfoW(mon, &mut mi) }.as_bool() {
        let w = mi.rcWork;
        let max_x = (w.right - dlg_w).max(w.left);
        let max_y = (w.bottom - dlg_h).max(w.top);
        x = x.clamp(w.left, max_x);
        y = y.clamp(w.top, max_y);
    }
    (x, y)
}

fn load_app_icon(hinst: HINSTANCE, size_px: i32) -> Option<HICON> {
    unsafe {
        LoadImageW(
            Some(hinst),
            PCWSTR(1 as *const u16),
            IMAGE_ICON,
            size_px,
            size_px,
            LR_DEFAULTCOLOR,
        )
        .ok()
        .map(|h| HICON(h.0))
    }
}

/// Opens the native Windows 11 file picker filtered to PDF files.
pub fn pick_pdf_file(owner: HWND) -> Option<PathBuf> {
    unsafe {
        let dialog: IFileOpenDialog =
            CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).ok()?;

        let filters = [
            COMDLG_FILTERSPEC {
                pszName: w!("PDF Documents"),
                pszSpec: w!("*.pdf"),
            },
            COMDLG_FILTERSPEC {
                pszName: w!("All Files"),
                pszSpec: w!("*.*"),
            },
        ];
        let _ = dialog.SetFileTypes(&filters);
        let _ = dialog.SetTitle(w!("Open PDF — RustyPDF"));

        if let Ok(opts) = dialog.GetOptions() {
            let _ = dialog.SetOptions(
                opts | FOS_FORCEFILESYSTEM | FOS_FILEMUSTEXIST | FOS_PATHMUSTEXIST,
            );
        }

        if dialog.Show(Some(owner)).is_err() {
            return None;
        }
        let item = dialog.GetResult().ok()?;
        let path_ptr: PWSTR = item.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
        let path_str = path_ptr.to_string().ok();
        CoTaskMemFree(Some(path_ptr.0 as *const _));
        path_str.map(PathBuf::from)
    }
}

// ---------------------------------------------------------------------------
// Reusable themed modal dialog (Error / About / Keyboard Shortcuts)
// ---------------------------------------------------------------------------

enum InfoKind {
    Message { body: String, accent_heading: Option<String> },
    About,
    Shortcuts,
    Properties(DocProperties),
}

struct InfoDlgState {
    colors: DlgColors,
    bg_brush: HBRUSH,
    font: HFONT,
    font_bold: HFONT,
    font_title: HFONT,
    icon: Option<HICON>,
    kind: InfoKind,
    btn_label: &'static str,
    dpi: f32,
    done: bool,
}

const ID_INFO_OK: usize = 301;

fn run_info_dialog(owner: HWND, title: &str, kind: InfoKind, btn_label: &'static str, theme: &Theme) {
    let class_name = w!("RustyPDF_InfoDlg");
    let hinst: HINSTANCE = match unsafe { GetModuleHandleW(None) } {
        Ok(h) => h.into(),
        Err(_) => return,
    };

    let colors = DlgColors::from_theme(theme);
    let bg_brush = unsafe { CreateSolidBrush(rgb_to_colorref(colors.bg)) };

    let wc = WNDCLASSW {
        lpfnWndProc: Some(info_wnd_proc),
        hInstance: hinst,
        hbrBackground: HBRUSH::default(),
        lpszClassName: class_name,
        ..Default::default()
    };
    unsafe {
        let _ = RegisterClassW(&wc);
    }

    let dpi = (unsafe { GetDpiForWindow(owner) }.max(96) as f32) / 96.0;
    let (dw, dh) = match &kind {
        InfoKind::About => (460.0, 368.0),
        InfoKind::Shortcuts => (440.0, 530.0),
        InfoKind::Properties(_) => (480.0, 316.0),
        InfoKind::Message { .. } => (410.0, 178.0),
    };
    let dlg_w = (dw * dpi).round() as i32;
    let dlg_h = (dh * dpi).round() as i32;

    let (x, y) = center_on_owner_monitor(owner, dlg_w, dlg_h);

    let font = make_font(dpi, 13.0, false);
    let font_bold = make_font(dpi, 13.0, true);
    let font_title = make_font(dpi, 18.0, true);
    let icon = if matches!(kind, InfoKind::About) {
        load_app_icon(hinst, (52.0 * dpi).round() as i32)
    } else {
        None
    };

    let mut state = Box::new(InfoDlgState {
        colors,
        bg_brush,
        font,
        font_bold,
        font_title,
        icon,
        kind,
        btn_label,
        dpi,
        done: false,
    });

    let title_w = to_wide(title);
    let dlg = match unsafe {
        CreateWindowExW(
            WS_EX_DLGMODALFRAME,
            class_name,
            PCWSTR(title_w.as_ptr()),
            WS_POPUP | WS_CAPTION | WS_SYSMENU | WS_VISIBLE,
            x,
            y,
            dlg_w,
            dlg_h,
            Some(owner),
            None,
            Some(hinst),
            None,
        )
    } {
        Ok(h) => h,
        Err(_) => {
            unsafe {
                let _ = DeleteObject(HGDIOBJ(bg_brush.0));
                let _ = DeleteObject(HGDIOBJ(font.0));
                let _ = DeleteObject(HGDIOBJ(font_bold.0));
                let _ = DeleteObject(HGDIOBJ(font_title.0));
            }
            return;
        }
    };

    apply_dlg_dwm(dlg, theme.is_dark);

    unsafe {
        SetWindowLongPtrW(dlg, GWLP_USERDATA, (&mut *state as *mut InfoDlgState) as isize);

        // Compute client rect to place OK button accurately regardless of titlebar height.
        let mut crc = RECT::default();
        let _ = windows::Win32::UI::WindowsAndMessaging::GetClientRect(dlg, &mut crc);
        let cw = crc.right - crc.left;
        let ch = crc.bottom - crc.top;
        let bw = (90.0 * dpi).round() as i32;
        let bh = (32.0 * dpi).round() as i32;
        let bx = cw - bw - (20.0 * dpi).round() as i32;
        let by = ch - bh - (18.0 * dpi).round() as i32;

        let lbl_w = to_wide(btn_label);
        if let Ok(ok_btn) = CreateWindowExW(
            Default::default(),
            w!("BUTTON"),
            PCWSTR(lbl_w.as_ptr()),
            WS_CHILD | WS_VISIBLE | WS_TABSTOP | windows::Win32::UI::WindowsAndMessaging::WINDOW_STYLE(BS_OWNERDRAW),
            bx,
            by,
            bw,
            bh,
            Some(dlg),
            Some(HMENU(ID_INFO_OK as *mut _)),
            Some(hinst),
            None,
        ) {
            SendMessageW(ok_btn, WM_SETFONT, Some(WPARAM(font_bold.0 as usize)), Some(LPARAM(1)));
            let _ = SetFocus(Some(ok_btn));
        }

        let _ = EnableWindow(owner, false);
        let _ = ShowWindow(dlg, SW_SHOW);
        let _ = windows::Win32::Graphics::Gdi::InvalidateRect(Some(dlg), None, true);

        let mut msg = MSG::default();
        while !state.done && GetMessageW(&mut msg, None, 0, 0).as_bool() {
            if msg.message == WM_KEYDOWN && (msg.wParam.0 == 0x0D || msg.wParam.0 == 0x1B || msg.wParam.0 == 0x20) {
                state.done = true;
                let _ = DestroyWindow(dlg);
                continue;
            }
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }

        let _ = EnableWindow(owner, true);
        let _ = SetFocus(Some(owner));
        let _ = DeleteObject(HGDIOBJ(bg_brush.0));
        let _ = DeleteObject(HGDIOBJ(font.0));
        let _ = DeleteObject(HGDIOBJ(font_bold.0));
        let _ = DeleteObject(HGDIOBJ(font_title.0));
        if let Some(ico) = state.icon {
            let _ = windows::Win32::UI::WindowsAndMessaging::DestroyIcon(ico);
        }
    }
}

unsafe extern "system" fn info_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut InfoDlgState;
    match msg {
        WM_CREATE => LRESULT(0),
        windows::Win32::UI::WindowsAndMessaging::WM_ERASEBKGND => LRESULT(1),
        windows::Win32::UI::WindowsAndMessaging::WM_PAINT => {
            let mut ps = windows::Win32::Graphics::Gdi::PAINTSTRUCT::default();
            let hdc = windows::Win32::Graphics::Gdi::BeginPaint(hwnd, &mut ps);
            if !ptr.is_null() {
                let s = &*ptr;
                let mut crc = RECT::default();
                let _ = windows::Win32::UI::WindowsAndMessaging::GetClientRect(hwnd, &mut crc);
                FillRect(hdc, &crc, s.bg_brush);
                let _ = SetBkMode(hdc, TRANSPARENT);
                let dpi = s.dpi;
                let pad = (22.0 * dpi).round() as i32;

                match &s.kind {
                    InfoKind::About => {
                        let ico_sz = (52.0 * dpi).round() as i32;
                        let top_y = (22.0 * dpi).round() as i32;
                        if let Some(ico) = s.icon {
                            let _ = DrawIconEx(
                                hdc,
                                pad,
                                top_y,
                                ico,
                                ico_sz,
                                ico_sz,
                                0,
                                None,
                                DI_NORMAL,
                            );
                        }
                        let tx = pad + ico_sz + (16.0 * dpi).round() as i32;
                        let old = SelectObject(hdc, HGDIOBJ(s.font_title.0));
                        SetTextColor(hdc, rgb_to_colorref(s.colors.text));
                        let mut title_txt: Vec<u16> = "RustyPDF".encode_utf16().collect();
                        let mut tr = RECT {
                            left: tx,
                            top: top_y + (1.0 * dpi).round() as i32,
                            right: crc.right - pad,
                            bottom: top_y + (30.0 * dpi).round() as i32,
                        };
                        let _ = DrawTextW(hdc, &mut title_txt, &mut tr, DT_LEFT | DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX);

                        SelectObject(hdc, HGDIOBJ(s.font_bold.0));
                        SetTextColor(hdc, rgb_to_colorref(s.colors.accent));
                        let mut ver: Vec<u16> =
                            concat!("Version ", env!("CARGO_PKG_VERSION"), "  ·  Windows 11 (x64)")
                                .encode_utf16()
                                .collect();
                        let mut vr = RECT {
                            left: tx,
                            top: top_y + (30.0 * dpi).round() as i32,
                            right: crc.right - pad,
                            bottom: top_y + (50.0 * dpi).round() as i32,
                        };
                        let _ = DrawTextW(hdc, &mut ver, &mut vr, DT_LEFT | DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX);

                        // Tagline
                        SelectObject(hdc, HGDIOBJ(s.font.0));
                        SetTextColor(hdc, rgb_to_colorref(s.colors.muted));
                        let mut body: Vec<u16> =
                            "A fast, lightweight, minimalist PDF reader built for crisp rendering, low memory usage, and zero idle CPU."
                                .encode_utf16()
                                .collect();
                        let mut br = RECT {
                            left: pad,
                            top: top_y + ico_sz + (14.0 * dpi).round() as i32,
                            right: crc.right - pad,
                            bottom: top_y + ico_sz + (54.0 * dpi).round() as i32,
                        };
                        let _ = DrawTextW(hdc, &mut body, &mut br, DT_LEFT | DT_WORDBREAK | DT_NOPREFIX);

                        // Subtle divider line
                        let sep_y = top_y + ico_sz + (60.0 * dpi).round() as i32;
                        let sep_brush = CreateSolidBrush(rgb_to_colorref(s.colors.border));
                        let sep_rc = RECT {
                            left: pad,
                            top: sep_y,
                            right: crc.right - pad,
                            bottom: sep_y + 1,
                        };
                        FillRect(hdc, &sep_rc, sep_brush);
                        let _ = DeleteObject(HGDIOBJ(sep_brush.0));

                        // Structured metadata rows
                        const INFO_ROWS: &[(&str, &str)] = &[
                            ("Author", "Prince Saini"),
                            ("License", "MIT License"),
                            ("Built with", "Rust, Win32, Direct2D & DirectWrite"),
                            ("PDF Engine", "PDFium (BSD-3-Clause / Apache-2.0)"),
                            ("Source", "github.com/princesaini/RustyPDF"),
                        ];
                        let key_w = (96.0 * dpi).round() as i32;
                        let row_h = (24.0 * dpi).round() as i32;
                        let rows_top = sep_y + (12.0 * dpi).round() as i32;
                        for (i, (k, v)) in INFO_ROWS.iter().enumerate() {
                            let ry = rows_top + i as i32 * row_h;
                            SelectObject(hdc, HGDIOBJ(s.font_bold.0));
                            SetTextColor(hdc, rgb_to_colorref(s.colors.muted));
                            let mut kt: Vec<u16> = k.encode_utf16().collect();
                            let mut kr = RECT {
                                left: pad,
                                top: ry,
                                right: pad + key_w,
                                bottom: ry + row_h,
                            };
                            let _ = DrawTextW(hdc, &mut kt, &mut kr, DT_LEFT | DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX);

                            SelectObject(hdc, HGDIOBJ(s.font.0));
                            SetTextColor(hdc, rgb_to_colorref(s.colors.text));
                            let mut vt: Vec<u16> = v.encode_utf16().collect();
                            let mut vr = RECT {
                                left: pad + key_w,
                                top: ry,
                                right: crc.right - pad,
                                bottom: ry + row_h,
                            };
                            let _ = DrawTextW(
                                hdc,
                                &mut vt,
                                &mut vr,
                                DT_LEFT
                                    | DT_SINGLELINE
                                    | DT_VCENTER
                                    | DT_NOPREFIX
                                    | windows::Win32::Graphics::Gdi::DT_END_ELLIPSIS,
                            );
                        }

                        // Subtle footer copyright aligned with OK button
                        SelectObject(hdc, HGDIOBJ(s.font.0));
                        SetTextColor(hdc, rgb_to_colorref(s.colors.muted));
                        let mut copy: Vec<u16> = "© 2026 Prince Saini".encode_utf16().collect();
                        let mut cr = RECT {
                            left: pad,
                            top: crc.bottom - (46.0 * dpi).round() as i32,
                            right: crc.right - (124.0 * dpi).round() as i32,
                            bottom: crc.bottom - (20.0 * dpi).round() as i32,
                        };
                        let _ = DrawTextW(hdc, &mut copy, &mut cr, DT_LEFT | DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX);

                        let _ = SelectObject(hdc, old);
                    }
                    InfoKind::Shortcuts => {
                        const ROWS: &[(&str, &str)] = &[
                            ("Ctrl+O", "Open PDF"),
                            ("Ctrl+W", "Close document"),
                            ("F5 / Ctrl+R", "Reload document"),
                            ("Ctrl+P", "Print"),
                            ("Ctrl+A", "Select all on page"),
                            ("Ctrl+C", "Copy selected text"),
                            ("Ctrl+F", "Find text"),
                            ("F3 / Shift+F3", "Next / Previous match"),
                            ("Ctrl++ / Ctrl+-", "Zoom in / out"),
                            ("Ctrl+Wheel", "Smooth zoom"),
                            ("Ctrl+1", "Fit width"),
                            ("Ctrl+0", "Fit page"),
                            ("Ctrl+2", "Actual size (100%)"),
                            ("Ctrl+3", "Two-page view"),
                            ("Ctrl+Shift+R", "Rotate clockwise"),
                            ("Ctrl+Shift+L", "Rotate counter-clockwise"),
                            ("Ctrl+B", "Bookmarks sidebar"),
                            ("Ctrl+D", "Dark mode"),
                            ("F11", "Fullscreen"),
                            ("Home / End", "First / Last page"),
                            ("Alt+← / Alt+→", "History Back / Forward"),
                        ];
                        let old = SelectObject(hdc, HGDIOBJ(s.font.0));
                        let row_h = (20.5 * dpi).round() as i32;
                        let key_w = (128.0 * dpi).round() as i32;
                        let start_y = (14.0 * dpi).round() as i32;
                        for (i, (k, v)) in ROWS.iter().enumerate() {
                            let y = start_y + i as i32 * row_h;
                            SelectObject(hdc, HGDIOBJ(s.font_bold.0));
                            SetTextColor(hdc, rgb_to_colorref(s.colors.accent));
                            let mut kt: Vec<u16> = k.encode_utf16().collect();
                            let mut kr = RECT {
                                left: pad,
                                top: y,
                                right: pad + key_w,
                                bottom: y + row_h,
                            };
                            let _ = DrawTextW(hdc, &mut kt, &mut kr, DT_LEFT | DT_SINGLELINE | DT_VCENTER);

                            SelectObject(hdc, HGDIOBJ(s.font.0));
                            SetTextColor(hdc, rgb_to_colorref(s.colors.text));
                            let mut vt: Vec<u16> = v.encode_utf16().collect();
                            let mut vr = RECT {
                                left: pad + key_w,
                                top: y,
                                right: crc.right - pad,
                                bottom: y + row_h,
                            };
                            let _ = DrawTextW(hdc, &mut vt, &mut vr, DT_LEFT | DT_SINGLELINE | DT_VCENTER);
                        }
                        let _ = SelectObject(hdc, old);
                    }
                    InfoKind::Properties(p) => {
                        let size_str = format_file_size(p.file_bytes);
                        let (pw, ph) = p.page_size;
                        let dim_str = format!(
                            "{:.0} × {:.0} pt  ({:.1} × {:.1} in)",
                            pw,
                            ph,
                            pw / 72.0,
                            ph / 72.0
                        );
                        let pages_str = p.page_count.to_string();
                        fn val(s: &str) -> &str {
                            if s.is_empty() { "—" } else { s }
                        }
                        let rows: [(&str, &str); 7] = [
                            ("Title", val(&p.title)),
                            ("Author", val(&p.author)),
                            ("Subject", val(&p.subject)),
                            ("Creator", val(&p.creator)),
                            ("Pages", &pages_str),
                            ("Page Size", &dim_str),
                            ("File Size", &size_str),
                        ];
                        let old = SelectObject(hdc, HGDIOBJ(s.font.0));
                        let row_h = (25.0 * dpi).round() as i32;
                        let key_w = (96.0 * dpi).round() as i32;
                        let start_y = (18.0 * dpi).round() as i32;
                        for (i, (k, v)) in rows.iter().enumerate() {
                            let y = start_y + i as i32 * row_h;
                            SelectObject(hdc, HGDIOBJ(s.font_bold.0));
                            SetTextColor(hdc, rgb_to_colorref(s.colors.muted));
                            let mut kt: Vec<u16> = k.encode_utf16().collect();
                            let mut kr = RECT {
                                left: pad,
                                top: y,
                                right: pad + key_w,
                                bottom: y + row_h,
                            };
                            let _ = DrawTextW(hdc, &mut kt, &mut kr, DT_LEFT | DT_SINGLELINE | DT_VCENTER);

                            SelectObject(hdc, HGDIOBJ(s.font.0));
                            SetTextColor(hdc, rgb_to_colorref(s.colors.text));
                            let mut vt: Vec<u16> = v.encode_utf16().collect();
                            let mut vr = RECT {
                                left: pad + key_w,
                                top: y,
                                right: crc.right - pad,
                                bottom: y + row_h,
                            };
                            let _ = DrawTextW(
                                hdc,
                                &mut vt,
                                &mut vr,
                                DT_LEFT
                                    | DT_SINGLELINE
                                    | DT_VCENTER
                                    | DT_NOPREFIX
                                    | windows::Win32::Graphics::Gdi::DT_END_ELLIPSIS,
                            );
                        }
                        // Path at bottom above button
                        let py = start_y + rows.len() as i32 * row_h + (4.0 * dpi).round() as i32;
                        SelectObject(hdc, HGDIOBJ(s.font_bold.0));
                        SetTextColor(hdc, rgb_to_colorref(s.colors.muted));
                        let mut pk: Vec<u16> = "Location".encode_utf16().collect();
                        let mut pkr = RECT {
                            left: pad,
                            top: py,
                            right: pad + key_w,
                            bottom: py + (24.0 * dpi).round() as i32,
                        };
                        let _ = DrawTextW(hdc, &mut pk, &mut pkr, DT_LEFT | DT_SINGLELINE | DT_VCENTER);
                        SelectObject(hdc, HGDIOBJ(s.font.0));
                        SetTextColor(hdc, rgb_to_colorref(s.colors.text));
                        let mut pv: Vec<u16> = p.path.encode_utf16().collect();
                        let mut pvr = RECT {
                            left: pad + key_w,
                            top: py,
                            right: crc.right - pad,
                            bottom: py + (24.0 * dpi).round() as i32,
                        };
                        let _ = DrawTextW(
                            hdc,
                            &mut pv,
                            &mut pvr,
                            DT_LEFT
                                | DT_SINGLELINE
                                | DT_VCENTER
                                | DT_NOPREFIX
                                | windows::Win32::Graphics::Gdi::DT_PATH_ELLIPSIS,
                        );
                        let _ = SelectObject(hdc, old);
                    }
                    InfoKind::Message { body, accent_heading } => {
                        let mut top = (22.0 * dpi).round() as i32;
                        let old = SelectObject(hdc, HGDIOBJ(s.font_bold.0));
                        if let Some(h) = accent_heading {
                            SetTextColor(hdc, rgb_to_colorref(s.colors.accent));
                            let mut ht: Vec<u16> = h.encode_utf16().collect();
                            let mut hr = RECT {
                                left: pad,
                                top,
                                right: crc.right - pad,
                                bottom: top + (24.0 * dpi).round() as i32,
                            };
                            let _ = DrawTextW(hdc, &mut ht, &mut hr, DT_LEFT | DT_SINGLELINE | DT_VCENTER);
                            top += (28.0 * dpi).round() as i32;
                        }
                        SelectObject(hdc, HGDIOBJ(s.font.0));
                        SetTextColor(hdc, rgb_to_colorref(s.colors.text));
                        let mut bt: Vec<u16> = body.encode_utf16().collect();
                        let mut br = RECT {
                            left: pad,
                            top,
                            right: crc.right - pad,
                            bottom: crc.bottom - (56.0 * dpi).round() as i32,
                        };
                        let _ = DrawTextW(hdc, &mut bt, &mut br, DT_LEFT | DT_WORDBREAK | DT_NOPREFIX);
                        let _ = SelectObject(hdc, old);
                    }
                }
            }
            let _ = windows::Win32::Graphics::Gdi::EndPaint(hwnd, &ps);
            LRESULT(0)
        }
        WM_DRAWITEM => {
            if !ptr.is_null() {
                let s = &*ptr;
                let dis = &*(lparam.0 as *const DRAWITEMSTRUCT);
                if dis.CtlID == ID_INFO_OK as u32 {
                    draw_themed_button(dis, s.btn_label, true, &s.colors, s.font_bold);
                    return LRESULT(1);
                }
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_COMMAND => {
            if !ptr.is_null() && (wparam.0 & 0xFFFF) == ID_INFO_OK {
                (*ptr).done = true;
                let _ = DestroyWindow(hwnd);
                return LRESULT(0);
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_CLOSE => {
            if !ptr.is_null() {
                (*ptr).done = true;
                let _ = DestroyWindow(hwnd);
                return LRESULT(0);
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_DESTROY => {
            if !ptr.is_null() {
                (*ptr).done = true;
            }
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

pub fn show_error(hwnd: HWND, title: &str, message: &str, theme: &Theme) {
    run_info_dialog(
        hwnd,
        title,
        InfoKind::Message {
            body: message.to_string(),
            accent_heading: Some("Unable to complete action".to_string()),
        },
        "OK",
        theme,
    );
}

pub fn show_about(hwnd: HWND, theme: &Theme) {
    run_info_dialog(hwnd, "About RustyPDF", InfoKind::About, "OK", theme);
}

pub fn show_shortcuts(hwnd: HWND, theme: &Theme) {
    run_info_dialog(
        hwnd,
        "Keyboard Shortcuts — RustyPDF",
        InfoKind::Shortcuts,
        "Close",
        theme,
    );
}

pub fn show_properties(hwnd: HWND, props: DocProperties, theme: &Theme) {
    run_info_dialog(
        hwnd,
        "Document Properties — RustyPDF",
        InfoKind::Properties(props),
        "Close",
        theme,
    );
}

fn format_file_size(bytes: u64) -> String {
    if bytes < 1024 {
        format!("{bytes} B")
    } else if bytes < 1024 * 1024 {
        format!("{:.1} KB ({} bytes)", bytes as f64 / 1024.0, bytes)
    } else {
        format!("{:.2} MB ({} bytes)", bytes as f64 / (1024.0 * 1024.0), bytes)
    }
}

// ---------------------------------------------------------------------------
// Themed Password Prompt Dialog
// ---------------------------------------------------------------------------

struct PasswordState {
    edit: HWND,
    cancel_btn: HWND,
    ok: bool,
    value: String,
    font: HFONT,
    font_bold: HFONT,
    bg_brush: HBRUSH,
    edit_brush: HBRUSH,
    colors: DlgColors,
    done: bool,
}

const ID_PWD_EDIT: usize = 101;
const ID_PWD_OK: usize = 102;
const ID_PWD_CANCEL: usize = 103;

/// Displays a compact themed modal password prompt for encrypted PDFs.
pub fn prompt_password(owner: HWND, retry: bool, theme: &Theme) -> Option<String> {
    let class_name = w!("RustyPDF_PasswordDlg");
    let hinst: HINSTANCE = unsafe { GetModuleHandleW(None).ok()?.into() };
    let colors = DlgColors::from_theme(theme);
    let bg_brush = unsafe { CreateSolidBrush(rgb_to_colorref(colors.bg)) };
    let edit_brush = unsafe { CreateSolidBrush(rgb_to_colorref(colors.input_bg)) };

    let wc = WNDCLASSW {
        lpfnWndProc: Some(pwd_wnd_proc),
        hInstance: hinst,
        hbrBackground: HBRUSH::default(),
        lpszClassName: class_name,
        ..Default::default()
    };
    unsafe {
        let _ = RegisterClassW(&wc);
    }

    let dpi = (unsafe { GetDpiForWindow(owner) }.max(96) as f32) / 96.0;
    let dlg_w = (390.0 * dpi).round() as i32;
    let dlg_h = (170.0 * dpi).round() as i32;
    let (x, y) = center_on_owner_monitor(owner, dlg_w, dlg_h);

    let font = make_font(dpi, 13.0, false);
    let font_bold = make_font(dpi, 13.0, true);

    let mut state = Box::new(PasswordState {
        edit: HWND::default(),
        cancel_btn: HWND::default(),
        ok: false,
        value: String::new(),
        font,
        font_bold,
        bg_brush,
        edit_brush,
        colors,
        done: false,
    });

    let title = if retry {
        w!("Incorrect Password — RustyPDF")
    } else {
        w!("Password Required — RustyPDF")
    };

    let dlg = match unsafe {
        CreateWindowExW(
            WS_EX_DLGMODALFRAME,
            class_name,
            title,
            WS_POPUP | WS_CAPTION | WS_SYSMENU | WS_VISIBLE,
            x,
            y,
            dlg_w,
            dlg_h,
            Some(owner),
            None,
            Some(hinst),
            None,
        )
    } {
        Ok(h) => h,
        Err(_) => {
            unsafe {
                let _ = DeleteObject(HGDIOBJ(bg_brush.0));
                let _ = DeleteObject(HGDIOBJ(edit_brush.0));
                let _ = DeleteObject(HGDIOBJ(font.0));
                let _ = DeleteObject(HGDIOBJ(font_bold.0));
            }
            return None;
        }
    };

    apply_dlg_dwm(dlg, theme.is_dark);

    unsafe {
        SetWindowLongPtrW(dlg, GWLP_USERDATA, (&mut *state as *mut PasswordState) as isize);

        let pad = (18.0 * dpi).round() as i32;
        let mut crc = RECT::default();
        let _ = windows::Win32::UI::WindowsAndMessaging::GetClientRect(dlg, &mut crc);
        let cw = crc.right - crc.left;

        let label_text = if retry {
            w!("Incorrect password. Please try again:")
        } else {
            w!("This PDF is protected. Enter its password:")
        };
        if let Ok(lbl) = CreateWindowExW(
            Default::default(),
            w!("STATIC"),
            label_text,
            WS_CHILD | WS_VISIBLE,
            pad,
            (16.0 * dpi).round() as i32,
            cw - pad * 2,
            (22.0 * dpi).round() as i32,
            Some(dlg),
            None,
            Some(hinst),
            None,
        ) {
            SendMessageW(lbl, WM_SETFONT, Some(WPARAM(font.0 as usize)), Some(LPARAM(1)));
        }

        if let Ok(edit) = CreateWindowExW(
            Default::default(),
            w!("EDIT"),
            w!(""),
            WS_CHILD
                | WS_VISIBLE
                | WS_TABSTOP
                | windows::Win32::UI::WindowsAndMessaging::WINDOW_STYLE(
                    0x00800000 | ES_PASSWORD as u32 | ES_AUTOHSCROLL as u32,
                ),
            pad,
            (44.0 * dpi).round() as i32,
            cw - pad * 2,
            (28.0 * dpi).round() as i32,
            Some(dlg),
            Some(HMENU(ID_PWD_EDIT as *mut _)),
            Some(hinst),
            None,
        ) {
            state.edit = edit;
            SendMessageW(edit, WM_SETFONT, Some(WPARAM(font.0 as usize)), Some(LPARAM(1)));
            let _ = SetFocus(Some(edit));
        }

        let bw = (82.0 * dpi).round() as i32;
        let bh = (30.0 * dpi).round() as i32;
        let by = (88.0 * dpi).round() as i32;
        let cancel_x = cw - pad - bw;
        let ok_x = cancel_x - bw - (8.0 * dpi).round() as i32;

        if let Ok(b) = CreateWindowExW(
            Default::default(),
            w!("BUTTON"),
            w!("Open"),
            WS_CHILD
                | WS_VISIBLE
                | WS_TABSTOP
                | windows::Win32::UI::WindowsAndMessaging::WINDOW_STYLE(BS_OWNERDRAW),
            ok_x,
            by,
            bw,
            bh,
            Some(dlg),
            Some(HMENU(ID_PWD_OK as *mut _)),
            Some(hinst),
            None,
        ) {
            SendMessageW(b, WM_SETFONT, Some(WPARAM(font_bold.0 as usize)), Some(LPARAM(1)));
        }

        if let Ok(b) = CreateWindowExW(
            Default::default(),
            w!("BUTTON"),
            w!("Cancel"),
            WS_CHILD
                | WS_VISIBLE
                | WS_TABSTOP
                | windows::Win32::UI::WindowsAndMessaging::WINDOW_STYLE(BS_OWNERDRAW),
            cancel_x,
            by,
            bw,
            bh,
            Some(dlg),
            Some(HMENU(ID_PWD_CANCEL as *mut _)),
            Some(hinst),
            None,
        ) {
            state.cancel_btn = b;
            SendMessageW(b, WM_SETFONT, Some(WPARAM(font.0 as usize)), Some(LPARAM(1)));
        }

        let _ = EnableWindow(owner, false);
        let _ = ShowWindow(dlg, SW_SHOW);

        let mut msg = MSG::default();
        while !state.done && GetMessageW(&mut msg, None, 0, 0).as_bool() {
            if msg.message == WM_KEYDOWN {
                if msg.wParam.0 == 0x0D {
                    let on_cancel = !state.cancel_btn.0.is_null() && GetFocus() == state.cancel_btn;
                    capture_and_close(dlg, &mut state, !on_cancel);
                    continue;
                } else if msg.wParam.0 == 0x1B {
                    capture_and_close(dlg, &mut state, false);
                    continue;
                }
            }
            if IsDialogMessageW(dlg, &msg).as_bool() {
                continue;
            }
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }

        let _ = EnableWindow(owner, true);
        let _ = SetFocus(Some(owner));
        let _ = DeleteObject(HGDIOBJ(bg_brush.0));
        let _ = DeleteObject(HGDIOBJ(edit_brush.0));
        let _ = DeleteObject(HGDIOBJ(font.0));
        let _ = DeleteObject(HGDIOBJ(font_bold.0));
    }

    if state.ok {
        Some(state.value)
    } else {
        None
    }
}

unsafe fn capture_and_close(dlg: HWND, state: &mut PasswordState, accept: bool) {
    if accept {
        let len = GetWindowTextLengthW(state.edit);
        if len > 0 {
            let mut buf = vec![0u16; len as usize + 1];
            let copied = GetWindowTextW(state.edit, &mut buf);
            state.value = String::from_utf16_lossy(&buf[..copied as usize]);
        }
        state.ok = true;
    }
    state.done = true;
    let _ = DestroyWindow(dlg);
}

unsafe extern "system" fn pwd_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut PasswordState;
    match msg {
        WM_CREATE => LRESULT(0),
        windows::Win32::UI::WindowsAndMessaging::WM_ERASEBKGND => {
            if !ptr.is_null() {
                let s = &*ptr;
                let hdc = windows::Win32::Graphics::Gdi::HDC(wparam.0 as *mut _);
                let mut crc = RECT::default();
                let _ = windows::Win32::UI::WindowsAndMessaging::GetClientRect(hwnd, &mut crc);
                FillRect(hdc, &crc, s.bg_brush);
                return LRESULT(1);
            }
            LRESULT(1)
        }
        WM_CTLCOLORSTATIC => {
            if !ptr.is_null() {
                let s = &*ptr;
                let hdc = windows::Win32::Graphics::Gdi::HDC(wparam.0 as *mut _);
                SetTextColor(hdc, rgb_to_colorref(s.colors.text));
                SetBkColor(hdc, rgb_to_colorref(s.colors.bg));
                return LRESULT(s.bg_brush.0 as isize);
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_CTLCOLOREDIT => {
            if !ptr.is_null() {
                let s = &*ptr;
                let hdc = windows::Win32::Graphics::Gdi::HDC(wparam.0 as *mut _);
                SetTextColor(hdc, rgb_to_colorref(s.colors.input_text));
                SetBkColor(hdc, rgb_to_colorref(s.colors.input_bg));
                return LRESULT(s.edit_brush.0 as isize);
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_DRAWITEM => {
            if !ptr.is_null() {
                let s = &*ptr;
                let dis = &*(lparam.0 as *const DRAWITEMSTRUCT);
                if dis.CtlID == ID_PWD_OK as u32 {
                    draw_themed_button(dis, "Open", true, &s.colors, s.font_bold);
                    return LRESULT(1);
                } else if dis.CtlID == ID_PWD_CANCEL as u32 {
                    draw_themed_button(dis, "Cancel", false, &s.colors, s.font);
                    return LRESULT(1);
                }
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_COMMAND => {
            if !ptr.is_null() {
                let id = wparam.0 & 0xFFFF;
                if id == ID_PWD_OK {
                    capture_and_close(hwnd, &mut *ptr, true);
                    return LRESULT(0);
                } else if id == ID_PWD_CANCEL {
                    capture_and_close(hwnd, &mut *ptr, false);
                    return LRESULT(0);
                }
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_CLOSE => {
            if !ptr.is_null() {
                capture_and_close(hwnd, &mut *ptr, false);
                return LRESULT(0);
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_DESTROY => {
            if !ptr.is_null() {
                (*ptr).done = true;
            }
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn format_file_size_boundaries() {
        assert_eq!(format_file_size(0), "0 B");
        assert_eq!(format_file_size(1023), "1023 B");
        assert_eq!(format_file_size(1024), "1.0 KB (1024 bytes)");
        assert_eq!(format_file_size(1536), "1.5 KB (1536 bytes)");
        assert_eq!(format_file_size(1024 * 1024), "1.00 MB (1048576 bytes)");
    }
}
