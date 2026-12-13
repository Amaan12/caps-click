# CapsClick

Ultra-lightweight Windows system-tray utility written in pure Win32 Rust (~1.5–3 MB RAM, ~146 KB `.exe`) that turns keyboard keys into **Left / Middle / Right** mouse clicks whenever **Caps Lock is ON**.

Built for trackpad-first workflows (Blender, CAD, Photoshop, Premiere, browsing): keep your right hand gliding smoothly on the trackpad while your left hand clicks and drags effortlessly without trackpad click friction.

---

## Install (Windows 10/11)

Run in PowerShell:

```powershell
irm https://raw.githubusercontent.com/Amaan12/caps-click/main/install.ps1 | iex
```

This downloads `caps-click.exe` from the latest GitHub Release to `%LOCALAPPDATA%\CapsClick\`, adds it to startup, and launches it in the system tray.

To uninstall:

```powershell
& ([scriptblock]::Create((irm https://raw.githubusercontent.com/Amaan12/caps-click/main/install.ps1))) -Uninstall
```

---

## Controls

- **Caps Lock OFF:** Normal keyboard (`Shift + S/D/F` for capitals, `Ctrl+S/D/F`, Blender `Shift+D/S`, etc.).
- **Caps Lock ON:**
  - `S` → **Left Click** (hold to drag)
  - `D` → **Middle Click** (hold to orbit/pan in Blender/CAD)
  - `F` → **Right Click**
  - Your keyboard's **Caps Lock LED** and the **tray icon color** (green = active, gray = standby, amber = paused) show the current state.

Right-click the tray icon (or double-click it) to:
- Rebind any of the three keys in **Settings...**
- Toggle **Scroll tick sends Space input (global)** in **Settings...** — intercepts vertical mouse wheel ticks (`WM_MOUSEWHEEL`) and sends a `Space` key press instead of scrolling (useful for browser/FPS games like Krunker where wheel-jump triggers background scrolling). Works independently of Caps Lock (and respects **Pause**).
- Toggle **Run at Startup**
- **Pause / Resume**
- **Exit**

Key bindings and settings (`scroll_to_space`) are saved in `%APPDATA%\CapsClick\config.ini`.

---

## Recommended Windows Touchpad Setting

Windows Precision Touchpads pause cursor movement briefly while non-modifier keys are pressed (*Accidental Activation Prevention*). For smooth dragging while holding `S`/`D`/`F`:

**Settings → Bluetooth & devices → Touchpad → Taps → Touchpad sensitivity → Most sensitive**

---

## Build from Source

```powershell
cargo build --release
```

Output binary: `target\release\caps-click.exe`.
