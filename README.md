# CapsClick

Ultra-lightweight Windows system-tray utility written in pure Win32 Rust (~1.5–3 MB RAM, sub-500 KB `.exe`) that turns keyboard keys into **Left / Middle / Right** mouse clicks whenever **Caps Lock is ON**.

Designed for trackpad-first workflows (Blender, CAD, Photoshop, Premiere, browsing): keep your right hand gliding smoothly on the trackpad while your left hand clicks and drags effortlessly without trackpad click friction.

---

## Default Controls

- **Caps Lock OFF:** Normal keyboard (type capital `S`/`D`/`F` with `Shift`, use `Ctrl+S`/`Ctrl+D`/`Ctrl+F`, Blender `Shift+D`/`Shift+S`, etc.).
- **Caps Lock ON:**
  - `S` → **Left Click** (hold to drag)
  - `D` → **Middle Click** (hold to orbit/pan in Blender/CAD)
  - `F` → **Right Click**
  - Your keyboard's **Caps Lock LED** and the **tray icon color** (green = active, gray = standby, amber = paused) show the current state.

Right-click the tray icon (or double-click it) to:
- Rebind any of the three keys in **Settings...**
- Toggle **Run at Startup**
- **Pause / Resume**
- **Exit**

Bindings are saved in `%APPDATA%\CapsClick\config.ini`.

---

## Setup on Any New Windows PC (Zero Build Tools Needed)

1. Push this repo to GitHub.
2. Run the **Build & Release** GitHub Action (or push a tag like `v0.1.0`) so `caps-click.exe` is attached to GitHub Releases.
3. On any new Windows 10/11 PC, run:

```powershell
irm https://raw.githubusercontent.com/Amaan12/caps-click/main/install.ps1 | iex
```

*(Or to pass a fork/custom repo dynamically, run `& ([scriptblock]::Create((irm https://raw.githubusercontent.com/Amaan12/caps-click/main/install.ps1))) -Repo "Amaan12/caps-click"`.)*

To uninstall:

```powershell
& ([scriptblock]::Create((irm https://raw.githubusercontent.com/Amaan12/caps-click/main/install.ps1))) -Uninstall
```

---

## Recommended Windows Touchpad Setting

Windows Precision Touchpads pause cursor movement briefly while non-modifier keys are pressed (*Accidental Activation Prevention*). For smooth dragging while holding `S`/`D`/`F`:

**Settings → Bluetooth & devices → Touchpad → Taps → Touchpad sensitivity → Most sensitive**

---

## Building Locally (Optional)

If you have Rust + MSVC Build Tools installed:

```powershell
cargo build --release
```

Output binary: `target\release\caps-click.exe`.
