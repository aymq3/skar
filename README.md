# Skar

A lightweight, **100% native** (zero Electron / WebView bloat) Dynamic Island-style HUD for **Windows 10/11** and **Linux** written in Rust.

Turns the top-center of your primary display into a hover-activated pill or notch HUD with smooth spring morphing, OS-native blur/compositing, and everyday power-user utilities.

## Features

- **4 Themes & 2 Shapes**
  - **Themes**: `Black` (OLED jet black), `Liquid Glass` (specular refractive glass + OS backdrop blur), `Acrylic` (frosted translucent matte + Windows DWM Acrylic / Linux compositor blur), and `Pastel` (`Lavender`, `Peach`, `Mint`, `Sky` palettes).
  - **Shapes**: Switch anytime between **Notch** (flush with top edge) and **Floating Island** (configurable top margin).
- **Universal Media Controls + Synced Lyrics**
  - **Windows**: Native WinRT SMTC (`GlobalSystemMediaTransportControlsSessionManager`) — works with Spotify, Chrome, Edge, VLC, Foobar2000, YouTube Music, etc.
  - **Linux**: Native MPRIS2 (`playerctl` / D-Bus `org.mpris.MediaPlayer2.*`).
  - **Synced Lyrics**: Automatic LRC synced lyrics fetching via LRCLIB with local caching and real-time active line highlight.
- **Drag-and-Drop File Shelf + Zero-App Local Wi-Fi QR Transfers**
  - Drag files directly onto the HUD (even while collapsed — it auto-expands to the Shelf!).
  - Click **Start QR Share** to spin up a private, token-protected local HTTP server on your Wi-Fi LAN and render a scannable QR code right inside the HUD.
  - Scan with any iOS or Android camera (no app required) to download shelf files **or** upload photos/files from your phone back to your PC.
- **Pinned Clipboard History (Text, Links, Images, and Files)**
  - Tracks text, clickable URLs, images (with inline thumbnail previews + re-copy), and copied file lists (`CF_HDROP` on Windows, `text/uri-list` on Linux).
  - Pin favorites, search/filter by type, and persist across restarts.
- **Global Mic Mute (`Ctrl+Alt+M`) + Call Timer**
  - **Windows**: Native `RegisterHotKey` + Core Audio (`IAudioEndpointVolume::SetMute`).
  - **Linux**: Native X11 `XGrabKey` + PipeWire (`wpctl`) / PulseAudio (`pactl`).
  - Built-in Call Timer with live compact pill indicator.
- **Consolidated Notifications**
  - **Windows**: WinRT `UserNotificationListener` toast feed.
  - **Linux**: D-Bus `org.freedesktop.Notifications` monitor.
  - Unified Dynamic Island toast banners + Do Not Disturb mode.
- **Fullscreen-Compatible FPS / CPU / GPU / RAM Performance Strip + In-Game Reminders**
  - Live telemetry cards with sparklines, optional compact top-center **Performance Strip**, topmost overlay flags (`WS_EX_TOPMOST | WS_EX_TOOLWINDOW` on Windows, `_NET_WM_STATE_ABOVE` / `_NET_WM_WINDOW_TYPE_DOCK` on Linux).
  - Configurable repeating **In-Game Reminders** (Hydrate, Posture, 20-20-20 eye break, or custom) that show non-focus-stealing overlay banners.
- **Weather, Focus Timer, Quick App Launchers & Taskbar/Start Menu Integration**
  - **Weather**: Zero-API-key Open-Meteo weather with automatic IP geolocation or custom city + °C/°F toggle.
  - **Focus Timer**: Pomodoro Work / Short Break / Long Break with circular progress ring in both expanded & compact views.
  - **Quick App Launchers**: Customizable app grid + 1-click **Start Menu / Show Desktop / Task Manager / System Settings / Lock Screen** controls.
  - **System Tray & Autostart**: Native Win32 tray (`Shell_NotifyIconW`) on Windows, StatusNotifierItem (`ksni`) on Linux, plus 1-click Start Menu / `.desktop` App Menu shortcut & login autostart installer.

## Building & Installing

### Linux
```bash
# Optional runtime utilities for full Linux desktop integration:
# playerctl (or D-Bus MPRIS2), wpctl/pactl, xclip, xdotool, wmctrl
./scripts/install-linux.sh           # builds release binary + installs App Menu entry
./scripts/install-linux.sh --autostart
```

### Windows 10/11
```powershell
# Requires Rust toolchain (rustup / MSVC Build Tools)
.\scripts\build-windows.ps1
.\scripts\install-windows.ps1 -Autostart
```

### Configuration & Data Paths
- **Linux**: `~/.config/skar/` (config & clipboard history), `~/.cache/skar/` (lyrics & image thumbnails)
- **Windows**: `%APPDATA%\skar\`, `%LOCALAPPDATA%\skar\`
