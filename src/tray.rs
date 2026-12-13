use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{HWND, LPARAM, POINT, WPARAM};
use windows::Win32::Graphics::Gdi::{CreateBitmap, DeleteObject};
use windows::Win32::UI::Shell::{
    Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY,
    NOTIFYICONDATAW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreateIconIndirect, CreatePopupMenu, DestroyIcon, DestroyMenu, GetCursorPos,
    LoadIconW, PostMessageW, SetForegroundWindow, TrackPopupMenu, HICON, HMENU, ICONINFO,
    IDI_APPLICATION, MENU_ITEM_FLAGS, MF_CHECKED, MF_SEPARATOR, MF_STRING, MF_UNCHECKED,
    TPM_BOTTOMALIGN, TPM_LEFTALIGN, TPM_NONOTIFY, TPM_RETURNCMD, TPM_RIGHTBUTTON, WM_NULL,
};

use crate::config::vk_label;
use crate::hook::is_caps_lock_on;
use crate::startup::is_startup_enabled;
use crate::state::{with_state, WM_APP_TRAY};

pub const IDM_SETTINGS: usize = 1001;
pub const IDM_STARTUP: usize = 1002;
pub const IDM_PAUSE: usize = 1003;
pub const IDM_EXIT: usize = 1004;
pub const IDM_SYNC_CAPS: usize = 1005;

#[derive(Clone, Copy, PartialEq, Eq)]
enum TrayVisual {
    Off,
    Active,
    Paused,
}

pub struct TrayManager {
    hwnd: HWND,
    icon_off: HICON,
    icon_active: HICON,
    icon_paused: HICON,
    added: bool,
}

impl TrayManager {
    pub fn new(hwnd: HWND) -> Self {
        let icon_off = create_badge_icon(0xFF64_748B, 0xFF1E_293B);
        let icon_active = create_badge_icon(0xFF22_C55E, 0xFF05_2E16);
        let icon_paused = create_badge_icon(0xFFF5_9E0B, 0xFF45_1A03);

        let mut mgr = Self {
            hwnd,
            icon_off,
            icon_active,
            icon_paused,
            added: false,
        };
        mgr.ensure_added();
        mgr
    }

    pub fn ensure_added(&mut self) {
        let nid = self.build_nid();
        unsafe {
            self.added = Shell_NotifyIconW(NIM_ADD, &nid).as_bool();
        }
    }

    pub fn refresh(&mut self) {
        if !self.added {
            self.ensure_added();
            return;
        }
        let nid = self.build_nid();
        unsafe {
            let _ = Shell_NotifyIconW(NIM_MODIFY, &nid);
        }
    }

    pub fn remove(&mut self) {
        if self.added {
            let mut nid = NOTIFYICONDATAW::default();
            nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
            nid.hWnd = self.hwnd;
            nid.uID = 1;
            unsafe {
                let _ = Shell_NotifyIconW(NIM_DELETE, &nid);
            }
            self.added = false;
        }
    }

    fn current_visual_and_tip(&self) -> (TrayVisual, String) {
        let (paused, bindings) = with_state(|st| (st.paused, st.bindings));
        let caps = is_caps_lock_on();
        let keys = format!(
            "{}/{}/{}",
            vk_label(bindings.left),
            vk_label(bindings.middle),
            vk_label(bindings.right)
        );

        let scroll_suffix = if bindings.scroll_to_space {
            " + Scroll->Space"
        } else {
            ""
        };

        if paused {
            (TrayVisual::Paused, format!("CapsClick (Paused) - {keys}{scroll_suffix}"))
        } else if caps {
            (
                TrayVisual::Active,
                format!("CapsClick: ON ({keys} -> L/M/R){scroll_suffix}"),
            )
        } else {
            (
                TrayVisual::Off,
                format!("CapsClick: Standby (Caps OFF) - {keys}{scroll_suffix}"),
            )
        }
    }

    fn build_nid(&self) -> NOTIFYICONDATAW {
        let (visual, tip) = self.current_visual_and_tip();
        let hicon = match visual {
            TrayVisual::Active => self.icon_active,
            TrayVisual::Paused => self.icon_paused,
            TrayVisual::Off => self.icon_off,
        };

        let mut nid = NOTIFYICONDATAW::default();
        nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
        nid.hWnd = self.hwnd;
        nid.uID = 1;
        nid.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
        nid.uCallbackMessage = WM_APP_TRAY;
        nid.hIcon = hicon;

        let utf16: Vec<u16> = tip.encode_utf16().take(127).collect();
        for (dst, &src) in nid.szTip.iter_mut().zip(utf16.iter()) {
            *dst = src;
        }
        nid
    }
}

impl Drop for TrayManager {
    fn drop(&mut self) {
        self.remove();
        unsafe {
            if !self.icon_off.0.is_null() {
                let _ = DestroyIcon(self.icon_off);
            }
            if !self.icon_active.0.is_null() {
                let _ = DestroyIcon(self.icon_active);
            }
            if !self.icon_paused.0.is_null() {
                let _ = DestroyIcon(self.icon_paused);
            }
        }
    }
}

pub fn show_context_menu(hwnd: HWND) -> Option<usize> {
    let (paused, bindings) = with_state(|st| (st.paused, st.bindings));
    let caps = is_caps_lock_on();
    let startup = is_startup_enabled();

    let scroll_suffix = if bindings.scroll_to_space {
        " | Scroll->Space: ON"
    } else {
        ""
    };

    let status_text = if paused {
        format!("Status: Paused{scroll_suffix}")
    } else if caps {
        format!(
            "Click Mode: ON ({} / {} / {}){scroll_suffix} [Flip Sync]",
            vk_label(bindings.left),
            vk_label(bindings.middle),
            vk_label(bindings.right)
        )
    } else {
        format!(
            "Click Mode: OFF ({} / {} / {}){scroll_suffix} [Flip Sync]",
            vk_label(bindings.left),
            vk_label(bindings.middle),
            vk_label(bindings.right)
        )
    };

    unsafe {
        let Ok(hmenu) = CreatePopupMenu() else {
            return None;
        };

        append_str(hmenu, MF_STRING, IDM_SYNC_CAPS, &status_text);
        let _ = AppendMenuW(hmenu, MF_SEPARATOR, 0, None);
        let _ = AppendMenuW(hmenu, MF_STRING, IDM_SETTINGS, w!("Settings..."));

        let startup_flags = if startup {
            MF_STRING | MF_CHECKED
        } else {
            MF_STRING | MF_UNCHECKED
        };
        let _ = AppendMenuW(hmenu, startup_flags, IDM_STARTUP, w!("Run at Startup"));

        let pause_flags = if paused {
            MF_STRING | MF_CHECKED
        } else {
            MF_STRING | MF_UNCHECKED
        };
        let _ = AppendMenuW(hmenu, pause_flags, IDM_PAUSE, w!("Pause"));

        let _ = AppendMenuW(hmenu, MF_SEPARATOR, 0, None);
        let _ = AppendMenuW(hmenu, MF_STRING, IDM_EXIT, w!("Exit"));

        let mut selected = None;
        let mut pt = POINT::default();
        if GetCursorPos(&mut pt).is_ok() {
            let _ = SetForegroundWindow(hwnd);
            let res = TrackPopupMenu(
                hmenu,
                TPM_LEFTALIGN | TPM_BOTTOMALIGN | TPM_RIGHTBUTTON | TPM_RETURNCMD | TPM_NONOTIFY,
                pt.x,
                pt.y,
                Some(0),
                hwnd,
                None,
            );
            let _ = PostMessageW(Some(hwnd), WM_NULL, WPARAM(0), LPARAM(0));
            if res.0 > 0 {
                selected = Some(res.0 as usize);
            }
        }

        let _ = DestroyMenu(hmenu);
        selected
    }
}

unsafe fn append_str(hmenu: HMENU, flags: MENU_ITEM_FLAGS, id: usize, text: &str) {
    let wide: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
    let _ = AppendMenuW(hmenu, flags, id, PCWSTR(wide.as_ptr()));
}

/// Generates a clean 16x16 32-bit ARGB badge icon in memory (no external .ico file required).
fn create_badge_icon(fill_argb: u32, border_argb: u32) -> HICON {
    const SIZE: i32 = 16;
    let mut pixels = [0u32; (SIZE * SIZE) as usize];

    for y in 0..SIZE {
        for x in 0..SIZE {
            // Rounded 14x14 square centered in 16x16.
            let in_box = (1..=14).contains(&x) && (1..=14).contains(&y);
            let corner = (x == 1 || x == 14) && (y == 1 || y == 14);
            if !in_box || corner {
                continue;
            }
            let is_border = x == 1 || x == 14 || y == 1 || y == 14;
            let idx = (y * SIZE + x) as usize;
            if is_border {
                pixels[idx] = border_argb;
            } else if (5..=10).contains(&x) && (5..=10).contains(&y) {
                // Inner white/bright center dot
                pixels[idx] = 0xFFFA_FAFC;
            } else {
                pixels[idx] = fill_argb;
            }
        }
    }

    let and_mask = [0u8; 32]; // 16x16 1bpp mask (16*16/8 = 32 bytes; alpha channel controls transparency)

    unsafe {
        let hbm_color = CreateBitmap(SIZE, SIZE, 1, 32, Some(pixels.as_ptr().cast()));
        let hbm_mask = CreateBitmap(SIZE, SIZE, 1, 1, Some(and_mask.as_ptr().cast()));
        let info = ICONINFO {
            fIcon: true.into(),
            xHotspot: 0,
            yHotspot: 0,
            hbmMask: hbm_mask,
            hbmColor: hbm_color,
        };
        let icon = CreateIconIndirect(&info).unwrap_or_else(|_| {
            LoadIconW(None, IDI_APPLICATION).unwrap_or_default()
        });
        let _ = DeleteObject(hbm_color.into());
        let _ = DeleteObject(hbm_mask.into());
        icon
    }
}
