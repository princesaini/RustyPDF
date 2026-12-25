use crate::dialog::to_wide;
use crate::document::Document;
use crate::pdfium::FPDF_PRINTING;
use std::ffi::c_int;
use windows::core::PCWSTR;
use windows::Win32::Foundation::{GlobalFree, HWND};
use windows::Win32::Graphics::Gdi::{DeleteDC, GetDeviceCaps, HORZRES, VERTRES};
use windows::Win32::Storage::Xps::{EndDoc, EndPage, StartDocW, StartPage, DOCINFOW};
use windows::Win32::UI::Controls::Dialogs::{
    PrintDlgW, PD_ALLPAGES, PD_NOSELECTION, PD_PAGENUMS, PD_RETURNDC, PRINTDLGEX_FLAGS, PRINTDLGW,
};

/// Prints the current PDF document using the native Windows Print dialog and GDI HDC.
pub fn print_document(owner: HWND, doc: &Document, current_page: usize, rotate: i32) {
    let total = doc.page_count();
    if total == 0 {
        return;
    }

    let max_u16 = total.min(u16::MAX as usize) as u16;
    let mut pd = PRINTDLGW {
        lStructSize: std::mem::size_of::<PRINTDLGW>() as u32,
        hwndOwner: owner,
        Flags: PD_RETURNDC | PD_NOSELECTION | PD_ALLPAGES,
        nFromPage: 1,
        nToPage: max_u16,
        nMinPage: 1,
        nMaxPage: max_u16,
        nCopies: 1,
        ..Default::default()
    };
    let _ = current_page;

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
        return;
    }

    let (start_idx, end_idx) = if (pd.Flags & PD_PAGENUMS) != PRINTDLGEX_FLAGS(0) {
        let s = (pd.nFromPage.max(1) as usize - 1).min(total - 1);
        let e = (pd.nToPage.max(pd.nFromPage) as usize - 1).min(total - 1);
        (s, e)
    } else {
        (0, total - 1)
    };

    let doc_name = to_wide(&doc.title);
    let di = DOCINFOW {
        cbSize: std::mem::size_of::<DOCINFOW>() as i32,
        lpszDocName: PCWSTR(doc_name.as_ptr()),
        ..Default::default()
    };

    let api = doc.api();
    let handle = doc.raw_handle();

    unsafe {
        if StartDocW(pd.hDC, &di) > 0 {
            let dev_w = GetDeviceCaps(Some(pd.hDC), HORZRES).max(1);
            let dev_h = GetDeviceCaps(Some(pd.hDC), VERTRES).max(1);

            for page_idx in start_idx..=end_idx {
                if StartPage(pd.hDC) <= 0 {
                    break;
                }
                let page = (api.load_page)(handle, page_idx as c_int);
                if !page.is_null() {
                    let (pw, ph) = doc.rotated_page_size(page_idx, rotate);
                    let scale = (dev_w as f32 / pw.max(1.0)).min(dev_h as f32 / ph.max(1.0));
                    let rw = (pw * scale).round() as c_int;
                    let rh = (ph * scale).round() as c_int;
                    let ox = (dev_w - rw) / 2;
                    let oy = (dev_h - rh) / 2;

                    (api.render_page)(
                        pd.hDC.0,
                        page,
                        ox,
                        oy,
                        rw,
                        rh,
                        rotate & 3,
                        FPDF_PRINTING,
                    );
                    (api.close_page)(page);
                }
                let _ = EndPage(pd.hDC);
            }
            let _ = EndDoc(pd.hDC);
        }

        let _ = DeleteDC(pd.hDC);
        if !pd.hDevMode.is_invalid() && !pd.hDevMode.0.is_null() {
            let _ = GlobalFree(Some(pd.hDevMode));
        }
        if !pd.hDevNames.is_invalid() && !pd.hDevNames.0.is_null() {
            let _ = GlobalFree(Some(pd.hDevNames));
        }
    }
}
