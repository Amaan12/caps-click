#![windows_subsystem = "windows"]

mod config;
mod hook;
mod settings;
mod startup;
mod state;
mod tray;

use std::cell::RefCell;

use windows::core::w;
use windows::Win32::Foundation::{ERROR_ALREADY_EXISTS, GetLastError, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetMessageW, PostQuitMessage,
    RegisterClassExW, RegisterWindowMessageW, TranslateMessage, MSG, WINDOW_EX_STYLE,
    WINDOW_STYLE, WM_CLOSE, WM_COMMAND, WM_CONTEXTMENU, WM_DESTROY, WM_ENDSESSION,
    WM_LBUTTONDBLCLK, WM_QUERYENDSESSION, WM_RBUTTONUP, WNDCLASSEXW,
};

use crate::hook::{install_hook, release_all_held, uninstall_hook};
use crate::settings::open_settings_window;
use crate::startup::{is_startup_enabled, set_startup_enabled};
use crate::state::{with_state_mut, WM_APP_EXIT, WM_APP_REFRESH_TRAY, WM_APP_TRAY};
use crate::tray::{
    show_context_menu, TrayManager, IDM_EXIT, IDM_PAUSE, IDM_SETTINGS, IDM_STARTUP, IDM_SYNC_CAPS,
};

thread_local! {
    static TRAY_MGR: RefCell<Option<TrayManager>> = const { RefCell::new(None) };
    static TASKBAR_CREATED_MSG: RefCell<u32> = const { RefCell::new(0) };
}

fn main() {
    unsafe {
        // Ensure only one instance of CapsClick runs at a time.
        let Ok(_mutex) = CreateMutexW(None, true, w!("Local\\CapsClickSingleInstanceMutex")) else {
            return;
        };
        if GetLastError() == ERROR_ALREADY_EXISTS {
            return;
        }

        let Ok(hinstance) = GetModuleHandleW(None) else {
            return;
        };

        let class_name = w!("CapsClickHiddenWindow");
        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(main_wnd_proc),
            hInstance: hinstance.into(),
            lpszClassName: class_name,
            ..Default::default()
        };
        if RegisterClassExW(&wc) == 0 {
            return;
        }

        // Hidden top-level window (not HWND_MESSAGE) so TaskbarCreated broadcasts are received.
        let Ok(hwnd) = CreateWindowExW(
            WINDOW_EX_STYLE(0),
            class_name,
            w!("CapsClick"),
            WINDOW_STYLE(0),
            0,
            0,
            0,
            0,
            None,
            None,
            Some(hinstance.into()),
            None,
        ) else {
            return;
        };

        with_state_mut(|st| st.main_hwnd = hwnd);

        let tb_msg = RegisterWindowMessageW(w!("TaskbarCreated"));
        TASKBAR_CREATED_MSG.with(|m| *m.borrow_mut() = tb_msg);

        TRAY_MGR.with(|t| {
            *t.borrow_mut() = Some(TrayManager::new(hwnd));
        });

        let Ok(hook) = install_hook(hinstance.into()) else {
            TRAY_MGR.with(|t| *t.borrow_mut() = None);
            return;
        };

        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }

        uninstall_hook(hook);
        TRAY_MGR.with(|t| {
            *t.borrow_mut() = None;
        });
        std::process::exit(0);
    }
}

fn refresh_tray() {
    TRAY_MGR.with(|t| {
        if let Some(mgr) = t.borrow_mut().as_mut() {
            mgr.refresh();
        }
    });
}

unsafe fn begin_shutdown(hwnd: HWND) {
    release_all_held();
    let settings = with_state_mut(|st| st.settings_hwnd.take());
    if let Some(sh) = settings {
        if !sh.0.is_null() {
            let _ = DestroyWindow(sh);
        }
    }
    TRAY_MGR.with(|t| {
        *t.borrow_mut() = None;
    });
    let _ = DestroyWindow(hwnd);
}

unsafe fn handle_menu_command(hwnd: HWND, cmd: usize) {
    match cmd {
        IDM_SETTINGS => open_settings_window(),
        IDM_STARTUP => {
            let current = is_startup_enabled();
            let _ = set_startup_enabled(!current);
        }
        IDM_PAUSE => {
            let now_paused = with_state_mut(|st| {
                st.paused = !st.paused;
                st.paused
            });
            if now_paused {
                release_all_held();
            }
            refresh_tray();
        }
        IDM_SYNC_CAPS => {
            let now_on = with_state_mut(|st| {
                st.caps_on = !st.caps_on;
                st.caps_key_down = false;
                st.caps_on
            });
            if !now_on {
                release_all_held();
            }
            refresh_tray();
        }
        IDM_EXIT => begin_shutdown(hwnd),
        _ => {}
    }
}

unsafe extern "system" fn main_wnd_proc(
    hwnd: HWND,
    msg: u32,
    w_param: WPARAM,
    l_param: LPARAM,
) -> LRESULT {
    let tb_msg = TASKBAR_CREATED_MSG.with(|m| *m.borrow());
    if tb_msg != 0 && msg == tb_msg {
        TRAY_MGR.with(|t| {
            if let Some(mgr) = t.borrow_mut().as_mut() {
                mgr.ensure_added();
            }
        });
        return LRESULT(0);
    }

    match msg {
        WM_APP_TRAY => {
            let mouse_msg = (l_param.0 & 0xFFFF) as u32;
            if mouse_msg == WM_RBUTTONUP || mouse_msg == WM_CONTEXTMENU {
                if let Some(cmd) = show_context_menu(hwnd) {
                    handle_menu_command(hwnd, cmd);
                }
            } else if mouse_msg == WM_LBUTTONDBLCLK {
                open_settings_window();
            }
            LRESULT(0)
        }
        WM_APP_REFRESH_TRAY => {
            refresh_tray();
            LRESULT(0)
        }
        WM_APP_EXIT => {
            begin_shutdown(hwnd);
            LRESULT(0)
        }
        WM_COMMAND => {
            let cmd = w_param.0 & 0xFFFF;
            handle_menu_command(hwnd, cmd);
            LRESULT(0)
        }
        WM_CLOSE => {
            begin_shutdown(hwnd);
            LRESULT(0)
        }
        WM_QUERYENDSESSION => LRESULT(1),
        WM_ENDSESSION => {
            if w_param.0 != 0 {
                release_all_held();
                TRAY_MGR.with(|t| {
                    *t.borrow_mut() = None;
                });
            }
            LRESULT(0)
        }
        WM_DESTROY => {
            release_all_held();
            PostQuitMessage(0);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, w_param, l_param),
    }
}
