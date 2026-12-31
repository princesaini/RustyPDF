use crate::assoc;
use crate::cache::{PageBitmapCache, PageCacheKey, CACHE_BUDGET_BYTES, THUMB_CACHE_BUDGET_BYTES};
use crate::config::AppConfig;
use crate::dialog::to_wide;
use crate::document::{Document, LinkTarget, SearchMatch};
use crate::menu::{
    draw_menu_bar, draw_menu_item, hit_test_menu_bar, measure_menu_item, MenuState, IDM_ABOUT,
    IDM_ACTUAL_SIZE, IDM_CLOSE, IDM_COPY, IDM_COPY_IMAGE, IDM_COPY_LINK, IDM_DARK_MODE, IDM_EXIT,
    IDM_FIND, IDM_FIND_NEXT, IDM_FIND_PREV, IDM_FIRST_PAGE, IDM_FIT_PAGE, IDM_FIT_WIDTH,
    IDM_FULLSCREEN, IDM_LAST_PAGE, IDM_NAV_BACK, IDM_NAV_FORWARD, IDM_NEXT_PAGE, IDM_OPEN,
    IDM_OPEN_WITH, IDM_ORIGINAL_COLORS, IDM_PREV_PAGE, IDM_PRINT, IDM_PROPERTIES, IDM_RECENT_BASE,
    IDM_RECENT_CLEAR, IDM_RECENT_END, IDM_RELOAD, IDM_ROTATE_CCW, IDM_ROTATE_CW, IDM_SELECT_ALL,
    IDM_SET_DEFAULT, IDM_SHORTCUTS, IDM_SIDEBAR, IDM_TWO_PAGE, IDM_ZOOM_IN, IDM_ZOOM_OUT,
    MENU_BAR_HEIGHT, TOP_MENUS,
};
use crate::pdfium::{FPDF_MATCHCASE, FPDF_MATCHWHOLEWORD};
use crate::theme::Theme;
use crate::ui::{
    build_toolbar_layout, d2d_color, draw_icon, find_bar_buttons, find_bar_rect,
    make_stroke_style, ButtonRect, ToolBtn, ToolbarLayout, FIND_BAR_H, PAGE_GAP, PAGE_PAD,
    SIDEBAR_WIDTH, TOOLBAR_HEIGHT,
};
use std::cell::{Cell, RefCell};
use std::path::PathBuf;

thread_local! {
    static ORIG_PAGE_EDIT_PROC: Cell<WNDPROC> = const { Cell::new(None) };
    static ORIG_FIND_EDIT_PROC: Cell<WNDPROC> = const { Cell::new(None) };
}
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{COLORREF, GlobalFree, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_ALPHA_MODE_IGNORE, D2D1_PIXEL_FORMAT, D2D_RECT_F, D2D_SIZE_U,
};
use windows_numerics::Vector2 as D2D_POINT_2F;
use windows::Win32::Graphics::Direct2D::{
    D2D1CreateFactory, ID2D1Factory, ID2D1HwndRenderTarget, ID2D1SolidColorBrush, ID2D1StrokeStyle,
    D2D1_BITMAP_INTERPOLATION_MODE_LINEAR, D2D1_BITMAP_PROPERTIES, D2D1_DRAW_TEXT_OPTIONS_CLIP,
    D2D1_FACTORY_TYPE_SINGLE_THREADED, D2D1_FEATURE_LEVEL_DEFAULT, D2D1_HWND_RENDER_TARGET_PROPERTIES,
    D2D1_PRESENT_OPTIONS_NONE, D2D1_RENDER_TARGET_PROPERTIES, D2D1_RENDER_TARGET_TYPE_SOFTWARE,
    D2D1_RENDER_TARGET_USAGE_NONE, D2D1_ROUNDED_RECT,
};
use windows::Win32::Graphics::DirectWrite::{
    DWriteCreateFactory, IDWriteFactory, IDWriteTextFormat, DWRITE_FACTORY_TYPE_SHARED,
    DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_WEIGHT_NORMAL,
    DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_PARAGRAPH_ALIGNMENT_CENTER, DWRITE_READING_DIRECTION_LEFT_TO_RIGHT,
    DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_LEADING, DWRITE_TEXT_ALIGNMENT_TRAILING,
    DWRITE_WORD_WRAPPING_NO_WRAP,
};
use windows::Win32::Graphics::Dwm::{
    DwmSetWindowAttribute, DWMWA_USE_IMMERSIVE_DARK_MODE, DWMWA_WINDOW_CORNER_PREFERENCE,
    DWMWCP_ROUND,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Gdi::{
    BeginPaint, CreateFontW, CreateSolidBrush, DeleteObject, EndPaint, InvalidateRect, SetBkColor,
    SetTextColor, FONT_CHARSET, FONT_CLIP_PRECISION, FONT_OUTPUT_PRECISION, FONT_QUALITY, HBRUSH,
    HDC, HFONT, HGDIOBJ, PAINTSTRUCT,
};
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData,
};
use windows::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};
use windows::Win32::System::Ole::{CF_DIB, CF_UNICODETEXT};
use windows::Win32::UI::Controls::{
    DRAWITEMSTRUCT, MEASUREITEMSTRUCT, SetScrollInfo, WM_MOUSELEAVE,
};
use windows::Win32::UI::HiDpi::{GetDpiForWindow, GetSystemMetricsForDpi};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, ReleaseCapture, SetCapture, SetFocus, TrackMouseEvent, TME_LEAVE,
    TRACKMOUSEEVENT, VK_CONTROL, VK_SHIFT,
};
use windows::Win32::UI::Shell::{DragAcceptFiles, DragFinish, DragQueryFileW, ShellExecuteW, HDROP};
use windows::Win32::UI::WindowsAndMessaging::{
    CallWindowProcW, CreateWindowExW, DefWindowProcW, GetClientRect, GetScrollInfo,
    GetWindowLongPtrW, GetWindowPlacement, GetWindowTextLengthW, GetWindowTextW, KillTimer,
    LoadCursorW, PostQuitMessage, SendMessageW, SetCursor, SetTimer, SetWindowLongPtrW,
    SetWindowPlacement, SetWindowPos, SetWindowTextW, ShowWindow, GWLP_USERDATA, GWLP_WNDPROC,
    HMENU, IDC_ARROW, IDC_HAND, IDC_IBEAM, SB_CTL, SIF_ALL, SCROLLINFO, SM_CXVSCROLL,
    SWP_FRAMECHANGED, SWP_NOZORDER, SW_HIDE, SW_SHOW, SW_SHOWMAXIMIZED, WM_CHAR, WM_COMMAND, WM_CONTEXTMENU,
    WM_CTLCOLOREDIT, WM_DESTROY, WM_DPICHANGED, WM_DRAWITEM, WM_DROPFILES, WM_ENDSESSION,
    WM_ERASEBKGND, WM_HSCROLL, WM_KEYDOWN, WM_KILLFOCUS, WM_LBUTTONDBLCLK, WM_LBUTTONDOWN,
    WM_LBUTTONUP, WM_MEASUREITEM, WM_MOUSEHWHEEL, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_PAINT,
    WM_QUERYENDSESSION, WM_SETCURSOR, WM_SETFONT, WM_SIZE, WM_SYSKEYDOWN, WM_TIMER, WM_VSCROLL,
    WINDOWPLACEMENT, WINDOW_STYLE, WNDPROC, WS_CHILD, WS_VISIBLE,
};

// Documented uxtheme.dll export to match Win32 scrollbar theme with Light/Dark mode.
#[link(name = "uxtheme")]
extern "system" {
    fn SetWindowTheme(hwnd: HWND, pszSubAppName: *const u16, pszSubIdList: *const u16) -> i32;
}

const TIMER_TOAST: usize = 1;
const TIMER_SEARCH: usize = 2;
const TIMER_SEARCH_DEBOUNCE: usize = 3;
const TIMER_DRAG_SCROLL: usize = 4;
const SIZE_MINIMIZED: usize = 1;

const ID_PAGE_EDIT: usize = 201;
const ID_FIND_EDIT: usize = 202;

const ZOOM_MIN: f32 = 0.25;
const ZOOM_MAX: f32 = 6.0;
const ZOOM_STEPS: &[f32] = &[
    0.25, 0.33, 0.5, 0.67, 0.75, 0.9, 1.0, 1.1, 1.25, 1.5, 1.75, 2.0, 2.5, 3.0, 4.0, 5.0, 6.0,
];

const BOOKMARK_ROW_H: f32 = 28.0;
const SIDEBAR_TAB_H: f32 = 34.0;
const THUMB_ROW_H: f32 = 188.0;
const THUMB_MAX_W: f32 = 136.0;
const THUMB_MAX_H: f32 = 152.0;
const MAX_NAV_HISTORY: usize = 64;
const SCROLL_SCALE_MAX: f32 = 30_000.0;
const WM_XBUTTONDOWN: u32 = 0x020B;

#[derive(Clone, Copy, PartialEq, Eq)]
enum SidebarTab {
    Contents,
    Pages,
}

#[derive(Clone, Copy)]
struct PagePos {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum FitMode {
    None,
    Width,
    Page,
}

#[derive(Clone, Copy)]
struct TextSelection {
    anchor_page: usize,
    anchor_char: i32,
    focus_page: usize,
    focus_char: i32,
}

impl TextSelection {
    /// Returns ordered `((start_page, start_char), (end_page, end_char))`.
    fn ordered(self) -> ((usize, i32), (usize, i32)) {
        if (self.anchor_page, self.anchor_char) <= (self.focus_page, self.focus_char) {
            ((self.anchor_page, self.anchor_char), (self.focus_page, self.focus_char))
        } else {
            ((self.focus_page, self.focus_char), (self.anchor_page, self.anchor_char))
        }
    }

    fn range_for_page(self, page: usize, char_count: i32) -> Option<(i32, i32)> {
        if char_count <= 0 {
            return None;
        }
        let ((sp, sc), (ep, ec)) = self.ordered();
        if page < sp || page > ep {
            return None;
        }
        if sp == ep {
            Some((sc, ec))
        } else if page == sp {
            Some((sc, char_count - 1))
        } else if page == ep {
            Some((0, ec))
        } else {
            Some((0, char_count - 1))
        }
    }
}

struct SearchState {
    query: String,
    query_utf16: Vec<u16>,
    next_page: usize,
    matches: Vec<SearchMatch>,
    active_idx: Option<usize>,
    in_progress: bool,
    generation: u64,
}

impl SearchState {
    fn new() -> Self {
        Self {
            query: String::new(),
            query_utf16: Vec::new(),
            next_page: 0,
            matches: Vec::new(),
            active_idx: None,
            in_progress: false,
            generation: 0,
        }
    }

    fn clear(&mut self) {
        self.generation = self.generation.wrapping_add(1);
        self.query.clear();
        self.query_utf16.clear();
        self.next_page = 0;
        self.matches.clear();
        self.active_idx = None;
        self.in_progress = false;
    }

    fn start(&mut self, query: &str) {
        self.generation = self.generation.wrapping_add(1);
        self.query = query.to_string();
        self.query_utf16 = query.encode_utf16().chain(std::iter::once(0)).collect();
        self.next_page = 0;
        self.matches.clear();
        self.active_idx = None;
        self.in_progress = !query.is_empty();
    }
}

#[derive(Clone, Copy)]
struct ScrollAnchor {
    page: usize,
    frac: f32,
}

/// Modal actions returned from `App::handle_message` and executed after releasing `&mut App`
/// to prevent re-entrant aliasing UB during nested Win32 modal loops.
pub enum DeferredAction {
    PickAndOpen,
    OpenPath(PathBuf),
    Reload {
        path: PathBuf,
        page: usize,
        zoom: f32,
        rotate: i32,
        keep_fit: bool,
    },
    OpenMenu(usize),
    ContextMenu(i32, i32),
    Properties,
    Print,
    SetDefaultApp,
    About,
    Shortcuts,
    ShowError(String, String),
    Exit,
}

pub struct App {
    hwnd: HWND,
    vscroll: HWND,
    page_edit: HWND,
    find_edit: HWND,
    orig_page_edit_proc: WNDPROC,
    orig_find_edit_proc: WNDPROC,
    edit_font: HFONT,
    edit_bg_brush: HBRUSH,

    d2d_factory: ID2D1Factory,
    rt: Option<ID2D1HwndRenderTarget>,
    brush: Option<ID2D1SolidColorBrush>,
    stroke_style: Option<ID2D1StrokeStyle>,
    fmt_ui: IDWriteTextFormat,
    fmt_ui_center: IDWriteTextFormat,
    fmt_ui_small: IDWriteTextFormat,
    fmt_title: IDWriteTextFormat,
    fmt_btn: IDWriteTextFormat,

    win_w_dip: f32,
    win_h_dip: f32,
    dpi_scale: f32,

    pub theme: Theme,
    pub config: AppConfig,
    doc: Option<Document>,
    cache: PageBitmapCache,
    thumb_cache: PageBitmapCache,

    page_positions: Vec<PagePos>,
    doc_total_h: f32,
    doc_max_w: f32,

    zoom: f32,
    fit_mode: FitMode,
    two_page: bool,
    original_colors: bool,
    rotate: i32,
    scroll_x: f32,
    scroll_y: f32,
    current_page: usize,

    sidebar_open: bool,
    sidebar_tab: SidebarTab,
    sidebar_scroll: f32,
    thumb_scroll: f32,
    hovered_bookmark: Option<usize>,
    hovered_thumb: Option<usize>,

    find_open: bool,
    find_case: bool,
    find_whole: bool,
    search: SearchState,

    nav_back: Vec<(usize, f32)>,
    nav_forward: Vec<(usize, f32)>,

    hovered_menu: Option<usize>,
    active_menu: Option<usize>,
    hovered_btn: Option<ToolBtn>,
    hovered_link: Option<LinkTarget>,
    tracking_mouse: bool,
    cursor_kind: CursorKind,

    selection: Option<TextSelection>,
    selecting: bool,
    last_mouse_y: f32,
    last_mouse_x: f32,
    drag_start: Option<(f32, f32)>,
    context_image: Option<(usize, f32, f32)>,
    context_link: Option<String>,

    fullscreen: bool,
    saved_placement: Option<WINDOWPLACEMENT>,
    saved_style: u32,

    toast: Option<String>,
    syncing_page_edit: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum CursorKind {
    Arrow,
    Hand,
    IBeam,
}

impl App {
    pub fn new(hwnd: HWND, config: AppConfig) -> Result<Box<Self>, String> {
        let dpi = unsafe { GetDpiForWindow(hwnd) }.max(96) as f32;
        let dpi_scale = dpi / 96.0;

        let d2d_factory: ID2D1Factory = unsafe {
            D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)
                .map_err(|e| format!("Direct2D init failed: {e}"))?
        };
        let dwrite_factory: IDWriteFactory = unsafe {
            DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)
                .map_err(|e| format!("DirectWrite init failed: {e}"))?
        };
        let stroke_style = make_stroke_style(&d2d_factory);

        let make_fmt = |size: f32, bold: bool, align: i32| -> Result<IDWriteTextFormat, String> {
            let weight = if bold {
                DWRITE_FONT_WEIGHT_SEMI_BOLD
            } else {
                DWRITE_FONT_WEIGHT_NORMAL
            };
            // Windows 11 native font; DirectWrite falls back cleanly to Segoe UI if unavailable.
            let fmt = unsafe {
                dwrite_factory
                    .CreateTextFormat(
                        w!("Segoe UI Variable Text"),
                        None,
                        weight,
                        DWRITE_FONT_STYLE_NORMAL,
                        DWRITE_FONT_STRETCH_NORMAL,
                        size,
                        w!("en-us"),
                    )
                    .or_else(|_| {
                        dwrite_factory.CreateTextFormat(
                            w!("Segoe UI"),
                            None,
                            weight,
                            DWRITE_FONT_STYLE_NORMAL,
                            DWRITE_FONT_STRETCH_NORMAL,
                            size,
                            w!("en-us"),
                        )
                    })
                    .map_err(|e| format!("TextFormat failed: {e}"))?
            };
            unsafe {
                let _ = fmt.SetReadingDirection(DWRITE_READING_DIRECTION_LEFT_TO_RIGHT);
                let _ = fmt.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
                let _ = fmt.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
                let talign = match align {
                    1 => DWRITE_TEXT_ALIGNMENT_CENTER,
                    2 => DWRITE_TEXT_ALIGNMENT_TRAILING,
                    _ => DWRITE_TEXT_ALIGNMENT_LEADING,
                };
                let _ = fmt.SetTextAlignment(talign);
            }
            Ok(fmt)
        };

        let fmt_ui = make_fmt(13.0, false, 0)?;
        let fmt_ui_center = make_fmt(12.5, false, 1)?;
        let fmt_ui_small = make_fmt(11.5, false, 2)?;
        let fmt_title = make_fmt(26.0, true, 1)?;
        let fmt_btn = make_fmt(13.5, true, 1)?;

        let config_two_page = config.two_page;
        let config_original_colors = config.original_colors;
        let theme = Theme::for_mode(config.dark_mode);
        let edit_bg_brush = unsafe { CreateSolidBrush(COLORREF(theme.input_bg_hex_bgr())) };
        let edit_font = Self::create_edit_font(dpi_scale);

        let mut app = Box::new(Self {
            hwnd,
            vscroll: HWND::default(),
            page_edit: HWND::default(),
            find_edit: HWND::default(),
            orig_page_edit_proc: None,
            orig_find_edit_proc: None,
            edit_font,
            edit_bg_brush,
            d2d_factory,
            rt: None,
            brush: None,
            stroke_style,
            fmt_ui,
            fmt_ui_center,
            fmt_ui_small,
            fmt_title,
            fmt_btn,
            win_w_dip: 1080.0,
            win_h_dip: 720.0,
            dpi_scale,
            theme,
            config,
            doc: None,
            cache: PageBitmapCache::new(CACHE_BUDGET_BYTES),
            thumb_cache: PageBitmapCache::new(THUMB_CACHE_BUDGET_BYTES),
            page_positions: Vec::new(),
            doc_total_h: 0.0,
            doc_max_w: 0.0,
            zoom: 1.0,
            fit_mode: FitMode::Width,
            two_page: config_two_page,
            original_colors: config_original_colors,
            rotate: 0,
            scroll_x: 0.0,
            scroll_y: 0.0,
            current_page: 0,
            sidebar_open: false,
            sidebar_tab: SidebarTab::Contents,
            sidebar_scroll: 0.0,
            thumb_scroll: 0.0,
            hovered_bookmark: None,
            hovered_thumb: None,
            find_open: false,
            find_case: false,
            find_whole: false,
            search: SearchState::new(),
            nav_back: Vec::new(),
            nav_forward: Vec::new(),
            hovered_menu: None,
            active_menu: None,
            hovered_btn: None,
            hovered_link: None,
            tracking_mouse: false,
            cursor_kind: CursorKind::Arrow,
            selection: None,
            selecting: false,
            last_mouse_y: 0.0,
            last_mouse_x: 0.0,
            drag_start: None,
            context_image: None,
            context_link: None,
            fullscreen: false,
            saved_placement: None,
            saved_style: 0,
            toast: None,
            syncing_page_edit: false,
        });

        app.apply_dwm_attributes();
        app.create_child_edits();
        app.update_size();
        unsafe { DragAcceptFiles(hwnd, true) };
        Ok(app)
    }

    fn create_edit_font(dpi_scale: f32) -> HFONT {
        let px = -(13.0 * dpi_scale).round() as i32;
        unsafe {
            CreateFontW(
                px,
                0,
                0,
                0,
                400,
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
        }
    }

    pub fn attach_child_cell(&self, cell: *const RefCell<App>) {
        let ptr = cell as isize;
        unsafe {
            if !self.page_edit.0.is_null() {
                SetWindowLongPtrW(self.page_edit, GWLP_USERDATA, ptr);
            }
            if !self.find_edit.0.is_null() {
                SetWindowLongPtrW(self.find_edit, GWLP_USERDATA, ptr);
            }
        }
    }

    pub fn document(&self) -> Option<&Document> {
        self.doc.as_ref()
    }

    pub fn current_page(&self) -> usize {
        self.current_page
    }

    pub fn rotate(&self) -> i32 {
        self.rotate
    }

    pub fn dpi_scale(&self) -> f32 {
        self.dpi_scale
    }

    pub fn is_fullscreen(&self) -> bool {
        self.fullscreen
    }

    pub fn restore_window_mode(&mut self) {
        if self.config.fullscreen {
            // Preserve the configured normal/maximized placement so F11 exits cleanly.
            let mut wp = WINDOWPLACEMENT {
                length: std::mem::size_of::<WINDOWPLACEMENT>() as u32,
                ..Default::default()
            };
            if unsafe { GetWindowPlacement(self.hwnd, &mut wp) }.is_ok() {
                if self.config.maximized {
                    wp.showCmd = SW_SHOWMAXIMIZED.0 as u32;
                }
                self.saved_placement = Some(wp);
            }
            self.enter_fullscreen();
        }
    }

    fn enter_fullscreen(&mut self) {
        if self.fullscreen {
            return;
        }
        unsafe {
            if self.saved_placement.is_none() {
                let mut wp = WINDOWPLACEMENT {
                    length: std::mem::size_of::<WINDOWPLACEMENT>() as u32,
                    ..Default::default()
                };
                if GetWindowPlacement(self.hwnd, &mut wp).is_ok() {
                    self.saved_placement = Some(wp);
                }
            }
            let style = GetWindowLongPtrW(
                self.hwnd,
                windows::Win32::UI::WindowsAndMessaging::GWL_STYLE,
            ) as u32;
            self.saved_style = style;
            let fs_style = style & !(0x00C00000 | 0x00040000); // remove WS_CAPTION | WS_THICKFRAME
            SetWindowLongPtrW(
                self.hwnd,
                windows::Win32::UI::WindowsAndMessaging::GWL_STYLE,
                fs_style as isize,
            );
            let mon = windows::Win32::Graphics::Gdi::MonitorFromWindow(
                self.hwnd,
                windows::Win32::Graphics::Gdi::MONITOR_DEFAULTTONEAREST,
            );
            let mut mi = windows::Win32::Graphics::Gdi::MONITORINFO {
                cbSize: std::mem::size_of::<windows::Win32::Graphics::Gdi::MONITORINFO>() as u32,
                ..Default::default()
            };
            let _ = windows::Win32::Graphics::Gdi::GetMonitorInfoW(mon, &mut mi);
            let _ = SetWindowPos(
                self.hwnd,
                Some(windows::Win32::UI::WindowsAndMessaging::HWND_TOP),
                mi.rcMonitor.left,
                mi.rcMonitor.top,
                mi.rcMonitor.right - mi.rcMonitor.left,
                mi.rcMonitor.bottom - mi.rcMonitor.top,
                SWP_FRAMECHANGED,
            );
            self.fullscreen = true;
        }
        self.save_window_state();
        self.config.save_if_dirty();
        self.update_size();
        self.invalidate();
    }

    fn save_window_state(&mut self) {
        let mut wp = WINDOWPLACEMENT {
            length: std::mem::size_of::<WINDOWPLACEMENT>() as u32,
            ..Default::default()
        };
        let got = if self.fullscreen {
            if let Some(saved) = self.saved_placement {
                wp = saved;
                true
            } else {
                unsafe { GetWindowPlacement(self.hwnd, &mut wp).is_ok() }
            }
        } else {
            unsafe { GetWindowPlacement(self.hwnd, &mut wp).is_ok() }
        };

        if got {
            let r = wp.rcNormalPosition;
            let w = r.right - r.left;
            let h = r.bottom - r.top;
            let rect = if w >= 320 && h >= 240 {
                Some((r.left, r.top, w, h))
            } else {
                self.config.win_rect
            };
            let maximized = wp.showCmd == SW_SHOWMAXIMIZED.0 as u32;
            self.config.set_window_state(rect, maximized, self.fullscreen);
        } else {
            self.config
                .set_window_state(self.config.win_rect, self.config.maximized, self.fullscreen);
        }
    }

    pub fn set_active_menu(&mut self, idx: Option<usize>) {
        self.active_menu = idx;
        self.hovered_menu = idx;
        self.invalidate();
    }

    pub fn render_now(&mut self) {
        self.render();
    }

    fn create_child_edits(&mut self) {
        unsafe {
            if let Ok(pe) = CreateWindowExW(
                Default::default(),
                w!("EDIT"),
                w!(""),
                WS_CHILD | WS_VISIBLE | WINDOW_STYLE(0x0001 | 0x0080), // ES_CENTER | ES_AUTOHSCROLL
                0,
                0,
                40,
                22,
                Some(self.hwnd),
                Some(HMENU(ID_PAGE_EDIT as *mut _)),
                None,
                None,
            ) {
                self.page_edit = pe;
                SendMessageW(
                    pe,
                    WM_SETFONT,
                    Some(WPARAM(self.edit_font.0 as usize)),
                    Some(LPARAM(1)),
                );
                let prev = SetWindowLongPtrW(pe, GWLP_WNDPROC, page_edit_proc as *const () as isize);
                self.orig_page_edit_proc = std::mem::transmute(prev);
                ORIG_PAGE_EDIT_PROC.set(self.orig_page_edit_proc);
            }

            if let Ok(fe) = CreateWindowExW(
                Default::default(),
                w!("EDIT"),
                w!(""),
                WS_CHILD | WINDOW_STYLE(0x0080), // ES_AUTOHSCROLL (hidden initially)
                0,
                0,
                160,
                22,
                Some(self.hwnd),
                Some(HMENU(ID_FIND_EDIT as *mut _)),
                None,
                None,
            ) {
                self.find_edit = fe;
                SendMessageW(
                    fe,
                    WM_SETFONT,
                    Some(WPARAM(self.edit_font.0 as usize)),
                    Some(LPARAM(1)),
                );
                let prev = SetWindowLongPtrW(fe, GWLP_WNDPROC, find_edit_proc as *const () as isize);
                self.orig_find_edit_proc = std::mem::transmute(prev);
                ORIG_FIND_EDIT_PROC.set(self.orig_find_edit_proc);
            }

            // Child vertical scrollbar positioned strictly below the toolbar (and menu bar).
            if let Ok(vs) = CreateWindowExW(
                Default::default(),
                w!("SCROLLBAR"),
                w!(""),
                WS_CHILD | WINDOW_STYLE(0x0001), // SBS_VERT
                0,
                0,
                16,
                100,
                Some(self.hwnd),
                None,
                None,
                None,
            ) {
                self.vscroll = vs;
                let theme_name = if self.theme.is_dark {
                    w!("DarkMode_Explorer")
                } else {
                    w!("Explorer")
                };
                let _ = SetWindowTheme(vs, theme_name.as_ptr(), std::ptr::null());
            }
        }
    }

    fn apply_dwm_attributes(&self) {
        unsafe {
            let dark: i32 = if self.theme.is_dark { 1 } else { 0 };
            let _ = DwmSetWindowAttribute(
                self.hwnd,
                DWMWA_USE_IMMERSIVE_DARK_MODE,
                &dark as *const _ as *const _,
                std::mem::size_of::<i32>() as u32,
            );
            let corner = DWMWCP_ROUND.0;
            let _ = DwmSetWindowAttribute(
                self.hwnd,
                DWMWA_WINDOW_CORNER_PREFERENCE,
                &corner as *const _ as *const _,
                std::mem::size_of::<i32>() as u32,
            );
            // Match native scrollbar theme (DarkMode_Explorer vs Explorer)
            let theme_name = if self.theme.is_dark {
                w!("DarkMode_Explorer")
            } else {
                w!("Explorer")
            };
            let _ = SetWindowTheme(self.hwnd, theme_name.as_ptr(), std::ptr::null());
            if !self.vscroll.0.is_null() {
                let _ = SetWindowTheme(self.vscroll, theme_name.as_ptr(), std::ptr::null());
                let _ = InvalidateRect(Some(self.vscroll), None, true);
            }
            let _ = SetWindowPos(
                self.hwnd,
                None,
                0,
                0,
                0,
                0,
                windows::Win32::UI::WindowsAndMessaging::SWP_NOMOVE
                    | windows::Win32::UI::WindowsAndMessaging::SWP_NOSIZE
                    | SWP_NOZORDER
                    | SWP_FRAMECHANGED,
            );
        }
    }

    fn ensure_render_target(&mut self) -> bool {
        if self.rt.is_some() {
            return true;
        }
        let mut rc = RECT::default();
        let _ = unsafe { GetClientRect(self.hwnd, &mut rc) };
        let w = (rc.right - rc.left).max(1) as u32;
        let h = (rc.bottom - rc.top).max(1) as u32;

        let rt_props = D2D1_RENDER_TARGET_PROPERTIES {
            r#type: D2D1_RENDER_TARGET_TYPE_SOFTWARE,
            pixelFormat: D2D1_PIXEL_FORMAT {
                format: DXGI_FORMAT_B8G8R8A8_UNORM,
                alphaMode: D2D1_ALPHA_MODE_IGNORE,
            },
            dpiX: self.dpi_scale * 96.0,
            dpiY: self.dpi_scale * 96.0,
            usage: D2D1_RENDER_TARGET_USAGE_NONE,
            minLevel: D2D1_FEATURE_LEVEL_DEFAULT,
        };
        let hwnd_props = D2D1_HWND_RENDER_TARGET_PROPERTIES {
            hwnd: self.hwnd,
            pixelSize: D2D_SIZE_U { width: w, height: h },
            presentOptions: D2D1_PRESENT_OPTIONS_NONE,
        };
        match unsafe {
            self.d2d_factory
                .CreateHwndRenderTarget(&rt_props, &hwnd_props)
        } {
            Ok(rt) => {
                let brush = unsafe { rt.CreateSolidColorBrush(&d2d_color(self.theme.text), None).ok() };
                self.rt = Some(rt);
                self.brush = brush;
                true
            }
            Err(_) => false,
        }
    }

    fn discard_render_target(&mut self) {
        self.cache.clear();
        self.thumb_cache.clear();
        self.brush = None;
        self.rt = None;
    }

    fn menubar_top(&self) -> f32 {
        if self.fullscreen {
            0.0
        } else {
            MENU_BAR_HEIGHT
        }
    }

    fn toolbar_top(&self) -> f32 {
        if self.fullscreen {
            0.0
        } else {
            MENU_BAR_HEIGHT + TOOLBAR_HEIGHT
        }
    }

    fn sidebar_w(&self) -> f32 {
        if self.sidebar_open && self.doc.is_some() && !self.fullscreen {
            SIDEBAR_WIDTH
        } else {
            0.0
        }
    }

    fn scrollbar_w_px(&self) -> i32 {
        let dpi = (self.dpi_scale * 96.0).round().max(96.0) as u32;
        let w = unsafe { GetSystemMetricsForDpi(SM_CXVSCROLL, dpi) };
        if w > 0 {
            w
        } else {
            (17.0 * self.dpi_scale).round() as i32
        }
    }

    fn scrollbar_visible(&self) -> bool {
        let vh = (self.win_h_dip - self.toolbar_top()).max(1.0);
        self.doc.is_some() && self.doc_total_h > vh + 1.0
    }

    fn scrollbar_w_dip(&self) -> f32 {
        if self.scrollbar_visible() {
            self.scrollbar_w_px() as f32 / self.dpi_scale
        } else {
            0.0
        }
    }

    fn viewport(&self) -> (f32, f32, f32, f32) {
        let left = self.sidebar_w();
        let top = self.toolbar_top();
        let sb = self.scrollbar_w_dip();
        let w = (self.win_w_dip - left - sb).max(1.0);
        let h = (self.win_h_dip - top).max(1.0);
        (left, top, w, h)
    }

    fn position_scrollbar(&self) {
        if self.vscroll.0.is_null() {
            return;
        }
        let s = self.dpi_scale;
        let top = self.toolbar_top();
        let sb_w = self.scrollbar_w_px();
        let x = (self.win_w_dip * s).round() as i32 - sb_w;
        let y = (top * s).round() as i32;
        let h = ((self.win_h_dip - top).max(1.0) * s).round() as i32;
        let vis = self.scrollbar_visible();
        unsafe {
            let _ = SetWindowPos(self.vscroll, None, x, y, sb_w, h, SWP_NOZORDER);
            let _ = ShowWindow(self.vscroll, if vis { SW_SHOW } else { SW_HIDE });
        }
    }

    fn position_child_edits(&self) {
        let s = self.dpi_scale;
        unsafe {
            if self.fullscreen {
                let _ = ShowWindow(self.page_edit, windows::Win32::UI::WindowsAndMessaging::SW_HIDE);
            } else {
                let tb = build_toolbar_layout(
                    self.win_w_dip,
                    self.menubar_top(),
                    self.doc.is_some(),
                    self.sidebar_open,
                    self.fit_mode == FitMode::Width,
                    self.fit_mode == FitMode::Page,
                    self.two_page,
                    self.find_open,
                    self.theme.is_dark,
                );
                let pb = tb.page_box;
                let px = ((pb.left + 3.0) * s).round() as i32;
                let py = ((pb.top + 4.0) * s).round() as i32;
                let pw = ((pb.right - pb.left - 6.0) * s).round().max(10.0) as i32;
                let ph = ((pb.bottom - pb.top - 7.0) * s).round().max(10.0) as i32;
                let _ = SetWindowPos(self.page_edit, None, px, py, pw, ph, SWP_NOZORDER);
                let _ = ShowWindow(
                    self.page_edit,
                    if self.doc.is_some() {
                        SW_SHOW
                    } else {
                        windows::Win32::UI::WindowsAndMessaging::SW_HIDE
                    },
                );
            }

            if self.find_open && self.doc.is_some() {
                let bar = find_bar_rect(self.win_w_dip - self.scrollbar_w_dip(), self.toolbar_top());
                let btns = find_bar_buttons(bar, self.find_case, self.find_whole);
                let fx = ((bar.left + 12.0) * s).round() as i32;
                let fy = ((bar.top + 9.0) * s).round() as i32;
                let fw = ((btns[0].x - bar.left - 68.0) * s).round().max(60.0) as i32;
                let fh = ((FIND_BAR_H - 18.0) * s).round().max(14.0) as i32;
                let _ = SetWindowPos(self.find_edit, None, fx, fy, fw, fh, SWP_NOZORDER);
                let _ = ShowWindow(self.find_edit, SW_SHOW);
            } else {
                let _ = ShowWindow(self.find_edit, windows::Win32::UI::WindowsAndMessaging::SW_HIDE);
            }
        }
    }

    fn sync_page_edit(&mut self) {
        if self.page_edit.0.is_null() {
            return;
        }
        let text = match &self.doc {
            Some(d) => d.page_display(self.current_page),
            None => String::new(),
        };
        let w = to_wide(&text);
        self.syncing_page_edit = true;
        unsafe {
            let _ = SetWindowTextW(self.page_edit, PCWSTR(w.as_ptr()));
            let _ = InvalidateRect(Some(self.page_edit), None, true);
        }
        self.syncing_page_edit = false;
    }

    fn update_title(&self) {
        let title = match &self.doc {
            Some(d) => format!("{} — RustyPDF", d.title),
            None => "RustyPDF".to_string(),
        };
        let w = to_wide(&title);
        unsafe {
            let _ = SetWindowTextW(self.hwnd, PCWSTR(w.as_ptr()));
        }
    }

    fn capture_scroll_anchor(&self) -> Option<ScrollAnchor> {
        if self.page_positions.is_empty() {
            return None;
        }
        let idx = self
            .page_positions
            .partition_point(|p| p.y + p.h <= self.scroll_y)
            .min(self.page_positions.len() - 1);
        let p = self.page_positions[idx];
        let frac = ((self.scroll_y - p.y) / p.h.max(1.0)).clamp(-0.5, 1.5);
        Some(ScrollAnchor { page: idx, frac })
    }

    fn restore_scroll_anchor(&mut self, anchor: ScrollAnchor) {
        if let Some(p) = self.page_positions.get(anchor.page) {
            self.scroll_y = (p.y + anchor.frac * p.h).max(0.0);
        }
    }

    fn update_size(&mut self) {
        self.update_size_inner(true);
    }

    fn update_size_inner(&mut self, allow_scrollbar_recheck: bool) {
        let mut rc = RECT::default();
        let _ = unsafe { GetClientRect(self.hwnd, &mut rc) };
        let raw_w = rc.right - rc.left;
        let raw_h = rc.bottom - rc.top;
        // Ignore minimized (0x0) client area so reading position & zoom are never lost.
        if raw_w <= 0 || raw_h <= 0 {
            return;
        }
        let anchor = self.capture_scroll_anchor();
        let pw = raw_w as u32;
        let ph = raw_h as u32;
        self.win_w_dip = pw as f32 / self.dpi_scale;
        self.win_h_dip = ph as f32 / self.dpi_scale;
        self.cache.update_budget_for_viewport(pw, ph);

        if let Some(rt) = &self.rt {
            let _ = unsafe { rt.Resize(&D2D_SIZE_U { width: pw, height: ph }) };
        }
        if self.fit_mode != FitMode::None {
            self.recompute_fit_zoom();
        }
        self.relayout_pages();
        if let Some(a) = anchor {
            self.restore_scroll_anchor(a);
        }
        self.clamp_scroll_internal(true);
        self.update_scrollbar();
        self.position_child_edits();

        // Showing/hiding the scrollbar can change client width; re-sync once if it changed.
        if allow_scrollbar_recheck {
            let mut rc2 = RECT::default();
            let _ = unsafe { GetClientRect(self.hwnd, &mut rc2) };
            if rc2.right - rc2.left != raw_w || rc2.bottom - rc2.top != raw_h {
                self.update_size_inner(false);
            }
        }
    }

    fn toggle_two_page(&mut self) {
        self.two_page = !self.two_page;
        self.config.set_two_page(self.two_page);
        self.config.save_if_dirty();
        if self.doc.is_some() {
            let keep_page = self.current_page;
            self.cache.clear(); // Drop old-zoom bitmaps immediately to keep RAM low.
            if self.fit_mode != FitMode::None {
                self.recompute_fit_zoom();
            }
            self.relayout_pages();
            self.jump_to_page(keep_page);
            self.show_toast(if self.two_page {
                "Two-page view"
            } else {
                "Single-page view"
            });
        } else {
            self.invalidate();
        }
    }

    fn recompute_fit_zoom(&mut self) {
        let Some(doc) = &self.doc else {
            return;
        };
        let (_, _, vw, vh) = self.viewport();
        let count = doc.page_count();
        let (spread_w, spread_h) = if self.two_page && count > 1 {
            let pair_start = self.current_page & !1;
            let (lw, lh) = doc.rotated_page_size(pair_start, self.rotate);
            if pair_start + 1 < count {
                let (rw, rh) = doc.rotated_page_size(pair_start + 1, self.rotate);
                (lw + rw, lh.max(rh))
            } else {
                (lw, lh)
            }
        } else {
            doc.rotated_page_size(self.current_page, self.rotate)
        };
        let gap_reserve = if self.two_page && count > 1 {
            PAGE_GAP
        } else {
            0.0
        };
        let avail_w = (vw - PAGE_PAD * 2.0 - gap_reserve).max(80.0);
        let avail_h = (vh - PAGE_PAD * 2.0).max(80.0);
        let z = match self.fit_mode {
            FitMode::Width => avail_w / spread_w.max(1.0),
            FitMode::Page => (avail_w / spread_w.max(1.0)).min(avail_h / spread_h.max(1.0)),
            FitMode::None => self.zoom,
        };
        self.zoom = z.clamp(ZOOM_MIN, ZOOM_MAX);
    }

    fn relayout_pages(&mut self) {
        self.page_positions.clear();
        let Some(doc) = &self.doc else {
            self.doc_total_h = 0.0;
            self.doc_max_w = 0.0;
            return;
        };
        let (_, _, vw, _) = self.viewport();
        let count = doc.page_count();
        self.page_positions.reserve(count);

        let mut max_w = 0.0f32;
        if self.two_page {
            let mut i = 0;
            while i < count {
                let (lw, _) = doc.rotated_page_size(i, self.rotate);
                let row_w = if i + 1 < count {
                    let (rw, _) = doc.rotated_page_size(i + 1, self.rotate);
                    lw * self.zoom + PAGE_GAP + rw * self.zoom
                } else {
                    lw * self.zoom
                };
                if row_w > max_w {
                    max_w = row_w;
                }
                i += 2;
            }
        } else {
            for i in 0..count {
                let (pw, _) = doc.rotated_page_size(i, self.rotate);
                let dw = pw * self.zoom;
                if dw > max_w {
                    max_w = dw;
                }
            }
        }
        self.doc_max_w = max_w;
        let content_w = vw.max(max_w + PAGE_PAD * 2.0);

        let mut y = PAGE_PAD;
        if self.two_page {
            let mut i = 0;
            while i < count {
                let (lpw, lph) = doc.rotated_page_size(i, self.rotate);
                let lw = lpw * self.zoom;
                let lh = lph * self.zoom;
                if i + 1 < count {
                    let (rpw, rph) = doc.rotated_page_size(i + 1, self.rotate);
                    let rw = rpw * self.zoom;
                    let rh = rph * self.zoom;
                    let row_w = lw + PAGE_GAP + rw;
                    let x = ((content_w - row_w) * 0.5).max(PAGE_PAD);
                    self.page_positions.push(PagePos { x, y, w: lw, h: lh });
                    self.page_positions.push(PagePos {
                        x: x + lw + PAGE_GAP,
                        y,
                        w: rw,
                        h: rh,
                    });
                    y += lh.max(rh) + PAGE_GAP;
                } else {
                    let x = ((content_w - lw) * 0.5).max(PAGE_PAD);
                    self.page_positions.push(PagePos { x, y, w: lw, h: lh });
                    y += lh + PAGE_GAP;
                }
                i += 2;
            }
        } else {
            for i in 0..count {
                let (pw, ph) = doc.rotated_page_size(i, self.rotate);
                let dw = pw * self.zoom;
                let dh = ph * self.zoom;
                let x = ((content_w - dw) * 0.5).max(PAGE_PAD);
                self.page_positions.push(PagePos { x, y, w: dw, h: dh });
                y += dh + PAGE_GAP;
            }
        }
        self.doc_total_h = if count > 0 {
            y - PAGE_GAP + PAGE_PAD
        } else {
            0.0
        };
    }

    fn clamp_scroll(&mut self) {
        self.clamp_scroll_internal(true);
    }

    fn clamp_scroll_internal(&mut self, update_page: bool) {
        let (_, _, vw, vh) = self.viewport();
        let max_y = (self.doc_total_h - vh).max(0.0);
        let max_x = ((self.doc_max_w + PAGE_PAD * 2.0) - vw).max(0.0);
        self.scroll_y = self.scroll_y.clamp(0.0, max_y);
        self.scroll_x = self.scroll_x.clamp(0.0, max_x);
        let bm_count = self.doc.as_ref().map_or(0, |d| d.bookmarks.len());
        let total_bm_h = bm_count as f32 * BOOKMARK_ROW_H + 16.0;
        let max_s = (total_bm_h - (self.win_h_dip - self.toolbar_top() - SIDEBAR_TAB_H)).max(0.0);
        self.sidebar_scroll = self.sidebar_scroll.clamp(0.0, max_s);
        let page_count = self.doc.as_ref().map_or(0, |d| d.page_count());
        let total_thumb_h = page_count as f32 * THUMB_ROW_H + 12.0;
        let max_ts = (total_thumb_h - (self.win_h_dip - self.toolbar_top() - SIDEBAR_TAB_H)).max(0.0);
        self.thumb_scroll = self.thumb_scroll.clamp(0.0, max_ts);
        if update_page {
            self.update_current_page_from_scroll();
        }
    }

    fn update_current_page_from_scroll(&mut self) {
        if self.page_positions.is_empty() {
            return;
        }
        let (_, _, _, vh) = self.viewport();
        let probe = self.scroll_y + vh * 0.32;
        let idx = self
            .page_positions
            .partition_point(|p| p.y + p.h + PAGE_GAP * 0.5 <= probe);
        let clamped = idx.min(self.page_positions.len() - 1);
        if clamped != self.current_page {
            self.current_page = clamped;
            if let Some(doc) = &self.doc {
                self.config.update_last_page(&doc.path, clamped);
            }
            self.sync_page_edit();
        }
    }

    fn update_scrollbar(&self) {
        if self.vscroll.0.is_null() {
            return;
        }
        let (_, _, _, vh) = self.viewport();
        let has_scroll = self.scrollbar_visible();
        let (nmax, npage, npos) = if has_scroll {
            let scale = if self.doc_total_h > SCROLL_SCALE_MAX {
                SCROLL_SCALE_MAX / self.doc_total_h
            } else {
                1.0
            };
            (
                (self.doc_total_h * scale).round() as i32,
                (vh * scale).round().max(1.0) as u32,
                (self.scroll_y * scale).round() as i32,
            )
        } else {
            (0, 0, 0)
        };
        let si = SCROLLINFO {
            cbSize: std::mem::size_of::<SCROLLINFO>() as u32,
            fMask: SIF_ALL,
            nMin: 0,
            nMax: nmax,
            nPage: npage,
            nPos: npos,
            nTrackPos: 0,
        };
        unsafe {
            SetScrollInfo(self.vscroll, SB_CTL, &si, has_scroll);
        }
        self.position_scrollbar();
    }

    fn scroll_scale(&self) -> f32 {
        if self.doc_total_h > SCROLL_SCALE_MAX {
            SCROLL_SCALE_MAX / self.doc_total_h
        } else {
            1.0
        }
    }

    fn invalidate(&self) {
        unsafe {
            let _ = InvalidateRect(Some(self.hwnd), None, false);
        }
    }

    fn show_toast(&mut self, msg: impl Into<String>) {
        self.toast = Some(msg.into());
        unsafe {
            SetTimer(Some(self.hwnd), TIMER_TOAST, 1800, None);
        }
        self.invalidate();
    }

    pub fn install_document(&mut self, doc: Document, restore: Option<(usize, f32, i32, bool)>) {
        // Persist last-read page of the document being replaced.
        if let Some(prev) = &self.doc {
            self.config.update_last_page(&prev.path, self.current_page);
        }

        self.cache.clear();
        self.thumb_cache.clear();
        self.search.clear();
        self.selection = None;
        self.selecting = false;
        self.context_image = None;
        self.context_link = None;
        self.hovered_link = None;
        self.nav_back.clear();
        self.nav_forward.clear();
        self.sidebar_scroll = 0.0;
        self.thumb_scroll = 0.0;
        self.hovered_bookmark = None;
        self.hovered_thumb = None;
        self.scroll_x = 0.0;
        self.scroll_y = 0.0;
        self.current_page = 0;

        if restore.is_none() && !self.find_edit.0.is_null() {
            unsafe {
                let _ = SetWindowTextW(self.find_edit, w!(""));
            }
        }

        let target_page = if let Some((page, zoom, rotate, keep_fit)) = restore {
            self.rotate = rotate & 3;
            self.zoom = zoom.clamp(ZOOM_MIN, ZOOM_MAX);
            if !keep_fit {
                self.fit_mode = FitMode::None;
            }
            Some(page)
        } else {
            self.rotate = 0;
            self.fit_mode = FitMode::Width;
            // Show Contents panel automatically when bookmarks exist; otherwise default tab to Pages.
            if !doc.bookmarks.is_empty() {
                self.sidebar_open = true;
                self.sidebar_tab = SidebarTab::Contents;
            } else {
                self.sidebar_open = false;
                self.sidebar_tab = SidebarTab::Pages;
            }
            self.config.last_page_for(&doc.path)
        };

        let doc_path = doc.path.clone();
        self.doc = Some(doc);
        if self.fit_mode != FitMode::None {
            self.recompute_fit_zoom();
        }
        self.relayout_pages();

        if let Some(page) = target_page {
            self.jump_to_page(page);
            if restore.is_some() {
                self.show_toast("Reloaded");
            } else {
                self.show_toast(format!("Resumed at page {}", self.current_page + 1));
            }
        } else {
            self.clamp_scroll();
            self.update_scrollbar();
        }

        self.config.touch_recent(&doc_path, self.current_page);
        self.config.save_if_dirty();

        self.position_child_edits();
        self.sync_page_edit();
        self.update_title();
        self.invalidate();
    }

    fn close_document(&mut self) {
        if let Some(doc) = &self.doc {
            self.config.update_last_page(&doc.path, self.current_page);
            self.config.save_if_dirty();
        }
        self.doc = None;
        self.cache.clear();
        self.thumb_cache.clear();
        self.discard_render_target();
        self.search.clear();
        self.selection = None;
        self.selecting = false;
        self.context_image = None;
        self.context_link = None;
        self.hovered_link = None;
        self.nav_back.clear();
        self.nav_forward.clear();
        self.find_open = false;
        self.sidebar_open = false;
        self.sidebar_scroll = 0.0;
        self.thumb_scroll = 0.0;
        self.hovered_bookmark = None;
        self.hovered_thumb = None;
        self.page_positions.clear();
        self.doc_total_h = 0.0;
        self.doc_max_w = 0.0;
        self.scroll_x = 0.0;
        self.scroll_y = 0.0;
        self.current_page = 0;
        self.rotate = 0;
        self.fit_mode = FitMode::Width;
        if !self.find_edit.0.is_null() {
            unsafe {
                let _ = SetWindowTextW(self.find_edit, w!(""));
            }
        }
        self.position_child_edits();
        self.sync_page_edit();
        self.update_scrollbar();
        self.update_title();
        self.invalidate();
    }

    fn select_all_on_page(&mut self) {
        let page = self.current_page;
        let count = self
            .doc
            .as_mut()
            .map(|d| d.char_count(page))
            .unwrap_or(0);
        if count > 0 {
            self.selection = Some(TextSelection {
                anchor_page: page,
                anchor_char: 0,
                focus_page: page,
                focus_char: count - 1,
            });
            self.invalidate();
            self.show_toast("Selected page text");
        }
    }

    fn reload_action(&self) -> Option<DeferredAction> {
        let path = self.doc.as_ref()?.path.clone();
        Some(DeferredAction::Reload {
            path,
            page: self.current_page,
            zoom: self.zoom,
            rotate: self.rotate,
            keep_fit: self.fit_mode != FitMode::None,
        })
    }

    fn push_nav_history(&mut self) {
        if self.doc.is_none() {
            return;
        }
        let cur = (self.current_page, self.scroll_y);
        let duplicate = self
            .nav_back
            .last()
            .is_some_and(|&(p, y)| p == cur.0 && (y - cur.1).abs() < 40.0);
        if !duplicate {
            if self.nav_back.len() >= MAX_NAV_HISTORY {
                self.nav_back.remove(0);
            }
            self.nav_back.push(cur);
        }
        self.nav_forward.clear();
    }

    fn navigate_to_page(&mut self, index: usize) {
        if self.page_positions.is_empty() {
            return;
        }
        let idx = index.min(self.page_positions.len() - 1);
        if idx != self.current_page {
            self.push_nav_history();
        }
        self.jump_to_page(idx);
    }

    fn nav_go_back(&mut self) {
        let Some((page, sy)) = self.nav_back.pop() else {
            return;
        };
        if self.nav_forward.len() >= MAX_NAV_HISTORY {
            self.nav_forward.remove(0);
        }
        self.nav_forward.push((self.current_page, self.scroll_y));
        self.scroll_y = sy;
        self.current_page = page.min(self.page_positions.len().saturating_sub(1));
        self.clamp_scroll_internal(false);
        self.update_scrollbar();
        self.sync_page_edit();
        self.invalidate();
    }

    fn nav_go_forward(&mut self) {
        let Some((page, sy)) = self.nav_forward.pop() else {
            return;
        };
        if self.nav_back.len() >= MAX_NAV_HISTORY {
            self.nav_back.remove(0);
        }
        self.nav_back.push((self.current_page, self.scroll_y));
        self.scroll_y = sy;
        self.current_page = page.min(self.page_positions.len().saturating_sub(1));
        self.clamp_scroll_internal(false);
        self.update_scrollbar();
        self.sync_page_edit();
        self.invalidate();
    }

    fn jump_to_page(&mut self, index: usize) {
        if self.page_positions.is_empty() {
            return;
        }
        let idx = index.min(self.page_positions.len() - 1);
        let pos = self.page_positions[idx];
        self.scroll_y = (pos.y - PAGE_PAD * 0.5).max(0.0);
        self.current_page = idx;
        // Preserve the explicitly requested page (e.g. right page in two-page view or low zoom).
        self.clamp_scroll_internal(false);
        if let Some(doc) = &self.doc {
            self.config.update_last_page(&doc.path, idx);
        }
        self.update_scrollbar();
        self.sync_page_edit();
        self.invalidate();
    }

    fn set_zoom(&mut self, new_zoom: f32, anchor_y_dip: Option<f32>) {
        if self.doc.is_none() {
            return;
        }
        let old_total = self.doc_total_h.max(1.0);
        let (_, top, _, vh) = self.viewport();
        let ay = anchor_y_dip.unwrap_or(top + vh * 0.5) - top;
        let old_ratio = (self.scroll_y + ay) / old_total;

        self.fit_mode = FitMode::None;
        self.zoom = new_zoom.clamp(ZOOM_MIN, ZOOM_MAX);
        self.relayout_pages();

        self.scroll_y = old_ratio * self.doc_total_h.max(1.0) - ay;
        self.clamp_scroll();
        self.update_scrollbar();
        self.invalidate();
    }

    fn zoom_step(&mut self, dir: i32, anchor_y_dip: Option<f32>) {
        let cur = self.zoom;
        let next = if dir > 0 {
            ZOOM_STEPS
                .iter()
                .copied()
                .find(|&z| z > cur + 0.01)
                .unwrap_or(ZOOM_MAX)
        } else {
            ZOOM_STEPS
                .iter()
                .rev()
                .copied()
                .find(|&z| z < cur - 0.01)
                .unwrap_or(ZOOM_MIN)
        };
        self.set_zoom(next, anchor_y_dip);
    }

    fn set_fit_mode(&mut self, mode: FitMode) {
        if self.doc.is_none() {
            return;
        }
        let keep_page = self.current_page;
        self.fit_mode = mode;
        self.recompute_fit_zoom();
        self.relayout_pages();
        self.jump_to_page(keep_page);
    }

    fn rotate_by(&mut self, steps_cw: i32) {
        if self.doc.is_none() {
            return;
        }
        let keep_page = self.current_page;
        self.rotate = (self.rotate + steps_cw).rem_euclid(4);
        self.selection = None;
        self.cache.clear(); // Drop stale-rotation bitmaps immediately to keep RAM low.
        self.thumb_cache.clear();
        if self.fit_mode != FitMode::None {
            self.recompute_fit_zoom();
        }
        self.relayout_pages();
        self.jump_to_page(keep_page);
        self.show_toast(format!("Rotated {}°", self.rotate * 90));
    }

    fn rotate_cw(&mut self) {
        self.rotate_by(1);
    }

    fn rotate_ccw(&mut self) {
        self.rotate_by(-1);
    }

    fn toggle_theme(&mut self) {
        let dark = !self.theme.is_dark;
        self.theme = Theme::for_mode(dark);
        self.config.set_dark_mode(dark);
        self.config.save_if_dirty();
        self.cache.clear();
        self.thumb_cache.clear();
        unsafe {
            if !self.edit_bg_brush.0.is_null() {
                let _ = DeleteObject(HGDIOBJ(self.edit_bg_brush.0));
            }
            self.edit_bg_brush = CreateSolidBrush(COLORREF(self.theme.input_bg_hex_bgr()));
            let _ = InvalidateRect(Some(self.page_edit), None, true);
            let _ = InvalidateRect(Some(self.find_edit), None, true);
        }
        self.apply_dwm_attributes();
        self.invalidate();
    }

    fn toggle_original_colors(&mut self) {
        self.original_colors = !self.original_colors;
        self.config.set_original_colors(self.original_colors);
        self.config.save_if_dirty();
        self.cache.clear();
        self.thumb_cache.clear();
        self.show_toast(if self.original_colors {
            "Original page colors"
        } else {
            "Inverted dark pages"
        });
        self.invalidate();
    }

    fn toggle_sidebar(&mut self) {
        if self.doc.is_none() {
            return;
        }
        let anchor = self.capture_scroll_anchor();
        self.sidebar_open = !self.sidebar_open;
        if self.fit_mode != FitMode::None {
            self.recompute_fit_zoom();
        }
        self.relayout_pages();
        if let Some(a) = anchor {
            self.restore_scroll_anchor(a);
        }
        self.clamp_scroll_internal(true);
        self.update_scrollbar();
        self.invalidate();
    }

    fn toggle_fullscreen(&mut self) {
        if !self.fullscreen {
            self.saved_placement = None;
            self.enter_fullscreen();
            return;
        }
        unsafe {
            if self.saved_style != 0 {
                SetWindowLongPtrW(
                    self.hwnd,
                    windows::Win32::UI::WindowsAndMessaging::GWL_STYLE,
                    self.saved_style as isize,
                );
            }
            if let Some(wp) = self.saved_placement.take() {
                let _ = SetWindowPlacement(self.hwnd, &wp);
            }
            let _ = SetWindowPos(
                self.hwnd,
                None,
                0,
                0,
                0,
                0,
                windows::Win32::UI::WindowsAndMessaging::SWP_NOMOVE
                    | windows::Win32::UI::WindowsAndMessaging::SWP_NOSIZE
                    | SWP_NOZORDER
                    | SWP_FRAMECHANGED,
            );
            self.fullscreen = false;
        }
        self.save_window_state();
        self.config.save_if_dirty();
        self.update_size();
        self.invalidate();
    }

    fn open_find(&mut self) {
        if self.doc.is_none() {
            return;
        }
        self.find_open = true;
        self.position_child_edits();
        unsafe {
            let _ = SetFocus(Some(self.find_edit));
            SendMessageW(
                self.find_edit,
                0x00B1, // EM_SETSEL
                Some(WPARAM(0)),
                Some(LPARAM(-1)),
            );
        }
        self.invalidate();
    }

    fn close_find(&mut self) {
        self.find_open = false;
        unsafe {
            let _ = KillTimer(Some(self.hwnd), TIMER_SEARCH);
            let _ = KillTimer(Some(self.hwnd), TIMER_SEARCH_DEBOUNCE);
        }
        self.search.clear();
        self.position_child_edits();
        unsafe {
            let _ = SetFocus(Some(self.hwnd));
        }
        self.invalidate();
    }

    fn schedule_search_timer(&self) {
        unsafe {
            SetTimer(Some(self.hwnd), TIMER_SEARCH, 15, None);
        }
    }

    fn schedule_search_debounce(&self) {
        unsafe {
            let _ = KillTimer(Some(self.hwnd), TIMER_SEARCH);
            SetTimer(Some(self.hwnd), TIMER_SEARCH_DEBOUNCE, 150, None);
        }
    }

    fn trigger_search(&mut self) {
        let len = unsafe { GetWindowTextLengthW(self.find_edit) };
        if len <= 0 {
            unsafe {
                let _ = KillTimer(Some(self.hwnd), TIMER_SEARCH);
                let _ = KillTimer(Some(self.hwnd), TIMER_SEARCH_DEBOUNCE);
            }
            self.search.clear();
            self.invalidate();
            return;
        }
        let mut buf = vec![0u16; len as usize + 1];
        let copied = unsafe { GetWindowTextW(self.find_edit, &mut buf) };
        let q = String::from_utf16_lossy(&buf[..copied as usize]);
        if q.trim().is_empty() {
            self.search.clear();
            self.invalidate();
            return;
        }
        if q == self.search.query {
            self.step_search_match(1);
            return;
        }
        self.search.start(&q);
        self.schedule_search_timer();
        self.invalidate();
    }

    fn search_flags(&self) -> u32 {
        let mut flags = 0;
        if self.find_case {
            flags |= FPDF_MATCHCASE;
        }
        if self.find_whole {
            flags |= FPDF_MATCHWHOLEWORD;
        }
        flags
    }

    fn restart_search_if_active(&mut self) {
        if !self.search.query.is_empty() {
            let q = self.search.query.clone();
            self.search.start(&q);
            self.schedule_search_timer();
            self.invalidate();
        } else {
            self.invalidate();
        }
    }

    fn run_search_step(&mut self, gen: usize) {
        if !self.search.in_progress || (self.search.generation as usize) != gen {
            unsafe {
                let _ = KillTimer(Some(self.hwnd), TIMER_SEARCH);
            }
            return;
        }
        let flags = self.search_flags();
        let Some(doc) = self.doc.as_mut() else {
            self.search.in_progress = false;
            unsafe {
                let _ = KillTimer(Some(self.hwnd), TIMER_SEARCH);
            }
            return;
        };
        let total = doc.page_count();
        let batch_end = (self.search.next_page + 4).min(total);
        let prev_len = self.search.matches.len();

        for p in self.search.next_page..batch_end {
            doc.search_page(p, &self.search.query_utf16, flags, &mut self.search.matches);
        }
        self.search.next_page = batch_end;

        if self.search.active_idx.is_none() && !self.search.matches.is_empty() {
            // Select first match on or after current page.
            let idx = self
                .search
                .matches
                .iter()
                .position(|m| m.page >= self.current_page)
                .unwrap_or(0);
            self.search.active_idx = Some(idx);
            self.scroll_to_match(idx);
        }

        if self.search.next_page >= total {
            self.search.in_progress = false;
            unsafe {
                let _ = KillTimer(Some(self.hwnd), TIMER_SEARCH);
            }
            if self.search.matches.is_empty() {
                self.show_toast("No matches found");
            }
        }

        if self.search.matches.len() != prev_len || !self.search.in_progress {
            self.invalidate();
        }
    }

    fn step_search_match(&mut self, dir: i32) {
        let len = self.search.matches.len();
        if len == 0 {
            return;
        }
        let next = match self.search.active_idx {
            Some(i) if dir >= 0 => (i + 1) % len,
            Some(i) => (i + len - 1) % len,
            None => 0,
        };
        self.search.active_idx = Some(next);
        self.scroll_to_match(next);
        self.invalidate();
    }

    fn scroll_to_match(&mut self, match_idx: usize) {
        let Some(m) = self.search.matches.get(match_idx) else {
            return;
        };
        let Some(doc) = &self.doc else {
            return;
        };
        let Some(pos) = self.page_positions.get(m.page).copied() else {
            return;
        };
        let Some(r) = m.rects.first() else {
            self.jump_to_page(m.page);
            return;
        };
        let (nx0, ny0, nx1, ny1) = doc.rect_to_norm(m.page, *r, self.rotate);
        let match_x = pos.x + (nx0 + nx1) * 0.5 * pos.w;
        let match_y = pos.y + (ny0 + ny1) * 0.5 * pos.h;
        let (_, _, vw, vh) = self.viewport();
        self.scroll_y = (match_y - vh * 0.42).max(0.0);
        // Ensure horizontally zoomed matches are scrolled into view as well.
        if match_x < self.scroll_x + 24.0 || match_x > self.scroll_x + vw - 24.0 {
            self.scroll_x = (match_x - vw * 0.5).max(0.0);
        }
        self.clamp_scroll();
        self.update_scrollbar();
    }

    fn copy_text_to_clipboard(&mut self, text: &str, toast: &str) {
        if text.is_empty() {
            return;
        }
        let wide: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
        let byte_len = wide.len() * std::mem::size_of::<u16>();

        unsafe {
            if OpenClipboard(Some(self.hwnd)).is_ok() {
                let _ = EmptyClipboard();
                if let Ok(hmem) = GlobalAlloc(GMEM_MOVEABLE, byte_len) {
                    let dst = GlobalLock(hmem);
                    if !dst.is_null() {
                        std::ptr::copy_nonoverlapping(wide.as_ptr(), dst as *mut u16, wide.len());
                        let _ = GlobalUnlock(hmem);
                        if SetClipboardData(
                            CF_UNICODETEXT.0 as u32,
                            Some(windows::Win32::Foundation::HANDLE(hmem.0)),
                        )
                        .is_err()
                        {
                            let _ = GlobalFree(Some(hmem));
                        }
                    } else {
                        let _ = GlobalFree(Some(hmem));
                    }
                }
                let _ = CloseClipboard();
                self.show_toast(toast);
            }
        }
    }

    fn copy_context_link(&mut self) {
        if let Some(url) = self.context_link.clone() {
            self.copy_text_to_clipboard(&url, "Link copied to clipboard");
        }
    }

    fn copy_selection(&mut self) {
        let Some(sel) = self.selection else {
            return;
        };
        let ((sp, _), (ep, _)) = sel.ordered();
        let mut parts: Vec<String> = Vec::new();
        if let Some(doc) = self.doc.as_mut() {
            for p in sp..=ep {
                let cc = doc.char_count(p);
                if let Some((lo, hi)) = sel.range_for_page(p, cc) {
                    let s = doc.extract_text(p, lo, hi);
                    if !s.is_empty() {
                        parts.push(s);
                    }
                }
            }
        }
        let joined = parts.join("\r\n\r\n");
        self.copy_text_to_clipboard(&joined, "Copied to clipboard");
    }

    fn handle_action(&mut self, btn: ToolBtn) -> Option<DeferredAction> {
        match btn {
            ToolBtn::Open | ToolBtn::EmptyOpen => return Some(DeferredAction::PickAndOpen),
            ToolBtn::Sidebar => self.toggle_sidebar(),
            ToolBtn::PrevPage => {
                if self.current_page > 0 {
                    let target = if self.two_page {
                        (self.current_page & !1).saturating_sub(2)
                    } else {
                        self.current_page.saturating_sub(1)
                    };
                    self.jump_to_page(target);
                }
            }
            ToolBtn::NextPage => {
                if let Some(doc) = &self.doc {
                    let count = doc.page_count();
                    let next = if self.two_page {
                        (self.current_page & !1) + 2
                    } else {
                        self.current_page + 1
                    };
                    if next < count {
                        self.jump_to_page(next);
                    }
                }
            }
            ToolBtn::ZoomOut => self.zoom_step(-1, None),
            ToolBtn::ZoomIn => self.zoom_step(1, None),
            ToolBtn::FitWidth => self.set_fit_mode(FitMode::Width),
            ToolBtn::FitPage => self.set_fit_mode(FitMode::Page),
            ToolBtn::TwoPage => self.toggle_two_page(),
            ToolBtn::Rotate => self.rotate_cw(),
            ToolBtn::Find => {
                if self.find_open {
                    self.close_find();
                } else {
                    self.open_find();
                }
            }
            ToolBtn::Theme => self.toggle_theme(),
            ToolBtn::Print => {
                if self.doc.is_some() {
                    return Some(DeferredAction::Print);
                }
            }
            ToolBtn::FindCase => {
                self.find_case = !self.find_case;
                self.restart_search_if_active();
            }
            ToolBtn::FindWhole => {
                self.find_whole = !self.find_whole;
                self.restart_search_if_active();
            }
            ToolBtn::FindPrev => self.step_search_match(-1),
            ToolBtn::FindNext => self.step_search_match(1),
            ToolBtn::FindClose => self.close_find(),
        }
        None
    }

    fn empty_open_button_rect(&self) -> ButtonRect {
        let (_, top, vw, vh) = self.viewport();
        let w = 148.0;
        let h = 40.0;
        ButtonRect {
            id: ToolBtn::EmptyOpen,
            x: (vw - w) * 0.5,
            y: top + vh * 0.5 + 34.0,
            w,
            h,
            active: false,
            disabled: false,
        }
    }

    fn copy_context_image(&mut self) {
        let Some((page, nx, ny)) = self.context_image else {
            return;
        };
        let rotate = self.rotate;
        let extracted = self
            .doc
            .as_ref()
            .and_then(|d| d.extract_image_dib_at_norm(page, nx, ny, rotate));
        let Some((w, h, pixels)) = extracted else {
            self.show_toast("Could not copy image");
            return;
        };

        // BITMAPINFOHEADER (40 bytes) for bottom-up 32-bit BI_RGB CF_DIB.
        #[repr(C)]
        struct BitmapInfoHeader {
            bi_size: u32,
            bi_width: i32,
            bi_height: i32,
            bi_planes: u16,
            bi_bit_count: u16,
            bi_compression: u32,
            bi_size_image: u32,
            bi_x_pels_per_meter: i32,
            bi_y_pels_per_meter: i32,
            bi_clr_used: u32,
            bi_clr_important: u32,
        }
        let header_size = std::mem::size_of::<BitmapInfoHeader>();
        let Some(total_bytes) = header_size.checked_add(pixels.len()) else {
            return;
        };
        let header = BitmapInfoHeader {
            bi_size: header_size as u32,
            bi_width: w as i32,
            bi_height: h as i32, // positive = bottom-up (widest app compatibility)
            bi_planes: 1,
            bi_bit_count: 32,
            bi_compression: 0, // BI_RGB
            bi_size_image: pixels.len() as u32,
            bi_x_pels_per_meter: 0,
            bi_y_pels_per_meter: 0,
            bi_clr_used: 0,
            bi_clr_important: 0,
        };

        let mut copied = false;
        unsafe {
            if OpenClipboard(Some(self.hwnd)).is_ok() {
                let _ = EmptyClipboard();
                if let Ok(hmem) = GlobalAlloc(GMEM_MOVEABLE, total_bytes) {
                    let dst = GlobalLock(hmem) as *mut u8;
                    if !dst.is_null() {
                        std::ptr::copy_nonoverlapping(
                            &header as *const BitmapInfoHeader as *const u8,
                            dst,
                            header_size,
                        );
                        std::ptr::copy_nonoverlapping(
                            pixels.as_ptr(),
                            dst.add(header_size),
                            pixels.len(),
                        );
                        let _ = GlobalUnlock(hmem);
                        if SetClipboardData(
                            CF_DIB.0 as u32,
                            Some(windows::Win32::Foundation::HANDLE(hmem.0)),
                        )
                        .is_ok()
                        {
                            copied = true;
                        } else {
                            let _ = GlobalFree(Some(hmem));
                        }
                    } else {
                        let _ = GlobalFree(Some(hmem));
                    }
                }
                let _ = CloseClipboard();
            }
        }
        self.show_toast(if copied {
            "Image copied to clipboard"
        } else {
            "Could not copy image"
        });
    }

    pub fn current_menu_state(&self) -> MenuState {
        let page_count = self.doc.as_ref().map_or(0, |d| d.page_count());
        let can_prev = if self.two_page {
            (self.current_page & !1) > 0
        } else {
            self.current_page > 0
        };
        let can_next = if page_count == 0 {
            false
        } else if self.two_page {
            (self.current_page & !1) + 2 < page_count
        } else {
            self.current_page + 1 < page_count
        };
        MenuState {
            has_doc: self.doc.is_some(),
            has_selection: self.selection.is_some(),
            has_matches: !self.search.matches.is_empty(),
            can_prev,
            can_next,
            can_back: !self.nav_back.is_empty(),
            can_forward: !self.nav_forward.is_empty(),
            fit_width: self.fit_mode == FitMode::Width,
            fit_page: self.fit_mode == FitMode::Page,
            two_page: self.two_page,
            sidebar_open: self.sidebar_open,
            dark_mode: self.theme.is_dark,
            original_colors: self.original_colors,
            fullscreen: self.fullscreen,
            open_with_registered: assoc::is_registered(),
            has_image: self.context_image.is_some(),
            has_link: self.context_link.is_some(),
        }
    }

    fn hit_test_button(&self, x: f32, y: f32) -> Option<ToolBtn> {
        if self.doc.is_none() {
            let eb = self.empty_open_button_rect();
            if eb.contains(x, y) {
                return Some(ToolBtn::EmptyOpen);
            }
        }
        let mb_top = self.menubar_top();
        if !self.fullscreen && y >= mb_top && y <= mb_top + TOOLBAR_HEIGHT {
            let tb = build_toolbar_layout(
                self.win_w_dip,
                mb_top,
                self.doc.is_some(),
                self.sidebar_open,
                self.fit_mode == FitMode::Width,
                self.fit_mode == FitMode::Page,
                self.two_page,
                self.find_open,
                self.theme.is_dark,
            );
            for b in tb.buttons {
                if !b.disabled && b.contains(x, y) {
                    return Some(b.id);
                }
            }
            return None;
        }
        if !self.fullscreen && y < mb_top {
            return None;
        }
        if self.find_open && self.doc.is_some() {
            let bar = find_bar_rect(self.win_w_dip - self.scrollbar_w_dip(), self.toolbar_top());
            for b in find_bar_buttons(bar, self.find_case, self.find_whole) {
                if b.contains(x, y) {
                    return Some(b.id);
                }
            }
        }
        None
    }

    fn hit_test_sidebar_tab(&self, x: f32, y: f32) -> Option<SidebarTab> {
        let sw = self.sidebar_w();
        let top = self.toolbar_top();
        if sw <= 0.0 || x >= sw || y < top || y > top + SIDEBAR_TAB_H {
            return None;
        }
        if x < sw * 0.5 {
            Some(SidebarTab::Contents)
        } else {
            Some(SidebarTab::Pages)
        }
    }

    fn hit_test_bookmark(&self, x: f32, y: f32) -> Option<usize> {
        let sw = self.sidebar_w();
        let top = self.toolbar_top();
        if sw <= 0.0 || self.sidebar_tab != SidebarTab::Contents || x >= sw || y <= top + SIDEBAR_TAB_H {
            return None;
        }
        let doc = self.doc.as_ref()?;
        let row = ((y - (top + SIDEBAR_TAB_H) + self.sidebar_scroll) / BOOKMARK_ROW_H).floor() as isize;
        if row >= 0 && (row as usize) < doc.bookmarks.len() {
            Some(row as usize)
        } else {
            None
        }
    }

    fn hit_test_thumb(&self, x: f32, y: f32) -> Option<usize> {
        let sw = self.sidebar_w();
        let top = self.toolbar_top();
        if sw <= 0.0 || self.sidebar_tab != SidebarTab::Pages || x >= sw || y <= top + SIDEBAR_TAB_H {
            return None;
        }
        let doc = self.doc.as_ref()?;
        let row = ((y - (top + SIDEBAR_TAB_H) + self.thumb_scroll) / THUMB_ROW_H).floor() as isize;
        if row >= 0 && (row as usize) < doc.page_count() {
            Some(row as usize)
        } else {
            None
        }
    }

    /// Map window DIP point to `(page_index, norm_x, norm_y)` if inside a page.
    fn point_to_page_norm(&self, x: f32, y: f32) -> Option<(usize, f32, f32)> {
        let (vleft, vtop, _, _) = self.viewport();
        if x < vleft || y < vtop {
            return None;
        }
        let doc_x = x - vleft + self.scroll_x;
        let doc_y = y - vtop + self.scroll_y;
        for (i, p) in self.page_positions.iter().enumerate() {
            if doc_y >= p.y && doc_y <= p.y + p.h && doc_x >= p.x && doc_x <= p.x + p.w {
                let nx = ((doc_x - p.x) / p.w.max(1.0)).clamp(0.0, 1.0);
                let ny = ((doc_y - p.y) / p.h.max(1.0)).clamp(0.0, 1.0);
                return Some((i, nx, ny));
            }
        }
        None
    }

    fn hit_test_link(&mut self, x: f32, y: f32) -> Option<LinkTarget> {
        let (page, nx, ny) = self.point_to_page_norm(x, y)?;
        let rotate = self.rotate;
        let doc = self.doc.as_mut()?;
        let links = doc.page_links(page).to_vec();
        for link in links {
            let (lx0, ly0, lx1, ly1) = doc.rect_to_norm(page, link.rect, rotate);
            if nx >= lx0 && nx <= lx1 && ny >= ly0 && ny <= ly1 {
                return Some(link.target);
            }
        }
        None
    }

    fn open_uri(uri: &str) {
        if !(uri.starts_with("http://")
            || uri.starts_with("https://")
            || uri.starts_with("mailto:"))
        {
            return;
        }
        let wide = to_wide(uri);
        unsafe {
            ShellExecuteW(None, w!("open"), PCWSTR(wide.as_ptr()), None, None, SW_SHOW);
        }
    }

    fn render(&mut self) {
        if !self.ensure_render_target() {
            return;
        }
        let Some(rt) = self.rt.clone() else {
            return;
        };
        let Some(brush) = self.brush.clone() else {
            return;
        };

        unsafe {
            rt.BeginDraw();
            rt.Clear(Some(&d2d_color(self.theme.canvas_bg)));
        }

        if self.doc.is_some() {
            self.draw_pages(&rt, &brush);
        } else {
            self.draw_empty_state(&rt, &brush);
        }

        if self.sidebar_w() > 0.0 {
            self.draw_sidebar(&rt, &brush);
        }
        if !self.fullscreen {
            draw_menu_bar(
                &rt,
                &brush,
                &self.fmt_ui_center,
                &self.theme,
                self.win_w_dip,
                self.hovered_menu,
                self.active_menu,
            );
            self.draw_toolbar(&rt, &brush);
        }
        if self.find_open && self.doc.is_some() {
            self.draw_find_bar(&rt, &brush);
            self.draw_find_tooltip(&rt, &brush);
        }
        if self.hovered_link.is_some() && self.toast.is_none() {
            self.draw_link_preview(&rt, &brush);
        }
        if let Some(toast) = &self.toast {
            self.draw_toast(&rt, &brush, toast);
        }

        let res = unsafe { rt.EndDraw(None, None) };
        if res.is_err() {
            // Device lost (D2DERR_RECREATE_TARGET) — rebuild cleanly on next paint.
            self.discard_render_target();
        }
    }

    fn draw_pages(&mut self, rt: &ID2D1HwndRenderTarget, brush: &ID2D1SolidColorBrush) {
        let (vleft, vtop, vw, vh) = self.viewport();
        let dpi = self.dpi_scale;
        let max_dim = unsafe { rt.GetMaximumBitmapSize() }.min(4096).max(512);
        let dark = self.theme.is_dark;
        let invert_colors = !self.original_colors;
        let rotate = self.rotate;

        self.cache.begin_frame();

        unsafe {
            rt.PushAxisAlignedClip(
                &D2D_RECT_F {
                    left: vleft,
                    top: vtop,
                    right: vleft + vw,
                    bottom: vtop + vh,
                },
                windows::Win32::Graphics::Direct2D::D2D1_ANTIALIAS_MODE_ALIASED,
            );
        }

        let vis_top = self.scroll_y - 24.0;
        let vis_bot = self.scroll_y + vh + 24.0;
        let mut first = self
            .page_positions
            .partition_point(|p| p.y + p.h < vis_top);
        // Keep two-page spreads together when left/right pages have different heights.
        if self.two_page && (first & 1) == 1 {
            first -= 1;
        }

        let positions_len = self.page_positions.len();
        for idx in first..positions_len {
            let p = self.page_positions[idx];
            if p.y > vis_bot {
                break;
            }
            let draw_x = vleft + p.x - self.scroll_x;
            let draw_y = vtop + p.y - self.scroll_y;
            let rect = D2D_RECT_F {
                left: draw_x,
                top: draw_y,
                right: draw_x + p.w,
                bottom: draw_y + p.h,
            };

            // Soft Windows 11 drop shadow
            unsafe {
                brush.SetColor(&d2d_color(self.theme.page_shadow));
                rt.FillRectangle(
                    &D2D_RECT_F {
                        left: rect.left + 2.0,
                        top: rect.top + 3.0,
                        right: rect.right + 2.0,
                        bottom: rect.bottom + 3.0,
                    },
                    brush,
                );
            }

            // Compute exact native pixel size. When a zoomed page exceeds max_dim (4096 px),
            // render only the visible viewport tile at full crispness so zoomed text never blurs.
            let full_w = (p.w * dpi).round().max(1.0) as u32;
            let full_h = (p.h * dpi).round().max(1.0) as u32;
            let (tile_x, tile_y, tile_w, tile_h, dst_rect) = if full_w > max_dim || full_h > max_dim {
                let vl = (vleft - draw_x).max(0.0);
                let vt = (vtop - draw_y).max(0.0);
                let vr = (vleft + vw - draw_x).min(p.w);
                let vb = (vtop + vh - draw_y).min(p.h);
                if vr <= vl || vb <= vt {
                    continue;
                }
                let tx = (vl * dpi).floor().max(0.0) as u32;
                let ty = (vt * dpi).floor().max(0.0) as u32;
                let tx2 = ((vr * dpi).ceil() as u32).min(full_w).max(tx.saturating_add(1));
                let ty2 = ((vb * dpi).ceil() as u32).min(full_h).max(ty.saturating_add(1));
                let tw = (tx2 - tx).min(max_dim).max(1);
                let th = (ty2 - ty).min(max_dim).max(1);
                let dr = D2D_RECT_F {
                    left: draw_x + tx as f32 / dpi,
                    top: draw_y + ty as f32 / dpi,
                    right: draw_x + (tx + tw) as f32 / dpi,
                    bottom: draw_y + (ty + th) as f32 / dpi,
                };
                (tx, ty, tw, th, dr)
            } else {
                (0, 0, full_w, full_h, rect)
            };

            let key = PageCacheKey {
                page_index: idx,
                width: tile_w,
                height: tile_h,
                tile_x,
                tile_y,
                full_w,
                full_h,
                rotate,
                dark_mode: dark,
                invert_colors,
            };

            let bitmap = if let Some(bmp) = self.cache.get_exact(key) {
                Some(bmp)
            } else if let Some(doc) = &self.doc {
                let rendered = doc.render_page_region_bgrx(
                    idx,
                    full_w,
                    full_h,
                    tile_x,
                    tile_y,
                    tile_w,
                    tile_h,
                    rotate,
                    dark,
                    invert_colors,
                );
                if let Some(pixels) = rendered {
                    let props = D2D1_BITMAP_PROPERTIES {
                        pixelFormat: D2D1_PIXEL_FORMAT {
                            format: DXGI_FORMAT_B8G8R8A8_UNORM,
                            alphaMode: D2D1_ALPHA_MODE_IGNORE,
                        },
                        dpiX: 96.0,
                        dpiY: 96.0,
                    };
                    let created = unsafe {
                        rt.CreateBitmap(
                            D2D_SIZE_U {
                                width: tile_w,
                                height: tile_h,
                            },
                            Some(pixels.as_ptr() as *const _),
                            tile_w * 4,
                            &props,
                        )
                        .ok()
                    };
                    // `pixels` drops right here — only Direct2D bitmap remains in cache!
                    if let Some(bmp) = created {
                        self.cache.insert(key, bmp.clone());
                        Some(bmp)
                    } else {
                        self.cache.get_fallback(idx, rotate, dark, invert_colors)
                    }
                } else {
                    None
                }
            } else {
                None
            };

            if tile_w != full_w || tile_h != full_h {
                // Fill uncovered paper background if tile is smaller than the full zoomed page.
                let paper = if dark && invert_colors { 0x1E1E22 } else { 0xFFFFFF };
                unsafe {
                    brush.SetColor(&d2d_color(crate::theme::Rgba::hex(paper)));
                    rt.FillRectangle(&rect, brush);
                }
            }

            if let Some(bmp) = bitmap {
                unsafe {
                    rt.DrawBitmap(
                        &bmp,
                        Some(&dst_rect),
                        1.0,
                        D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
                        None,
                    );
                }
            } else {
                let paper = if dark && invert_colors { 0x1E1E22 } else { 0xFFFFFF };
                unsafe {
                    brush.SetColor(&d2d_color(crate::theme::Rgba::hex(paper)));
                    rt.FillRectangle(&rect, brush);
                }
            }

            // Hairline page border
            unsafe {
                brush.SetColor(&d2d_color(self.theme.page_border));
                rt.DrawRectangle(&rect, brush, 1.0, None);
            }

            // Search match highlights
            for (mi, m) in self.search.matches.iter().enumerate() {
                if m.page != idx {
                    continue;
                }
                let is_active = self.search.active_idx == Some(mi);
                let fill = if is_active {
                    self.theme.match_active_fill
                } else {
                    self.theme.match_fill
                };
                for r in &m.rects {
                    let (nx0, ny0, nx1, ny1) = self
                        .doc
                        .as_ref()
                        .map(|d| d.rect_to_norm(idx, *r, rotate))
                        .unwrap_or((0.0, 0.0, 0.0, 0.0));
                    let hr = D2D_RECT_F {
                        left: draw_x + nx0 * p.w - 1.0,
                        top: draw_y + ny0 * p.h - 1.0,
                        right: draw_x + nx1 * p.w + 1.0,
                        bottom: draw_y + ny1 * p.h + 1.0,
                    };
                    unsafe {
                        brush.SetColor(&d2d_color(fill));
                        rt.FillRectangle(&hr, brush);
                        if is_active {
                            brush.SetColor(&d2d_color(self.theme.match_active_stroke));
                            rt.DrawRectangle(&hr, brush, 1.4, None);
                        }
                    }
                }
            }

            // Cross-page text selection highlights
            if let Some(sel) = self.selection {
                let cc = self
                    .doc
                    .as_mut()
                    .map(|d| d.char_count(idx))
                    .unwrap_or(0);
                if let Some((lo, hi)) = sel.range_for_page(idx, cc) {
                    let rects = self
                        .doc
                        .as_mut()
                        .map(|d| d.selection_rects(idx, lo, hi))
                        .unwrap_or_default();
                    unsafe {
                        brush.SetColor(&d2d_color(self.theme.select_fill));
                    }
                    for r in rects {
                        let (nx0, ny0, nx1, ny1) = self
                            .doc
                            .as_ref()
                            .map(|d| d.rect_to_norm(idx, r, rotate))
                            .unwrap_or((0.0, 0.0, 0.0, 0.0));
                        let sr = D2D_RECT_F {
                            left: draw_x + nx0 * p.w,
                            top: draw_y + ny0 * p.h,
                            right: draw_x + nx1 * p.w,
                            bottom: draw_y + ny1 * p.h,
                        };
                        unsafe { rt.FillRectangle(&sr, brush) };
                    }
                }
            }
        }

        unsafe { rt.PopAxisAlignedClip() };
    }

    fn draw_empty_state(&self, rt: &ID2D1HwndRenderTarget, brush: &ID2D1SolidColorBrush) {
        let (_, top, vw, vh) = self.viewport();
        let cx = vw * 0.5;
        let cy = top + vh * 0.5 - 40.0;

        // Clean minimal RustyPDF document emblem
        let doc_rect = D2D1_ROUNDED_RECT {
            rect: D2D_RECT_F {
                left: cx - 28.0,
                top: cy - 68.0,
                right: cx + 28.0,
                bottom: cy - 2.0,
            },
            radiusX: 8.0,
            radiusY: 8.0,
        };
        unsafe {
            brush.SetColor(&d2d_color(crate::theme::Rgba {
                r: self.theme.accent.r,
                g: self.theme.accent.g,
                b: self.theme.accent.b,
                a: 0.14,
            }));
            rt.FillRoundedRectangle(&doc_rect, brush);
            brush.SetColor(&d2d_color(self.theme.accent));
            rt.DrawRoundedRectangle(&doc_rect, brush, 2.0, None);

            // Stylized lines inside emblem
            for (i, w) in [24.0f32, 32.0, 20.0].iter().enumerate() {
                let ly = cy - 44.0 + i as f32 * 11.0;
                rt.DrawLine(
                    D2D_POINT_2F { x: cx - 16.0, y: ly },
                    D2D_POINT_2F { x: cx - 16.0 + *w, y: ly },
                    brush,
                    2.2,
                    self.stroke_style.as_ref(),
                );
            }

            let title = to_wide("RustyPDF");
            brush.SetColor(&d2d_color(self.theme.text));
            rt.DrawText(
                &title[..title.len() - 1],
                &self.fmt_title,
                &D2D_RECT_F {
                    left: 0.0,
                    top: cy + 6.0,
                    right: vw,
                    bottom: cy + 44.0,
                },
                brush,
                D2D1_DRAW_TEXT_OPTIONS_CLIP,
                windows::Win32::Graphics::DirectWrite::DWRITE_MEASURING_MODE_NATURAL,
            );

            let sub = to_wide("Drop a PDF here, or open a file to start reading");
            brush.SetColor(&d2d_color(self.theme.text_muted));
            rt.DrawText(
                &sub[..sub.len() - 1],
                &self.fmt_ui_center,
                &D2D_RECT_F {
                    left: 0.0,
                    top: cy + 42.0,
                    right: vw,
                    bottom: cy + 66.0,
                },
                brush,
                D2D1_DRAW_TEXT_OPTIONS_CLIP,
                windows::Win32::Graphics::DirectWrite::DWRITE_MEASURING_MODE_NATURAL,
            );

            let btn = self.empty_open_button_rect();
            let hovered = self.hovered_btn == Some(ToolBtn::EmptyOpen);
            brush.SetColor(&d2d_color(if hovered {
                self.theme.accent_hover
            } else {
                self.theme.accent
            }));
            rt.FillRoundedRectangle(
                &D2D1_ROUNDED_RECT {
                    rect: btn.d2d(),
                    radiusX: 7.0,
                    radiusY: 7.0,
                },
                brush,
            );
            let label = to_wide("Open PDF");
            brush.SetColor(&d2d_color(self.theme.accent_text));
            rt.DrawText(
                &label[..label.len() - 1],
                &self.fmt_btn,
                &btn.d2d(),
                brush,
                D2D1_DRAW_TEXT_OPTIONS_CLIP,
                windows::Win32::Graphics::DirectWrite::DWRITE_MEASURING_MODE_NATURAL,
            );

            let hints = to_wide("Ctrl+O Open   •   Ctrl+F Find   •   Ctrl+D Dark mode   •   Ctrl+P Print   •   F11 Fullscreen");
            brush.SetColor(&d2d_color(self.theme.text_muted));
            rt.DrawText(
                &hints[..hints.len() - 1],
                &self.fmt_ui_center,
                &D2D_RECT_F {
                    left: 0.0,
                    top: btn.y + btn.h + 24.0,
                    right: vw,
                    bottom: btn.y + btn.h + 46.0,
                },
                brush,
                D2D1_DRAW_TEXT_OPTIONS_CLIP,
                windows::Win32::Graphics::DirectWrite::DWRITE_MEASURING_MODE_NATURAL,
            );
        }
    }

    fn draw_toolbar(&self, rt: &ID2D1HwndRenderTarget, brush: &ID2D1SolidColorBrush) {
        let top_y = self.menubar_top();
        let bot_y = top_y + TOOLBAR_HEIGHT;
        let tb: ToolbarLayout = build_toolbar_layout(
            self.win_w_dip,
            top_y,
            self.doc.is_some(),
            self.sidebar_open,
            self.doc.is_some() && self.fit_mode == FitMode::Width,
            self.doc.is_some() && self.fit_mode == FitMode::Page,
            self.two_page,
            self.find_open,
            self.theme.is_dark,
        );

        unsafe {
            brush.SetColor(&d2d_color(self.theme.toolbar_bg));
            rt.FillRectangle(
                &D2D_RECT_F {
                    left: 0.0,
                    top: top_y,
                    right: self.win_w_dip,
                    bottom: bot_y,
                },
                brush,
            );
            brush.SetColor(&d2d_color(self.theme.border));
            rt.DrawLine(
                D2D_POINT_2F {
                    x: 0.0,
                    y: bot_y - 0.5,
                },
                D2D_POINT_2F {
                    x: self.win_w_dip,
                    y: bot_y - 0.5,
                },
                brush,
                1.0,
                None,
            );

            for sx in tb.sep_xs {
                rt.DrawLine(
                    D2D_POINT_2F {
                        x: sx,
                        y: top_y + 11.0,
                    },
                    D2D_POINT_2F {
                        x: sx,
                        y: bot_y - 11.0,
                    },
                    brush,
                    1.0,
                    None,
                );
            }
        }

        // Page input box frame + total count
        unsafe {
            brush.SetColor(&d2d_color(self.theme.input_bg));
            let pb = D2D1_ROUNDED_RECT {
                rect: tb.page_box,
                radiusX: 4.0,
                radiusY: 4.0,
            };
            rt.FillRoundedRectangle(&pb, brush);
            brush.SetColor(&d2d_color(self.theme.border));
            rt.DrawRoundedRectangle(&pb, brush, 1.0, None);
            if self.doc.is_none() {
                let dash = to_wide("—");
                brush.SetColor(&d2d_color(self.theme.text_muted));
                rt.DrawText(
                    &dash[..dash.len() - 1],
                    &self.fmt_ui_center,
                    &tb.page_box,
                    brush,
                    D2D1_DRAW_TEXT_OPTIONS_CLIP,
                    windows::Win32::Graphics::DirectWrite::DWRITE_MEASURING_MODE_NATURAL,
                );
            }

            let total_text = match &self.doc {
                Some(d) => format!("/ {}", d.page_count()),
                None => "/ —".to_string(),
            };
            let w = to_wide(&total_text);
            brush.SetColor(&d2d_color(self.theme.text_muted));
            rt.DrawText(
                &w[..w.len() - 1],
                &self.fmt_ui,
                &D2D_RECT_F {
                    left: tb.page_total_x,
                    top: top_y,
                    right: tb.page_total_x + 48.0,
                    bottom: bot_y,
                },
                brush,
                D2D1_DRAW_TEXT_OPTIONS_CLIP,
                windows::Win32::Graphics::DirectWrite::DWRITE_MEASURING_MODE_NATURAL,
            );

            let zoom_txt = if self.doc.is_some() {
                format!("{}%", (self.zoom * 100.0).round() as i32)
            } else {
                "—".to_string()
            };
            let zw = to_wide(&zoom_txt);
            brush.SetColor(&d2d_color(self.theme.text));
            rt.DrawText(
                &zw[..zw.len() - 1],
                &self.fmt_ui_center,
                &tb.zoom_label_rect,
                brush,
                D2D1_DRAW_TEXT_OPTIONS_CLIP,
                windows::Win32::Graphics::DirectWrite::DWRITE_MEASURING_MODE_NATURAL,
            );
        }

        for btn in &tb.buttons {
            let hovered = self.hovered_btn == Some(btn.id) && !btn.disabled;
            if btn.active || hovered {
                let bg = if btn.active {
                    self.theme.btn_active
                } else {
                    self.theme.btn_hover
                };
                unsafe {
                    brush.SetColor(&d2d_color(bg));
                    rt.FillRoundedRectangle(
                        &D2D1_ROUNDED_RECT {
                            rect: btn.d2d(),
                            radiusX: 5.0,
                            radiusY: 5.0,
                        },
                        brush,
                    );
                }
            }
            draw_icon(
                rt,
                &self.d2d_factory,
                self.stroke_style.as_ref(),
                brush,
                btn.id,
                btn,
                &self.theme,
            );
        }
    }

    fn draw_sidebar(&mut self, rt: &ID2D1HwndRenderTarget, brush: &ID2D1SolidColorBrush) {
        let top = self.toolbar_top();
        let sw = SIDEBAR_WIDTH;
        let half = sw * 0.5;
        unsafe {
            brush.SetColor(&d2d_color(self.theme.sidebar_bg));
            rt.FillRectangle(
                &D2D_RECT_F {
                    left: 0.0,
                    top,
                    right: sw,
                    bottom: self.win_h_dip,
                },
                brush,
            );
            brush.SetColor(&d2d_color(self.theme.border));
            rt.DrawLine(
                D2D_POINT_2F { x: sw - 0.5, y: top },
                D2D_POINT_2F {
                    x: sw - 0.5,
                    y: self.win_h_dip,
                },
                brush,
                1.0,
                None,
            );

            // Compact 2-tab header: Contents | Pages
            let tabs = [
                (SidebarTab::Contents, "Contents", 0.0, half),
                (SidebarTab::Pages, "Pages", half, sw - 1.0),
            ];
            for (tab, label, lx, rx) in tabs {
                let active = self.sidebar_tab == tab;
                let w = to_wide(label);
                brush.SetColor(&d2d_color(if active {
                    self.theme.text
                } else {
                    self.theme.text_muted
                }));
                rt.DrawText(
                    &w[..w.len() - 1],
                    &self.fmt_ui_center,
                    &D2D_RECT_F {
                        left: lx,
                        top,
                        right: rx,
                        bottom: top + SIDEBAR_TAB_H - 2.0,
                    },
                    brush,
                    D2D1_DRAW_TEXT_OPTIONS_CLIP,
                    windows::Win32::Graphics::DirectWrite::DWRITE_MEASURING_MODE_NATURAL,
                );
                if active {
                    brush.SetColor(&d2d_color(self.theme.accent));
                    rt.FillRectangle(
                        &D2D_RECT_F {
                            left: lx + 12.0,
                            top: top + SIDEBAR_TAB_H - 2.5,
                            right: rx - 12.0,
                            bottom: top + SIDEBAR_TAB_H - 0.5,
                        },
                        brush,
                    );
                }
            }
            brush.SetColor(&d2d_color(self.theme.border));
            rt.DrawLine(
                D2D_POINT_2F {
                    x: 0.0,
                    y: top + SIDEBAR_TAB_H - 0.5,
                },
                D2D_POINT_2F {
                    x: sw - 1.0,
                    y: top + SIDEBAR_TAB_H - 0.5,
                },
                brush,
                1.0,
                None,
            );
        }

        if self.sidebar_tab == SidebarTab::Pages {
            self.draw_sidebar_thumbs(rt, brush);
            return;
        }

        let Some(doc) = &self.doc else {
            return;
        };
        if doc.bookmarks.is_empty() {
            let empty = to_wide("No bookmarks in this PDF");
            unsafe {
                brush.SetColor(&d2d_color(self.theme.text_muted));
                rt.DrawText(
                    &empty[..empty.len() - 1],
                    &self.fmt_ui_center,
                    &D2D_RECT_F {
                        left: 12.0,
                        top: top + SIDEBAR_TAB_H + 16.0,
                        right: sw - 12.0,
                        bottom: top + SIDEBAR_TAB_H + 44.0,
                    },
                    brush,
                    D2D1_DRAW_TEXT_OPTIONS_CLIP,
                    windows::Win32::Graphics::DirectWrite::DWRITE_MEASURING_MODE_NATURAL,
                );
            }
            return;
        }

        unsafe {
            rt.PushAxisAlignedClip(
                &D2D_RECT_F {
                    left: 0.0,
                    top: top + SIDEBAR_TAB_H,
                    right: sw - 1.0,
                    bottom: self.win_h_dip,
                },
                windows::Win32::Graphics::Direct2D::D2D1_ANTIALIAS_MODE_ALIASED,
            );
        }

        for (i, bm) in doc.bookmarks.iter().enumerate() {
            let ry = top + SIDEBAR_TAB_H + 2.0 + i as f32 * BOOKMARK_ROW_H - self.sidebar_scroll;
            if ry + BOOKMARK_ROW_H < top + SIDEBAR_TAB_H {
                continue;
            }
            if ry > self.win_h_dip {
                break;
            }
            let row_rect = D2D_RECT_F {
                left: 6.0,
                top: ry,
                right: sw - 6.0,
                bottom: ry + BOOKMARK_ROW_H,
            };
            let is_cur = bm.page_index == Some(self.current_page);
            if self.hovered_bookmark == Some(i) || is_cur {
                unsafe {
                    brush.SetColor(&d2d_color(if is_cur {
                        self.theme.btn_active
                    } else {
                        self.theme.btn_hover
                    }));
                    rt.FillRoundedRectangle(
                        &D2D1_ROUNDED_RECT {
                            rect: row_rect,
                            radiusX: 4.0,
                            radiusY: 4.0,
                        },
                        brush,
                    );
                }
            }

            let indent = (bm.depth.min(6) as f32) * 14.0;
            let title_w = to_wide(&bm.title);
            unsafe {
                brush.SetColor(&d2d_color(if is_cur {
                    self.theme.accent
                } else {
                    self.theme.text
                }));
                rt.DrawText(
                    &title_w[..title_w.len() - 1],
                    &self.fmt_ui,
                    &D2D_RECT_F {
                        left: 12.0 + indent,
                        top: ry,
                        right: sw - 42.0,
                        bottom: ry + BOOKMARK_ROW_H,
                    },
                    brush,
                    D2D1_DRAW_TEXT_OPTIONS_CLIP,
                    windows::Win32::Graphics::DirectWrite::DWRITE_MEASURING_MODE_NATURAL,
                );
                if let Some(p) = bm.page_index {
                    let pn = to_wide(&doc.page_display(p));
                    brush.SetColor(&d2d_color(self.theme.text_muted));
                    rt.DrawText(
                        &pn[..pn.len() - 1],
                        &self.fmt_ui_small,
                        &D2D_RECT_F {
                            left: sw - 48.0,
                            top: ry,
                            right: sw - 12.0,
                            bottom: ry + BOOKMARK_ROW_H,
                        },
                        brush,
                        D2D1_DRAW_TEXT_OPTIONS_CLIP,
                        windows::Win32::Graphics::DirectWrite::DWRITE_MEASURING_MODE_NATURAL,
                    );
                }
            }
        }

        unsafe { rt.PopAxisAlignedClip() };
    }

    fn draw_sidebar_thumbs(&mut self, rt: &ID2D1HwndRenderTarget, brush: &ID2D1SolidColorBrush) {
        let top = self.toolbar_top();
        let sw = SIDEBAR_WIDTH;
        let Some(count) = self.doc.as_ref().map(|d| d.page_count()) else {
            return;
        };
        if count == 0 {
            return;
        }
        let dark = self.theme.is_dark;
        let invert = !self.original_colors;
        let rotate = self.rotate;
        let dpi = self.dpi_scale;

        self.thumb_cache.begin_frame();
        unsafe {
            rt.PushAxisAlignedClip(
                &D2D_RECT_F {
                    left: 0.0,
                    top: top + SIDEBAR_TAB_H,
                    right: sw - 1.0,
                    bottom: self.win_h_dip,
                },
                windows::Win32::Graphics::Direct2D::D2D1_ANTIALIAS_MODE_ALIASED,
            );
        }

        let start_idx = ((self.thumb_scroll / THUMB_ROW_H).floor().max(0.0) as usize).min(count - 1);
        for idx in start_idx..count {
            let ry = top + SIDEBAR_TAB_H + 8.0 + idx as f32 * THUMB_ROW_H - self.thumb_scroll;
            if ry > self.win_h_dip {
                break;
            }
            let (pw, ph) = self
                .doc
                .as_ref()
                .map(|d| d.rotated_page_size(idx, rotate))
                .unwrap_or((612.0, 792.0));
            let s = (THUMB_MAX_W / pw.max(1.0)).min(THUMB_MAX_H / ph.max(1.0));
            let tw = (pw * s).max(20.0);
            let th = (ph * s).max(20.0);
            let tx = (sw - tw) * 0.5;
            let ty = ry + (THUMB_MAX_H - th) * 0.5;
            let card_rect = D2D_RECT_F {
                left: tx - 6.0,
                top: ry - 4.0,
                right: tx + tw + 6.0,
                bottom: ry + THUMB_MAX_H + 24.0,
            };
            let is_cur = idx == self.current_page;
            let is_hov = self.hovered_thumb == Some(idx);
            if is_cur || is_hov {
                unsafe {
                    brush.SetColor(&d2d_color(if is_cur {
                        self.theme.btn_active
                    } else {
                        self.theme.btn_hover
                    }));
                    rt.FillRoundedRectangle(
                        &D2D1_ROUNDED_RECT {
                            rect: card_rect,
                            radiusX: 6.0,
                            radiusY: 6.0,
                        },
                        brush,
                    );
                }
            }

            let img_rect = D2D_RECT_F {
                left: tx,
                top: ty,
                right: tx + tw,
                bottom: ty + th,
            };
            let pix_w = (tw * dpi).round().clamp(16.0, 220.0) as u32;
            let pix_h = (th * dpi).round().clamp(16.0, 260.0) as u32;
            let key = PageCacheKey {
                page_index: idx,
                width: pix_w,
                height: pix_h,
                tile_x: 0,
                tile_y: 0,
                full_w: pix_w,
                full_h: pix_h,
                rotate,
                dark_mode: dark,
                invert_colors: invert,
            };
            let bmp = if let Some(b) = self.thumb_cache.get_exact(key) {
                Some(b)
            } else if let Some(doc) = &self.doc {
                doc.render_page_region_bgrx(
                    idx, pix_w, pix_h, 0, 0, pix_w, pix_h, rotate, dark, invert,
                )
                .and_then(|pixels| {
                    let props = D2D1_BITMAP_PROPERTIES {
                        pixelFormat: D2D1_PIXEL_FORMAT {
                            format: DXGI_FORMAT_B8G8R8A8_UNORM,
                            alphaMode: D2D1_ALPHA_MODE_IGNORE,
                        },
                        dpiX: 96.0,
                        dpiY: 96.0,
                    };
                    let created = unsafe {
                        rt.CreateBitmap(
                            D2D_SIZE_U {
                                width: pix_w,
                                height: pix_h,
                            },
                            Some(pixels.as_ptr() as *const _),
                            pix_w * 4,
                            &props,
                        )
                        .ok()
                    };
                    if let Some(b) = created {
                        self.thumb_cache.insert(key, b.clone());
                        Some(b)
                    } else {
                        None
                    }
                })
            } else {
                None
            };

            unsafe {
                brush.SetColor(&d2d_color(self.theme.page_shadow));
                rt.FillRectangle(
                    &D2D_RECT_F {
                        left: img_rect.left + 1.5,
                        top: img_rect.top + 2.0,
                        right: img_rect.right + 1.5,
                        bottom: img_rect.bottom + 2.0,
                    },
                    brush,
                );
                if let Some(b) = bmp {
                    rt.DrawBitmap(
                        &b,
                        Some(&img_rect),
                        1.0,
                        D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
                        None,
                    );
                } else {
                    let paper = if dark && invert { 0x1E1E22 } else { 0xFFFFFF };
                    brush.SetColor(&d2d_color(crate::theme::Rgba::hex(paper)));
                    rt.FillRectangle(&img_rect, brush);
                }
                brush.SetColor(&d2d_color(if is_cur {
                    self.theme.accent
                } else {
                    self.theme.page_border
                }));
                rt.DrawRectangle(&img_rect, brush, if is_cur { 1.8 } else { 1.0 }, None);

                let lbl_txt = self
                    .doc
                    .as_ref()
                    .map(|d| d.page_display(idx))
                    .unwrap_or_else(|| (idx + 1).to_string());
                let lw = to_wide(&lbl_txt);
                brush.SetColor(&d2d_color(if is_cur {
                    self.theme.accent
                } else {
                    self.theme.text_muted
                }));
                rt.DrawText(
                    &lw[..lw.len() - 1],
                    &self.fmt_ui_center,
                    &D2D_RECT_F {
                        left: 0.0,
                        top: ry + THUMB_MAX_H + 3.0,
                        right: sw,
                        bottom: ry + THUMB_MAX_H + 22.0,
                    },
                    brush,
                    D2D1_DRAW_TEXT_OPTIONS_CLIP,
                    windows::Win32::Graphics::DirectWrite::DWRITE_MEASURING_MODE_NATURAL,
                );
            }
        }

        unsafe { rt.PopAxisAlignedClip() };
    }

    fn draw_link_preview(&self, rt: &ID2D1HwndRenderTarget, brush: &ID2D1SolidColorBrush) {
        let Some(target) = &self.hovered_link else {
            return;
        };
        let label = match target {
            LinkTarget::Uri(u) => u.clone(),
            LinkTarget::Page(p) => {
                let disp = self
                    .doc
                    .as_ref()
                    .map(|d| d.page_display(*p))
                    .unwrap_or_else(|| (*p + 1).to_string());
                format!("Go to page {disp}")
            }
        };
        let (vleft, _, vw, _) = self.viewport();
        let max_w = (vw - 24.0).clamp(120.0, 520.0);
        let tw = (label.chars().count() as f32 * 6.8 + 20.0).clamp(80.0, max_w);
        let th = 26.0;
        let lx = vleft + (vw - tw) * 0.5;
        let rect = D2D_RECT_F {
            left: lx,
            top: self.win_h_dip - th - 12.0,
            right: lx + tw,
            bottom: self.win_h_dip - 12.0,
        };
        unsafe {
            brush.SetColor(&d2d_color(self.theme.find_bg));
            rt.FillRoundedRectangle(
                &D2D1_ROUNDED_RECT {
                    rect,
                    radiusX: 6.0,
                    radiusY: 6.0,
                },
                brush,
            );
            brush.SetColor(&d2d_color(self.theme.border));
            rt.DrawRoundedRectangle(
                &D2D1_ROUNDED_RECT {
                    rect,
                    radiusX: 6.0,
                    radiusY: 6.0,
                },
                brush,
                1.0,
                None,
            );
            let w = to_wide(&label);
            brush.SetColor(&d2d_color(self.theme.text_muted));
            rt.DrawText(
                &w[..w.len() - 1],
                &self.fmt_ui_center,
                &D2D_RECT_F {
                    left: rect.left + 10.0,
                    top: rect.top,
                    right: rect.right - 10.0,
                    bottom: rect.bottom,
                },
                brush,
                D2D1_DRAW_TEXT_OPTIONS_CLIP,
                windows::Win32::Graphics::DirectWrite::DWRITE_MEASURING_MODE_NATURAL,
            );
        }
    }

    fn draw_find_bar(&self, rt: &ID2D1HwndRenderTarget, brush: &ID2D1SolidColorBrush) {
        let bar = find_bar_rect(self.win_w_dip - self.scrollbar_w_dip(), self.toolbar_top());
        let btns = find_bar_buttons(bar, self.find_case, self.find_whole);
        unsafe {
            brush.SetColor(&d2d_color(self.theme.page_shadow));
            rt.FillRoundedRectangle(
                &D2D1_ROUNDED_RECT {
                    rect: D2D_RECT_F {
                        left: bar.left + 1.0,
                        top: bar.top + 2.0,
                        right: bar.right + 1.0,
                        bottom: bar.bottom + 2.0,
                    },
                    radiusX: 8.0,
                    radiusY: 8.0,
                },
                brush,
            );
            brush.SetColor(&d2d_color(self.theme.find_bg));
            rt.FillRoundedRectangle(
                &D2D1_ROUNDED_RECT {
                    rect: bar,
                    radiusX: 8.0,
                    radiusY: 8.0,
                },
                brush,
            );
            brush.SetColor(&d2d_color(self.theme.border));
            rt.DrawRoundedRectangle(
                &D2D1_ROUNDED_RECT {
                    rect: bar,
                    radiusX: 8.0,
                    radiusY: 8.0,
                },
                brush,
                1.0,
                None,
            );

            // Match counter
            let counter = if self.search.query.is_empty() {
                String::new()
            } else if self.search.matches.is_empty() {
                if self.search.in_progress {
                    "...".to_string()
                } else {
                    "0 / 0".to_string()
                }
            } else {
                let cur = self.search.active_idx.map_or(0, |i| i + 1);
                format!(
                    "{cur}/{}{}",
                    self.search.matches.len(),
                    if self.search.in_progress { "+" } else { "" }
                )
            };
            if !counter.is_empty() {
                let cw = to_wide(&counter);
                brush.SetColor(&d2d_color(self.theme.text_muted));
                rt.DrawText(
                    &cw[..cw.len() - 1],
                    &self.fmt_ui_small,
                    &D2D_RECT_F {
                        left: btns[0].x - 65.0,
                        top: bar.top,
                        right: btns[0].x - 10.0,
                        bottom: bar.bottom,
                    },
                    brush,
                    D2D1_DRAW_TEXT_OPTIONS_CLIP,
                    windows::Win32::Graphics::DirectWrite::DWRITE_MEASURING_MODE_NATURAL,
                );
            }
        }

        unsafe {
            brush.SetColor(&d2d_color(self.theme.border));
            // Subtle divider separating counter | [Aa] [ab] | [^ v x]
            let left_sep_x = btns[0].x - 5.0;
            let right_sep_x = btns[2].x - 3.5;
            for sx in [left_sep_x, right_sep_x] {
                rt.DrawLine(
                    D2D_POINT_2F { x: sx, y: bar.top + 9.0 },
                    D2D_POINT_2F { x: sx, y: bar.bottom - 9.0 },
                    brush,
                    1.0,
                    None,
                );
            }
        }

        for btn in &btns {
            let hov = self.hovered_btn == Some(btn.id);
            if btn.active || hov {
                unsafe {
                    brush.SetColor(&d2d_color(if btn.active {
                        self.theme.btn_active
                    } else {
                        self.theme.btn_hover
                    }));
                    rt.FillRoundedRectangle(
                        &D2D1_ROUNDED_RECT {
                            rect: btn.d2d(),
                            radiusX: 4.0,
                            radiusY: 4.0,
                        },
                        brush,
                    );
                }
            }
            match btn.id {
                ToolBtn::FindCase | ToolBtn::FindWhole => {
                    let is_whole = btn.id == ToolBtn::FindWhole;
                    let txt = if is_whole { "ab" } else { "Aa" };
                    let w = to_wide(txt);
                    let fg = if btn.active {
                        self.theme.accent
                    } else {
                        self.theme.text_muted
                    };
                    let mut tr = btn.d2d();
                    if is_whole {
                        tr.top -= 1.5;
                        tr.bottom -= 1.5;
                    }
                    unsafe {
                        brush.SetColor(&d2d_color(fg));
                        rt.DrawText(
                            &w[..w.len() - 1],
                            &self.fmt_ui_center,
                            &tr,
                            brush,
                            D2D1_DRAW_TEXT_OPTIONS_CLIP,
                            windows::Win32::Graphics::DirectWrite::DWRITE_MEASURING_MODE_NATURAL,
                        );
                        // Underlined word-boundary bracket under "ab" (VS Code style)
                        if is_whole {
                            let bl = btn.x + 4.5;
                            let br = btn.x + btn.w - 4.5;
                            let by = btn.y + btn.h - 4.5;
                            rt.DrawLine(
                                D2D_POINT_2F { x: bl, y: by - 3.0 },
                                D2D_POINT_2F { x: bl, y: by },
                                brush,
                                1.2,
                                None,
                            );
                            rt.DrawLine(
                                D2D_POINT_2F { x: bl, y: by },
                                D2D_POINT_2F { x: br, y: by },
                                brush,
                                1.2,
                                None,
                            );
                            rt.DrawLine(
                                D2D_POINT_2F { x: br, y: by - 3.0 },
                                D2D_POINT_2F { x: br, y: by },
                                brush,
                                1.2,
                                None,
                            );
                        }
                    }
                }
                _ => draw_icon(
                    rt,
                    &self.d2d_factory,
                    self.stroke_style.as_ref(),
                    brush,
                    btn.id,
                    btn,
                    &self.theme,
                ),
            }
        }
    }

    fn draw_find_tooltip(&self, rt: &ID2D1HwndRenderTarget, brush: &ID2D1SolidColorBrush) {
        let Some(hov) = self.hovered_btn else {
            return;
        };
        let label = match hov {
            ToolBtn::FindCase => "Match Case",
            ToolBtn::FindWhole => "Whole Word",
            ToolBtn::FindPrev => "Previous match (Shift+F3)",
            ToolBtn::FindNext => "Next match (F3)",
            ToolBtn::FindClose => "Close (Esc)",
            _ => return,
        };
        let bar = find_bar_rect(self.win_w_dip - self.scrollbar_w_dip(), self.toolbar_top());
        let btns = find_bar_buttons(bar, self.find_case, self.find_whole);
        let Some(btn) = btns.iter().find(|b| b.id == hov) else {
            return;
        };
        let tw = (label.len() as f32 * 6.9 + 18.0).clamp(76.0, 200.0);
        let th = 24.0;
        let max_right = self.win_w_dip - self.scrollbar_w_dip() - 8.0;
        let mut lx = btn.x + (btn.w - tw) * 0.5;
        if lx + tw > max_right {
            lx = max_right - tw;
        }
        if lx < 8.0 {
            lx = 8.0;
        }
        let ly = bar.bottom + 6.0;
        let rect = D2D_RECT_F {
            left: lx,
            top: ly,
            right: lx + tw,
            bottom: ly + th,
        };
        unsafe {
            brush.SetColor(&d2d_color(self.theme.toast_bg));
            rt.FillRoundedRectangle(
                &D2D1_ROUNDED_RECT {
                    rect,
                    radiusX: 5.0,
                    radiusY: 5.0,
                },
                brush,
            );
            let w = to_wide(label);
            brush.SetColor(&d2d_color(self.theme.toast_text));
            rt.DrawText(
                &w[..w.len() - 1],
                &self.fmt_ui_center,
                &rect,
                brush,
                D2D1_DRAW_TEXT_OPTIONS_CLIP,
                windows::Win32::Graphics::DirectWrite::DWRITE_MEASURING_MODE_NATURAL,
            );
        }
    }

    fn draw_toast(&self, rt: &ID2D1HwndRenderTarget, brush: &ID2D1SolidColorBrush, msg: &str) {
        let tw = (msg.len() as f32 * 7.5 + 32.0).clamp(110.0, 280.0);
        let th = 32.0;
        let (vleft, _, vw, _) = self.viewport();
        let x = vleft + (vw - tw) * 0.5;
        let y = self.win_h_dip - th - 22.0;
        let rect = D2D_RECT_F {
            left: x,
            top: y,
            right: x + tw,
            bottom: y + th,
        };
        unsafe {
            brush.SetColor(&d2d_color(self.theme.toast_bg));
            rt.FillRoundedRectangle(
                &D2D1_ROUNDED_RECT {
                    rect,
                    radiusX: 16.0,
                    radiusY: 16.0,
                },
                brush,
            );
            let w = to_wide(msg);
            brush.SetColor(&d2d_color(self.theme.toast_text));
            rt.DrawText(
                &w[..w.len() - 1],
                &self.fmt_ui_center,
                &rect,
                brush,
                D2D1_DRAW_TEXT_OPTIONS_CLIP,
                windows::Win32::Graphics::DirectWrite::DWRITE_MEASURING_MODE_NATURAL,
            );
        }
    }

    pub fn handle_message(
        &mut self,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> (Option<LRESULT>, Option<DeferredAction>) {
        match msg {
            WM_ERASEBKGND => (Some(LRESULT(1)), None),
            WM_PAINT => {
                let mut ps = PAINTSTRUCT::default();
                unsafe {
                    let _ = BeginPaint(self.hwnd, &mut ps);
                }
                self.render();
                unsafe {
                    let _ = EndPaint(self.hwnd, &ps);
                }
                (Some(LRESULT(0)), None)
            }
            WM_SIZE => {
                // Ignore minimized windows so zoom & reading position stay intact.
                if wparam.0 == SIZE_MINIMIZED {
                    return (Some(LRESULT(0)), None);
                }
                self.update_size();
                self.invalidate();
                (Some(LRESULT(0)), None)
            }
            WM_QUERYENDSESSION => (Some(LRESULT(1)), None),
            WM_ENDSESSION => {
                if wparam.0 != 0 {
                    if let Some(doc) = &self.doc {
                        self.config.update_last_page(&doc.path, self.current_page);
                    }
                    self.save_window_state();
                    self.config.save_if_dirty();
                }
                (Some(LRESULT(0)), None)
            }
            WM_DPICHANGED => {
                let new_dpi = (wparam.0 & 0xFFFF) as f32;
                self.dpi_scale = (new_dpi / 96.0).max(1.0);
                unsafe {
                    let new_font = Self::create_edit_font(self.dpi_scale);
                    if !new_font.is_invalid() && !new_font.0.is_null() {
                        if !self.edit_font.0.is_null() {
                            let _ = DeleteObject(HGDIOBJ(self.edit_font.0));
                        }
                        self.edit_font = new_font;
                        SendMessageW(
                            self.page_edit,
                            WM_SETFONT,
                            Some(WPARAM(self.edit_font.0 as usize)),
                            Some(LPARAM(1)),
                        );
                        SendMessageW(
                            self.find_edit,
                            WM_SETFONT,
                            Some(WPARAM(self.edit_font.0 as usize)),
                            Some(LPARAM(1)),
                        );
                    }
                    let suggested = &*(lparam.0 as *const RECT);
                    let _ = SetWindowPos(
                        self.hwnd,
                        None,
                        suggested.left,
                        suggested.top,
                        suggested.right - suggested.left,
                        suggested.bottom - suggested.top,
                        SWP_NOZORDER,
                    );
                }
                if let Some(rt) = &self.rt {
                    unsafe { rt.SetDpi(self.dpi_scale * 96.0, self.dpi_scale * 96.0) };
                }
                self.cache.clear();
                self.update_size();
                self.invalidate();
                (Some(LRESULT(0)), None)
            }
            WM_CTLCOLOREDIT => {
                let hdc = HDC(wparam.0 as *mut _);
                unsafe {
                    SetTextColor(hdc, COLORREF(self.theme.input_text_hex_bgr()));
                    SetBkColor(hdc, COLORREF(self.theme.input_bg_hex_bgr()));
                }
                (Some(LRESULT(self.edit_bg_brush.0 as isize)), None)
            }
            WM_MEASUREITEM => {
                let mis = unsafe { &mut *(lparam.0 as *mut MEASUREITEMSTRUCT) };
                if mis.CtlType.0 == 1 {
                    // ODT_MENU
                    measure_menu_item(mis, self.dpi_scale, &self.config.recent);
                    return (Some(LRESULT(1)), None);
                }
                (None, None)
            }
            WM_DRAWITEM => {
                let dis = unsafe { &*(lparam.0 as *const DRAWITEMSTRUCT) };
                if dis.CtlType.0 == 1 {
                    // ODT_MENU
                    draw_menu_item(dis, &self.theme, self.edit_font, self.dpi_scale, &self.config.recent);
                    return (Some(LRESULT(1)), None);
                }
                (None, None)
            }
            WM_CONTEXTMENU => {
                let sx = (lparam.0 & 0xFFFF) as i16 as i32;
                let sy = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
                if sx != -1 && sy != -1 {
                    let mut pt = windows::Win32::Foundation::POINT { x: sx, y: sy };
                    unsafe {
                        let _ = windows::Win32::Graphics::Gdi::ScreenToClient(self.hwnd, &mut pt);
                    }
                    let mx = pt.x as f32 / self.dpi_scale;
                    let my = pt.y as f32 / self.dpi_scale;
                    self.context_image = self.point_to_page_norm(mx, my).and_then(|(p, nx, ny)| {
                        let rotate = self.rotate;
                        let hit = self
                            .doc
                            .as_ref()
                            .map(|d| d.has_image_at_norm(p, nx, ny, rotate))
                            .unwrap_or(false);
                        if hit { Some((p, nx, ny)) } else { None }
                    });
                    self.context_link = match self.hit_test_link(mx, my) {
                        Some(LinkTarget::Uri(u)) => Some(u),
                        _ => None,
                    };
                    return (Some(LRESULT(0)), Some(DeferredAction::ContextMenu(sx, sy)));
                }
                (None, None)
            }
            WM_SYSKEYDOWN => {
                let vk = wparam.0 as u32;
                if vk == 0x25 {
                    // Alt+Left -> Back
                    self.nav_go_back();
                    return (Some(LRESULT(0)), None);
                } else if vk == 0x27 {
                    // Alt+Right -> Forward
                    self.nav_go_forward();
                    return (Some(LRESULT(0)), None);
                }
                if !self.fullscreen {
                    if let Some(idx) = TOP_MENUS.iter().position(|m| m.alt_vk == vk) {
                        return (Some(LRESULT(0)), Some(DeferredAction::OpenMenu(idx)));
                    }
                }
                (None, None)
            }
            WM_XBUTTONDOWN => {
                let xbtn = (wparam.0 >> 16) & 0xFFFF;
                if xbtn == 1 {
                    self.nav_go_back();
                } else if xbtn == 2 {
                    self.nav_go_forward();
                }
                (Some(LRESULT(1)), None)
            }
            WM_COMMAND => {
                let id = wparam.0 & 0xFFFF;
                let code = (wparam.0 >> 16) & 0xFFFF;
                if id == ID_FIND_EDIT && code == 0x0300 {
                    // EN_CHANGE: debounced live incremental search while typing.
                    if self.find_open {
                        let len = unsafe { GetWindowTextLengthW(self.find_edit) };
                        if len == 0 {
                            unsafe {
                                let _ = KillTimer(Some(self.hwnd), TIMER_SEARCH);
                                let _ = KillTimer(Some(self.hwnd), TIMER_SEARCH_DEBOUNCE);
                            }
                            self.search.clear();
                            self.invalidate();
                        } else {
                            self.schedule_search_debounce();
                        }
                    }
                    return (Some(LRESULT(0)), None);
                }
                // Menu bar commands (code == 0)
                if code == 0 {
                    let deferred = match id {
                        IDM_OPEN => self.handle_action(ToolBtn::Open),
                        IDM_RELOAD => self.reload_action(),
                        IDM_CLOSE => {
                            self.close_document();
                            None
                        }
                        IDM_PROPERTIES => {
                            if self.doc.is_some() {
                                Some(DeferredAction::Properties)
                            } else {
                                None
                            }
                        }
                        IDM_PRINT => self.handle_action(ToolBtn::Print),
                        IDM_OPEN_WITH => {
                            if assoc::is_registered() {
                                assoc::unregister();
                                self.show_toast("Removed from Open With menu");
                                None
                            } else {
                                match assoc::register() {
                                    Ok(()) => {
                                        self.show_toast("Added to Open With menu");
                                        None
                                    }
                                    Err(e) => Some(DeferredAction::ShowError(
                                        "RustyPDF — Open With".to_string(),
                                        e,
                                    )),
                                }
                            }
                        }
                        IDM_SET_DEFAULT => Some(DeferredAction::SetDefaultApp),
                        IDM_EXIT => Some(DeferredAction::Exit),
                        IDM_RECENT_CLEAR => {
                            self.config.clear_recent();
                            self.config.save_if_dirty();
                            self.show_toast("Cleared recent files");
                            None
                        }
                        i if (IDM_RECENT_BASE..IDM_RECENT_END).contains(&i) => self
                            .config
                            .recent
                            .get(i - IDM_RECENT_BASE)
                            .map(|e| DeferredAction::OpenPath(e.path.clone())),
                        IDM_COPY_LINK => {
                            self.copy_context_link();
                            None
                        }
                        IDM_COPY_IMAGE => {
                            self.copy_context_image();
                            None
                        }
                        IDM_COPY => {
                            self.copy_selection();
                            None
                        }
                        IDM_SELECT_ALL => {
                            self.select_all_on_page();
                            None
                        }
                        IDM_FIND => {
                            self.open_find();
                            None
                        }
                        IDM_FIND_NEXT => {
                            self.step_search_match(1);
                            None
                        }
                        IDM_FIND_PREV => {
                            self.step_search_match(-1);
                            None
                        }
                        IDM_ZOOM_IN => {
                            self.zoom_step(1, None);
                            None
                        }
                        IDM_ZOOM_OUT => {
                            self.zoom_step(-1, None);
                            None
                        }
                        IDM_ACTUAL_SIZE => {
                            self.set_zoom(1.0, None);
                            None
                        }
                        IDM_FIT_WIDTH => {
                            self.set_fit_mode(FitMode::Width);
                            None
                        }
                        IDM_FIT_PAGE => {
                            self.set_fit_mode(FitMode::Page);
                            None
                        }
                        IDM_TWO_PAGE => {
                            self.toggle_two_page();
                            None
                        }
                        IDM_ROTATE_CW => {
                            self.rotate_cw();
                            None
                        }
                        IDM_ROTATE_CCW => {
                            self.rotate_ccw();
                            None
                        }
                        IDM_SIDEBAR => {
                            self.toggle_sidebar();
                            None
                        }
                        IDM_DARK_MODE => {
                            self.toggle_theme();
                            None
                        }
                        IDM_ORIGINAL_COLORS => {
                            self.toggle_original_colors();
                            None
                        }
                        IDM_FULLSCREEN => {
                            self.toggle_fullscreen();
                            None
                        }
                        IDM_NAV_BACK => {
                            self.nav_go_back();
                            None
                        }
                        IDM_NAV_FORWARD => {
                            self.nav_go_forward();
                            None
                        }
                        IDM_PREV_PAGE => self.handle_action(ToolBtn::PrevPage),
                        IDM_NEXT_PAGE => self.handle_action(ToolBtn::NextPage),
                        IDM_FIRST_PAGE => {
                            if self.doc.is_some() {
                                self.navigate_to_page(0);
                            }
                            None
                        }
                        IDM_LAST_PAGE => {
                            if let Some(d) = &self.doc {
                                if d.page_count() > 0 {
                                    self.navigate_to_page(d.page_count() - 1);
                                }
                            }
                            None
                        }
                        IDM_SHORTCUTS => Some(DeferredAction::Shortcuts),
                        IDM_ABOUT => Some(DeferredAction::About),
                        _ => return (None, None),
                    };
                    return (Some(LRESULT(0)), deferred);
                }
                (None, None)
            }
            WM_TIMER => {
                match wparam.0 {
                    TIMER_TOAST => {
                        unsafe {
                            let _ = KillTimer(Some(self.hwnd), TIMER_TOAST);
                        }
                        self.toast = None;
                        self.invalidate();
                    }
                    TIMER_SEARCH_DEBOUNCE => {
                        unsafe {
                            let _ = KillTimer(Some(self.hwnd), TIMER_SEARCH_DEBOUNCE);
                        }
                        if self.find_open {
                            let len = unsafe { GetWindowTextLengthW(self.find_edit) };
                            if len <= 0 {
                                self.search.clear();
                                self.invalidate();
                            } else {
                                let mut buf = vec![0u16; len as usize + 1];
                                let copied = unsafe { GetWindowTextW(self.find_edit, &mut buf) };
                                let q = String::from_utf16_lossy(&buf[..copied as usize]);
                                if q.trim().is_empty() {
                                    self.search.clear();
                                    self.invalidate();
                                } else if q != self.search.query {
                                    self.search.start(&q);
                                    self.schedule_search_timer();
                                    self.invalidate();
                                }
                            }
                        }
                    }
                    TIMER_SEARCH => {
                        let gen = self.search.generation as usize;
                        self.run_search_step(gen);
                    }
                    TIMER_DRAG_SCROLL => {
                        if !self.selecting {
                            unsafe {
                                let _ = KillTimer(Some(self.hwnd), TIMER_DRAG_SCROLL);
                            }
                        } else {
                            let (_, vtop, _, vh) = self.viewport();
                            let dy = if self.last_mouse_y < vtop + 12.0 {
                                -28.0
                            } else if self.last_mouse_y > vtop + vh - 12.0 {
                                28.0
                            } else {
                                0.0
                            };
                            if dy != 0.0 {
                                self.scroll_y += dy;
                                self.clamp_scroll();
                                self.update_scrollbar();
                                if let Some((page, nx, ny)) =
                                    self.point_to_page_norm(self.last_mouse_x, self.last_mouse_y)
                                {
                                    let rotate = self.rotate;
                                    if let Some(doc) = self.doc.as_mut() {
                                        if let Some(ci) = doc.char_index_at_norm(page, nx, ny, rotate, 8.0) {
                                            if let Some(sel) = &mut self.selection {
                                                sel.focus_page = page;
                                                sel.focus_char = ci;
                                            }
                                        }
                                    }
                                }
                                self.invalidate();
                            }
                        }
                    }
                    _ => {}
                }
                (Some(LRESULT(0)), None)
            }
            WM_DROPFILES => {
                let hdrop = HDROP(wparam.0 as *mut _);
                let len = unsafe { DragQueryFileW(hdrop, 0, None) };
                let deferred = if len > 0 {
                    let mut buf = vec![0u16; len as usize + 1];
                    unsafe { DragQueryFileW(hdrop, 0, Some(&mut buf)) };
                    let p = PathBuf::from(String::from_utf16_lossy(&buf[..len as usize]));
                    unsafe { DragFinish(hdrop) };
                    Some(DeferredAction::OpenPath(p))
                } else {
                    unsafe { DragFinish(hdrop) };
                    None
                };
                (Some(LRESULT(0)), deferred)
            }
            WM_MOUSEWHEEL => {
                let delta = ((wparam.0 >> 16) as i16) as f32;
                let ctrl = unsafe { GetKeyState(VK_CONTROL.0 as i32) } < 0;
                let shift = unsafe { GetKeyState(VK_SHIFT.0 as i32) } < 0;

                let mut pt = windows::Win32::Foundation::POINT {
                    x: (lparam.0 & 0xFFFF) as i16 as i32,
                    y: ((lparam.0 >> 16) & 0xFFFF) as i16 as i32,
                };
                unsafe {
                    let _ = windows::Win32::Graphics::Gdi::ScreenToClient(self.hwnd, &mut pt);
                }
                let mx = pt.x as f32 / self.dpi_scale;
                let my = pt.y as f32 / self.dpi_scale;

                if ctrl && self.doc.is_some() {
                    let factor = 1.12f32.powf(delta / 120.0);
                    self.set_zoom(self.zoom * factor, Some(my));
                } else if self.sidebar_w() > 0.0 && mx < self.sidebar_w() && my > self.toolbar_top()
                {
                    if self.sidebar_tab == SidebarTab::Pages {
                        let count = self.doc.as_ref().map_or(0, |d| d.page_count());
                        let total_th = count as f32 * THUMB_ROW_H + 12.0;
                        let max_ts =
                            (total_th - (self.win_h_dip - self.toolbar_top() - SIDEBAR_TAB_H)).max(0.0);
                        self.thumb_scroll =
                            (self.thumb_scroll - (delta / 120.0) * 96.0).clamp(0.0, max_ts);
                    } else {
                        let bm_count = self.doc.as_ref().map_or(0, |d| d.bookmarks.len());
                        let total_bm_h = bm_count as f32 * BOOKMARK_ROW_H + 16.0;
                        let max_s =
                            (total_bm_h - (self.win_h_dip - self.toolbar_top() - SIDEBAR_TAB_H)).max(0.0);
                        self.sidebar_scroll =
                            (self.sidebar_scroll - (delta / 120.0) * 60.0).clamp(0.0, max_s);
                    }
                    self.invalidate();
                } else if shift {
                    self.scroll_x -= (delta / 120.0) * 72.0;
                    self.clamp_scroll();
                    self.invalidate();
                } else {
                    self.scroll_y -= (delta / 120.0) * 84.0;
                    self.clamp_scroll();
                    self.update_scrollbar();
                    self.invalidate();
                }
                (Some(LRESULT(0)), None)
            }
            WM_MOUSEHWHEEL => {
                let delta = ((wparam.0 >> 16) as i16) as f32;
                self.scroll_x += (delta / 120.0) * 60.0;
                self.clamp_scroll();
                self.invalidate();
                (Some(LRESULT(0)), None)
            }
            WM_VSCROLL => {
                let action = (wparam.0 & 0xFFFF) as u32;
                let (_, _, _, vh) = self.viewport();
                let mut si = SCROLLINFO {
                    cbSize: std::mem::size_of::<SCROLLINFO>() as u32,
                    fMask: SIF_ALL,
                    ..Default::default()
                };
                unsafe {
                    let _ = GetScrollInfo(self.vscroll, SB_CTL, &mut si);
                }
                let scale = self.scroll_scale().max(0.0001);
                match action {
                    0 => self.scroll_y -= 48.0,                     // SB_LINEUP
                    1 => self.scroll_y += 48.0,                     // SB_LINEDOWN
                    2 => self.scroll_y -= vh * 0.9,                 // SB_PAGEUP
                    3 => self.scroll_y += vh * 0.9,                 // SB_PAGEDOWN
                    4 | 5 => self.scroll_y = si.nTrackPos as f32 / scale, // THUMBPOSITION/TRACK
                    6 => self.scroll_y = 0.0,                       // SB_TOP
                    7 => self.scroll_y = self.doc_total_h,          // SB_BOTTOM
                    _ => {}
                }
                self.clamp_scroll();
                self.update_scrollbar();
                self.invalidate();
                (Some(LRESULT(0)), None)
            }
            WM_HSCROLL => (Some(LRESULT(0)), None),
            WM_MOUSEMOVE => {
                if !self.tracking_mouse {
                    let mut tme = TRACKMOUSEEVENT {
                        cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                        dwFlags: TME_LEAVE,
                        hwndTrack: self.hwnd,
                        dwHoverTime: 0,
                    };
                    unsafe {
                        let _ = TrackMouseEvent(&mut tme);
                    }
                    self.tracking_mouse = true;
                }
                let mx = (lparam.0 & 0xFFFF) as i16 as f32 / self.dpi_scale;
                let my = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32 / self.dpi_scale;
                self.last_mouse_x = mx;
                self.last_mouse_y = my;

                if self.selecting {
                    let (_, vtop, _, vh) = self.viewport();
                    if my < vtop + 12.0 || my > vtop + vh - 12.0 {
                        unsafe {
                            SetTimer(Some(self.hwnd), TIMER_DRAG_SCROLL, 30, None);
                        }
                    } else {
                        unsafe {
                            let _ = KillTimer(Some(self.hwnd), TIMER_DRAG_SCROLL);
                        }
                    }
                    if let Some((page, nx, ny)) = self.point_to_page_norm(mx, my) {
                        let rotate = self.rotate;
                        if let Some(doc) = self.doc.as_mut() {
                            if let Some(ci) = doc.char_index_at_norm(page, nx, ny, rotate, 8.0) {
                                if let Some(sel) = &mut self.selection {
                                    if sel.focus_page != page || sel.focus_char != ci {
                                        sel.focus_page = page;
                                        sel.focus_char = ci;
                                        self.invalidate();
                                    }
                                }
                            }
                        }
                    }
                    return (Some(LRESULT(0)), None);
                }

                let new_menu = if !self.fullscreen {
                    hit_test_menu_bar(mx, my)
                } else {
                    None
                };
                let new_btn = self.hit_test_button(mx, my);
                let new_tab = self.hit_test_sidebar_tab(mx, my);
                let new_bm = self.hit_test_bookmark(mx, my);
                let new_th = self.hit_test_thumb(mx, my);
                let new_link = if new_menu.is_none()
                    && new_btn.is_none()
                    && new_tab.is_none()
                    && new_bm.is_none()
                    && new_th.is_none()
                {
                    self.hit_test_link(mx, my)
                } else {
                    None
                };
                let link_changed = match (&self.hovered_link, &new_link) {
                    (None, None) => false,
                    (Some(LinkTarget::Uri(a)), Some(LinkTarget::Uri(b))) => a != b,
                    (Some(LinkTarget::Page(a)), Some(LinkTarget::Page(b))) => a != b,
                    _ => true,
                };
                let changed = new_menu != self.hovered_menu
                    || new_btn != self.hovered_btn
                    || new_bm != self.hovered_bookmark
                    || new_th != self.hovered_thumb
                    || link_changed;
                self.hovered_menu = new_menu;
                self.hovered_btn = new_btn;
                self.hovered_bookmark = new_bm;
                self.hovered_thumb = new_th;
                self.hovered_link = new_link;

                self.cursor_kind = if new_menu.is_some()
                    || new_btn.is_some()
                    || new_tab.is_some()
                    || new_bm.is_some()
                    || new_th.is_some()
                    || self.hovered_link.is_some()
                {
                    CursorKind::Hand
                } else if self.point_to_page_norm(mx, my).is_some() {
                    CursorKind::IBeam
                } else {
                    CursorKind::Arrow
                };

                if changed {
                    self.invalidate();
                }
                (Some(LRESULT(0)), None)
            }
            WM_MOUSELEAVE => {
                self.tracking_mouse = false;
                if self.hovered_menu.is_some()
                    || self.hovered_btn.is_some()
                    || self.hovered_bookmark.is_some()
                    || self.hovered_thumb.is_some()
                    || self.hovered_link.is_some()
                {
                    self.hovered_menu = None;
                    self.hovered_btn = None;
                    self.hovered_bookmark = None;
                    self.hovered_thumb = None;
                    self.hovered_link = None;
                    self.invalidate();
                }
                (Some(LRESULT(0)), None)
            }
            WM_SETCURSOR => {
                let hit = (lparam.0 & 0xFFFF) as u32;
                if hit == 1 {
                    // HTCLIENT
                    let id = match self.cursor_kind {
                        CursorKind::Hand => IDC_HAND,
                        CursorKind::IBeam => IDC_IBEAM,
                        CursorKind::Arrow => IDC_ARROW,
                    };
                    if let Ok(cur) = unsafe { LoadCursorW(None, id) } {
                        unsafe {
                            SetCursor(Some(cur));
                        }
                    }
                    return (Some(LRESULT(1)), None);
                }
                (None, None)
            }
            WM_LBUTTONDOWN => {
                unsafe {
                    let _ = SetFocus(Some(self.hwnd));
                }
                let mx = (lparam.0 & 0xFFFF) as i16 as f32 / self.dpi_scale;
                let my = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32 / self.dpi_scale;

                if !self.fullscreen {
                    if let Some(mi) = hit_test_menu_bar(mx, my) {
                        return (Some(LRESULT(0)), Some(DeferredAction::OpenMenu(mi)));
                    }
                }
                if let Some(btn) = self.hit_test_button(mx, my) {
                    let d = self.handle_action(btn);
                    return (Some(LRESULT(0)), d);
                }
                if let Some(tab) = self.hit_test_sidebar_tab(mx, my) {
                    if self.sidebar_tab != tab {
                        self.sidebar_tab = tab;
                        self.hovered_bookmark = None;
                        self.hovered_thumb = None;
                        if tab == SidebarTab::Contents {
                            // Release thumbnail RAM immediately when switching back to Contents.
                            self.thumb_cache.clear();
                        }
                        self.invalidate();
                    }
                    return (Some(LRESULT(0)), None);
                }
                if let Some(bi) = self.hit_test_bookmark(mx, my) {
                    if let Some(page) = self
                        .doc
                        .as_ref()
                        .and_then(|d| d.bookmarks.get(bi))
                        .and_then(|b| b.page_index)
                    {
                        self.navigate_to_page(page);
                    }
                    return (Some(LRESULT(0)), None);
                }
                if let Some(ti) = self.hit_test_thumb(mx, my) {
                    self.navigate_to_page(ti);
                    return (Some(LRESULT(0)), None);
                }

                // Start possible link click or cross-page text selection
                self.drag_start = Some((mx, my));
                if let Some((page, nx, ny)) = self.point_to_page_norm(mx, my) {
                    let rotate = self.rotate;
                    let ci = self
                        .doc
                        .as_mut()
                        .and_then(|d| d.char_index_at_norm(page, nx, ny, rotate, 6.0));
                    if let Some(ci) = ci {
                        self.selection = Some(TextSelection {
                            anchor_page: page,
                            anchor_char: ci,
                            focus_page: page,
                            focus_char: ci,
                        });
                        self.selecting = true;
                        unsafe { SetCapture(self.hwnd) };
                    } else {
                        self.selection = None;
                    }
                    self.invalidate();
                } else if self.selection.is_some() {
                    self.selection = None;
                    self.invalidate();
                }
                (Some(LRESULT(0)), None)
            }
            WM_LBUTTONUP => {
                let mx = (lparam.0 & 0xFFFF) as i16 as f32 / self.dpi_scale;
                let my = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32 / self.dpi_scale;
                let was_click = self
                    .drag_start
                    .map(|(sx, sy)| (mx - sx).abs() < 4.0 && (my - sy).abs() < 4.0)
                    .unwrap_or(false);
                self.drag_start = None;

                if self.selecting {
                    self.selecting = false;
                    unsafe {
                        let _ = KillTimer(Some(self.hwnd), TIMER_DRAG_SCROLL);
                        let _ = ReleaseCapture();
                    }
                }
                if was_click {
                    if let Some(target) = self.hit_test_link(mx, my) {
                        self.selection = None;
                        match target {
                            LinkTarget::Page(p) => self.navigate_to_page(p),
                            LinkTarget::Uri(u) => Self::open_uri(&u),
                        }
                    } else {
                        self.selection = None;
                        self.invalidate();
                    }
                }
                (Some(LRESULT(0)), None)
            }
            WM_LBUTTONDBLCLK => {
                let mx = (lparam.0 & 0xFFFF) as i16 as f32 / self.dpi_scale;
                let my = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32 / self.dpi_scale;
                // Treat rapid clicks on menus, toolbar/find buttons, sidebar tabs, bookmarks & thumbs as normal clicks.
                if !self.fullscreen {
                    if let Some(mi) = hit_test_menu_bar(mx, my) {
                        return (Some(LRESULT(0)), Some(DeferredAction::OpenMenu(mi)));
                    }
                }
                if let Some(btn) = self.hit_test_button(mx, my) {
                    let d = self.handle_action(btn);
                    return (Some(LRESULT(0)), d);
                }
                if let Some(tab) = self.hit_test_sidebar_tab(mx, my) {
                    self.sidebar_tab = tab;
                    if tab == SidebarTab::Contents {
                        self.thumb_cache.clear();
                    }
                    self.invalidate();
                    return (Some(LRESULT(0)), None);
                }
                if let Some(bi) = self.hit_test_bookmark(mx, my) {
                    if let Some(page) = self
                        .doc
                        .as_ref()
                        .and_then(|d| d.bookmarks.get(bi))
                        .and_then(|b| b.page_index)
                    {
                        self.navigate_to_page(page);
                    }
                    return (Some(LRESULT(0)), None);
                }
                if let Some(ti) = self.hit_test_thumb(mx, my) {
                    self.navigate_to_page(ti);
                    return (Some(LRESULT(0)), None);
                }
                if let Some((page, nx, ny)) = self.point_to_page_norm(mx, my) {
                    let rotate = self.rotate;
                    if let Some(doc) = self.doc.as_mut() {
                        if let Some(ci) = doc.char_index_at_norm(page, nx, ny, rotate, 6.0) {
                            if let Some((lo, hi)) = doc.word_bounds(page, ci) {
                                self.selection = Some(TextSelection {
                                    anchor_page: page,
                                    anchor_char: lo,
                                    focus_page: page,
                                    focus_char: hi,
                                });
                                self.invalidate();
                            }
                        }
                    }
                }
                (Some(LRESULT(0)), None)
            }
            WM_KEYDOWN => {
                let vk = wparam.0 as u32;
                let ctrl = unsafe { GetKeyState(VK_CONTROL.0 as i32) } < 0;
                let shift = unsafe { GetKeyState(VK_SHIFT.0 as i32) } < 0;
                let (_, _, _, vh) = self.viewport();

                let deferred = match vk {
                    0x4F if ctrl => self.handle_action(ToolBtn::Open),       // Ctrl+O
                    0x57 if ctrl => {
                        // Ctrl+W Close document
                        self.close_document();
                        None
                    }
                    0x41 if ctrl => {
                        // Ctrl+A Select all on current page
                        self.select_all_on_page();
                        None
                    }
                    0x46 if ctrl => {
                        self.open_find();
                        None
                    }
                    0x43 if ctrl => {
                        self.copy_selection();
                        None
                    }
                    0x44 if ctrl => {
                        self.toggle_theme();
                        None
                    }
                    0x42 if ctrl => {
                        self.toggle_sidebar();
                        None
                    }
                    0x50 if ctrl => self.handle_action(ToolBtn::Print),      // Ctrl+P
                    0x52 if ctrl && shift => {
                        self.rotate_cw();
                        None
                    }
                    0x4C if ctrl && shift => {
                        self.rotate_ccw();
                        None
                    }
                    0x52 if ctrl => self.reload_action(),                    // Ctrl+R
                    0x74 => self.reload_action(),                            // F5
                    0x79 if shift => {
                        // Shift+F10 opens context menu at viewport center.
                        let (vl, vt, vw, vh) = self.viewport();
                        let mut pt = windows::Win32::Foundation::POINT {
                            x: ((vl + vw * 0.5) * self.dpi_scale).round() as i32,
                            y: ((vt + vh * 0.35) * self.dpi_scale).round() as i32,
                        };
                        unsafe {
                            let _ = windows::Win32::Graphics::Gdi::ClientToScreen(self.hwnd, &mut pt);
                        }
                        self.context_image = None;
                        Some(DeferredAction::ContextMenu(pt.x, pt.y))
                    }
                    0x5D => {
                        // VK_APPS (Menu key)
                        let (vl, vt, vw, vh) = self.viewport();
                        let mut pt = windows::Win32::Foundation::POINT {
                            x: ((vl + vw * 0.5) * self.dpi_scale).round() as i32,
                            y: ((vt + vh * 0.35) * self.dpi_scale).round() as i32,
                        };
                        unsafe {
                            let _ = windows::Win32::Graphics::Gdi::ClientToScreen(self.hwnd, &mut pt);
                        }
                        self.context_image = None;
                        Some(DeferredAction::ContextMenu(pt.x, pt.y))
                    }
                    0x7A => {
                        self.toggle_fullscreen();
                        None
                    }
                    0x72 => {
                        self.step_search_match(if shift { -1 } else { 1 });
                        None
                    }
                    0xBB | 0x6B if ctrl => {
                        self.zoom_step(1, None);
                        None
                    }
                    0xBD | 0x6D if ctrl => {
                        self.zoom_step(-1, None);
                        None
                    }
                    0x30 | 0x60 if ctrl => {
                        self.set_fit_mode(FitMode::Page);
                        None
                    }
                    0x31 | 0x61 if ctrl => {
                        self.set_fit_mode(FitMode::Width);
                        None
                    }
                    0x32 | 0x62 if ctrl => {
                        self.set_zoom(1.0, None);
                        None
                    }
                    0x33 | 0x63 if ctrl => {
                        self.toggle_two_page();
                        None
                    }
                    0x1B => {
                        if self.find_open {
                            self.close_find();
                        } else if self.fullscreen {
                            self.toggle_fullscreen();
                        } else if self.selection.is_some() {
                            self.selection = None;
                            self.invalidate();
                        }
                        None
                    }
                    0x26 => {
                        self.scroll_y -= 64.0;
                        self.clamp_scroll();
                        self.update_scrollbar();
                        self.invalidate();
                        None
                    }
                    0x28 => {
                        self.scroll_y += 64.0;
                        self.clamp_scroll();
                        self.update_scrollbar();
                        self.invalidate();
                        None
                    }
                    0x25 => {
                        self.scroll_x -= 64.0;
                        self.clamp_scroll();
                        self.invalidate();
                        None
                    }
                    0x27 => {
                        self.scroll_x += 64.0;
                        self.clamp_scroll();
                        self.invalidate();
                        None
                    }
                    0x21 => {
                        self.scroll_y -= vh * 0.9;
                        self.clamp_scroll();
                        self.update_scrollbar();
                        self.invalidate();
                        None
                    }
                    0x22 | 0x20 => {
                        let delta = if vk == 0x20 && shift { -vh * 0.9 } else { vh * 0.9 };
                        self.scroll_y += delta;
                        self.clamp_scroll();
                        self.update_scrollbar();
                        self.invalidate();
                        None
                    }
                    0x24 => {
                        self.scroll_y = 0.0;
                        self.clamp_scroll();
                        self.update_scrollbar();
                        self.invalidate();
                        None
                    }
                    0x23 => {
                        self.scroll_y = self.doc_total_h;
                        self.clamp_scroll();
                        self.update_scrollbar();
                        self.invalidate();
                        None
                    }
                    _ => return (None, None),
                };
                (Some(LRESULT(0)), deferred)
            }
            0x0215 => {
                // WM_CAPTURECHANGED: stop drag-select auto-scroll cleanly if focus/capture is lost.
                if self.selecting {
                    self.selecting = false;
                    unsafe {
                        let _ = KillTimer(Some(self.hwnd), TIMER_DRAG_SCROLL);
                    }
                }
                (Some(LRESULT(0)), None)
            }
            WM_DESTROY => {
                if let Some(doc) = &self.doc {
                    self.config.update_last_page(&doc.path, self.current_page);
                }
                self.save_window_state();
                self.config.save_if_dirty();
                self.cache.clear();
                self.doc = None;
                unsafe {
                    if !self.page_edit.0.is_null() {
                        SetWindowLongPtrW(self.page_edit, GWLP_USERDATA, 0);
                        if let Some(p) = self.orig_page_edit_proc {
                            SetWindowLongPtrW(self.page_edit, GWLP_WNDPROC, p as *const () as isize);
                        }
                    }
                    if !self.find_edit.0.is_null() {
                        SetWindowLongPtrW(self.find_edit, GWLP_USERDATA, 0);
                        if let Some(p) = self.orig_find_edit_proc {
                            SetWindowLongPtrW(self.find_edit, GWLP_WNDPROC, p as *const () as isize);
                        }
                    }
                    if !self.edit_font.0.is_null() {
                        let _ = DeleteObject(HGDIOBJ(self.edit_font.0));
                    }
                    if !self.edit_bg_brush.0.is_null() {
                        let _ = DeleteObject(HGDIOBJ(self.edit_bg_brush.0));
                    }
                    PostQuitMessage(0);
                }
                (Some(LRESULT(0)), None)
            }
            _ => (None, None),
        }
    }
}

impl Theme {
    fn input_bg_hex_bgr(&self) -> u32 {
        let h = self.input_bg_hex;
        ((h & 0xFF) << 16) | (h & 0xFF00) | ((h >> 16) & 0xFF)
    }

    fn input_text_hex_bgr(&self) -> u32 {
        let h = self.input_text_hex;
        ((h & 0xFF) << 16) | (h & 0xFF00) | ((h >> 16) & 0xFF)
    }
}

/// Subclass proc for the page-jump edit box: handles Enter to jump, Esc to cancel, Ctrl+A.
unsafe extern "system" fn page_edit_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let orig = ORIG_PAGE_EDIT_PROC.get();
    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const RefCell<App>;
    if !ptr.is_null() {
        let cell = &*ptr;
        if msg == WM_KEYDOWN {
            if wparam.0 == 0x41 && GetKeyState(VK_CONTROL.0 as i32) < 0 {
                SendMessageW(hwnd, 0x00B1, Some(WPARAM(0)), Some(LPARAM(-1))); // EM_SETSEL
                return LRESULT(0);
            } else if wparam.0 == 0x0D {
                let len = GetWindowTextLengthW(hwnd);
                let raw = if len > 0 {
                    let mut buf = vec![0u16; len as usize + 1];
                    let n = GetWindowTextW(hwnd, &mut buf);
                    String::from_utf16_lossy(&buf[..n as usize])
                } else {
                    String::new()
                };
                if let Ok(mut app) = cell.try_borrow_mut() {
                    let target = app.doc.as_ref().and_then(|d| d.find_page_by_input(&raw));
                    if let Some(page_idx) = target {
                        app.navigate_to_page(page_idx);
                    } else {
                        app.sync_page_edit();
                    }
                    let main_hwnd = app.hwnd;
                    drop(app);
                    let _ = SetFocus(Some(main_hwnd));
                }
                return LRESULT(0);
            } else if wparam.0 == 0x1B {
                if let Ok(mut app) = cell.try_borrow_mut() {
                    app.sync_page_edit();
                    let main_hwnd = app.hwnd;
                    drop(app);
                    let _ = SetFocus(Some(main_hwnd));
                }
                return LRESULT(0);
            }
        } else if msg == WM_CHAR && (wparam.0 == 0x0D || wparam.0 == 0x1B || wparam.0 == 0x01) {
            return LRESULT(0); // Suppress ding beep
        } else if msg == WM_KILLFOCUS {
            if let Ok(mut app) = cell.try_borrow_mut() {
                if !app.syncing_page_edit {
                    app.sync_page_edit();
                }
            }
        }
        return CallWindowProcW(orig, hwnd, msg, wparam, lparam);
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

/// Subclass proc for the Find bar edit box: Enter/Shift+Enter cycles matches, Esc closes, Ctrl+A.
unsafe extern "system" fn find_edit_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let orig = ORIG_FIND_EDIT_PROC.get();
    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const RefCell<App>;
    if !ptr.is_null() {
        let cell = &*ptr;
        if msg == WM_KEYDOWN {
            if wparam.0 == 0x41 && GetKeyState(VK_CONTROL.0 as i32) < 0 {
                SendMessageW(hwnd, 0x00B1, Some(WPARAM(0)), Some(LPARAM(-1))); // EM_SETSEL
                return LRESULT(0);
            } else if wparam.0 == 0x0D {
                let shift = GetKeyState(VK_SHIFT.0 as i32) < 0;
                if let Ok(mut app) = cell.try_borrow_mut() {
                    // Always check whether the query text changed before stepping matches
                    // (handles hitting Enter inside the 150ms live-search debounce window).
                    let len = GetWindowTextLengthW(hwnd);
                    let cur = if len > 0 {
                        let mut buf = vec![0u16; len as usize + 1];
                        let n = GetWindowTextW(hwnd, &mut buf);
                        String::from_utf16_lossy(&buf[..n as usize])
                    } else {
                        String::new()
                    };
                    if cur != app.search.query || (app.search.matches.is_empty() && !app.search.in_progress) {
                        app.trigger_search();
                    } else {
                        app.step_search_match(if shift { -1 } else { 1 });
                    }
                }
                return LRESULT(0);
            } else if wparam.0 == 0x1B {
                if let Ok(mut app) = cell.try_borrow_mut() {
                    app.close_find();
                }
                return LRESULT(0);
            } else if wparam.0 == 0x72 {
                let shift = GetKeyState(VK_SHIFT.0 as i32) < 0;
                if let Ok(mut app) = cell.try_borrow_mut() {
                    app.step_search_match(if shift { -1 } else { 1 });
                }
                return LRESULT(0);
            }
        } else if msg == WM_CHAR && (wparam.0 == 0x0D || wparam.0 == 0x1B || wparam.0 == 0x01) {
            return LRESULT(0); // Suppress ding beep
        }
        return CallWindowProcW(orig, hwnd, msg, wparam, lparam);
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cross_page_selection_ranges() {
        // Forward selection across pages 1..=3
        let sel = TextSelection {
            anchor_page: 1,
            anchor_char: 10,
            focus_page: 3,
            focus_char: 5,
        };
        assert_eq!(sel.range_for_page(0, 100), None);
        assert_eq!(sel.range_for_page(1, 100), Some((10, 99)));
        assert_eq!(sel.range_for_page(2, 50), Some((0, 49)));
        assert_eq!(sel.range_for_page(3, 80), Some((0, 5)));
        assert_eq!(sel.range_for_page(4, 80), None);

        // Reverse drag across pages 3 -> 1
        let rev = TextSelection {
            anchor_page: 3,
            anchor_char: 5,
            focus_page: 1,
            focus_char: 10,
        };
        assert_eq!(rev.range_for_page(1, 100), Some((10, 99)));
        assert_eq!(rev.range_for_page(2, 50), Some((0, 49)));
        assert_eq!(rev.range_for_page(3, 80), Some((0, 5)));

        // Single-page selection
        let one = TextSelection {
            anchor_page: 2,
            anchor_char: 20,
            focus_page: 2,
            focus_char: 5,
        };
        assert_eq!(one.range_for_page(2, 100), Some((5, 20)));
    }
}
