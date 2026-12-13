use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::OnceLock;
use std::thread::{self, JoinHandle};
use std::time::Duration;

use windows::Win32::Foundation::{HINSTANCE, LPARAM, LRESULT, WPARAM};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    MapVirtualKeyW, SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, INPUT_MOUSE, KEYBDINPUT,
    KEYBD_EVENT_FLAGS, KEYEVENTF_KEYUP, MAPVK_VK_TO_VSC, MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP,
    MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_MIDDLEUP, MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP,
    MOUSEINPUT, MOUSE_EVENT_FLAGS, VK_CAPITAL, VK_ESCAPE, VK_SPACE,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, PostMessageW, SetWindowsHookExW, UnhookWindowsHookEx, HHOOK, KBDLLHOOKSTRUCT,
    LLKHF_INJECTED, LLMHF_INJECTED, MSLLHOOKSTRUCT, WH_KEYBOARD_LL, WH_MOUSE_LL, WM_KEYDOWN,
    WM_KEYUP, WM_MOUSEWHEEL, WM_SYSKEYDOWN, WM_SYSKEYUP,
};

use crate::state::{with_state, with_state_mut, WM_APP_KEY_CAPTURED, WM_APP_REFRESH_TRAY};

const CAPSCLICK_EXTRA_INFO: usize = 0x4341_5053;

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
    with_state(|st| st.caps_on)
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
                dwExtraInfo: CAPSCLICK_EXTRA_INFO,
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

static PENDING_JUMPS: AtomicUsize = AtomicUsize::new(0);
static WORKER_STOP: AtomicBool = AtomicBool::new(false);
static JUMP_WORKER: OnceLock<JoinHandle<()>> = OnceLock::new();

pub struct Hooks {
    kb: HHOOK,
    mouse: HHOOK,
}

fn ensure_jump_worker() -> &'static JoinHandle<()> {
    JUMP_WORKER.get_or_init(|| {
        thread::spawn(|| {
            while !WORKER_STOP.load(Ordering::Acquire) {
                let mut did_work = false;
                while PENDING_JUMPS.load(Ordering::Acquire) > 0
                    && !WORKER_STOP.load(Ordering::Acquire)
                {
                    PENDING_JUMPS.fetch_sub(1, Ordering::AcqRel);
                    did_work = true;
                    send_space_key(false);
                    thread::sleep(Duration::from_millis(10));
                    send_space_key(true);
                    thread::sleep(Duration::from_millis(5));
                }
                if !did_work && !WORKER_STOP.load(Ordering::Acquire) {
                    thread::park();
                }
            }
        })
    })
}

fn send_space_key(key_up: bool) {
    let scan = unsafe { MapVirtualKeyW(VK_SPACE.0 as u32, MAPVK_VK_TO_VSC) } as u16;
    let flags = if key_up {
        KEYEVENTF_KEYUP
    } else {
        KEYBD_EVENT_FLAGS(0)
    };
    let input = INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: VK_SPACE,
                wScan: scan,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: CAPSCLICK_EXTRA_INFO,
            },
        },
    };
    unsafe {
        SendInput(&[input], std::mem::size_of::<INPUT>() as i32);
    }
}

pub fn install_hook(hinstance: HINSTANCE) -> windows::core::Result<Hooks> {
    let _ = ensure_jump_worker();
    unsafe {
        let kb = SetWindowsHookExW(WH_KEYBOARD_LL, Some(low_level_keyboard_proc), Some(hinstance), 0)?;
        let mouse = match SetWindowsHookExW(WH_MOUSE_LL, Some(low_level_mouse_proc), Some(hinstance), 0) {
            Ok(m) => m,
            Err(err) => {
                let _ = UnhookWindowsHookEx(kb);
                return Err(err);
            }
        };
        Ok(Hooks { kb, mouse })
    }
}

pub fn uninstall_hook(hooks: Hooks) {
    release_all_held();
    WORKER_STOP.store(true, Ordering::Release);
    if let Some(handle) = JUMP_WORKER.get() {
        handle.thread().unpark();
    }
    unsafe {
        let _ = UnhookWindowsHookEx(hooks.mouse);
        let _ = UnhookWindowsHookEx(hooks.kb);
    }
}

unsafe extern "system" fn low_level_mouse_proc(
    n_code: i32,
    w_param: WPARAM,
    l_param: LPARAM,
) -> LRESULT {
    if n_code < 0 || (w_param.0 as u32) != WM_MOUSEWHEEL {
        return CallNextHookEx(None, n_code, w_param, l_param);
    }

    let ms = &*(l_param.0 as *const MSLLHOOKSTRUCT);
    if (ms.flags & LLMHF_INJECTED) != 0 {
        return CallNextHookEx(None, n_code, w_param, l_param);
    }

    let enabled = with_state(|st| {
        st.bindings.scroll_to_space && !st.paused && st.settings_hwnd.is_none()
    });
    if !enabled {
        return CallNextHookEx(None, n_code, w_param, l_param);
    }

    PENDING_JUMPS.fetch_add(1, Ordering::Release);
    ensure_jump_worker().thread().unpark();
    LRESULT(1)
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
    if kb.dwExtraInfo == CAPSCLICK_EXTRA_INFO {
        return CallNextHookEx(None, n_code, w_param, l_param);
    }

    let msg = w_param.0 as u32;
    let is_down = msg == WM_KEYDOWN || msg == WM_SYSKEYDOWN;
    let is_up = msg == WM_KEYUP || msg == WM_SYSKEYUP;
    let vk = kb.vkCode;

    // Track Caps Lock toggle state directly in the LL hook (GetKeyState goes stale in background threads).
    if vk == VK_CAPITAL.0 as u32 {
        let changed = with_state_mut(|st| {
            if is_down {
                if !st.caps_key_down {
                    st.caps_key_down = true;
                    st.caps_on = !st.caps_on;
                    return true;
                }
            } else if is_up {
                st.caps_key_down = false;
            }
            false
        });
        if changed {
            let hwnd = with_state(|st| st.main_hwnd);
            if !hwnd.0.is_null() {
                let _ = PostMessageW(Some(hwnd), WM_APP_REFRESH_TRAY, WPARAM(0), LPARAM(0));
            }
        }
        return CallNextHookEx(None, n_code, w_param, l_param);
    }

    if (kb.flags.0 & LLKHF_INJECTED.0) != 0 {
        return CallNextHookEx(None, n_code, w_param, l_param);
    }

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

    // Do not intercept keys while Settings is open.
    if with_state(|st| st.settings_hwnd.is_some()) {
        return CallNextHookEx(None, n_code, w_param, l_param);
    }

    enum HookAction {
        Pass,
        SwallowOnly,
        SendAndSwallow(MOUSE_EVENT_FLAGS),
    }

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
            if !st.paused && st.caps_on {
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
