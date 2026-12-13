use std::cell::RefCell;

use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Input::KeyboardAndMouse::{GetKeyState, VK_CAPITAL};

use crate::config::{load_config, KeyBindings};

pub const WM_APP_TRAY: u32 = 0x8000 + 1;
pub const WM_APP_REFRESH_TRAY: u32 = 0x8000 + 2;
pub const WM_APP_KEY_CAPTURED: u32 = 0x8000 + 3;
pub const WM_APP_EXIT: u32 = 0x8000 + 4;

pub struct AppState {
    pub bindings: KeyBindings,
    pub paused: bool,
    pub caps_on: bool,
    pub caps_key_down: bool,
    pub held: [bool; 3],
    pub capturing_slot: Option<usize>,
    pub suppress_up_vk: Option<u32>,
    pub main_hwnd: HWND,
    pub settings_hwnd: Option<HWND>,
}

impl AppState {
    fn new() -> Self {
        let initial_caps = unsafe { (GetKeyState(VK_CAPITAL.0 as i32) & 1) != 0 };
        Self {
            bindings: load_config(),
            paused: false,
            caps_on: initial_caps,
            caps_key_down: false,
            held: [false; 3],
            capturing_slot: None,
            suppress_up_vk: None,
            main_hwnd: HWND::default(),
            settings_hwnd: None,
        }
    }
}

thread_local! {
    static STATE: RefCell<AppState> = RefCell::new(AppState::new());
}

pub fn with_state<R>(f: impl FnOnce(&AppState) -> R) -> R {
    STATE.with(|s| f(&s.borrow()))
}

pub fn with_state_mut<R>(f: impl FnOnce(&mut AppState) -> R) -> R {
    STATE.with(|s| f(&mut s.borrow_mut()))
}
