use std::fs;
use std::path::PathBuf;

/// Virtual-key codes for Left, Middle, and Right mouse button emulation, plus extra options.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KeyBindings {
    pub left: u32,
    pub middle: u32,
    pub right: u32,
    pub scroll_to_space: bool,
}

impl Default for KeyBindings {
    fn default() -> Self {
        Self {
            left: 0x53,   // 'S'
            middle: 0x44, // 'D'
            right: 0x46,  // 'F'
            scroll_to_space: false,
        }
    }
}

impl KeyBindings {
    pub fn as_array(&self) -> [u32; 3] {
        [self.left, self.middle, self.right]
    }

    /// Assigns `vk` to `slot` (0=Left, 1=Middle, 2=Right), swapping if already used in another slot.
    pub fn set_slot(&mut self, slot: usize, vk: u32) {
        let mut arr = self.as_array();
        if let Some(existing) = arr.iter().position(|&k| k == vk) {
            if existing != slot {
                arr.swap(existing, slot);
            }
        } else {
            arr[slot] = vk;
        }
        self.left = arr[0];
        self.middle = arr[1];
        self.right = arr[2];
    }
}

fn config_path() -> Option<PathBuf> {
    std::env::var_os("APPDATA").map(|dir| PathBuf::from(dir).join("CapsClick").join("config.ini"))
}

pub fn load_config() -> KeyBindings {
    let mut cfg = KeyBindings::default();
    let Some(path) = config_path() else {
        return cfg;
    };
    let Ok(contents) = fs::read_to_string(path) else {
        return cfg;
    };

    for line in contents.lines() {
        let Some((k, v)) = line.split_once('=') else {
            continue;
        };
        let key = k.trim();
        let val = v.trim();
        if key == "scroll_to_space" {
            cfg.scroll_to_space = matches!(val.to_ascii_lowercase().as_str(), "1" | "true" | "yes");
            continue;
        }
        let parsed = if let Some(hex) = val.strip_prefix("0x").or_else(|| val.strip_prefix("0X")) {
            u32::from_str_radix(hex, 16).ok()
        } else {
            val.parse::<u32>().ok()
        };
        if let Some(vk) = parsed.filter(|&code| code > 0 && code < 256) {
            match key {
                "left" => cfg.left = vk,
                "middle" => cfg.middle = vk,
                "right" => cfg.right = vk,
                _ => {}
            }
        }
    }
    cfg
}

pub fn save_config(cfg: &KeyBindings) {
    let Some(path) = config_path() else {
        return;
    };
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let body = format!(
        "# CapsClick configuration (Win32 Virtual-Key codes)\r\nleft=0x{:02X}\r\nmiddle=0x{:02X}\r\nright=0x{:02X}\r\nscroll_to_space={}\r\n",
        cfg.left, cfg.middle, cfg.right, cfg.scroll_to_space
    );
    let _ = fs::write(path, body);
}

/// Human-readable label for a Win32 virtual-key code.
pub fn vk_label(vk: u32) -> String {
    match vk {
        0x08 => "Backspace".into(),
        0x09 => "Tab".into(),
        0x0D => "Enter".into(),
        0x10 | 0xA0 | 0xA1 => "Shift".into(),
        0x11 | 0xA2 | 0xA3 => "Ctrl".into(),
        0x12 | 0xA4 | 0xA5 => "Alt".into(),
        0x13 => "Pause".into(),
        0x14 => "CapsLock".into(),
        0x1B => "Esc".into(),
        0x20 => "Space".into(),
        0x21 => "PageUp".into(),
        0x22 => "PageDown".into(),
        0x23 => "End".into(),
        0x24 => "Home".into(),
        0x25 => "Left".into(),
        0x26 => "Up".into(),
        0x27 => "Right".into(),
        0x28 => "Down".into(),
        0x2D => "Insert".into(),
        0x2E => "Delete".into(),
        0x30..=0x39 => ((vk as u8) as char).to_string(),
        0x41..=0x5A => ((vk as u8) as char).to_string(),
        0x60..=0x69 => format!("Num{}", vk - 0x60),
        0x70..=0x87 => format!("F{}", vk - 0x6F),
        0x91 => "ScrollLock".into(),
        0xBA => ";".into(),
        0xBB => "=".into(),
        0xBC => ",".into(),
        0xBD => "-".into(),
        0xBE => ".".into(),
        0xBF => "/".into(),
        0xC0 => "`".into(),
        0xDB => "[".into(),
        0xDC => "\\".into(),
        0xDD => "]".into(),
        0xDE => "'".into(),
        _ => format!("Key(0x{vk:02X})"),
    }
}
