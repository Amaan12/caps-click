use windows::Win32::Foundation::{HINSTANCE, LPARAM, LRESULT, WPARAM};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, SendInput, INPUT, INPUT_0, INPUT_MOUSE, MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP,
    MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_MIDDLEUP, MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP,
    MOUSEINPUT, MOUSE_EVENT_FLAGS, VK_CAPITAL, VK_ESCAPE,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, PostMessageW, SetWindowsHookExW, UnhookWindowsHookEx, HHOOK, KBDLLHOOKSTRUCT,
    LLKHF_INJECTED, WH_KEYBOARD_LL, WM_KEYDOWN, WM_KEYUP, WM_SYSKEYDOWN, WM_SYSKEYUP,
};

use crate::state::{with_state, with_state_mut, WM_APP_KEY_CAPTURED, WM_APP_REFRESH_TRAY};

const BUTTON_DOWN_FLAGS: [MOUSE_EVENT_FLAGS; 3] = [
    MOUSEEVENTF_LEFTDOWN,
    MOUSEEVENTF_MIDDLEDOWN,
    MOUSEEVENTF_RIGHTDOWN,
];

const BUTTON_UP_FLAGS: [MOUSE_EVENT_FLAGS; 3] = [
    MOUSEEVENTF_LEFTUP,
    MOUSEEVENTF_MIDDLEUP,
    MOUSEEVENTF_RIGHTUP,
];

pub fn is_caps_lock_on() -> bool {
    unsafe { (GetKeyState(VK_CAPITAL.0 as i32) & 1) != 0 }
}

fn send_mouse_flag(flags: MOUSE_EVENT_FLAGS) {
    let input = INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT {
                dx: 0,
                dy: 0,
                mouseData: 0,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    };
    unsafe {
        SendInput(&[input], std::mem::size_of::<INPUT>() as i32);
    }
}

/// Releases any mouse buttons currently held by keyboard emulation.
pub fn release_all_held() {
    let to_release = with_state_mut(|st| {
        let prev = st.held;
        st.held = [false; 3];
        prev
    });
    for (slot, was_held) in to_release.into_iter().enumerate() {
        if was_held {
            send_mouse_flag(BUTTON_UP_FLAGS[slot]);
        }
    }
}

pub fn install_hook(hinstance: HINSTANCE) -> windows::core::Result<HHOOK> {
    unsafe { SetWindowsHookExW(WH_KEYBOARD_LL, Some(low_level_keyboard_proc), Some(hinstance), 0) }
}

pub fn uninstall_hook(hook: HHOOK) {
    release_all_held();
    unsafe {
        let _ = UnhookWindowsHookEx(hook);
    }
}

unsafe extern "system" fn low_level_keyboard_proc(
    n_code: i32,
    w_param: WPARAM,
    l_param: LPARAM,
) -> LRESULT {
    if n_code < 0 {
        return CallNextHookEx(None, n_code, w_param, l_param);
    }

    let kb = &*(l_param.0 as *const KBDLLHOOKSTRUCT);
    if (kb.flags.0 & LLKHF_INJECTED.0) != 0 {
        return CallNextHookEx(None, n_code, w_param, l_param);
    }

    let msg = w_param.0 as u32;
    let is_down = msg == WM_KEYDOWN || msg == WM_SYSKEYDOWN;
    let is_up = msg == WM_KEYUP || msg == WM_SYSKEYUP;
    let vk = kb.vkCode;

    // Key capture mode when the Settings window is waiting for a new key bind.
    enum CaptureAction {
        None,
        Swallow,
        Notify { target: windows::Win32::Foundation::HWND, vk: u32, slot: usize },
    }

    let capture_action = with_state_mut(|st| {
        if is_up && st.suppress_up_vk == Some(vk) {
            st.suppress_up_vk = None;
            return CaptureAction::Swallow;
        }
        if let Some(slot) = st.capturing_slot {
            if is_down {
                if vk == VK_CAPITAL.0 as u32 {
                    return CaptureAction::None;
                }
                st.capturing_slot = None;
                st.suppress_up_vk = Some(vk);
                if let Some(target) = st.settings_hwnd {
                    let out_vk = if vk == VK_ESCAPE.0 as u32 { 0 } else { vk };
                    return CaptureAction::Notify {
                        target,
                        vk: out_vk,
                        slot,
                    };
                }
                return CaptureAction::Swallow;
            }
        }
        CaptureAction::None
    });

    match capture_action {
        CaptureAction::Swallow => return LRESULT(1),
        CaptureAction::Notify { target, vk: out_vk, slot } => {
            let _ = PostMessageW(
                Some(target),
                WM_APP_KEY_CAPTURED,
                WPARAM(out_vk as usize),
                LPARAM(slot as isize),
            );
            return LRESULT(1);
        }
        CaptureAction::None => {}
    }

    // Refresh tray icon/tooltip whenever Caps Lock is toggled.
    if vk == VK_CAPITAL.0 as u32 {
        let hwnd = with_state(|st| st.main_hwnd);
        if !hwnd.0.is_null() {
            let _ = PostMessageW(Some(hwnd), WM_APP_REFRESH_TRAY, WPARAM(0), LPARAM(0));
        }
        return CallNextHookEx(None, n_code, w_param, l_param);
    }

    // Do not intercept keys while Settings is open.
    if with_state(|st| st.settings_hwnd.is_some()) {
        return CallNextHookEx(None, n_code, w_param, l_param);
    }

    enum HookAction {
        Pass,
        SwallowOnly,
        SendAndSwallow(MOUSE_EVENT_FLAGS),
    }

    let caps_on = is_caps_lock_on();

    let action = with_state_mut(|st| {
        let Some(slot) = st.bindings.as_array().iter().position(|&b| b == vk) else {
            return HookAction::Pass;
        };

        if is_up {
            if st.held[slot] {
                st.held[slot] = false;
                return HookAction::SendAndSwallow(BUTTON_UP_FLAGS[slot]);
            }
            return HookAction::Pass;
        }

        if is_down {
            if !st.paused && caps_on {
                if !st.held[slot] {
                    st.held[slot] = true;
                    return HookAction::SendAndSwallow(BUTTON_DOWN_FLAGS[slot]);
                }
                // Ignore key auto-repeat while the mouse button is already held.
                return HookAction::SwallowOnly;
            } else if st.held[slot] {
                // Keep swallowing repeats if Caps Lock was toggled off mid-drag until key-up.
                return HookAction::SwallowOnly;
            }
        }

        HookAction::Pass
    });

    match action {
        HookAction::Pass => CallNextHookEx(None, n_code, w_param, l_param),
        HookAction::SwallowOnly => LRESULT(1),
        HookAction::SendAndSwallow(flag) => {
            send_mouse_flag(flag);
            LRESULT(1)
        }
    }
}
