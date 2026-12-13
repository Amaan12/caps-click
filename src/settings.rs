use std::cell::RefCell;
use std::sync::Once;

use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::Gdi::{GetStockObject, DEFAULT_GUI_FONT, HBRUSH};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetSystemMetrics, PostMessageW,
    RegisterClassExW, SendMessageW, SetForegroundWindow, SetWindowTextW, ShowWindow, HMENU,
    SM_CXSCREEN, SM_CYSCREEN, SW_SHOW, WINDOW_EX_STYLE, WINDOW_STYLE, WM_CLOSE, WM_COMMAND,
    WM_CREATE, WM_DESTROY, WM_SETFONT, WNDCLASSEXW, WS_CAPTION, WS_CHILD, WS_OVERLAPPED,
    WS_SYSMENU, WS_TABSTOP, WS_VISIBLE,
};

use crate::config::{save_config, vk_label, KeyBindings};
use crate::hook::release_all_held;
use crate::state::{
    with_state, with_state_mut, WM_APP_EXIT, WM_APP_KEY_CAPTURED, WM_APP_REFRESH_TRAY,
};

const SETTINGS_CLASS: PCWSTR = w!("CapsClickSettingsWindow");

const ID_BTN_LEFT: usize = 201;
const ID_BTN_MIDDLE: usize = 202;
const ID_BTN_RIGHT: usize = 203;
const ID_BTN_RESET: usize = 204;
const ID_BTN_CLOSE: usize = 205;
const ID_CHK_SCROLL_SPACE: usize = 206;
const ID_BTN_QUIT: usize = 207;

const BS_AUTOCHECKBOX: u32 = 0x0003;
const BM_GETCHECK: u32 = 0x00F0;
const BM_SETCHECK: u32 = 0x00F1;
const BST_UNCHECKED: usize = 0;
const BST_CHECKED: usize = 1;

static REGISTER_SETTINGS_CLASS: Once = Once::new();

thread_local! {
    static BTN_HWNDS: RefCell<[HWND; 3]> = RefCell::new([HWND::default(); 3]);
    static CHK_SCROLL_HWND: RefCell<HWND> = RefCell::new(HWND::default());
}

pub fn open_settings_window() {
    release_all_held();

    if let Some(existing) = with_state(|st| st.settings_hwnd) {
        unsafe {
            let _ = ShowWindow(existing, SW_SHOW);
            let _ = SetForegroundWindow(existing);
        }
        return;
    }

    unsafe {
        let Ok(hinstance) = GetModuleHandleW(None) else {
            return;
        };

        REGISTER_SETTINGS_CLASS.call_once(|| {
            // COLOR_BTNFACE is 15; Win32 expects (COLOR_BTNFACE + 1) cast to HBRUSH.
            let bg_brush = HBRUSH(16usize as *mut core::ffi::c_void);
            let wc = WNDCLASSEXW {
                cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
                lpfnWndProc: Some(settings_wnd_proc),
                hInstance: hinstance.into(),
                hbrBackground: bg_brush,
                lpszClassName: SETTINGS_CLASS,
                ..Default::default()
            };
            let _ = RegisterClassExW(&wc);
        });

        let win_w = 340;
        let win_h = 274;
        let screen_w = GetSystemMetrics(SM_CXSCREEN);
        let screen_h = GetSystemMetrics(SM_CYSCREEN);
        let x = (screen_w - win_w) / 2;
        let y = (screen_h - win_h) / 2;

        let Ok(hwnd) = CreateWindowExW(
            WINDOW_EX_STYLE(0),
            SETTINGS_CLASS,
            w!("CapsClick Settings"),
            WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU,
            x,
            y,
            win_w,
            win_h,
            None,
            None,
            Some(hinstance.into()),
            None,
        ) else {
            return;
        };

        with_state_mut(|st| {
            st.settings_hwnd = Some(hwnd);
            st.capturing_slot = None;
        });

        refresh_buttons();
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = SetForegroundWindow(hwnd);
    }
}

unsafe fn refresh_buttons() {
    let (bindings, capturing) = with_state(|st| (st.bindings, st.capturing_slot));
    let keys = bindings.as_array();
    let btns = BTN_HWNDS.with(|b| *b.borrow());

    for (slot, (&btn, &vk)) in btns.iter().zip(keys.iter()).enumerate() {
        if btn.0.is_null() {
            continue;
        }
        let label = if capturing == Some(slot) {
            "Press key... (Esc)".to_string()
        } else {
            vk_label(vk)
        };
        let wide: Vec<u16> = label.encode_utf16().chain(std::iter::once(0)).collect();
        let _ = SetWindowTextW(btn, PCWSTR(wide.as_ptr()));
    }

    let chk = CHK_SCROLL_HWND.with(|c| *c.borrow());
    if !chk.0.is_null() {
        let state = if bindings.scroll_to_space {
            BST_CHECKED
        } else {
            BST_UNCHECKED
        };
        let _ = SendMessageW(chk, BM_SETCHECK, Some(WPARAM(state)), Some(LPARAM(0)));
    }
}

unsafe fn create_child(
    parent: HWND,
    class: PCWSTR,
    text: PCWSTR,
    style: WINDOW_STYLE,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    id: usize,
    font: WPARAM,
) -> Option<HWND> {
    let hinstance = GetModuleHandleW(None).ok()?;
    let menu = HMENU(id as *mut core::ffi::c_void);
    let ctrl = CreateWindowExW(
        WINDOW_EX_STYLE(0),
        class,
        text,
        WS_CHILD | WS_VISIBLE | style,
        x,
        y,
        w,
        h,
        Some(parent),
        Some(menu),
        Some(hinstance.into()),
        None,
    )
    .ok()?;
    let _ = SendMessageW(ctrl, WM_SETFONT, Some(font), Some(LPARAM(1)));
    Some(ctrl)
}

unsafe extern "system" fn settings_wnd_proc(
    hwnd: HWND,
    msg: u32,
    w_param: WPARAM,
    l_param: LPARAM,
) -> LRESULT {
    match msg {
        WM_CREATE => {
            let font_obj = GetStockObject(DEFAULT_GUI_FONT);
            let font_wparam = WPARAM(font_obj.0 as usize);

            create_child(
                hwnd,
                w!("STATIC"),
                w!("When Caps Lock is ON, these keys act as mouse clicks:"),
                windows::Win32::UI::WindowsAndMessaging::WINDOW_STYLE(0),
                16,
                14,
                300,
                20,
                100,
                font_wparam,
            );

            let labels = [
                (w!("Left Click:"), ID_BTN_LEFT, 46),
                (w!("Middle Click:"), ID_BTN_MIDDLE, 82),
                (w!("Right Click:"), ID_BTN_RIGHT, 118),
            ];

            let mut created_btns = [HWND::default(); 3];
            for (slot, (label, btn_id, y)) in labels.into_iter().enumerate() {
                let _ = create_child(
                    hwnd,
                    w!("STATIC"),
                    label,
                    WINDOW_STYLE(0),
                    16,
                    y + 4,
                    90,
                    20,
                    btn_id + 100,
                    font_wparam,
                );
                if let Some(btn) = create_child(
                    hwnd,
                    w!("BUTTON"),
                    w!(""),
                    WS_TABSTOP,
                    118,
                    y,
                    192,
                    26,
                    btn_id,
                    font_wparam,
                ) {
                    created_btns[slot] = btn;
                }
            }
            BTN_HWNDS.with(|b| *b.borrow_mut() = created_btns);

            let chk_hwnd = create_child(
                hwnd,
                w!("BUTTON"),
                w!("Scroll tick sends Space input (global)"),
                WINDOW_STYLE(BS_AUTOCHECKBOX) | WS_TABSTOP,
                16,
                156,
                294,
                22,
                ID_CHK_SCROLL_SPACE,
                font_wparam,
            )
            .unwrap_or_default();
            CHK_SCROLL_HWND.with(|c| *c.borrow_mut() = chk_hwnd);

            let _ = create_child(
                hwnd,
                w!("BUTTON"),
                w!("Reset (S / D / F)"),
                WS_TABSTOP,
                16,
                194,
                122,
                26,
                ID_BTN_RESET,
                font_wparam,
            );
            let _ = create_child(
                hwnd,
                w!("BUTTON"),
                w!("Quit App"),
                WS_TABSTOP,
                146,
                194,
                76,
                26,
                ID_BTN_QUIT,
                font_wparam,
            );
            let _ = create_child(
                hwnd,
                w!("BUTTON"),
                w!("Close"),
                WS_TABSTOP,
                230,
                194,
                80,
                26,
                ID_BTN_CLOSE,
                font_wparam,
            );

            LRESULT(0)
        }
        WM_COMMAND => {
            let ctrl_id = w_param.0 & 0xFFFF;
            match ctrl_id {
                ID_BTN_LEFT => {
                    with_state_mut(|st| st.capturing_slot = Some(0));
                    refresh_buttons();
                }
                ID_BTN_MIDDLE => {
                    with_state_mut(|st| st.capturing_slot = Some(1));
                    refresh_buttons();
                }
                ID_BTN_RIGHT => {
                    with_state_mut(|st| st.capturing_slot = Some(2));
                    refresh_buttons();
                }
                ID_CHK_SCROLL_SPACE => {
                    let chk = CHK_SCROLL_HWND.with(|c| *c.borrow());
                    let checked = if !chk.0.is_null() {
                        SendMessageW(chk, BM_GETCHECK, Some(WPARAM(0)), Some(LPARAM(0))).0 as usize
                            == BST_CHECKED
                    } else {
                        false
                    };
                    let main_hwnd = with_state_mut(|st| {
                        st.bindings.scroll_to_space = checked;
                        save_config(&st.bindings);
                        st.main_hwnd
                    });
                    if !main_hwnd.0.is_null() {
                        let _ = PostMessageW(
                            Some(main_hwnd),
                            WM_APP_REFRESH_TRAY,
                            WPARAM(0),
                            LPARAM(0),
                        );
                    }
                }
                ID_BTN_RESET => {
                    let main_hwnd = with_state_mut(|st| {
                        st.capturing_slot = None;
                        st.bindings = KeyBindings::default();
                        save_config(&st.bindings);
                        st.main_hwnd
                    });
                    refresh_buttons();
                    if !main_hwnd.0.is_null() {
                        let _ = PostMessageW(
                            Some(main_hwnd),
                            WM_APP_REFRESH_TRAY,
                            WPARAM(0),
                            LPARAM(0),
                        );
                    }
                }
                ID_BTN_QUIT => {
                    release_all_held();
                    let main_hwnd = with_state(|st| st.main_hwnd);
                    let _ = DestroyWindow(hwnd);
                    if !main_hwnd.0.is_null() {
                        let _ = PostMessageW(Some(main_hwnd), WM_APP_EXIT, WPARAM(0), LPARAM(0));
                    }
                }
                ID_BTN_CLOSE => {
                    let _ = DestroyWindow(hwnd);
                }
                _ => {}
            }
            LRESULT(0)
        }
        WM_APP_KEY_CAPTURED => {
            let vk = w_param.0 as u32;
            let slot = l_param.0 as usize;
            if vk != 0 && slot < 3 {
                let main_hwnd = with_state_mut(|st| {
                    st.bindings.set_slot(slot, vk);
                    save_config(&st.bindings);
                    st.main_hwnd
                });
                if !main_hwnd.0.is_null() {
                    let _ = PostMessageW(
                        Some(main_hwnd),
                        WM_APP_REFRESH_TRAY,
                        WPARAM(0),
                        LPARAM(0),
                    );
                }
            }
            refresh_buttons();
            LRESULT(0)
        }
        WM_CLOSE => {
            let _ = DestroyWindow(hwnd);
            LRESULT(0)
        }
        WM_DESTROY => {
            BTN_HWNDS.with(|b| *b.borrow_mut() = [HWND::default(); 3]);
            CHK_SCROLL_HWND.with(|c| *c.borrow_mut() = HWND::default());
            with_state_mut(|st| {
                st.capturing_slot = None;
                st.settings_hwnd = None;
            });
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, w_param, l_param),
    }
}
