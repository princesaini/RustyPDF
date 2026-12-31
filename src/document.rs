use crate::pdfium::{
    FormFillInfo, FS_RECTF, FS_SIZEF, FPDF_ANNOT, FPDF_BITMAP_BGR, FPDF_BITMAP_BGRA,
    FPDF_BITMAP_BGRA_PREMUL, FPDF_BITMAP_BGRX, FPDF_BITMAP_GRAY, FPDF_BOOKMARK, FPDF_DOCUMENT,
    FPDF_FORMHANDLE, FPDF_LCD_TEXT, FPDF_LINK, FPDF_PAGE, FPDF_PAGEOBJECT, FPDF_PAGEOBJ_FORM,
    FPDF_PAGEOBJ_IMAGE, FPDF_TEXTPAGE, PDFACTION_GOTO, PDFACTION_URI, PdfiumApi,
};
use crate::theme::invert_bgrx_soft;
use std::collections::VecDeque;
use std::ffi::{c_double, c_int, c_ulong, CString};
use std::path::{Path, PathBuf};
use std::ptr;

const DEV_SCALE: c_int = 1_000_000;
const DEV_SCALE_F: f64 = 1_000_000.0;

#[derive(Debug)]
pub enum OpenError {
    Load(String),
    Pdfium(c_ulong),
}

/// Exact affine mapping from PDF page-space points -> normalized (0..1) top-left coords at
/// user rotation 0, computed directly from PDFium's `FPDF_PageToDevice` (handles intrinsic
/// `/Rotate`, CropBox origin, and MediaBox offsets identically to PDFium's renderer).
#[derive(Clone, Copy, Debug)]
struct PageTransform {
    /// Output at PDF point (0, 0)
    ox: f64,
    oy: f64,
    /// Delta per 1 pt in PDF X
    xx: f64,
    yx: f64,
    /// Delta per 1 pt in PDF Y
    xy: f64,
    yy: f64,
}

impl PageTransform {
    unsafe fn from_page(api: &PdfiumApi, page: FPDF_PAGE) -> Self {
        let mut x0: c_int = 0;
        let mut y0: c_int = 0;
        let mut x1: c_int = 0;
        let mut y1: c_int = 0;
        let mut x2: c_int = 0;
        let mut y2: c_int = 0;
        let ok0 = (api.page_to_device)(page, 0, 0, DEV_SCALE, DEV_SCALE, 0, 0.0, 0.0, &mut x0, &mut y0);
        let ok1 = (api.page_to_device)(
            page, 0, 0, DEV_SCALE, DEV_SCALE, 0, 1000.0, 0.0, &mut x1, &mut y1,
        );
        let ok2 = (api.page_to_device)(
            page, 0, 0, DEV_SCALE, DEV_SCALE, 0, 0.0, 1000.0, &mut x2, &mut y2,
        );
        if ok0 == 0 || ok1 == 0 || ok2 == 0 {
            let pw = (api.get_page_width_f)(page).max(1.0) as f64;
            let ph = (api.get_page_height_f)(page).max(1.0) as f64;
            return Self {
                ox: 0.0,
                oy: 1.0,
                xx: 1.0 / pw,
                yx: 0.0,
                xy: 0.0,
                yy: -1.0 / ph,
            };
        }
        Self {
            ox: x0 as f64 / DEV_SCALE_F,
            oy: y0 as f64 / DEV_SCALE_F,
            xx: (x1 - x0) as f64 / (DEV_SCALE_F * 1000.0),
            yx: (y1 - y0) as f64 / (DEV_SCALE_F * 1000.0),
            xy: (x2 - x0) as f64 / (DEV_SCALE_F * 1000.0),
            yy: (y2 - y0) as f64 / (DEV_SCALE_F * 1000.0),
        }
    }

    #[inline]
    fn map_point(&self, px: f64, py: f64) -> (f32, f32) {
        let nx = self.ox + px * self.xx + py * self.xy;
        let ny = self.oy + px * self.yx + py * self.yy;
        (nx as f32, ny as f32)
    }

    fn rect_to_norm(&self, r: PdfRect, rotate: i32) -> (f32, f32, f32, f32) {
        let (ax, ay) = self.map_point(r.left, r.bottom);
        let (bx, by) = self.map_point(r.right, r.top);
        let (cx, cy) = self.map_point(r.left, r.top);
        let (dx, dy) = self.map_point(r.right, r.bottom);
        let x0 = ax.min(bx).min(cx).min(dx);
        let y0 = ay.min(by).min(cy).min(dy);
        let x1 = ax.max(bx).max(cx).max(dx);
        let y1 = ay.max(by).max(cy).max(dy);
        rotate_norm_rect(x0, y0, x1, y1, rotate)
    }
}

#[inline]
fn rotate_norm_rect(nx0: f32, ny0: f32, nx1: f32, ny1: f32, rotate: i32) -> (f32, f32, f32, f32) {
    let (x0, y0, x1, y1) = match rotate & 3 {
        1 => (1.0 - ny1, nx0, 1.0 - ny0, nx1),
        2 => (1.0 - nx1, 1.0 - ny1, 1.0 - nx0, 1.0 - ny0),
        3 => (ny0, 1.0 - nx1, ny1, 1.0 - nx0),
        _ => (nx0, ny0, nx1, ny1),
    };
    (x0.min(x1), y0.min(y1), x0.max(x1), y0.max(y1))
}

/// A PDF rectangle in page-space coordinates (PDF points, origin bottom-left).
#[derive(Clone, Copy, Debug)]
pub struct PdfRect {
    pub left: f64,
    pub bottom: f64,
    pub right: f64,
    pub top: f64,
}

impl PdfRect {
    /// Fallback normalized conversion when no `PageTransform` is available.
    fn to_norm_fallback(self, page_w: f32, page_h: f32, rotate: i32) -> (f32, f32, f32, f32) {
        let pw = page_w.max(1.0) as f64;
        let ph = page_h.max(1.0) as f64;
        let nx0 = (self.left / pw) as f32;
        let nx1 = (self.right / pw) as f32;
        let ny0 = (1.0 - self.top / ph) as f32;
        let ny1 = (1.0 - self.bottom / ph) as f32;
        rotate_norm_rect(nx0.min(nx1), ny0.min(ny1), nx0.max(nx1), ny0.max(ny1), rotate)
    }
}

#[derive(Clone, Debug)]
pub struct Bookmark {
    pub title: String,
    pub page_index: Option<usize>,
    pub depth: usize,
}

#[derive(Clone, Debug)]
pub enum LinkTarget {
    Page(usize),
    Uri(String),
}

#[derive(Clone, Debug)]
pub struct PageLink {
    pub rect: PdfRect,
    pub target: LinkTarget,
}

#[derive(Clone, Debug)]
pub struct DocProperties {
    pub title: String,
    pub author: String,
    pub subject: String,
    pub creator: String,
    pub page_count: usize,
    pub page_size: (f32, f32),
    pub file_bytes: u64,
    pub path: String,
}

#[derive(Clone, Debug)]
pub struct SearchMatch {
    pub page: usize,
    pub rects: Vec<PdfRect>,
}

/// Tiny LRU cache for open FPDF_PAGE / FPDF_TEXTPAGE handles (keeps RAM minimal).
const MAX_TEXT_CACHE: usize = 2;
const MAX_LINK_CACHE: usize = 4;

struct CachedTextPage {
    page_index: usize,
    page: FPDF_PAGE,
    text_page: FPDF_TEXTPAGE,
    char_count: i32,
}

struct CachedLinks {
    page_index: usize,
    links: Vec<PageLink>,
}

pub struct Document {
    api: &'static PdfiumApi,
    handle: FPDF_DOCUMENT,
    /// Pinned for the lifetime of `form_handle` (PDFium holds a raw pointer to it).
    _form_info: Box<FormFillInfo>,
    form_handle: FPDF_FORMHANDLE,
    /// Only populated if we had to fall back to `FPDF_LoadMemDocument` (e.g. non-ASCII path).
    _backing_bytes: Option<Vec<u8>>,
    pub path: PathBuf,
    pub title: String,
    pub page_sizes: Vec<(f32, f32)>,
    /// Populated only when at least one page has a custom label (e.g. "iv", "A-1").
    page_labels: Vec<String>,
    page_transforms: Vec<Option<PageTransform>>,
    pub bookmarks: Vec<Bookmark>,
    text_cache: VecDeque<CachedTextPage>,
    link_cache: VecDeque<CachedLinks>,
}

impl Document {
    pub fn open(path: &Path, password: Option<&str>) -> Result<Self, OpenError> {
        let api = PdfiumApi::global().map_err(|e| OpenError::Load(e.to_string()))?;
        let (handle, backing) = api.load_file(path, password).map_err(OpenError::Pdfium)?;

        let mut form_info = Box::new(FormFillInfo::new());
        let form_handle = unsafe { (api.init_form_fill_env)(handle, &mut *form_info) };
        if !form_handle.is_null() {
            unsafe { (api.set_form_field_highlight_alpha)(form_handle, 0) };
        }

        let count = unsafe { (api.get_page_count)(handle) }.max(0) as usize;
        let mut page_sizes = Vec::with_capacity(count);
        for i in 0..count {
            let mut sz = FS_SIZEF::default();
            let ok = unsafe { (api.get_page_size_by_index_f)(handle, i as c_int, &mut sz) };
            if ok != 0 && sz.width > 1.0 && sz.height > 1.0 {
                page_sizes.push((sz.width, sz.height));
            } else {
                // Standard US Letter fallback if a page header is malformed.
                page_sizes.push((612.0, 792.0));
            }
        }

        let title = Self::read_title(api, handle, path);
        let bookmarks = Self::read_bookmarks(api, handle);
        let page_labels = Self::read_page_labels(api, handle, count);

        Ok(Self {
            api,
            handle,
            _form_info: form_info,
            form_handle,
            _backing_bytes: backing,
            path: path.to_path_buf(),
            title,
            page_sizes,
            page_labels,
            page_transforms: vec![None; count],
            bookmarks,
            text_cache: VecDeque::with_capacity(MAX_TEXT_CACHE),
            link_cache: VecDeque::with_capacity(MAX_LINK_CACHE),
        })
    }

    fn read_page_labels(api: &'static PdfiumApi, doc: FPDF_DOCUMENT, count: usize) -> Vec<String> {
        // Avoid allocating any Vec on normal PDFs that simply number pages 1..N.
        let mut labels = Vec::new();
        let mut has_custom = false;
        for i in 0..count {
            let lbl = PdfiumApi::read_utf16_string(|buf, len| unsafe {
                (api.get_page_label)(doc, i as c_int, buf, len)
            });
            let trimmed = lbl.trim();
            let default = (i + 1).to_string();
            if !trimmed.is_empty() && trimmed != default {
                if !has_custom {
                    has_custom = true;
                    labels = (0..i).map(|k| (k + 1).to_string()).collect();
                    labels.reserve(count - i);
                }
                labels.push(trimmed.to_string());
            } else if has_custom {
                labels.push(default);
            }
        }
        labels
    }

    /// Returns custom printed page label if this PDF defines page labels (e.g. "iv", "A-1").
    pub fn page_label(&self, index: usize) -> Option<&str> {
        self.page_labels.get(index).map(|s| s.as_str())
    }

    /// Display text for a page index: custom label if present, else 1-based page number.
    pub fn page_display(&self, index: usize) -> String {
        if let Some(lbl) = self.page_label(index) {
            lbl.to_string()
        } else {
            (index + 1).to_string()
        }
    }

    /// Find page index matching a custom page label (case-insensitive) or 1-based number.
    pub fn find_page_by_input(&self, input: &str) -> Option<usize> {
        let s = input.trim();
        if s.is_empty() {
            return None;
        }
        if !self.page_labels.is_empty() {
            if let Some(idx) = self
                .page_labels
                .iter()
                .position(|lbl| lbl.eq_ignore_ascii_case(s))
            {
                return Some(idx);
            }
        }
        s.parse::<usize>().ok().filter(|&p| p >= 1).map(|p| p - 1)
    }

    #[inline]
    fn record_transform(&mut self, page_index: usize, page: FPDF_PAGE) {
        if let Some(slot) = self.page_transforms.get_mut(page_index) {
            if slot.is_none() {
                *slot = Some(unsafe { PageTransform::from_page(self.api, page) });
            }
        }
    }

    /// Convert a PDF-space rect on `page_index` into normalized (0..1) top-left coords
    /// accounting for intrinsic `/Rotate`, CropBox origin, and user `rotate`.
    #[inline]
    pub fn rect_to_norm(&self, page_index: usize, r: PdfRect, rotate: i32) -> (f32, f32, f32, f32) {
        if let Some(Some(t)) = self.page_transforms.get(page_index) {
            t.rect_to_norm(r, rotate)
        } else {
            let (pw, ph) = self.page_sizes.get(page_index).copied().unwrap_or((612.0, 792.0));
            r.to_norm_fallback(pw, ph, rotate)
        }
    }

    fn read_meta(api: &'static PdfiumApi, doc: FPDF_DOCUMENT, key: &str) -> String {
        let Ok(tag) = CString::new(key) else {
            return String::new();
        };
        PdfiumApi::read_utf16_string(|buf, len| unsafe {
            (api.get_meta_text)(doc, tag.as_ptr(), buf, len)
        })
        .trim()
        .to_string()
    }

    fn read_title(api: &'static PdfiumApi, doc: FPDF_DOCUMENT, path: &Path) -> String {
        let meta = Self::read_meta(api, doc, "Title");
        if !meta.is_empty() {
            return meta;
        }
        path.file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "Untitled".to_string())
    }

    pub fn properties(&self, current_page: usize) -> DocProperties {
        let page_size = self
            .page_sizes
            .get(current_page)
            .copied()
            .or_else(|| self.page_sizes.first().copied())
            .unwrap_or((612.0, 792.0));
        let file_bytes = std::fs::metadata(&self.path).map(|m| m.len()).unwrap_or(0);
        DocProperties {
            title: Self::read_meta(self.api, self.handle, "Title"),
            author: Self::read_meta(self.api, self.handle, "Author"),
            subject: Self::read_meta(self.api, self.handle, "Subject"),
            creator: Self::read_meta(self.api, self.handle, "Creator"),
            page_count: self.page_count(),
            page_size,
            file_bytes,
            path: self.path.to_string_lossy().into_owned(),
        }
    }

    /// Return total character count on `page_index` (for Ctrl+A Select All).
    pub fn char_count(&mut self, page_index: usize) -> i32 {
        self.ensure_text_page(page_index)
            .map_or(0, |e| e.char_count)
    }

    fn read_bookmarks(api: &'static PdfiumApi, doc: FPDF_DOCUMENT) -> Vec<Bookmark> {
        fn walk(
            api: &'static PdfiumApi,
            doc: FPDF_DOCUMENT,
            parent: FPDF_BOOKMARK,
            depth: usize,
            out: &mut Vec<Bookmark>,
            budget: &mut usize,
        ) {
            if depth > 12 || *budget == 0 {
                return;
            }
            let mut bm = unsafe { (api.bookmark_get_first_child)(doc, parent) };
            while !bm.is_null() && *budget > 0 {
                *budget -= 1;
                let title = PdfiumApi::read_utf16_string(|buf, len| unsafe {
                    (api.bookmark_get_title)(bm, buf, len)
                });
                let mut page_index = None;
                let dest = unsafe { (api.bookmark_get_dest)(doc, bm) };
                if !dest.is_null() {
                    let idx = unsafe { (api.dest_get_dest_page_index)(doc, dest) };
                    if idx >= 0 {
                        page_index = Some(idx as usize);
                    }
                } else {
                    let action = unsafe { (api.bookmark_get_action)(bm) };
                    if !action.is_null()
                        && unsafe { (api.action_get_type)(action) } == PDFACTION_GOTO
                    {
                        let adest = unsafe { (api.action_get_dest)(doc, action) };
                        if !adest.is_null() {
                            let idx = unsafe { (api.dest_get_dest_page_index)(doc, adest) };
                            if idx >= 0 {
                                page_index = Some(idx as usize);
                            }
                        }
                    }
                }

                out.push(Bookmark {
                    title: if title.is_empty() {
                        "(Untitled)".to_string()
                    } else {
                        title
                    },
                    page_index,
                    depth,
                });
                walk(api, doc, bm, depth + 1, out, budget);
                bm = unsafe { (api.bookmark_get_next_sibling)(doc, bm) };
            }
        }

        let mut out = Vec::new();
        let mut budget = 2000usize;
        walk(api, doc, ptr::null_mut(), 0, &mut out, &mut budget);
        out
    }

    #[inline]
    pub fn page_count(&self) -> usize {
        self.page_sizes.len()
    }

    #[inline]
    pub fn rotated_page_size(&self, index: usize, rotate: i32) -> (f32, f32) {
        let (w, h) = self.page_sizes.get(index).copied().unwrap_or((612.0, 792.0));
        if (rotate & 1) != 0 {
            (h, w)
        } else {
            (w, h)
        }
    }

    pub fn raw_handle(&self) -> FPDF_DOCUMENT {
        self.handle
    }

    pub fn api(&self) -> &'static PdfiumApi {
        self.api
    }

    /// Render a full page or sub-tile into a freshly allocated BGRx pixel buffer (`tile_w * tile_h * 4`).
    /// Includes annotations and filled AcroForm widgets (via `FPDF_FFLDraw`).
    #[allow(clippy::too_many_arguments)]
    pub fn render_page_region_bgrx(
        &self,
        page_index: usize,
        full_w: u32,
        full_h: u32,
        tile_x: u32,
        tile_y: u32,
        tile_w: u32,
        tile_h: u32,
        rotate: i32,
        dark_mode: bool,
        invert_colors: bool,
    ) -> Option<Vec<u8>> {
        if page_index >= self.page_count() || tile_w == 0 || tile_h == 0 || full_w == 0 || full_h == 0 {
            return None;
        }
        let w = c_int::try_from(tile_w).ok()?;
        let h = c_int::try_from(tile_h).ok()?;
        let fw = c_int::try_from(full_w).ok()?;
        let fh = c_int::try_from(full_h).ok()?;
        let sx = -(c_int::try_from(tile_x).ok()?);
        let sy = -(c_int::try_from(tile_y).ok()?);
        let stride = (tile_w as usize).checked_mul(4)?;
        let stride_i32 = c_int::try_from(stride).ok()?;
        let byte_len = stride.checked_mul(tile_h as usize)?;
        let mut pixels = vec![0xFFu8; byte_len];

        let page = unsafe { (self.api.load_page)(self.handle, page_index as c_int) };
        if page.is_null() {
            return None;
        }

        if !self.form_handle.is_null() {
            unsafe { (self.api.form_on_after_load_page)(page, self.form_handle) };
        }

        let bmp = unsafe {
            (self.api.bitmap_create_ex)(
                w,
                h,
                FPDF_BITMAP_BGRX,
                pixels.as_mut_ptr() as *mut _,
                stride_i32,
            )
        };
        if !bmp.is_null() {
            let flags = FPDF_ANNOT | FPDF_LCD_TEXT;
            unsafe {
                (self.api.bitmap_fill_rect)(bmp, 0, 0, w, h, 0xFFFFFFFF);
                (self.api.render_page_bitmap)(bmp, page, sx, sy, fw, fh, rotate & 3, flags);
                if !self.form_handle.is_null() {
                    (self.api.ffl_draw)(self.form_handle, bmp, page, sx, sy, fw, fh, rotate & 3, flags);
                }
                (self.api.bitmap_destroy)(bmp);
            }
        }
        if !self.form_handle.is_null() {
            unsafe { (self.api.form_on_before_close_page)(page, self.form_handle) };
        }
        unsafe { (self.api.close_page)(page) };

        if dark_mode && invert_colors {
            invert_bgrx_soft(&mut pixels);
        }
        Some(pixels)
    }

    pub fn form_handle(&self) -> FPDF_FORMHANDLE {
        self.form_handle
    }

    fn ensure_text_page(&mut self, page_index: usize) -> Option<&CachedTextPage> {
        if let Some(pos) = self
            .text_cache
            .iter()
            .position(|entry| entry.page_index == page_index)
        {
            if let Some(entry) = self.text_cache.remove(pos) {
                self.text_cache.push_front(entry);
            }
            return self.text_cache.front();
        }
        if page_index >= self.page_count() {
            return None;
        }

        let page = unsafe { (self.api.load_page)(self.handle, page_index as c_int) };
        if page.is_null() {
            return None;
        }
        let text_page = unsafe { (self.api.text_load_page)(page) };
        if text_page.is_null() {
            unsafe { (self.api.close_page)(page) };
            return None;
        }
        self.record_transform(page_index, page);
        let char_count = unsafe { (self.api.text_count_chars)(text_page) }.max(0);

        while self.text_cache.len() >= MAX_TEXT_CACHE {
            if let Some(old) = self.text_cache.pop_back() {
                unsafe {
                    (self.api.text_close_page)(old.text_page);
                    (self.api.close_page)(old.page);
                }
            }
        }
        self.text_cache.push_front(CachedTextPage {
            page_index,
            page,
            text_page,
            char_count,
        });
        self.text_cache.front()
    }

    /// Hit-test a normalized (0..1) top-left-origin point on `page_index` to a character index
    /// using PDFium's `FPDF_DeviceToPage` (handles `/Rotate` and CropBox offsets accurately).
    pub fn char_index_at_norm(
        &mut self,
        page_index: usize,
        nx: f32,
        ny: f32,
        rotate: i32,
        tolerance_pts: f64,
    ) -> Option<i32> {
        let api = self.api;
        let entry = self.ensure_text_page(page_index)?;
        let dx = (nx as f64 * DEV_SCALE_F).round() as c_int;
        let dy = (ny as f64 * DEV_SCALE_F).round() as c_int;
        let (mut px, mut py) = (0.0 as c_double, 0.0 as c_double);
        if unsafe {
            (api.device_to_page)(
                entry.page, 0, 0, DEV_SCALE, DEV_SCALE, rotate & 3, dx, dy, &mut px, &mut py,
            )
        } == 0
        {
            return None;
        }
        let idx = unsafe {
            (api.text_get_char_index_at_pos)(
                entry.text_page,
                px,
                py,
                tolerance_pts,
                tolerance_pts,
            )
        };
        if idx >= 0 {
            Some(idx)
        } else {
            None
        }
    }

    /// Extract selected text from character index `start`..=`end`.
    pub fn extract_text(&mut self, page_index: usize, start: i32, end: i32) -> String {
        let api = self.api;
        let entry = match self.ensure_text_page(page_index) {
            Some(e) => e,
            None => return String::new(),
        };
        let lo = start.min(end).max(0);
        let hi = start.max(end).min(entry.char_count - 1);
        if hi < lo {
            return String::new();
        }
        let count = hi - lo + 1;
        let mut buf = vec![0u16; count as usize + 1];
        let written = unsafe { (api.text_get_text)(entry.text_page, lo, count, buf.as_mut_ptr()) };
        if written <= 1 {
            return String::new();
        }
        let slice = &buf[..(written as usize).saturating_sub(1)];
        String::from_utf16_lossy(slice)
    }

    /// Expand a character index to its surrounding word range (for double-click selection).
    pub fn word_bounds(&mut self, page_index: usize, char_idx: i32) -> Option<(i32, i32)> {
        let api = self.api;
        let entry = self.ensure_text_page(page_index)?;
        if char_idx < 0 || char_idx >= entry.char_count {
            return None;
        }
        let n = entry.char_count;
        let mut buf = vec![0u16; n as usize + 1];
        let written = unsafe { (api.text_get_text)(entry.text_page, 0, n, buf.as_mut_ptr()) };
        if written <= 1 {
            return None;
        }
        let chars = &buf[..(written as usize).saturating_sub(1)];
        let is_word = |u: u16| -> bool {
            char::from_u32(u as u32)
                .map(|c| c.is_alphanumeric() || c == '_' || c == '-')
                .unwrap_or(false)
        };
        let i = (char_idx as usize).min(chars.len().saturating_sub(1));
        if !is_word(chars[i]) {
            return Some((i as i32, i as i32));
        }
        let mut lo = i;
        while lo > 0 && is_word(chars[lo - 1]) {
            lo -= 1;
        }
        let mut hi = i;
        while hi + 1 < chars.len() && is_word(chars[hi + 1]) {
            hi += 1;
        }
        Some((lo as i32, hi as i32))
    }

    /// Get PDF-space bounding rectangles for selected characters `start`..=`end`.
    pub fn selection_rects(&mut self, page_index: usize, start: i32, end: i32) -> Vec<PdfRect> {
        let api = self.api;
        let entry = match self.ensure_text_page(page_index) {
            Some(e) => e,
            None => return Vec::new(),
        };
        let lo = start.min(end).max(0);
        let hi = start.max(end).min(entry.char_count - 1);
        if hi < lo {
            return Vec::new();
        }
        let tp = entry.text_page;
        let n = unsafe { (api.text_count_rects)(tp, lo, hi - lo + 1) }.max(0);
        let mut rects = Vec::with_capacity(n as usize);
        for r in 0..n {
            let (mut l, mut t, mut ri, mut b) = (0.0 as c_double, 0.0, 0.0, 0.0);
            if unsafe { (api.text_get_rect)(tp, r, &mut l, &mut t, &mut ri, &mut b) } != 0 {
                rects.push(PdfRect {
                    left: l,
                    bottom: b,
                    right: ri,
                    top: t,
                });
            }
        }
        rects
    }

    /// Search a single page for `query_utf16` (null-terminated) with PDFium flags
    /// (`FPDF_MATCHCASE`, `FPDF_MATCHWHOLEWORD`) and return match rects.
    pub fn search_page(
        &mut self,
        page_index: usize,
        query_utf16: &[u16],
        flags: c_ulong,
        out: &mut Vec<SearchMatch>,
    ) {
        if query_utf16.len() <= 1 || page_index >= self.page_count() {
            return;
        }
        let api = self.api;
        let page = unsafe { (api.load_page)(self.handle, page_index as c_int) };
        if page.is_null() {
            return;
        }
        self.record_transform(page_index, page);
        let tp = unsafe { (api.text_load_page)(page) };
        if !tp.is_null() {
            let sch = unsafe { (api.text_find_start)(tp, query_utf16.as_ptr(), flags, 0) };
            if !sch.is_null() {
                while unsafe { (api.text_find_next)(sch) } != 0 {
                    let idx = unsafe { (api.text_get_sch_result_index)(sch) };
                    let count = unsafe { (api.text_get_sch_count)(sch) };
                    if count > 0 {
                        let rc = unsafe { (api.text_count_rects)(tp, idx, count) }.max(0);
                        let mut rects = Vec::with_capacity(rc as usize);
                        for r in 0..rc {
                            let (mut l, mut t, mut ri, mut b) = (0.0, 0.0, 0.0, 0.0);
                            if unsafe { (api.text_get_rect)(tp, r, &mut l, &mut t, &mut ri, &mut b) }
                                != 0
                            {
                                rects.push(PdfRect {
                                    left: l,
                                    bottom: b,
                                    right: ri,
                                    top: t,
                                });
                            }
                        }
                        if !rects.is_empty() {
                            out.push(SearchMatch {
                                page: page_index,
                                rects,
                            });
                        }
                    }
                }
                unsafe { (api.text_find_close)(sch) };
            }
            unsafe { (api.text_close_page)(tp) };
        }
        unsafe { (api.close_page)(page) };
    }

    /// Return cached clickable links on `page_index`.
    pub fn page_links(&mut self, page_index: usize) -> &[PageLink] {
        if let Some(pos) = self
            .link_cache
            .iter()
            .position(|c| c.page_index == page_index)
        {
            if let Some(entry) = self.link_cache.remove(pos) {
                self.link_cache.push_front(entry);
            }
            return &self.link_cache.front().unwrap().links;
        }

        let mut links = Vec::new();
        if page_index < self.page_count() {
            let api = self.api;
            let page = unsafe { (api.load_page)(self.handle, page_index as c_int) };
            if !page.is_null() {
                self.record_transform(page_index, page);
                let mut pos: c_int = 0;
                let mut link: FPDF_LINK = ptr::null_mut();
                while unsafe { (api.link_enumerate)(page, &mut pos, &mut link) } != 0 {
                    let mut fs = FS_RECTF::default();
                    if unsafe { (api.link_get_annot_rect)(link, &mut fs) } == 0 {
                        continue;
                    }
                    let target = Self::resolve_link_target(api, self.handle, link);
                    if let Some(target) = target {
                        links.push(PageLink {
                            rect: PdfRect {
                                left: fs.left as f64,
                                bottom: fs.bottom.min(fs.top) as f64,
                                right: fs.right as f64,
                                top: fs.top.max(fs.bottom) as f64,
                            },
                            target,
                        });
                    }
                }
                unsafe { (api.close_page)(page) };
            }
        }

        while self.link_cache.len() >= MAX_LINK_CACHE {
            self.link_cache.pop_back();
        }
        self.link_cache.push_front(CachedLinks { page_index, links });
        &self.link_cache.front().unwrap().links
    }

    /// Returns `true` if a PDF image object exists under normalized page coords `(nx, ny)`.
    pub fn has_image_at_norm(&self, page_index: usize, nx: f32, ny: f32, rotate: i32) -> bool {
        if page_index >= self.page_count() {
            return false;
        }
        let api = self.api;
        let page = unsafe { (api.load_page)(self.handle, page_index as c_int) };
        if page.is_null() {
            return false;
        }
        let dx = (nx as f64 * DEV_SCALE_F).round() as c_int;
        let dy = (ny as f64 * DEV_SCALE_F).round() as c_int;
        let (mut px, mut py) = (0.0 as c_double, 0.0 as c_double);
        let ok = unsafe {
            (api.device_to_page)(
                page, 0, 0, DEV_SCALE, DEV_SCALE, rotate & 3, dx, dy, &mut px, &mut py,
            )
        };
        let found = ok != 0 && Self::find_image_obj_on_page(api, page, px as f32, py as f32).is_some();
        unsafe { (api.close_page)(page) };
        found
    }

    /// Extracts the topmost image object at `(nx, ny)` as a bottom-up 32-bit BGRx DIB buffer
    /// (composited over white if transparent) ready for Windows `CF_DIB` clipboard copy.
    pub fn extract_image_dib_at_norm(
        &self,
        page_index: usize,
        nx: f32,
        ny: f32,
        rotate: i32,
    ) -> Option<(u32, u32, Vec<u8>)> {
        if page_index >= self.page_count() {
            return None;
        }
        let api = self.api;
        let page = unsafe { (api.load_page)(self.handle, page_index as c_int) };
        if page.is_null() {
            return None;
        }

        let result = (|| {
            let dx = (nx as f64 * DEV_SCALE_F).round() as c_int;
            let dy = (ny as f64 * DEV_SCALE_F).round() as c_int;
            let (mut px, mut py) = (0.0 as c_double, 0.0 as c_double);
            if unsafe {
                (api.device_to_page)(
                    page, 0, 0, DEV_SCALE, DEV_SCALE, rotate & 3, dx, dy, &mut px, &mut py,
                )
            } == 0
            {
                return None;
            }
            let obj = Self::find_image_obj_on_page(api, page, px as f32, py as f32)?;
            // Prefer rendered bitmap (applies PDF colorspace/masks/ICC); fall back to raw bitmap.
            let mut bmp = unsafe { (api.image_obj_get_rendered_bitmap)(self.handle, page, obj) };
            if bmp.is_null() {
                bmp = unsafe { (api.image_obj_get_bitmap)(obj) };
            }
            if bmp.is_null() {
                return None;
            }
            let dib = Self::bitmap_to_bottom_up_bgrx(api, bmp);
            unsafe { (api.bitmap_destroy)(bmp) };
            dib
        })();

        unsafe { (api.close_page)(page) };
        result
    }

    fn find_image_obj_on_page(
        api: &'static PdfiumApi,
        page: FPDF_PAGE,
        px: f32,
        py: f32,
    ) -> Option<FPDF_PAGEOBJECT> {
        fn walk_objects(
            api: &'static PdfiumApi,
            count: c_int,
            get_obj: &dyn Fn(c_int) -> FPDF_PAGEOBJECT,
            px: f32,
            py: f32,
            depth: usize,
        ) -> Option<FPDF_PAGEOBJECT> {
            if depth > 4 || count <= 0 {
                return None;
            }
            // Reverse order so the topmost overlapping image is picked first.
            for i in (0..count).rev() {
                let obj = get_obj(i);
                if obj.is_null() {
                    continue;
                }
                let ty = unsafe { (api.page_obj_get_type)(obj) };
                if ty == FPDF_PAGEOBJ_IMAGE {
                    let (mut l, mut b, mut r, mut t) = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
                    if unsafe { (api.page_obj_get_bounds)(obj, &mut l, &mut b, &mut r, &mut t) } != 0
                    {
                        let x0 = l.min(r);
                        let x1 = l.max(r);
                        let y0 = b.min(t);
                        let y1 = b.max(t);
                        if px >= x0 && px <= x1 && py >= y0 && py <= y1 {
                            return Some(obj);
                        }
                    }
                } else if ty == FPDF_PAGEOBJ_FORM {
                    let fc = unsafe { (api.form_obj_count_objects)(obj) };
                    let form_get = |idx: c_int| unsafe { (api.form_obj_get_object)(obj, idx) };
                    if let Some(hit) = walk_objects(api, fc, &form_get, px, py, depth + 1) {
                        return Some(hit);
                    }
                }
            }
            None
        }

        let count = unsafe { (api.page_count_objects)(page) };
        let page_get = |idx: c_int| unsafe { (api.page_get_object)(page, idx) };
        walk_objects(api, count, &page_get, px, py, 0)
    }

    fn bitmap_to_bottom_up_bgrx(
        api: &'static PdfiumApi,
        bmp: crate::pdfium::FPDF_BITMAP,
    ) -> Option<(u32, u32, Vec<u8>)> {
        let w = unsafe { (api.bitmap_get_width)(bmp) };
        let h = unsafe { (api.bitmap_get_height)(bmp) };
        let stride = unsafe { (api.bitmap_get_stride)(bmp) };
        let format = unsafe { (api.bitmap_get_format)(bmp) };
        let src_ptr = unsafe { (api.bitmap_get_buffer)(bmp) } as *const u8;
        if w <= 0 || h <= 0 || stride <= 0 || src_ptr.is_null() {
            return None;
        }
        // Guard against absurdly huge malformed image dimensions (max 8192px / 256 MB).
        let wu = w as u32;
        let hu = h as u32;
        if wu > 8192 || hu > 8192 {
            return None;
        }
        let dst_row = (wu as usize).checked_mul(4)?;
        let dst_len = dst_row.checked_mul(hu as usize)?;
        if dst_len > 256 * 1024 * 1024 {
            return None;
        }
        let src_len = (stride as usize).checked_mul(hu as usize)?;
        let src = unsafe { std::slice::from_raw_parts(src_ptr, src_len) };

        let mut dst = vec![255u8; dst_len];
        for y in 0..hu as usize {
            let srow = &src[y * stride as usize..];
            // Windows CF_DIB positive height expects bottom-up scanlines.
            let dy = (hu as usize - 1) - y;
            let drow = &mut dst[dy * dst_row..(dy + 1) * dst_row];

            match format {
                FPDF_BITMAP_GRAY => {
                    for x in 0..wu as usize {
                        let g = *srow.get(x)?;
                        let o = x * 4;
                        drow[o] = g;
                        drow[o + 1] = g;
                        drow[o + 2] = g;
                        drow[o + 3] = 255;
                    }
                }
                FPDF_BITMAP_BGR => {
                    for x in 0..wu as usize {
                        let s = x * 3;
                        let o = x * 4;
                        if s + 2 >= srow.len() {
                            break;
                        }
                        drow[o] = srow[s];
                        drow[o + 1] = srow[s + 1];
                        drow[o + 2] = srow[s + 2];
                        drow[o + 3] = 255;
                    }
                }
                FPDF_BITMAP_BGRX => {
                    for x in 0..wu as usize {
                        let o = x * 4;
                        if o + 3 >= srow.len() {
                            break;
                        }
                        drow[o] = srow[o];
                        drow[o + 1] = srow[o + 1];
                        drow[o + 2] = srow[o + 2];
                        drow[o + 3] = 255;
                    }
                }
                FPDF_BITMAP_BGRA => {
                    for x in 0..wu as usize {
                        let o = x * 4;
                        if o + 3 >= srow.len() {
                            break;
                        }
                        let a = srow[o + 3] as u32;
                        let inv = 255 - a;
                        drow[o] = ((srow[o] as u32 * a + 255 * inv) / 255) as u8;
                        drow[o + 1] = ((srow[o + 1] as u32 * a + 255 * inv) / 255) as u8;
                        drow[o + 2] = ((srow[o + 2] as u32 * a + 255 * inv) / 255) as u8;
                        drow[o + 3] = 255;
                    }
                }
                FPDF_BITMAP_BGRA_PREMUL => {
                    for x in 0..wu as usize {
                        let o = x * 4;
                        if o + 3 >= srow.len() {
                            break;
                        }
                        let a = srow[o + 3] as u32;
                        let inv = 255 - a;
                        drow[o] = srow[o].saturating_add(inv as u8);
                        drow[o + 1] = srow[o + 1].saturating_add(inv as u8);
                        drow[o + 2] = srow[o + 2].saturating_add(inv as u8);
                        drow[o + 3] = 255;
                    }
                }
                _ => return None,
            }
        }
        Some((wu, hu, dst))
    }

    fn resolve_link_target(
        api: &'static PdfiumApi,
        doc: FPDF_DOCUMENT,
        link: FPDF_LINK,
    ) -> Option<LinkTarget> {
        let dest = unsafe { (api.link_get_dest)(doc, link) };
        if !dest.is_null() {
            let idx = unsafe { (api.dest_get_dest_page_index)(doc, dest) };
            if idx >= 0 {
                return Some(LinkTarget::Page(idx as usize));
            }
        }
        let action = unsafe { (api.link_get_action)(link) };
        if !action.is_null() {
            let ty = unsafe { (api.action_get_type)(action) };
            if ty == PDFACTION_GOTO {
                let adest = unsafe { (api.action_get_dest)(doc, action) };
                if !adest.is_null() {
                    let idx = unsafe { (api.dest_get_dest_page_index)(doc, adest) };
                    if idx >= 0 {
                        return Some(LinkTarget::Page(idx as usize));
                    }
                }
            } else if ty == PDFACTION_URI {
                let uri = api.read_uri_string(doc, action);
                if !uri.is_empty() {
                    return Some(LinkTarget::Uri(uri));
                }
            }
        }
        None
    }
}

impl Drop for Document {
    fn drop(&mut self) {
        for entry in self.text_cache.drain(..) {
            unsafe {
                (self.api.text_close_page)(entry.text_page);
                (self.api.close_page)(entry.page);
            }
        }
        if !self.form_handle.is_null() {
            unsafe { (self.api.exit_form_fill_env)(self.form_handle) };
            self.form_handle = ptr::null_mut();
        }
        if !self.handle.is_null() {
            unsafe { (self.api.close_document)(self.handle) };
            self.handle = ptr::null_mut();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rotate_norm_rect_all_orientations() {
        let (x0, y0, x1, y1) = rotate_norm_rect(0.1, 0.2, 0.3, 0.4, 0);
        assert!((x0 - 0.1).abs() < 1e-6 && (y0 - 0.2).abs() < 1e-6);
        assert!((x1 - 0.3).abs() < 1e-6 && (y1 - 0.4).abs() < 1e-6);

        let (rx0, ry0, rx1, ry1) = rotate_norm_rect(0.1, 0.2, 0.3, 0.4, 1);
        assert!((rx0 - 0.6).abs() < 1e-6 && (ry0 - 0.1).abs() < 1e-6);
        assert!((rx1 - 0.8).abs() < 1e-6 && (ry1 - 0.3).abs() < 1e-6);

        let (hx0, hy0, hx1, hy1) = rotate_norm_rect(0.1, 0.2, 0.3, 0.4, 2);
        assert!((hx0 - 0.7).abs() < 1e-6 && (hy0 - 0.6).abs() < 1e-6);
        assert!((hx1 - 0.9).abs() < 1e-6 && (hy1 - 0.8).abs() < 1e-6);
    }

    #[test]
    fn page_transform_handles_cropbox_offset() {
        // Simulate a 612x792 page whose CropBox starts at (50, 50)
        let t = PageTransform {
            ox: -50.0 / 612.0,
            oy: 1.0 + 50.0 / 792.0,
            xx: 1.0 / 612.0,
            yx: 0.0,
            xy: 0.0,
            yy: -1.0 / 792.0,
        };
        let (nx, ny) = t.map_point(100.0, 742.0);
        assert!((nx - 50.0 / 612.0).abs() < 1e-5);
        assert!((ny - 100.0 / 792.0).abs() < 1e-5);
    }
}
