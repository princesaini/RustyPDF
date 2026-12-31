//! Minimal, zero-dependency dynamic-loading FFI wrapper for PDFium (`pdfium.dll`).
//!
//! Only binds the exact C functions needed by RustyPDF.
#![allow(non_camel_case_types, non_snake_case, dead_code)]

use std::ffi::{c_char, c_double, c_int, c_uchar, c_ulong, c_ushort, c_void, CString};
use std::path::Path;
use std::ptr;
use std::sync::OnceLock;

pub type FPDF_DOCUMENT = *mut c_void;
pub type FPDF_PAGE = *mut c_void;
pub type FPDF_BITMAP = *mut c_void;
pub type FPDF_TEXTPAGE = *mut c_void;
pub type FPDF_SCHHANDLE = *mut c_void;
pub type FPDF_BOOKMARK = *mut c_void;
pub type FPDF_DEST = *mut c_void;
pub type FPDF_ACTION = *mut c_void;
pub type FPDF_LINK = *mut c_void;
pub type FPDF_PAGEOBJECT = *mut c_void;
pub type FPDF_FORMHANDLE = *mut c_void;
pub type FPDF_BOOL = c_int;
pub type FPDF_DWORD = c_ulong;

/// Pinned zero-callback FPDF_FORMFILLINFO (version 1). Over-sized and 8-byte aligned so all
/// PDFium v1/v2 callback fields are safely NULL.
#[repr(C, align(8))]
pub struct FormFillInfo {
    pub version: c_int,
    _zeros: [u8; 508],
}

impl FormFillInfo {
    pub fn new() -> Self {
        Self {
            version: 1,
            _zeros: [0u8; 508],
        }
    }
}

pub const FPDF_PAGEOBJ_IMAGE: c_int = 3;
pub const FPDF_PAGEOBJ_FORM: c_int = 5;

pub const FPDF_ERR_SUCCESS: c_ulong = 0;
pub const FPDF_ERR_FILE: c_ulong = 2;
pub const FPDF_ERR_FORMAT: c_ulong = 3;
pub const FPDF_ERR_PASSWORD: c_ulong = 4;
pub const FPDF_ERR_SECURITY: c_ulong = 5;

pub const FPDF_ANNOT: c_int = 0x01;
pub const FPDF_LCD_TEXT: c_int = 0x02;
pub const FPDF_PRINTING: c_int = 0x800;

pub const FPDF_MATCHCASE: c_ulong = 0x0000_0001;
pub const FPDF_MATCHWHOLEWORD: c_ulong = 0x0000_0002;

pub const FPDF_BITMAP_GRAY: c_int = 1;
pub const FPDF_BITMAP_BGR: c_int = 2;
pub const FPDF_BITMAP_BGRX: c_int = 3;
pub const FPDF_BITMAP_BGRA: c_int = 4;
pub const FPDF_BITMAP_BGRA_PREMUL: c_int = 5;

pub const PDFACTION_GOTO: c_ulong = 1;
pub const PDFACTION_URI: c_ulong = 3;

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct FS_SIZEF {
    pub width: f32,
    pub height: f32,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct FS_RECTF {
    pub left: f32,
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
}

// Kernel32 imports solely for safe LoadLibraryExW / GetProcAddress (avoids extra crate overhead).
const LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR: u32 = 0x0000_0100;
const LOAD_LIBRARY_SEARCH_SYSTEM32: u32 = 0x0000_0800;

#[link(name = "kernel32")]
extern "system" {
    fn LoadLibraryExW(
        lpLibFileName: *const u16,
        hFile: *mut c_void,
        dwFlags: u32,
    ) -> *mut c_void;
    fn GetProcAddress(hModule: *mut c_void, lpProcName: *const c_char) -> *mut c_void;
    fn FreeLibrary(hLibModule: *mut c_void) -> c_int;
}

pub struct PdfiumApi {
    _module: *mut c_void,
    pub init_library: unsafe extern "C" fn(),
    pub destroy_library: unsafe extern "C" fn(),
    pub load_document: unsafe extern "C" fn(*const c_char, *const c_char) -> FPDF_DOCUMENT,
    pub load_mem_document: unsafe extern "C" fn(*const c_void, c_int, *const c_char) -> FPDF_DOCUMENT,
    pub close_document: unsafe extern "C" fn(FPDF_DOCUMENT),
    pub get_last_error: unsafe extern "C" fn() -> c_ulong,
    pub get_page_count: unsafe extern "C" fn(FPDF_DOCUMENT) -> c_int,
    pub get_page_size_by_index_f: unsafe extern "C" fn(FPDF_DOCUMENT, c_int, *mut FS_SIZEF) -> FPDF_BOOL,
    pub load_page: unsafe extern "C" fn(FPDF_DOCUMENT, c_int) -> FPDF_PAGE,
    pub close_page: unsafe extern "C" fn(FPDF_PAGE),
    pub get_page_width_f: unsafe extern "C" fn(FPDF_PAGE) -> f32,
    pub get_page_height_f: unsafe extern "C" fn(FPDF_PAGE) -> f32,
    pub bitmap_create_ex:
        unsafe extern "C" fn(c_int, c_int, c_int, *mut c_void, c_int) -> FPDF_BITMAP,
    pub bitmap_fill_rect: unsafe extern "C" fn(FPDF_BITMAP, c_int, c_int, c_int, c_int, FPDF_DWORD) -> FPDF_BOOL,
    pub bitmap_destroy: unsafe extern "C" fn(FPDF_BITMAP),
    pub render_page_bitmap:
        unsafe extern "C" fn(FPDF_BITMAP, FPDF_PAGE, c_int, c_int, c_int, c_int, c_int, c_int),
    pub render_page:
        unsafe extern "C" fn(*mut c_void, FPDF_PAGE, c_int, c_int, c_int, c_int, c_int, c_int) -> FPDF_BOOL,
    pub page_to_device: unsafe extern "C" fn(
        FPDF_PAGE,
        c_int,
        c_int,
        c_int,
        c_int,
        c_int,
        c_double,
        c_double,
        *mut c_int,
        *mut c_int,
    ) -> FPDF_BOOL,
    pub device_to_page: unsafe extern "C" fn(
        FPDF_PAGE,
        c_int,
        c_int,
        c_int,
        c_int,
        c_int,
        c_int,
        c_int,
        *mut c_double,
        *mut c_double,
    ) -> FPDF_BOOL,
    pub text_load_page: unsafe extern "C" fn(FPDF_PAGE) -> FPDF_TEXTPAGE,
    pub text_close_page: unsafe extern "C" fn(FPDF_TEXTPAGE),
    pub text_count_chars: unsafe extern "C" fn(FPDF_TEXTPAGE) -> c_int,
    pub text_get_char_box: unsafe extern "C" fn(
        FPDF_TEXTPAGE,
        c_int,
        *mut c_double,
        *mut c_double,
        *mut c_double,
        *mut c_double,
    ) -> FPDF_BOOL,
    pub text_get_char_index_at_pos:
        unsafe extern "C" fn(FPDF_TEXTPAGE, c_double, c_double, c_double, c_double) -> c_int,
    pub text_get_text: unsafe extern "C" fn(FPDF_TEXTPAGE, c_int, c_int, *mut c_ushort) -> c_int,
    pub text_count_rects: unsafe extern "C" fn(FPDF_TEXTPAGE, c_int, c_int) -> c_int,
    pub text_get_rect: unsafe extern "C" fn(
        FPDF_TEXTPAGE,
        c_int,
        *mut c_double,
        *mut c_double,
        *mut c_double,
        *mut c_double,
    ) -> FPDF_BOOL,
    pub text_find_start:
        unsafe extern "C" fn(FPDF_TEXTPAGE, *const c_ushort, c_ulong, c_int) -> FPDF_SCHHANDLE,
    pub text_find_next: unsafe extern "C" fn(FPDF_SCHHANDLE) -> FPDF_BOOL,
    pub text_get_sch_result_index: unsafe extern "C" fn(FPDF_SCHHANDLE) -> c_int,
    pub text_get_sch_count: unsafe extern "C" fn(FPDF_SCHHANDLE) -> c_int,
    pub text_find_close: unsafe extern "C" fn(FPDF_SCHHANDLE),
    pub bookmark_get_first_child:
        unsafe extern "C" fn(FPDF_DOCUMENT, FPDF_BOOKMARK) -> FPDF_BOOKMARK,
    pub bookmark_get_next_sibling:
        unsafe extern "C" fn(FPDF_DOCUMENT, FPDF_BOOKMARK) -> FPDF_BOOKMARK,
    pub bookmark_get_title:
        unsafe extern "C" fn(FPDF_BOOKMARK, *mut c_void, c_ulong) -> c_ulong,
    pub bookmark_get_dest: unsafe extern "C" fn(FPDF_DOCUMENT, FPDF_BOOKMARK) -> FPDF_DEST,
    pub bookmark_get_action: unsafe extern "C" fn(FPDF_BOOKMARK) -> FPDF_ACTION,
    pub action_get_type: unsafe extern "C" fn(FPDF_ACTION) -> c_ulong,
    pub action_get_dest: unsafe extern "C" fn(FPDF_DOCUMENT, FPDF_ACTION) -> FPDF_DEST,
    pub action_get_uri_path:
        unsafe extern "C" fn(FPDF_DOCUMENT, FPDF_ACTION, *mut c_void, c_ulong) -> c_ulong,
    pub dest_get_dest_page_index: unsafe extern "C" fn(FPDF_DOCUMENT, FPDF_DEST) -> c_int,
    pub link_enumerate: unsafe extern "C" fn(FPDF_PAGE, *mut c_int, *mut FPDF_LINK) -> FPDF_BOOL,
    pub link_get_annot_rect: unsafe extern "C" fn(FPDF_LINK, *mut FS_RECTF) -> FPDF_BOOL,
    pub link_get_dest: unsafe extern "C" fn(FPDF_DOCUMENT, FPDF_LINK) -> FPDF_DEST,
    pub link_get_action: unsafe extern "C" fn(FPDF_LINK) -> FPDF_ACTION,
    pub get_meta_text:
        unsafe extern "C" fn(FPDF_DOCUMENT, *const c_char, *mut c_void, c_ulong) -> c_ulong,
    pub get_page_label:
        unsafe extern "C" fn(FPDF_DOCUMENT, c_int, *mut c_void, c_ulong) -> c_ulong,
    pub page_count_objects: unsafe extern "C" fn(FPDF_PAGE) -> c_int,
    pub page_get_object: unsafe extern "C" fn(FPDF_PAGE, c_int) -> FPDF_PAGEOBJECT,
    pub form_obj_count_objects: unsafe extern "C" fn(FPDF_PAGEOBJECT) -> c_int,
    pub form_obj_get_object: unsafe extern "C" fn(FPDF_PAGEOBJECT, c_int) -> FPDF_PAGEOBJECT,
    pub page_obj_get_type: unsafe extern "C" fn(FPDF_PAGEOBJECT) -> c_int,
    pub page_obj_get_bounds:
        unsafe extern "C" fn(FPDF_PAGEOBJECT, *mut f32, *mut f32, *mut f32, *mut f32) -> FPDF_BOOL,
    pub image_obj_get_rendered_bitmap:
        unsafe extern "C" fn(FPDF_DOCUMENT, FPDF_PAGE, FPDF_PAGEOBJECT) -> FPDF_BITMAP,
    pub image_obj_get_bitmap: unsafe extern "C" fn(FPDF_PAGEOBJECT) -> FPDF_BITMAP,
    pub bitmap_get_buffer: unsafe extern "C" fn(FPDF_BITMAP) -> *mut c_void,
    pub bitmap_get_width: unsafe extern "C" fn(FPDF_BITMAP) -> c_int,
    pub bitmap_get_height: unsafe extern "C" fn(FPDF_BITMAP) -> c_int,
    pub bitmap_get_stride: unsafe extern "C" fn(FPDF_BITMAP) -> c_int,
    pub bitmap_get_format: unsafe extern "C" fn(FPDF_BITMAP) -> c_int,
    pub init_form_fill_env:
        unsafe extern "C" fn(FPDF_DOCUMENT, *mut FormFillInfo) -> FPDF_FORMHANDLE,
    pub exit_form_fill_env: unsafe extern "C" fn(FPDF_FORMHANDLE),
    pub ffl_draw: unsafe extern "C" fn(
        FPDF_FORMHANDLE,
        FPDF_BITMAP,
        FPDF_PAGE,
        c_int,
        c_int,
        c_int,
        c_int,
        c_int,
        c_int,
    ),
    pub form_on_after_load_page: unsafe extern "C" fn(FPDF_PAGE, FPDF_FORMHANDLE),
    pub form_on_before_close_page: unsafe extern "C" fn(FPDF_PAGE, FPDF_FORMHANDLE),
    pub set_form_field_highlight_alpha: unsafe extern "C" fn(FPDF_FORMHANDLE, c_uchar),
}

unsafe impl Send for PdfiumApi {}
unsafe impl Sync for PdfiumApi {}

static PDFIUM: OnceLock<Result<PdfiumApi, String>> = OnceLock::new();

impl PdfiumApi {
    pub fn global() -> Result<&'static Self, &'static str> {
        match PDFIUM.get_or_init(Self::load) {
            Ok(api) => Ok(api),
            Err(e) => Err(e.as_str()),
        }
    }

    fn load_module() -> Result<*mut c_void, String> {
        // Security: load ONLY the full path beside RustyPDF.exe with restricted search flags
        // to prevent DLL planting from the current working directory (e.g. a PDF's folder).
        let exe = std::env::current_exe()
            .map_err(|e| format!("Could not determine RustyPDF.exe path: {e}"))?;
        let dir = exe
            .parent()
            .ok_or_else(|| "Could not determine RustyPDF.exe directory.".to_string())?;
        let dll_path = dir.join("pdfium.dll");
        if !dll_path.is_file() {
            return Err(format!(
                "Could not find pdfium.dll at {}. Place pdfium.dll next to RustyPDF.exe.",
                dll_path.display()
            ));
        }
        let wide: Vec<u16> = dll_path
            .as_os_str()
            .to_string_lossy()
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();
        let h = unsafe {
            LoadLibraryExW(
                wide.as_ptr(),
                ptr::null_mut(),
                LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_SYSTEM32,
            )
        };
        if h.is_null() {
            Err(format!(
                "Failed to load pdfium.dll from {}. Ensure it is a valid x64 PDFium binary.",
                dll_path.display()
            ))
        } else {
            Ok(h)
        }
    }

    fn sym<T>(module: *mut c_void, name: &str) -> Result<T, String> {
        let cname = CString::new(name).map_err(|e| e.to_string())?;
        let ptr = unsafe { GetProcAddress(module, cname.as_ptr()) };
        if ptr.is_null() {
            return Err(format!("Missing PDFium symbol: {name}"));
        }
        // SAFETY: Caller supplies the exact C function pointer signature matching PDFium's ABI.
        Ok(unsafe { std::mem::transmute_copy::<*mut c_void, T>(&ptr) })
    }

    fn load() -> Result<Self, String> {
        let module = Self::load_module()?;
        let res = (|| -> Result<Self, String> {
            Ok(Self {
                _module: module,
                init_library: Self::sym(module, "FPDF_InitLibrary")?,
                destroy_library: Self::sym(module, "FPDF_DestroyLibrary")?,
                load_document: Self::sym(module, "FPDF_LoadDocument")?,
                load_mem_document: Self::sym(module, "FPDF_LoadMemDocument")?,
                close_document: Self::sym(module, "FPDF_CloseDocument")?,
                get_last_error: Self::sym(module, "FPDF_GetLastError")?,
                get_page_count: Self::sym(module, "FPDF_GetPageCount")?,
                get_page_size_by_index_f: Self::sym(module, "FPDF_GetPageSizeByIndexF")?,
                load_page: Self::sym(module, "FPDF_LoadPage")?,
                close_page: Self::sym(module, "FPDF_ClosePage")?,
                get_page_width_f: Self::sym(module, "FPDF_GetPageWidthF")?,
                get_page_height_f: Self::sym(module, "FPDF_GetPageHeightF")?,
                bitmap_create_ex: Self::sym(module, "FPDFBitmap_CreateEx")?,
                bitmap_fill_rect: Self::sym(module, "FPDFBitmap_FillRect")?,
                bitmap_destroy: Self::sym(module, "FPDFBitmap_Destroy")?,
                render_page_bitmap: Self::sym(module, "FPDF_RenderPageBitmap")?,
                render_page: Self::sym(module, "FPDF_RenderPage")?,
                page_to_device: Self::sym(module, "FPDF_PageToDevice")?,
                device_to_page: Self::sym(module, "FPDF_DeviceToPage")?,
                text_load_page: Self::sym(module, "FPDFText_LoadPage")?,
                text_close_page: Self::sym(module, "FPDFText_ClosePage")?,
                text_count_chars: Self::sym(module, "FPDFText_CountChars")?,
                text_get_char_box: Self::sym(module, "FPDFText_GetCharBox")?,
                text_get_char_index_at_pos: Self::sym(module, "FPDFText_GetCharIndexAtPos")?,
                text_get_text: Self::sym(module, "FPDFText_GetText")?,
                text_count_rects: Self::sym(module, "FPDFText_CountRects")?,
                text_get_rect: Self::sym(module, "FPDFText_GetRect")?,
                text_find_start: Self::sym(module, "FPDFText_FindStart")?,
                text_find_next: Self::sym(module, "FPDFText_FindNext")?,
                text_get_sch_result_index: Self::sym(module, "FPDFText_GetSchResultIndex")?,
                text_get_sch_count: Self::sym(module, "FPDFText_GetSchCount")?,
                text_find_close: Self::sym(module, "FPDFText_FindClose")?,
                bookmark_get_first_child: Self::sym(module, "FPDFBookmark_GetFirstChild")?,
                bookmark_get_next_sibling: Self::sym(module, "FPDFBookmark_GetNextSibling")?,
                bookmark_get_title: Self::sym(module, "FPDFBookmark_GetTitle")?,
                bookmark_get_dest: Self::sym(module, "FPDFBookmark_GetDest")?,
                bookmark_get_action: Self::sym(module, "FPDFBookmark_GetAction")?,
                action_get_type: Self::sym(module, "FPDFAction_GetType")?,
                action_get_dest: Self::sym(module, "FPDFAction_GetDest")?,
                action_get_uri_path: Self::sym(module, "FPDFAction_GetURIPath")?,
                dest_get_dest_page_index: Self::sym(module, "FPDFDest_GetDestPageIndex")?,
                link_enumerate: Self::sym(module, "FPDFLink_Enumerate")?,
                link_get_annot_rect: Self::sym(module, "FPDFLink_GetAnnotRect")?,
                link_get_dest: Self::sym(module, "FPDFLink_GetDest")?,
                link_get_action: Self::sym(module, "FPDFLink_GetAction")?,
                get_meta_text: Self::sym(module, "FPDF_GetMetaText")?,
                get_page_label: Self::sym(module, "FPDF_GetPageLabel")?,
                page_count_objects: Self::sym(module, "FPDFPage_CountObjects")?,
                page_get_object: Self::sym(module, "FPDFPage_GetObject")?,
                form_obj_count_objects: Self::sym(module, "FPDFFormObj_CountObjects")?,
                form_obj_get_object: Self::sym(module, "FPDFFormObj_GetObject")?,
                page_obj_get_type: Self::sym(module, "FPDFPageObj_GetType")?,
                page_obj_get_bounds: Self::sym(module, "FPDFPageObj_GetBounds")?,
                image_obj_get_rendered_bitmap: Self::sym(module, "FPDFImageObj_GetRenderedBitmap")?,
                image_obj_get_bitmap: Self::sym(module, "FPDFImageObj_GetBitmap")?,
                bitmap_get_buffer: Self::sym(module, "FPDFBitmap_GetBuffer")?,
                bitmap_get_width: Self::sym(module, "FPDFBitmap_GetWidth")?,
                bitmap_get_height: Self::sym(module, "FPDFBitmap_GetHeight")?,
                bitmap_get_stride: Self::sym(module, "FPDFBitmap_GetStride")?,
                bitmap_get_format: Self::sym(module, "FPDFBitmap_GetFormat")?,
                init_form_fill_env: Self::sym(module, "FPDFDOC_InitFormFillEnvironment")?,
                exit_form_fill_env: Self::sym(module, "FPDFDOC_ExitFormFillEnvironment")?,
                ffl_draw: Self::sym(module, "FPDF_FFLDraw")?,
                form_on_after_load_page: Self::sym(module, "FORM_OnAfterLoadPage")?,
                form_on_before_close_page: Self::sym(module, "FORM_OnBeforeClosePage")?,
                set_form_field_highlight_alpha: Self::sym(module, "FPDF_SetFormFieldHighlightAlpha")?,
            })
        })();
        match res {
            Ok(api) => {
                unsafe { (api.init_library)() };
                Ok(api)
            }
            Err(e) => {
                unsafe { FreeLibrary(module) };
                Err(e)
            }
        }
    }

    pub fn load_file(
        &self,
        path: &Path,
        password: Option<&str>,
    ) -> Result<(FPDF_DOCUMENT, Option<Vec<u8>>), c_ulong> {
        let pwd = password.and_then(|s| CString::new(s).ok());
        let pwd_ptr = pwd.as_ref().map_or(ptr::null(), |c| c.as_ptr());

        // Fast lazy-stream path via UTF-8 filename first.
        if let Some(s) = path.to_str() {
            if let Ok(cpath) = CString::new(s) {
                let doc = unsafe { (self.load_document)(cpath.as_ptr(), pwd_ptr) };
                if !doc.is_null() {
                    return Ok((doc, None));
                }
                let err = unsafe { (self.get_last_error)() };
                // Only fall back to memory read on FPDF_ERR_FILE (e.g. non-ASCII path quirk).
                if err != FPDF_ERR_FILE {
                    return Err(err);
                }
            }
        }

        // Fallback: read file using Windows wide-path API and pass buffer to PDFium.
        let bytes = std::fs::read(path).map_err(|_| FPDF_ERR_FILE)?;
        if bytes.len() > c_int::MAX as usize {
            return Err(FPDF_ERR_FILE);
        }
        let doc = unsafe {
            (self.load_mem_document)(
                bytes.as_ptr() as *const c_void,
                bytes.len() as c_int,
                pwd_ptr,
            )
        };
        if doc.is_null() {
            Err(unsafe { (self.get_last_error)() })
        } else {
            Ok((doc, Some(bytes)))
        }
    }

    pub fn read_utf16_string(
        f: impl Fn(*mut c_void, c_ulong) -> c_ulong,
    ) -> String {
        let len = f(ptr::null_mut(), 0);
        if len <= 2 {
            return String::new();
        }
        let mut buf = vec![0u16; (len as usize).div_ceil(2)];
        f(buf.as_mut_ptr() as *mut c_void, (buf.len() * 2) as c_ulong);
        while buf.last() == Some(&0) {
            buf.pop();
        }
        String::from_utf16_lossy(&buf)
    }

    pub fn read_uri_string(
        &self,
        doc: FPDF_DOCUMENT,
        action: FPDF_ACTION,
    ) -> String {
        let len = unsafe { (self.action_get_uri_path)(doc, action, ptr::null_mut(), 0) };
        if len <= 1 {
            return String::new();
        }
        let mut buf = vec![0u8; len as usize];
        unsafe {
            (self.action_get_uri_path)(doc, action, buf.as_mut_ptr() as *mut c_void, len);
        }
        while buf.last() == Some(&0) {
            buf.pop();
        }
        String::from_utf8_lossy(&buf).into_owned()
    }
}

pub fn describe_error(code: c_ulong) -> &'static str {
    match code {
        FPDF_ERR_FILE => "File not found or could not be opened.",
        FPDF_ERR_FORMAT => "Not a valid PDF file or the file is corrupted.",
        FPDF_ERR_PASSWORD => "Password required or incorrect password.",
        FPDF_ERR_SECURITY => "Unsupported PDF security scheme.",
        _ => "Failed to open PDF document.",
    }
}
