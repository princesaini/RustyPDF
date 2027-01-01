//! Fully themed menu bar (Direct2D strip) + owner-drawn native popup menus.
//! Matches Windows 11 Light AND Dark mode seamlessly with zero undocumented APIs.
use crate::config::RecentEntry;
use crate::dialog::to_wide;
use crate::theme::Theme;
use crate::ui::d2d_color;
use std::cell::{Cell, RefCell};
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Direct2D::Common::D2D_RECT_F;
use windows::Win32::Graphics::Direct2D::{
    ID2D1HwndRenderTarget, ID2D1SolidColorBrush, D2D1_DRAW_TEXT_OPTIONS_CLIP, D2D1_ROUNDED_RECT,
};
use windows::Win32::Graphics::DirectWrite::{
    IDWriteTextFormat, DWRITE_MEASURING_MODE_NATURAL,
};
use windows::Win32::Graphics::Dwm::{
    DwmSetWindowAttribute, DWMWA_BORDER_COLOR, DWMWA_COLOR_NONE, DWMWA_USE_IMMERSIVE_DARK_MODE,
    DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND,
};
use windows::Win32::Graphics::Gdi::{
    ClientToScreen, CreateSolidBrush, DeleteObject, DrawTextW, ExcludeClipRect, FillRect,
    GetWindowDC, ReleaseDC, ScreenToClient, SelectObject, SetBkMode, SetTextColor, DT_LEFT,
    DT_NOPREFIX, DT_RIGHT, DT_SINGLELINE, DT_VCENTER, HBRUSH, HDC, HFONT, HGDIOBJ, TRANSPARENT,
};
use windows::Win32::UI::Controls::{
    DRAWITEMSTRUCT, MEASUREITEMSTRUCT, ODS_CHECKED, ODS_DISABLED, ODS_GRAYED, ODS_SELECTED,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CallNextHookEx, CallWindowProcW, CreatePopupMenu, DestroyMenu, EndMenu,
    GetClassNameW, GetClientRect, GetMenuItemCount, GetMenuState, GetWindowRect, SendMessageW,
    SetMenuInfo, SetWindowLongPtrW, SetWindowsHookExW, TrackPopupMenuEx, UnhookWindowsHookEx,
    CWPSTRUCT, GWLP_WNDPROC, HHOOK, HMENU, MENUINFO, MF_BYPOSITION, MF_GRAYED, MF_HILITE,
    MF_OWNERDRAW, MF_POPUP, MF_SEPARATOR, MIM_APPLYTOSUBMENUS, MIM_BACKGROUND, MSG, TPM_LEFTALIGN,
    TPM_TOPALIGN, WH_CALLWNDPROC, WH_MSGFILTER, WM_CREATE, WM_KEYDOWN, WM_MOUSEMOVE, WM_NCDESTROY,
    WM_NCPAINT, WM_PRINT, WM_WINDOWPOSCHANGING, WNDPROC,
};

#[link(name = "kernel32")]
extern "system" {
    fn GetCurrentThreadId() -> u32;
}

const MSGF_MENU: i32 = 2;
const PRF_NONCLIENT: u32 = 0x0000_0002;
const MN_GETHMENU: u32 = 0x01E1;

thread_local! {
    static HOOK_OWNER: Cell<isize> = const { Cell::new(0) };
    static HOOK_ACTIVE_IDX: Cell<usize> = const { Cell::new(0) };
    static HOOK_ACTIVE_HMENU: Cell<isize> = const { Cell::new(0) };
    static HOOK_DPI_SCALE: Cell<f32> = const { Cell::new(1.0) };
    static HOOK_NEXT_IDX: Cell<Option<usize>> = const { Cell::new(None) };
    static HOOK_MENU_BG: Cell<u32> = const { Cell::new(0xFFFFFF) };
    static HOOK_MENU_DARK: Cell<bool> = const { Cell::new(false) };
    static POPUP_ORIG_PROCS: RefCell<Vec<(isize, isize)>> = const { RefCell::new(Vec::new()) };
}

unsafe fn is_popup_menu_hwnd(hwnd: HWND) -> bool {
    let mut cls = [0u16; 16];
    let len = GetClassNameW(hwnd, &mut cls);
    if len != 6 {
        return false;
    }
    const MENU_CLASS: [u16; 6] = [b'#' as u16, b'3' as u16, b'2' as u16, b'7' as u16, b'6' as u16, b'8' as u16];
    cls[..6] == MENU_CLASS
}

unsafe fn apply_popup_dwm(hwnd: HWND) {
    let dark: i32 = if HOOK_MENU_DARK.get() { 1 } else { 0 };
    let _ = DwmSetWindowAttribute(
        hwnd,
        DWMWA_USE_IMMERSIVE_DARK_MODE,
        &dark as *const _ as *const _,
        std::mem::size_of::<i32>() as u32,
    );
    let corner = DWMWCP_ROUND.0;
    let _ = DwmSetWindowAttribute(
        hwnd,
        DWMWA_WINDOW_CORNER_PREFERENCE,
        &corner as *const _ as *const _,
        std::mem::size_of::<i32>() as u32,
    );
    let border = DWMWA_COLOR_NONE;
    let _ = DwmSetWindowAttribute(
        hwnd,
        DWMWA_BORDER_COLOR,
        &border as *const _ as *const _,
        std::mem::size_of::<u32>() as u32,
    );
}

unsafe fn paint_popup_nc_border(hwnd: HWND, hdc: HDC) {
    let mut win_rc = RECT::default();
    let mut cli_rc = RECT::default();
    if !GetWindowRect(hwnd, &mut win_rc).is_ok() || !GetClientRect(hwnd, &mut cli_rc).is_ok() {
        return;
    }
    let mut origin = POINT { x: 0, y: 0 };
    let _ = ClientToScreen(hwnd, &mut origin);
    let cl_left = origin.x - win_rc.left;
    let cl_top = origin.y - win_rc.top;
    let cl_right = cl_left + (cli_rc.right - cli_rc.left);
    let cl_bottom = cl_top + (cli_rc.bottom - cli_rc.top);

    let full_rc = RECT {
        left: 0,
        top: 0,
        right: win_rc.right - win_rc.left,
        bottom: win_rc.bottom - win_rc.top,
    };

    let bg_brush = CreateSolidBrush(rgb_to_colorref(HOOK_MENU_BG.get()));
    let _ = ExcludeClipRect(hdc, cl_left, cl_top, cl_right, cl_bottom);
    FillRect(hdc, &full_rc, bg_brush);
    let _ = DeleteObject(HGDIOBJ(bg_brush.0));
}

unsafe extern "system" fn popup_menu_wndproc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let orig_raw = POPUP_ORIG_PROCS.with(|list| {
        list.borrow()
            .iter()
            .find(|(h, _)| *h == hwnd.0 as isize)
            .map(|(_, p)| *p)
            .unwrap_or(0)
    });
    let orig: WNDPROC = if orig_raw != 0 {
        std::mem::transmute(orig_raw)
    } else {
        None
    };

    match msg {
        WM_NCPAINT => {
            let hdc = GetWindowDC(Some(hwnd));
            if !hdc.is_invalid() {
                paint_popup_nc_border(hwnd, hdc);
                let _ = ReleaseDC(Some(hwnd), hdc);
            }
            LRESULT(0)
        }
        WM_PRINT => {
            let res = CallWindowProcW(orig, hwnd, msg, wparam, lparam);
            if (lparam.0 as u32 & PRF_NONCLIENT) != 0 {
                let hdc = HDC(wparam.0 as *mut _);
                if !hdc.is_invalid() {
                    paint_popup_nc_border(hwnd, hdc);
                }
            }
            res
        }
        WM_WINDOWPOSCHANGING => {
            apply_popup_dwm(hwnd);
            CallWindowProcW(orig, hwnd, msg, wparam, lparam)
        }
        WM_NCDESTROY => {
            POPUP_ORIG_PROCS.with(|list| {
                list.borrow_mut().retain(|(h, _)| *h != hwnd.0 as isize);
            });
            if orig_raw != 0 {
                SetWindowLongPtrW(hwnd, GWLP_WNDPROC, orig_raw);
            }
            CallWindowProcW(orig, hwnd, msg, wparam, lparam)
        }
        _ => CallWindowProcW(orig, hwnd, msg, wparam, lparam),
    }
}

unsafe extern "system" fn popup_cwp_hook(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code >= 0 && lparam.0 != 0 {
        let cwp = &*(lparam.0 as *const CWPSTRUCT);
        if (cwp.message == WM_CREATE || cwp.message == WM_WINDOWPOSCHANGING)
            && is_popup_menu_hwnd(cwp.hwnd)
        {
            let key = cwp.hwnd.0 as isize;
            let already = POPUP_ORIG_PROCS.with(|list| {
                list.borrow().iter().any(|(h, _)| *h == key)
            });
            if !already {
                let prev = SetWindowLongPtrW(
                    cwp.hwnd,
                    GWLP_WNDPROC,
                    popup_menu_wndproc as *const () as usize as isize,
                );
                if prev != 0 {
                    POPUP_ORIG_PROCS.with(|list| list.borrow_mut().push((key, prev)));
                    apply_popup_dwm(cwp.hwnd);
                }
            }
        }
    }
    CallNextHookEx(Some(HHOOK::default()), code, wparam, lparam)
}

unsafe extern "system" fn menu_msg_filter(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code == MSGF_MENU && lparam.0 != 0 {
        let msg = &*(lparam.0 as *const MSG);
        let owner = HWND(HOOK_OWNER.get() as *mut _);
        let active = HOOK_ACTIVE_IDX.get();
        let dpi = HOOK_DPI_SCALE.get().max(1.0);

        if msg.message == WM_MOUSEMOVE {
            let mut pt = POINT {
                x: msg.pt.x,
                y: msg.pt.y,
            };
            if ScreenToClient(owner, &mut pt).as_bool() {
                let mx = pt.x as f32 / dpi;
                let my = pt.y as f32 / dpi;
                if let Some(hovered) = hit_test_menu_bar(mx, my) {
                    if hovered != active && HOOK_NEXT_IDX.get().is_none() {
                        HOOK_NEXT_IDX.set(Some(hovered));
                        let _ = EndMenu();
                    }
                }
            }
        } else if msg.message == WM_KEYDOWN && HOOK_NEXT_IDX.get().is_none() {
            let vk = msg.wParam.0 as u32;
            let active_menu_raw = if is_popup_menu_hwnd(msg.hwnd) {
                SendMessageW(msg.hwnd, MN_GETHMENU, None, None).0
            } else {
                0
            };
            let root_menu_raw = HOOK_ACTIVE_HMENU.get();
            if vk == 0x27 {
                // Let Win32 open the submenu if the highlighted item is an MF_POPUP entry.
                let on_submenu_item = if active_menu_raw != 0 {
                    let hmenu = HMENU(active_menu_raw as *mut _);
                    let count = GetMenuItemCount(Some(hmenu));
                    (0..count).any(|i| {
                        let st = GetMenuState(hmenu, i as u32, MF_BYPOSITION);
                        st != u32::MAX && (st & MF_HILITE.0) != 0 && (st & MF_POPUP.0) != 0
                    })
                } else {
                    false
                };
                if !on_submenu_item {
                    // Right arrow -> next top-level menu
                    HOOK_NEXT_IDX.set(Some((active + 1) % TOP_MENUS.len()));
                    let _ = EndMenu();
                    return LRESULT(1);
                }
            } else if vk == 0x25 {
                // Let Win32 close the nested submenu and return to its parent menu.
                let in_submenu =
                    active_menu_raw != 0 && root_menu_raw != 0 && active_menu_raw != root_menu_raw;
                if !in_submenu {
                    // Left arrow -> previous top-level menu
                    HOOK_NEXT_IDX.set(Some((active + TOP_MENUS.len() - 1) % TOP_MENUS.len()));
                    let _ = EndMenu();
                    return LRESULT(1);
                }
            }
        }
    }
    CallNextHookEx(Some(HHOOK::default()), code, wparam, lparam)
}

pub const MENU_BAR_HEIGHT: f32 = 26.0;

pub const IDM_OPEN: usize = 1001;
pub const IDM_RELOAD: usize = 1002;
pub const IDM_PRINT: usize = 1003;
pub const IDM_EXIT: usize = 1004;
pub const IDM_CLOSE: usize = 1005;
pub const IDM_PROPERTIES: usize = 1006;
pub const IDM_RECENT_SUBMENU: usize = 1007;
pub const IDM_OPEN_WITH: usize = 1008;
pub const IDM_SET_DEFAULT: usize = 1009;

pub const IDM_RECENT_BASE: usize = 2000;
pub const IDM_RECENT_END: usize = 2010;
pub const IDM_RECENT_EMPTY: usize = 2019;
pub const IDM_RECENT_CLEAR: usize = 2020;

pub const IDM_COPY: usize = 1101;
pub const IDM_FIND: usize = 1102;
pub const IDM_FIND_NEXT: usize = 1103;
pub const IDM_FIND_PREV: usize = 1104;
pub const IDM_SELECT_ALL: usize = 1105;
pub const IDM_COPY_IMAGE: usize = 1106;
pub const IDM_COPY_LINK: usize = 1107;

pub const IDM_ZOOM_IN: usize = 1201;
pub const IDM_ZOOM_OUT: usize = 1202;
pub const IDM_ACTUAL_SIZE: usize = 1203;
pub const IDM_FIT_WIDTH: usize = 1204;
pub const IDM_FIT_PAGE: usize = 1205;
pub const IDM_ROTATE_CW: usize = 1206;
pub const IDM_SIDEBAR: usize = 1207;
pub const IDM_DARK_MODE: usize = 1208;
pub const IDM_FULLSCREEN: usize = 1209;
pub const IDM_ROTATE_CCW: usize = 1210;
pub const IDM_TWO_PAGE: usize = 1211;
pub const IDM_ORIGINAL_COLORS: usize = 1212;

pub const IDM_PREV_PAGE: usize = 1301;
pub const IDM_NEXT_PAGE: usize = 1302;
pub const IDM_FIRST_PAGE: usize = 1303;
pub const IDM_LAST_PAGE: usize = 1304;
pub const IDM_NAV_BACK: usize = 1305;
pub const IDM_NAV_FORWARD: usize = 1306;

pub const IDM_SHORTCUTS: usize = 1401;
pub const IDM_ABOUT: usize = 1402;

#[derive(Clone, Copy)]
pub struct MenuItemSpec {
    pub id: usize,
    pub label: &'static str,
    pub shortcut: &'static str,
}

const SEP: MenuItemSpec = MenuItemSpec {
    id: 0,
    label: "",
    shortcut: "",
};

const FILE_ITEMS: &[MenuItemSpec] = &[
    MenuItemSpec { id: IDM_OPEN, label: "Open...", shortcut: "Ctrl+O" },
    MenuItemSpec { id: IDM_RECENT_SUBMENU, label: "Open Recent", shortcut: "▸" },
    MenuItemSpec { id: IDM_RELOAD, label: "Reload", shortcut: "F5" },
    MenuItemSpec { id: IDM_CLOSE, label: "Close", shortcut: "Ctrl+W" },
    SEP,
    MenuItemSpec { id: IDM_PROPERTIES, label: "Properties...", shortcut: "" },
    MenuItemSpec { id: IDM_PRINT, label: "Print...", shortcut: "Ctrl+P" },
    SEP,
    MenuItemSpec { id: IDM_OPEN_WITH, label: "Add to Open With Menu", shortcut: "" },
    MenuItemSpec { id: IDM_SET_DEFAULT, label: "Set as Default PDF App...", shortcut: "" },
    SEP,
    MenuItemSpec { id: IDM_EXIT, label: "Exit", shortcut: "Alt+F4" },
];

const EDIT_ITEMS: &[MenuItemSpec] = &[
    MenuItemSpec { id: IDM_COPY, label: "Copy", shortcut: "Ctrl+C" },
    MenuItemSpec { id: IDM_SELECT_ALL, label: "Select All (Page)", shortcut: "Ctrl+A" },
    SEP,
    MenuItemSpec { id: IDM_FIND, label: "Find...", shortcut: "Ctrl+F" },
    MenuItemSpec { id: IDM_FIND_NEXT, label: "Find Next", shortcut: "F3" },
    MenuItemSpec { id: IDM_FIND_PREV, label: "Find Previous", shortcut: "Shift+F3" },
];

const VIEW_ITEMS: &[MenuItemSpec] = &[
    MenuItemSpec { id: IDM_ZOOM_IN, label: "Zoom In", shortcut: "Ctrl++" },
    MenuItemSpec { id: IDM_ZOOM_OUT, label: "Zoom Out", shortcut: "Ctrl+-" },
    MenuItemSpec { id: IDM_ACTUAL_SIZE, label: "Actual Size (100%)", shortcut: "Ctrl+2" },
    SEP,
    MenuItemSpec { id: IDM_FIT_WIDTH, label: "Fit Width", shortcut: "Ctrl+1" },
    MenuItemSpec { id: IDM_FIT_PAGE, label: "Fit Page", shortcut: "Ctrl+0" },
    MenuItemSpec { id: IDM_TWO_PAGE, label: "Two-Page View", shortcut: "Ctrl+3" },
    SEP,
    MenuItemSpec { id: IDM_ROTATE_CW, label: "Rotate Clockwise", shortcut: "Ctrl+Shift+R" },
    MenuItemSpec { id: IDM_ROTATE_CCW, label: "Rotate Counter-Clockwise", shortcut: "Ctrl+Shift+L" },
    SEP,
    MenuItemSpec { id: IDM_SIDEBAR, label: "Bookmarks Sidebar", shortcut: "Ctrl+B" },
    MenuItemSpec { id: IDM_DARK_MODE, label: "Dark Mode", shortcut: "Ctrl+D" },
    MenuItemSpec { id: IDM_ORIGINAL_COLORS, label: "Original Page Colors", shortcut: "" },
    MenuItemSpec { id: IDM_FULLSCREEN, label: "Fullscreen", shortcut: "F11" },
];

const CONTEXT_ITEMS: &[MenuItemSpec] = &[
    MenuItemSpec { id: IDM_COPY_LINK, label: "Copy Link Address", shortcut: "" },
    MenuItemSpec { id: IDM_COPY_IMAGE, label: "Copy Image", shortcut: "" },
    MenuItemSpec { id: IDM_COPY, label: "Copy", shortcut: "Ctrl+C" },
    MenuItemSpec { id: IDM_SELECT_ALL, label: "Select All (Page)", shortcut: "Ctrl+A" },
    SEP,
    MenuItemSpec { id: IDM_FIND, label: "Find...", shortcut: "Ctrl+F" },
    MenuItemSpec { id: IDM_FIT_WIDTH, label: "Fit Width", shortcut: "Ctrl+1" },
    MenuItemSpec { id: IDM_ROTATE_CW, label: "Rotate Clockwise", shortcut: "Ctrl+Shift+R" },
    MenuItemSpec { id: IDM_DARK_MODE, label: "Dark Mode", shortcut: "Ctrl+D" },
    SEP,
    MenuItemSpec { id: IDM_PROPERTIES, label: "Properties...", shortcut: "" },
    MenuItemSpec { id: IDM_PRINT, label: "Print...", shortcut: "Ctrl+P" },
];

const GO_ITEMS: &[MenuItemSpec] = &[
    MenuItemSpec { id: IDM_NAV_BACK, label: "Back", shortcut: "Alt+←" },
    MenuItemSpec { id: IDM_NAV_FORWARD, label: "Forward", shortcut: "Alt+→" },
    SEP,
    MenuItemSpec { id: IDM_PREV_PAGE, label: "Previous Page", shortcut: "Page Up" },
    MenuItemSpec { id: IDM_NEXT_PAGE, label: "Next Page", shortcut: "Page Down" },
    SEP,
    MenuItemSpec { id: IDM_FIRST_PAGE, label: "First Page", shortcut: "Home" },
    MenuItemSpec { id: IDM_LAST_PAGE, label: "Last Page", shortcut: "End" },
];

const HELP_ITEMS: &[MenuItemSpec] = &[
    MenuItemSpec { id: IDM_SHORTCUTS, label: "Keyboard Shortcuts", shortcut: "" },
    SEP,
    MenuItemSpec { id: IDM_ABOUT, label: "About RustyPDF", shortcut: "" },
];

pub struct TopMenuDef {
    pub label: &'static str,
    pub alt_vk: u32,
    pub width: f32,
    pub items: &'static [MenuItemSpec],
}

pub const TOP_MENUS: &[TopMenuDef] = &[
    TopMenuDef { label: "File", alt_vk: 0x46, width: 42.0, items: FILE_ITEMS },
    TopMenuDef { label: "Edit", alt_vk: 0x45, width: 42.0, items: EDIT_ITEMS },
    TopMenuDef { label: "View", alt_vk: 0x56, width: 48.0, items: VIEW_ITEMS },
    TopMenuDef { label: "Go", alt_vk: 0x47, width: 36.0, items: GO_ITEMS },
    TopMenuDef { label: "Help", alt_vk: 0x48, width: 48.0, items: HELP_ITEMS },
];

pub struct MenuState {
    pub has_doc: bool,
    pub has_selection: bool,
    pub has_matches: bool,
    pub can_prev: bool,
    pub can_next: bool,
    pub can_back: bool,
    pub can_forward: bool,
    pub fit_width: bool,
    pub fit_page: bool,
    pub two_page: bool,
    pub sidebar_open: bool,
    pub dark_mode: bool,
    pub original_colors: bool,
    pub fullscreen: bool,
    pub open_with_registered: bool,
    pub has_image: bool,
    pub has_link: bool,
}

impl MenuState {
    fn is_enabled(&self, id: usize) -> bool {
        match id {
            IDM_OPEN
            | IDM_RECENT_SUBMENU
            | IDM_OPEN_WITH
            | IDM_SET_DEFAULT
            | IDM_EXIT
            | IDM_DARK_MODE
            | IDM_FULLSCREEN
            | IDM_SHORTCUTS
            | IDM_ABOUT => true,
            IDM_RECENT_EMPTY => false,
            IDM_ORIGINAL_COLORS => self.dark_mode,
            IDM_COPY => self.has_selection,
            IDM_COPY_IMAGE => self.has_image,
            IDM_COPY_LINK => self.has_link,
            IDM_FIND_NEXT | IDM_FIND_PREV => self.has_matches,
            IDM_NAV_BACK => self.has_doc && self.can_back,
            IDM_NAV_FORWARD => self.has_doc && self.can_forward,
            IDM_PREV_PAGE | IDM_FIRST_PAGE => self.has_doc && self.can_prev,
            IDM_NEXT_PAGE | IDM_LAST_PAGE => self.has_doc && self.can_next,
            _ => self.has_doc,
        }
    }

    fn is_checked(&self, id: usize) -> bool {
        match id {
            IDM_FIT_WIDTH => self.has_doc && self.fit_width,
            IDM_FIT_PAGE => self.has_doc && self.fit_page,
            IDM_TWO_PAGE => self.two_page,
            IDM_SIDEBAR => self.has_doc && self.sidebar_open,
            IDM_DARK_MODE => self.dark_mode,
            IDM_ORIGINAL_COLORS => self.original_colors,
            IDM_FULLSCREEN => self.fullscreen,
            IDM_OPEN_WITH => self.open_with_registered,
            _ => false,
        }
    }
}

pub fn menu_item_rect(index: usize) -> D2D_RECT_F {
    let mut x = 6.0;
    for (i, m) in TOP_MENUS.iter().enumerate() {
        if i == index {
            return D2D_RECT_F {
                left: x,
                top: 2.0,
                right: x + m.width,
                bottom: MENU_BAR_HEIGHT - 2.0,
            };
        }
        x += m.width + 2.0;
    }
    D2D_RECT_F::default()
}

pub fn hit_test_menu_bar(x: f32, y: f32) -> Option<usize> {
    if !(0.0..=MENU_BAR_HEIGHT).contains(&y) {
        return None;
    }
    for i in 0..TOP_MENUS.len() {
        let r = menu_item_rect(i);
        if x >= r.left && x <= r.right {
            return Some(i);
        }
    }
    None
}

pub fn draw_menu_bar(
    rt: &ID2D1HwndRenderTarget,
    brush: &ID2D1SolidColorBrush,
    fmt: &IDWriteTextFormat,
    theme: &Theme,
    win_w: f32,
    hovered: Option<usize>,
    active: Option<usize>,
) {
    unsafe {
        brush.SetColor(&d2d_color(theme.menubar_bg));
        rt.FillRectangle(
            &D2D_RECT_F {
                left: 0.0,
                top: 0.0,
                right: win_w,
                bottom: MENU_BAR_HEIGHT,
            },
            brush,
        );
    }

    for (i, m) in TOP_MENUS.iter().enumerate() {
        let r = menu_item_rect(i);
        if hovered == Some(i) || active == Some(i) {
            let bg = if active == Some(i) {
                theme.btn_active
            } else {
                theme.btn_hover
            };
            unsafe {
                brush.SetColor(&d2d_color(bg));
                rt.FillRoundedRectangle(
                    &D2D1_ROUNDED_RECT {
                        rect: r,
                        radiusX: 4.0,
                        radiusY: 4.0,
                    },
                    brush,
                );
            }
        }
        let w = to_wide(m.label);
        unsafe {
            brush.SetColor(&d2d_color(theme.text));
            rt.DrawText(
                &w[..w.len() - 1],
                fmt,
                &r,
                brush,
                D2D1_DRAW_TEXT_OPTIONS_CLIP,
                DWRITE_MEASURING_MODE_NATURAL,
            );
        }
    }
}

fn find_spec(id: usize) -> Option<&'static MenuItemSpec> {
    if id == IDM_RECENT_EMPTY {
        return Some(&MenuItemSpec {
            id: IDM_RECENT_EMPTY,
            label: "(No recent files)",
            shortcut: "",
        });
    }
    if id == IDM_RECENT_CLEAR {
        return Some(&MenuItemSpec {
            id: IDM_RECENT_CLEAR,
            label: "Clear Recent Files",
            shortcut: "",
        });
    }
    for m in TOP_MENUS {
        for item in m.items {
            if item.id == id && id != 0 {
                return Some(item);
            }
        }
    }
    for item in CONTEXT_ITEMS {
        if item.id == id && id != 0 {
            return Some(item);
        }
    }
    None
}

fn recent_label(recent: &[RecentEntry], id: usize) -> Option<(String, String)> {
    if !(IDM_RECENT_BASE..IDM_RECENT_END).contains(&id) {
        return None;
    }
    let idx = id - IDM_RECENT_BASE;
    let entry = recent.get(idx)?;
    let name = entry
        .path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| entry.path.to_string_lossy().into_owned());
    let sc = if entry.last_page > 0 {
        format!("p.{}", entry.last_page + 1)
    } else {
        String::new()
    };
    Some((name, sc))
}

#[inline]
fn rgb_to_colorref(rgb: u32) -> COLORREF {
    let r = (rgb >> 16) & 0xFF;
    let g = (rgb >> 8) & 0xFF;
    let b = rgb & 0xFF;
    COLORREF(r | (g << 8) | (b << 16))
}

/// Shows the themed owner-drawn popup menu anchored below top-level menu `index`.
/// Returns `Some(next_index)` if the user hovered another top-level menu item or pressed Left/Right.
pub fn show_popup_menu(
    owner: HWND,
    index: usize,
    screen_x: i32,
    screen_y: i32,
    dpi_scale: f32,
    theme: &Theme,
    state: &MenuState,
    recent: &[RecentEntry],
) -> Option<usize> {
    let def = TOP_MENUS.get(index)?;
    unsafe {
        let Ok(popup) = CreatePopupMenu() else {
            return None;
        };
        let bg_brush = CreateSolidBrush(rgb_to_colorref(theme.menu_bg_hex));
        let mi = MENUINFO {
            cbSize: std::mem::size_of::<MENUINFO>() as u32,
            fMask: MIM_BACKGROUND | MIM_APPLYTOSUBMENUS,
            hbrBack: bg_brush,
            ..Default::default()
        };
        let _ = SetMenuInfo(popup, &mi);

        for item in def.items {
            if item.id == 0 {
                let _ = AppendMenuW(popup, MF_OWNERDRAW | MF_SEPARATOR, 0, None);
            } else if item.id == IDM_RECENT_SUBMENU {
                if let Ok(sub) = CreatePopupMenu() {
                    let sub_mi = MENUINFO {
                        cbSize: std::mem::size_of::<MENUINFO>() as u32,
                        fMask: MIM_BACKGROUND,
                        hbrBack: bg_brush,
                        ..Default::default()
                    };
                    let _ = SetMenuInfo(sub, &sub_mi);
                    if recent.is_empty() {
                        let _ = AppendMenuW(sub, MF_OWNERDRAW | MF_GRAYED, IDM_RECENT_EMPTY, None);
                    } else {
                        for i in 0..recent.len().min(IDM_RECENT_END - IDM_RECENT_BASE) {
                            let _ = AppendMenuW(sub, MF_OWNERDRAW, IDM_RECENT_BASE + i, None);
                        }
                        let _ = AppendMenuW(sub, MF_OWNERDRAW | MF_SEPARATOR, 0, None);
                        let _ = AppendMenuW(sub, MF_OWNERDRAW, IDM_RECENT_CLEAR, None);
                    }
                    let _ = AppendMenuW(
                        popup,
                        MF_OWNERDRAW | MF_POPUP,
                        sub.0 as usize,
                        windows::core::PCWSTR(IDM_RECENT_SUBMENU as *const u16),
                    );
                }
            } else {
                let mut flags = MF_OWNERDRAW;
                if !state.is_enabled(item.id) {
                    flags |= windows::Win32::UI::WindowsAndMessaging::MF_GRAYED;
                }
                if state.is_checked(item.id) {
                    flags |= windows::Win32::UI::WindowsAndMessaging::MF_CHECKED;
                }
                let _ = AppendMenuW(popup, flags, item.id, None);
            }
        }

        HOOK_OWNER.set(owner.0 as isize);
        HOOK_ACTIVE_IDX.set(index);
        HOOK_ACTIVE_HMENU.set(popup.0 as isize);
        HOOK_DPI_SCALE.set(dpi_scale);
        HOOK_NEXT_IDX.set(None);
        HOOK_MENU_BG.set(theme.menu_bg_hex);
        HOOK_MENU_DARK.set(theme.is_dark);

        let tid = GetCurrentThreadId();
        let hook = SetWindowsHookExW(WH_MSGFILTER, Some(menu_msg_filter), None, tid).ok();
        let cwp_hook = SetWindowsHookExW(WH_CALLWNDPROC, Some(popup_cwp_hook), None, tid).ok();

        let _ = TrackPopupMenuEx(
            popup,
            (TPM_LEFTALIGN | TPM_TOPALIGN).0,
            screen_x,
            screen_y,
            owner,
            None,
        );

        if let Some(h) = cwp_hook {
            let _ = UnhookWindowsHookEx(h);
        }
        if let Some(h) = hook {
            let _ = UnhookWindowsHookEx(h);
        }
        let next = HOOK_NEXT_IDX.take();
        HOOK_ACTIVE_HMENU.set(0);

        let _ = DestroyMenu(popup);
        let _ = DeleteObject(HGDIOBJ(bg_brush.0));
        next
    }
}

/// Shows the minimal themed right-click context menu at screen coordinates `(screen_x, screen_y)`.
pub fn show_context_menu(
    owner: HWND,
    screen_x: i32,
    screen_y: i32,
    theme: &Theme,
    state: &MenuState,
) {
    unsafe {
        let Ok(popup) = CreatePopupMenu() else {
            return;
        };
        let bg_brush = CreateSolidBrush(rgb_to_colorref(theme.menu_bg_hex));
        let mi = MENUINFO {
            cbSize: std::mem::size_of::<MENUINFO>() as u32,
            fMask: MIM_BACKGROUND,
            hbrBack: bg_brush,
            ..Default::default()
        };
        let _ = SetMenuInfo(popup, &mi);

        for item in CONTEXT_ITEMS {
            if item.id == IDM_COPY_IMAGE && !state.has_image {
                continue;
            }
            if item.id == IDM_COPY_LINK && !state.has_link {
                continue;
            }
            if item.id == 0 {
                let _ = AppendMenuW(popup, MF_OWNERDRAW | MF_SEPARATOR, 0, None);
            } else {
                let mut flags = MF_OWNERDRAW;
                if !state.is_enabled(item.id) {
                    flags |= windows::Win32::UI::WindowsAndMessaging::MF_GRAYED;
                }
                if state.is_checked(item.id) {
                    flags |= windows::Win32::UI::WindowsAndMessaging::MF_CHECKED;
                }
                let _ = AppendMenuW(popup, flags, item.id, None);
            }
        }

        HOOK_MENU_BG.set(theme.menu_bg_hex);
        HOOK_MENU_DARK.set(theme.is_dark);
        let cwp_hook = SetWindowsHookExW(
            WH_CALLWNDPROC,
            Some(popup_cwp_hook),
            None,
            GetCurrentThreadId(),
        )
        .ok();

        let _ = TrackPopupMenuEx(
            popup,
            (TPM_LEFTALIGN | TPM_TOPALIGN).0,
            screen_x,
            screen_y,
            owner,
            None,
        );
        if let Some(h) = cwp_hook {
            let _ = UnhookWindowsHookEx(h);
        }
        let _ = DestroyMenu(popup);
        let _ = DeleteObject(HGDIOBJ(bg_brush.0));
    }
}

fn resolve_menu_text(id: usize, recent: &[RecentEntry]) -> Option<(String, String)> {
    if id == 0 {
        return None;
    }
    if let Some((name, sc)) = recent_label(recent, id) {
        return Some((name, sc));
    }
    let spec = find_spec(id)?;
    Some((spec.label.to_string(), spec.shortcut.to_string()))
}

pub fn measure_menu_item(mis: &mut MEASUREITEMSTRUCT, dpi_scale: f32, recent: &[RecentEntry]) {
    let resolved = if mis.itemData == IDM_RECENT_SUBMENU {
        Some(("Open Recent".to_string(), "▸".to_string()))
    } else if mis.itemID != 0 {
        resolve_menu_text(mis.itemID as usize, recent)
    } else {
        None
    };

    let Some((label, shortcut)) = resolved else {
        // Separator height
        mis.itemWidth = (180.0 * dpi_scale).round() as u32;
        mis.itemHeight = (9.0 * dpi_scale).round().max(5.0) as u32;
        return;
    };

    let char_w = 7.4 * dpi_scale;
    let label_w = (label.chars().count().min(36) as f32) * char_w;
    let sc_w = if shortcut.is_empty() {
        0.0
    } else {
        shortcut.chars().count() as f32 * char_w + 28.0 * dpi_scale
    };
    let pad = 44.0 * dpi_scale;
    mis.itemWidth = (label_w + sc_w + pad)
        .clamp(168.0 * dpi_scale, 380.0 * dpi_scale)
        .round() as u32;
    mis.itemHeight = (28.0 * dpi_scale).round().max(20.0) as u32;
}

pub fn draw_menu_item(
    dis: &DRAWITEMSTRUCT,
    theme: &Theme,
    font: HFONT,
    dpi_scale: f32,
    recent: &[RecentEntry],
) {
    let hdc = dis.hDC;
    let rc = dis.rcItem;

    unsafe {
        let bg_color = if (dis.itemState.0 & ODS_SELECTED.0) != 0
            && dis.itemID != 0
            && (dis.itemState.0 & (ODS_DISABLED.0 | ODS_GRAYED.0)) == 0
        {
            theme.menu_hover_hex
        } else {
            theme.menu_bg_hex
        };
        let bg_brush: HBRUSH = CreateSolidBrush(rgb_to_colorref(bg_color));
        FillRect(hdc, &rc, bg_brush);
        let _ = DeleteObject(HGDIOBJ(bg_brush.0));

        let resolved = if dis.itemData == IDM_RECENT_SUBMENU {
            Some(("Open Recent".to_string(), "▸".to_string()))
        } else if dis.itemID != 0 {
            resolve_menu_text(dis.itemID as usize, recent)
        } else {
            None
        };

        let Some((label, shortcut)) = resolved else {
            let cy = (rc.top + rc.bottom) / 2;
            let sep_rc = RECT {
                left: rc.left + (10.0 * dpi_scale).round() as i32,
                top: cy,
                right: rc.right - (10.0 * dpi_scale).round() as i32,
                bottom: cy + 1,
            };
            let sb = CreateSolidBrush(rgb_to_colorref(theme.menu_border_hex));
            FillRect(hdc, &sep_rc, sb);
            let _ = DeleteObject(HGDIOBJ(sb.0));
            return;
        };

        let old_font = SelectObject(hdc, HGDIOBJ(font.0));
        let _ = SetBkMode(hdc, TRANSPARENT);

        let disabled = (dis.itemState.0 & (ODS_DISABLED.0 | ODS_GRAYED.0)) != 0;
        let checked = (dis.itemState.0 & ODS_CHECKED.0) != 0;

        // Checkmark glyph in left gutter
        if checked {
            SetTextColor(
                hdc,
                rgb_to_colorref(if disabled {
                    theme.menu_disabled_hex
                } else {
                    theme.menu_accent_hex
                }),
            );
            let mut chk_rc = RECT {
                left: rc.left + (8.0 * dpi_scale).round() as i32,
                top: rc.top,
                right: rc.left + (28.0 * dpi_scale).round() as i32,
                bottom: rc.bottom,
            };
            let mut mark: Vec<u16> = "✓".encode_utf16().collect();
            let _ = DrawTextW(
                hdc,
                &mut mark,
                &mut chk_rc,
                DT_LEFT | DT_VCENTER | DT_SINGLELINE,
            );
        }

        // Main label (with ellipsis for long filenames)
        SetTextColor(
            hdc,
            rgb_to_colorref(if disabled {
                theme.menu_disabled_hex
            } else {
                theme.menu_text_hex
            }),
        );
        let sc_reserve = if shortcut.is_empty() {
            0
        } else {
            (shortcut.chars().count() as f32 * 7.2 * dpi_scale + 16.0 * dpi_scale).round() as i32
        };
        let mut label_rc = RECT {
            left: rc.left + (28.0 * dpi_scale).round() as i32,
            top: rc.top,
            right: rc.right - (14.0 * dpi_scale).round() as i32 - sc_reserve,
            bottom: rc.bottom,
        };
        let mut lbl: Vec<u16> = label.encode_utf16().collect();
        let _ = DrawTextW(
            hdc,
            &mut lbl,
            &mut label_rc,
            DT_LEFT
                | DT_VCENTER
                | DT_SINGLELINE
                | DT_NOPREFIX
                | windows::Win32::Graphics::Gdi::DT_END_ELLIPSIS,
        );

        // Right-aligned keyboard shortcut or page badge
        if !shortcut.is_empty() {
            let mut sc_rc = RECT {
                left: label_rc.right,
                top: rc.top,
                right: rc.right - (14.0 * dpi_scale).round() as i32,
                bottom: rc.bottom,
            };
            SetTextColor(
                hdc,
                rgb_to_colorref(if disabled {
                    theme.menu_disabled_hex
                } else {
                    theme.menu_muted_hex
                }),
            );
            let mut sc: Vec<u16> = shortcut.encode_utf16().collect();
            let _ = DrawTextW(
                hdc,
                &mut sc,
                &mut sc_rc,
                DT_RIGHT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
            );
        }

        let _ = SelectObject(hdc, old_font);
        // Suppress Win32's black native submenu chevron so only our themed arrow shows.
        if dis.itemData == IDM_RECENT_SUBMENU {
            let _ = ExcludeClipRect(hdc, rc.left, rc.top, rc.right, rc.bottom);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hit_test_menu_bar_bounds() {
        assert_eq!(hit_test_menu_bar(10.0, 10.0), Some(0)); // File
        assert_eq!(hit_test_menu_bar(60.0, 10.0), Some(1)); // Edit
        assert_eq!(hit_test_menu_bar(105.0, 10.0), Some(2)); // View
        assert_eq!(hit_test_menu_bar(2.0, 10.0), None); // Left margin
        assert_eq!(hit_test_menu_bar(500.0, 10.0), None); // Past Help
        assert_eq!(hit_test_menu_bar(10.0, -1.0), None); // Above bar
        assert_eq!(hit_test_menu_bar(10.0, MENU_BAR_HEIGHT + 1.0), None); // Below bar
    }

    #[test]
    fn menu_state_enabled_and_checked() {
        let empty = MenuState {
            has_doc: false,
            has_selection: false,
            has_matches: false,
            can_prev: false,
            can_next: false,
            can_back: false,
            can_forward: false,
            fit_width: false,
            fit_page: false,
            two_page: false,
            sidebar_open: false,
            dark_mode: false,
            original_colors: false,
            fullscreen: false,
            open_with_registered: false,
            has_image: false,
            has_link: false,
        };
        assert!(empty.is_enabled(IDM_OPEN));
        assert!(empty.is_enabled(IDM_DARK_MODE));
        assert!(!empty.is_enabled(IDM_ORIGINAL_COLORS));
        assert!(!empty.is_enabled(IDM_PRINT));
        assert!(!empty.is_enabled(IDM_COPY_LINK));
        assert!(!empty.is_enabled(IDM_NAV_BACK));
        assert!(!empty.is_checked(IDM_FIT_WIDTH));

        let loaded = MenuState {
            has_doc: true,
            has_selection: true,
            has_matches: true,
            can_prev: false,
            can_next: true,
            can_back: true,
            can_forward: false,
            fit_width: true,
            fit_page: false,
            two_page: true,
            sidebar_open: true,
            dark_mode: true,
            original_colors: true,
            fullscreen: false,
            open_with_registered: true,
            has_image: true,
            has_link: true,
        };
        assert!(loaded.is_enabled(IDM_PRINT));
        assert!(loaded.is_enabled(IDM_ORIGINAL_COLORS));
        assert!(loaded.is_enabled(IDM_COPY));
        assert!(loaded.is_enabled(IDM_COPY_IMAGE));
        assert!(loaded.is_enabled(IDM_COPY_LINK));
        assert!(loaded.is_enabled(IDM_NAV_BACK));
        assert!(!loaded.is_enabled(IDM_NAV_FORWARD));
        assert!(!loaded.is_enabled(IDM_PREV_PAGE));
        assert!(loaded.is_enabled(IDM_NEXT_PAGE));
        assert!(loaded.is_checked(IDM_FIT_WIDTH));
        assert!(loaded.is_checked(IDM_TWO_PAGE));
        assert!(loaded.is_checked(IDM_DARK_MODE));
        assert!(loaded.is_checked(IDM_ORIGINAL_COLORS));
    }
}
