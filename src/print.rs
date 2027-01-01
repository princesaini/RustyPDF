use crate::dialog::to_wide;
use crate::document::Document;
use crate::pdfium::{FPDF_ANNOT, FPDF_BITMAP_BGRX, FPDF_PRINTING};
use std::cell::Cell;
use std::ffi::c_int;
use windows::core::{w, BOOL, PCWSTR};
use windows::Win32::Foundation::{GlobalFree, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    DeleteDC, GetDeviceCaps, HDC, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DEVMODEW,
    DIB_RGB_COLORS, DMORIENT_LANDSCAPE, DMORIENT_PORTRAIT, DM_ORIENTATION, HORZRES, ResetDCW,
    SRCCOPY, StretchDIBits, VERTRES,
};
use windows::Win32::Storage::Xps::{AbortDoc, EndDoc, EndPage, SetAbortProc, StartDocW, StartPage, DOCINFOW};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Memory::{GlobalLock, GlobalUnlock};
use windows::Win32::UI::Controls::Dialogs::{
    PrintDlgW, PD_ALLPAGES, PD_COLLATE, PD_NOSELECTION, PD_PAGENUMS, PD_RETURNDC,
    PD_USEDEVMODECOPIESANDCOLLATE, PRINTDLGEX_FLAGS, PRINTDLGW,
};
use windows::Win32::UI::Input::KeyboardAndMouse::EnableWindow;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetWindowRect,
    IsDialogMessageW, PeekMessageW, RegisterClassW, SetWindowTextW, ShowWindow, TranslateMessage,
    HMENU, MSG, PM_REMOVE, SW_SHOW, WM_COMMAND, WNDCLASSW, WS_CAPTION, WS_CHILD, WS_POPUP,
    WS_SYSMENU, WS_VISIBLE,
};

struct OwnerDisableGuard(HWND);

impl OwnerDisableGuard {
    fn acquire(owner: HWND) -> Self {
        unsafe {
            let _ = EnableWindow(owner, false);
        }
        Self(owner)
    }
}

impl Drop for OwnerDisableGuard {
    fn drop(&mut self) {
        unsafe {
            let _ = EnableWindow(self.0, true);
        }
    }
}

thread_local! {
    static PRINT_ABORTED: Cell<bool> = const { Cell::new(false) };
}

unsafe extern "system" fn print_abort_proc(_hdc: HDC, _error: i32) -> BOOL {
    let mut msg = MSG::default();
    while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
        let _ = TranslateMessage(&msg);
        DispatchMessageW(&msg);
    }
    BOOL((!PRINT_ABORTED.get()) as i32)
}

unsafe extern "system" fn progress_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_COMMAND if (wparam.0 & 0xFFFF) == 1 => {
            PRINT_ABORTED.set(true);
            LRESULT(0)
        }
        windows::Win32::UI::WindowsAndMessaging::WM_CLOSE => {
            PRINT_ABORTED.set(true);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

fn create_progress_window(owner: HWND) -> (HWND, HWND) {
    let class = w!("RustyPDF_PrintProgress");
    let Ok(hinst) = (unsafe { GetModuleHandleW(None) }) else {
        return (HWND::default(), HWND::default());
    };
    let wc = WNDCLASSW {
        lpfnWndProc: Some(progress_wnd_proc),
        hInstance: hinst.into(),
        lpszClassName: class,
        ..Default::default()
    };
    unsafe {
        let _ = RegisterClassW(&wc);
    }
    let mut ow = RECT::default();
    let _ = unsafe { GetWindowRect(owner, &mut ow) };
    let dw = 300;
    let dh = 120;
    let x = ow.left + ((ow.right - ow.left) - dw) / 2;
    let y = ow.top + ((ow.bottom - ow.top) - dh) / 2;
    let Ok(dlg) = (unsafe {
        CreateWindowExW(
            Default::default(),
            class,
            w!("Printing — RustyPDF"),
            WS_POPUP | WS_CAPTION | WS_SYSMENU | WS_VISIBLE,
            x,
            y,
            dw,
            dh,
            Some(owner),
            None,
            Some(hinst.into()),
            None,
        )
    }) else {
        return (HWND::default(), HWND::default());
    };
    let lbl = unsafe {
        CreateWindowExW(
            Default::default(),
            w!("STATIC"),
            w!("Preparing document..."),
            WS_CHILD | WS_VISIBLE,
            18,
            16,
            250,
            22,
            Some(dlg),
            None,
            Some(hinst.into()),
            None,
        )
        .unwrap_or_default()
    };
    let _ = unsafe {
        CreateWindowExW(
            Default::default(),
            w!("BUTTON"),
            w!("Cancel"),
            WS_CHILD | WS_VISIBLE,
            105,
            48,
            80,
            26,
            Some(dlg),
            Some(HMENU(1 as *mut _)),
            Some(hinst.into()),
            None,
        )
    };
    unsafe {
        let _ = ShowWindow(dlg, SW_SHOW);
    }
    (dlg, lbl)
}

fn pump_progress(dlg: HWND) {
    let mut msg = MSG::default();
    unsafe {
        while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
            if !dlg.0.is_null() && IsDialogMessageW(dlg, &msg).as_bool() {
                continue;
            }
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}

/// Prints the current PDF document using the native Windows Print dialog and GDI HDC.
/// Renders annotations (`FPDF_ANNOT`), flattens form fields on a temporary page copy so filled
/// forms print without mutating the open document, respects `nCopies`, matches per-page
/// landscape/portrait orientation when `hDevMode` is available, and supports cancellation.
pub fn print_document(
    owner: HWND,
    doc: &Document,
    _current_page: usize,
    rotate: i32,
) -> Result<(), String> {
    let total = doc.page_count();
    if total == 0 {
        return Ok(());
    }

    let max_u16 = total.min(u16::MAX as usize) as u16;
    let mut pd = PRINTDLGW {
        lStructSize: std::mem::size_of::<PRINTDLGW>() as u32,
        hwndOwner: owner,
        Flags: PD_RETURNDC | PD_NOSELECTION | PD_ALLPAGES | PD_USEDEVMODECOPIESANDCOLLATE,
        nFromPage: 1,
        nToPage: max_u16,
        nMinPage: 1,
        nMaxPage: max_u16,
        nCopies: 1,
        ..Default::default()
    };

    let ok = unsafe { PrintDlgW(&mut pd) };
    if !ok.as_bool() || pd.hDC.is_invalid() || pd.hDC.0.is_null() {
        unsafe {
            if !pd.hDevMode.is_invalid() && !pd.hDevMode.0.is_null() {
                let _ = GlobalFree(Some(pd.hDevMode));
            }
            if !pd.hDevNames.is_invalid() && !pd.hDevNames.0.is_null() {
                let _ = GlobalFree(Some(pd.hDevNames));
            }
        }
        return Ok(());
    }

    let (start_idx, end_idx) = if (pd.Flags & PD_PAGENUMS) != PRINTDLGEX_FLAGS(0) {
        let s = (pd.nFromPage.max(1) as usize - 1).min(total - 1);
        let e = (pd.nToPage.max(pd.nFromPage) as usize - 1).min(total - 1);
        (s, e)
    } else {
        (0, total - 1)
    };

    // If the driver didn't accept PD_USEDEVMODECOPIESANDCOLLATE, loop manually.
    let manual_copies = if (pd.Flags & PD_USEDEVMODECOPIESANDCOLLATE) == PRINTDLGEX_FLAGS(0) {
        pd.nCopies.max(1) as usize
    } else {
        1
    };
    let collate = (pd.Flags & PD_COLLATE) != PRINTDLGEX_FLAGS(0);

    let mut page_order = Vec::with_capacity((end_idx - start_idx + 1) * manual_copies);
    if collate {
        for _ in 0..manual_copies {
            for p in start_idx..=end_idx {
                page_order.push(p);
            }
        }
    } else {
        for p in start_idx..=end_idx {
            for _ in 0..manual_copies {
                page_order.push(p);
            }
        }
    }

    let doc_name = to_wide(&doc.title);
    let di = DOCINFOW {
        cbSize: std::mem::size_of::<DOCINFOW>() as i32,
        lpszDocName: PCWSTR(doc_name.as_ptr()),
        ..Default::default()
    };

    PRINT_ABORTED.set(false);
    // Keep the owner window disabled for the entire print job (RAII guard restores it on any exit).
    let _owner_guard = OwnerDisableGuard::acquire(owner);
    let (prog_dlg, prog_lbl) = create_progress_window(owner);

    let api = doc.api();
    let handle = doc.raw_handle();
    let form_handle = doc.form_handle();
    let mut print_err: Option<String> = None;

    unsafe {
        let _ = SetAbortProc(pd.hDC, Some(print_abort_proc));
        if StartDocW(pd.hDC, &di) <= 0 {
            print_err = Some("Could not start the print job. Check that your printer is ready.".to_string());
        } else {
            let job_count = page_order.len();
            for (step, &page_idx) in page_order.iter().enumerate() {
                pump_progress(prog_dlg);
                if PRINT_ABORTED.get() {
                    break;
                }
                if !prog_lbl.0.is_null() {
                    let txt = to_wide(&format!(
                        "Printing page {} ({} of {})...",
                        page_idx + 1,
                        step + 1,
                        job_count
                    ));
                    let _ = SetWindowTextW(prog_lbl, PCWSTR(txt.as_ptr()));
                }

                // Match paper orientation per page when hDevMode is available.
                let (pw, ph) = doc.rotated_page_size(page_idx, rotate);
                if !pd.hDevMode.is_invalid() && !pd.hDevMode.0.is_null() {
                    let dm_ptr = GlobalLock(pd.hDevMode) as *mut DEVMODEW;
                    if !dm_ptr.is_null() {
                        let desired = if pw > ph {
                            DMORIENT_LANDSCAPE
                        } else {
                            DMORIENT_PORTRAIT
                        };
                        let dm = &mut *dm_ptr;
                        dm.dmFields |= DM_ORIENTATION;
                        dm.Anonymous1.Anonymous1.dmOrientation = desired as i16;
                        let _ = ResetDCW(pd.hDC, dm);
                        let _ = GlobalUnlock(pd.hDevMode);
                    }
                }

                if StartPage(pd.hDC) <= 0 {
                    print_err = Some(format!("Failed while starting page {}.", page_idx + 1));
                    break;
                }

                let page = (api.load_page)(handle, page_idx as c_int);
                if !page.is_null() {
                    let dev_w = GetDeviceCaps(Some(pd.hDC), HORZRES).max(1);
                    let dev_h = GetDeviceCaps(Some(pd.hDC), VERTRES).max(1);
                    let scale = (dev_w as f32 / pw.max(1.0)).min(dev_h as f32 / ph.max(1.0));
                    let rw = (pw * scale).round().max(1.0) as c_int;
                    let rh = (ph * scale).round().max(1.0) as c_int;
                    let ox = (dev_w - rw) / 2;
                    let oy = (dev_h - rh) / 2;

                    if form_handle.is_null() {
                        (api.render_page)(
                            pd.hDC.0,
                            page,
                            ox,
                            oy,
                            rw,
                            rh,
                            rotate & 3,
                            FPDF_PRINTING | FPDF_ANNOT,
                        );
                    } else {
                        // Render annotations + filled AcroForm widgets (including NeedAppearances
                        // fields without /AP streams) using bounded 512px bands (<= 8 MB peak RAM)
                        // without mutating the open document.
                        (api.form_on_after_load_page)(page, form_handle);
                        let max_px = 3600i32;
                        let fit = (max_px as f32 / rw.max(rh) as f32).min(1.0);
                        let bw = ((rw as f32 * fit).round() as c_int).max(1);
                        let bh = ((rh as f32 * fit).round() as c_int).max(1);
                        let band_max = 512i32.min(bh);
                        let stride = (bw as usize) * 4;
                        let mut band_buf = vec![0xFFu8; stride * band_max as usize];
                        let flags = FPDF_PRINTING | FPDF_ANNOT;

                        let mut y = 0i32;
                        while y < bh {
                            if PRINT_ABORTED.get() {
                                break;
                            }
                            let cur_h = (bh - y).min(band_max);
                            let bmp = (api.bitmap_create_ex)(
                                bw,
                                cur_h,
                                FPDF_BITMAP_BGRX,
                                band_buf.as_mut_ptr() as *mut _,
                                stride as c_int,
                            );
                            if !bmp.is_null() {
                                (api.bitmap_fill_rect)(bmp, 0, 0, bw, cur_h, 0xFFFFFFFF);
                                (api.render_page_bitmap)(bmp, page, 0, -y, bw, bh, rotate & 3, flags);
                                (api.ffl_draw)(form_handle, bmp, page, 0, -y, bw, bh, rotate & 3, flags);
                                (api.bitmap_destroy)(bmp);

                                let dst_y = oy + ((y as i64 * rh as i64) / bh as i64) as c_int;
                                let dst_y2 =
                                    oy + (((y + cur_h) as i64 * rh as i64) / bh as i64) as c_int;
                                let bmi = BITMAPINFO {
                                    bmiHeader: BITMAPINFOHEADER {
                                        biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                                        biWidth: bw,
                                        biHeight: -cur_h, // top-down
                                        biPlanes: 1,
                                        biBitCount: 32,
                                        biCompression: BI_RGB.0,
                                        ..Default::default()
                                    },
                                    ..Default::default()
                                };
                                let _ = StretchDIBits(
                                    pd.hDC,
                                    ox,
                                    dst_y,
                                    rw,
                                    (dst_y2 - dst_y).max(1),
                                    0,
                                    0,
                                    bw,
                                    cur_h,
                                    Some(band_buf.as_ptr() as *const _),
                                    &bmi,
                                    DIB_RGB_COLORS,
                                    SRCCOPY,
                                );
                            }
                            y += cur_h;
                        }
                        (api.form_on_before_close_page)(page, form_handle);
                    }
                    (api.close_page)(page);
                }

                if PRINT_ABORTED.get() {
                    break;
                }
                if EndPage(pd.hDC) <= 0 {
                    print_err = Some(format!("Failed while finishing page {}.", page_idx + 1));
                    break;
                }
            }
            if PRINT_ABORTED.get() {
                let _ = AbortDoc(pd.hDC);
            } else if EndDoc(pd.hDC) <= 0 && print_err.is_none() {
                print_err = Some("Failed to finish the print job.".to_string());
            }
        }

        if !prog_dlg.0.is_null() {
            let _ = DestroyWindow(prog_dlg);
        }
        let _ = DeleteDC(pd.hDC);
        if !pd.hDevMode.is_invalid() && !pd.hDevMode.0.is_null() {
            let _ = GlobalFree(Some(pd.hDevMode));
        }
        if !pd.hDevNames.is_invalid() && !pd.hDevNames.0.is_null() {
            let _ = GlobalFree(Some(pd.hDevNames));
        }
    }

    match print_err {
        Some(e) => Err(e),
        None => Ok(()),
    }
}
