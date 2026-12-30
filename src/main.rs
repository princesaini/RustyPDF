#![windows_subsystem = "windows"]

mod app;
mod assoc;
mod cache;
mod config;
mod dialog;
mod document;
mod menu;
mod pdfium;
mod print;
mod theme;
mod ui;

use app::{App, DeferredAction};
use dialog::{pick_pdf_file, prompt_password, show_about, show_error, show_properties, show_shortcuts};
use document::{Document, OpenError};
use menu::{menu_item_rect, show_context_menu, show_popup_menu, MENU_BAR_HEIGHT, TOP_MENUS};
use pdfium::{describe_error, FPDF_ERR_PASSWORD};
use print::print_document;
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{ClientToScreen, MonitorFromRect, MONITOR_DEFAULTTONULL};
use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::{
    GetDpiForSystem, SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetMessageW,
    GetSystemMetrics, GetWindowLongPtrW, GetWindowPlacement, LoadCursorW, LoadImageW,
    RegisterClassExW, SetWindowLongPtrW, SetWindowPlacement, ShowWindow, TranslateMessage,
    CS_DBLCLKS, CS_HREDRAW, CS_VREDRAW, CW_USEDEFAULT, GWLP_USERDATA, HICON, IDC_ARROW,
    IMAGE_ICON, LR_DEFAULTCOLOR, MSG, SM_CXICON, SM_CXSMICON, SM_CYICON, SM_CYSMICON,
    SW_SHOWNORMAL, SW_SHOW, SW_SHOWMAXIMIZED, WINDOWPLACEMENT, WNDCLASSEXW, WS_CLIPCHILDREN,
    WS_OVERLAPPEDWINDOW,
};

fn open_path_modal(hwnd: HWND, app_cell: &RefCell<App>, path: &Path, restore: Option<(usize, f32, i32, bool)>) {
    let mut password: Option<String> = None;
    let mut retry = false;
    let doc = loop {
        match Document::open(path, password.as_deref()) {
            Ok(d) => break d,
            Err(OpenError::Pdfium(code)) if code == FPDF_ERR_PASSWORD => {
                let theme = app_cell.borrow().theme;
                match prompt_password(hwnd, retry, &theme) {
                    Some(pwd) => {
                        password = Some(pwd);
                        retry = true;
                    }
                    None => return,
                }
            }
            Err(OpenError::Pdfium(code)) => {
                let theme = app_cell.borrow().theme;
                show_error(hwnd, "RustyPDF — Unable to Open File", describe_error(code), &theme);
                return;
            }
            Err(OpenError::Load(msg)) => {
                let theme = app_cell.borrow().theme;
                show_error(hwnd, "RustyPDF — PDF Engine Error", &msg, &theme);
                return;
            }
        }
    };
    app_cell.borrow_mut().install_document(doc, restore);
}

fn run_deferred(hwnd: HWND, app_cell: &RefCell<App>, action: DeferredAction) {
    match action {
        DeferredAction::PickAndOpen => {
            if let Some(path) = pick_pdf_file(hwnd) {
                open_path_modal(hwnd, app_cell, &path, None);
            }
        }
        DeferredAction::OpenPath(path) => {
            open_path_modal(hwnd, app_cell, &path, None);
        }
        DeferredAction::Reload { path, page, zoom, rotate, keep_fit } => {
            open_path_modal(hwnd, app_cell, &path, Some((page, zoom, rotate, keep_fit)));
        }
        DeferredAction::OpenMenu(mut index) => {
            loop {
                if index >= TOP_MENUS.len() {
                    break;
                }
                let (pt, dpi, theme, state, recent) = {
                    let mut app = app_cell.borrow_mut();
                    if app.is_fullscreen() {
                        break;
                    }
                    let r = menu_item_rect(index);
                    let dpi = app.dpi_scale();
                    let mut pt = POINT {
                        x: (r.left * dpi).round() as i32,
                        y: (MENU_BAR_HEIGHT * dpi).round() as i32,
                    };
                    unsafe {
                        let _ = ClientToScreen(hwnd, &mut pt);
                    }
                    app.set_active_menu(Some(index));
                    app.render_now();
                    (
                        pt,
                        dpi,
                        app.theme,
                        app.current_menu_state(),
                        app.config.recent.clone(),
                    )
                };
                match show_popup_menu(hwnd, index, pt.x, pt.y, dpi, &theme, &state, &recent) {
                    Some(next) if next < TOP_MENUS.len() => index = next,
                    _ => break,
                }
            }
            let mut app = app_cell.borrow_mut();
            app.set_active_menu(None);
        }
        DeferredAction::ContextMenu(sx, sy) => {
            let (theme, state) = {
                let app = app_cell.borrow();
                (app.theme, app.current_menu_state())
            };
            show_context_menu(hwnd, sx, sy, &theme, &state);
        }
        DeferredAction::Properties => {
            let (props, theme) = {
                let app = app_cell.borrow();
                let Some(doc) = app.document() else {
                    return;
                };
                (doc.properties(app.current_page()), app.theme)
            };
            show_properties(hwnd, props, &theme);
        }
        DeferredAction::Print => {
            // Borrow immutably during modal PrintDlgW so doc handle stays alive and pinned.
            let res = {
                let app = app_cell.borrow();
                app.document()
                    .map(|doc| print_document(hwnd, doc, app.current_page(), app.rotate()))
            };
            if let Some(Err(e)) = res {
                let theme = app_cell.borrow().theme;
                show_error(hwnd, "RustyPDF — Print Error", &e, &theme);
            }
        }
        DeferredAction::Exit => {
            // DestroyWindow runs after RefMut<App> is dropped so WM_DESTROY saves state and quits cleanly.
            unsafe {
                let _ = DestroyWindow(hwnd);
            }
        }
        DeferredAction::SetDefaultApp => match assoc::open_default_apps_settings() {
            Ok(()) => {}
            Err(e) => {
                let theme = app_cell.borrow().theme;
                show_error(hwnd, "RustyPDF — Default PDF App", &e, &theme);
            }
        },
        DeferredAction::About => {
            let theme = app_cell.borrow().theme;
            show_about(hwnd, &theme);
        }
        DeferredAction::Shortcuts => {
            let theme = app_cell.borrow().theme;
            show_shortcuts(hwnd, &theme);
        }
        DeferredAction::ShowError(title, msg) => {
            let theme = app_cell.borrow().theme;
            show_error(hwnd, &title, &msg, &theme);
        }
    }
}

unsafe extern "system" fn wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const RefCell<App>;
    if !ptr.is_null() {
        let cell = &*ptr;
        let outcome = if let Ok(mut app) = cell.try_borrow_mut() {
            app.handle_message(msg, wparam, lparam)
        } else {
            return DefWindowProcW(hwnd, msg, wparam, lparam);
        };
        let (res, deferred) = outcome;
        if let Some(act) = deferred {
            run_deferred(hwnd, cell, act);
        }
        if let Some(r) = res {
            return r;
        }
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

fn main() {
    // Support headless CLI registration flags for scripting / installers.
    if let Some(flag) = std::env::args().nth(1) {
        if flag == "--register" {
            let _ = assoc::register();
            return;
        } else if flag == "--unregister" {
            assoc::unregister();
            return;
        }
    }

    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    }

    let hinst: HINSTANCE = match unsafe { GetModuleHandleW(None) } {
        Ok(h) => h.into(),
        Err(_) => return,
    };

    let class_name = w!("RustyPDF_MainWindow");
    let icon_res = PCWSTR(1 as *const u16); // MAKEINTRESOURCEW(1) matching app.rc
    let icon_lg = unsafe {
        LoadImageW(
            Some(hinst),
            icon_res,
            IMAGE_ICON,
            GetSystemMetrics(SM_CXICON),
            GetSystemMetrics(SM_CYICON),
            LR_DEFAULTCOLOR,
        )
        .ok()
        .map(|h| HICON(h.0))
        .unwrap_or_default()
    };
    let icon_sm = unsafe {
        LoadImageW(
            Some(hinst),
            icon_res,
            IMAGE_ICON,
            GetSystemMetrics(SM_CXSMICON),
            GetSystemMetrics(SM_CYSMICON),
            LR_DEFAULTCOLOR,
        )
        .ok()
        .map(|h| HICON(h.0))
        .unwrap_or_default()
    };

    let wc = WNDCLASSEXW {
        cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
        style: CS_DBLCLKS | CS_HREDRAW | CS_VREDRAW,
        lpfnWndProc: Some(wnd_proc),
        hInstance: hinst,
        hIcon: icon_lg,
        hIconSm: icon_sm,
        hCursor: unsafe { LoadCursorW(None, IDC_ARROW).unwrap_or_default() },
        lpszClassName: class_name,
        ..Default::default()
    };
    unsafe {
        RegisterClassExW(&wc);
    }

    let config = config::AppConfig::load();
    let dpi_scale = unsafe { GetDpiForSystem() }.max(96) as f32 / 96.0;
    let default_w = (960.0 * dpi_scale).round() as i32;
    let default_h = (700.0 * dpi_scale).round() as i32;

    // Restore saved window rect via SetWindowPlacement so workspace coordinates never drift
    // on systems with a top or left taskbar.
    let saved_wp_rect = config.win_rect.and_then(|(x, y, w, h)| {
        let r = RECT {
            left: x,
            top: y,
            right: x + w,
            bottom: y + h,
        };
        let on_screen = unsafe { !MonitorFromRect(&r, MONITOR_DEFAULTTONULL).is_invalid() };
        if on_screen && w >= 320 && h >= 240 {
            Some(r)
        } else {
            None
        }
    });
    let start_fullscreen = config.fullscreen;
    let start_maximized = config.maximized;

    let hwnd = match unsafe {
        CreateWindowExW(
            Default::default(),
            class_name,
            w!("RustyPDF"),
            WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            default_w,
            default_h,
            None,
            None,
            Some(hinst),
            None,
        )
    } {
        Ok(h) => h,
        Err(_) => {
            unsafe { CoUninitialize() };
            return;
        }
    };

    if let Some(r) = saved_wp_rect {
        let mut wp = WINDOWPLACEMENT {
            length: std::mem::size_of::<WINDOWPLACEMENT>() as u32,
            ..Default::default()
        };
        if unsafe { GetWindowPlacement(hwnd, &mut wp) }.is_ok() {
            wp.rcNormalPosition = r;
            wp.showCmd = if start_maximized && !start_fullscreen {
                SW_SHOWMAXIMIZED.0 as u32
            } else {
                SW_SHOWNORMAL.0 as u32
            };
            unsafe {
                let _ = SetWindowPlacement(hwnd, &wp);
            }
        }
    }

    let app = match App::new(hwnd, config) {
        Ok(a) => a,
        Err(err) => {
            show_error(hwnd, "RustyPDF — Startup Error", &err, &theme::Theme::light());
            unsafe { CoUninitialize() };
            return;
        }
    };
    let app_cell = Box::new(RefCell::new(*app));

    unsafe {
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, (&*app_cell as *const RefCell<App>) as isize);
    }
    app_cell.borrow().attach_child_cell(&*app_cell);

    // Restore window mode before opening CLI document so Fit Width uses the exact final viewport.
    if start_fullscreen {
        app_cell.borrow_mut().restore_window_mode();
    } else if start_maximized {
        unsafe {
            let _ = ShowWindow(hwnd, SW_SHOWMAXIMIZED);
        }
    }

    // Open file passed on command line (supports Windows "Open with" & drag onto exe).
    if let Some(arg) = std::env::args_os().nth(1) {
        let path = PathBuf::from(arg);
        if path.exists() {
            open_path_modal(hwnd, &app_cell, &path, None);
        }
    }

    if start_fullscreen || !start_maximized {
        unsafe {
            let _ = ShowWindow(hwnd, SW_SHOW);
        }
    }

    // Pure event-driven message loop: 0.0% CPU when idle!
    let mut msg = MSG::default();
    while unsafe { GetMessageW(&mut msg, None, 0, 0) }.as_bool() {
        unsafe {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }

    unsafe {
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
    }
    drop(app_cell);
    unsafe {
        CoUninitialize();
    }
}
