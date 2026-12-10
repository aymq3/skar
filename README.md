# Skar

A lightweight, **100% native** (zero Electron / WebView bloat) Dynamic Island-style HUD for **Windows 10/11** and **Linux** written in Rust.

Turns the top-center of your primary display into a hover-activated pill or notch HUD with spring transitions, a desktop-sampled Liquid Glass backdrop, and everyday power-user utilities.

## Features

- **Themes & Shapes**
  - **Themes**: Black, Liquid Glass, Midnight, Nord, Sakura, Pastel, and Custom. Liquid Glass has adjustable frost and tint.
  - **Shapes**: Switch anytime between **Notch** (flush with top edge) and **Floating Island** (configurable top margin).
- **Universal Media Controls + Synced Lyrics**
  - **Windows**: Native WinRT SMTC (`GlobalSystemMediaTransportControlsSessionManager`) — works with Spotify, Chrome, Edge, VLC, Foobar2000, YouTube Music, etc.
  - **Linux**: Native MPRIS2 (`playerctl` / D-Bus `org.mpris.MediaPlayer2.*`).
  - **Synced Lyrics**: Automatic LRC synced lyrics fetching via LRCLIB with local caching and real-time active line highlight.
  - **Browser playback sync**: When Windows omits playback position or duration, the optional [Skar Playback Bridge](assets/browser-extension/playback/) sends the page player's position and track length to Skar over localhost. See [Browser playback setup](#browser-playback-setup).
- **Identify Song on Windows**
  - **Use Now Playing** reads the title and artist from your player without an account. Recent songs are stored locally with their titles, artists, and music links.
  - For unknown audio, open the waveform tab's settings and use **Listen with AudD**. Enter an [AudD API token](https://docs.audd.io/) for the session or set `AUDD_API_TOKEN` before launch. This sends up to 10 seconds of playback to AudD.
- **Search Screen**
  - Open the screen-search icon, choose a display, and drag to select a region of the frozen screen. Copy or save it as a PNG, copy text with OCR, or open a QR link or copy a Wi-Fi password.
  - **Search with Google** sends the selected image to Google Lens. **Translate** opens the recognized text in Google Translate. OCR runs locally using Windows language packs or Tesseract if installed. Linux screen search requires a composited X11 desktop.
- **Downloads**
  - Skar tracks in-progress files in your Downloads folder by default. Keep the optional `assets/browser-extension/` companion if you need browser-reported totals and pause, resume, or cancel controls. The extension requires permission to manage browser downloads.
- **Interaction Feedback**
  - Settings → Behavior includes **Reduce motion** for the main HUD transitions. Windows also offers opt-in action sounds and vibration on the first connected XInput controller.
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
- **Widgets**
  - Open **Settings → Widgets & Reminders** to add, remove, or reorder dashboard cards. Skar saves your layout.
  - The default grid includes live PC stats, Calculator, Ping, and Focus Timer. Add a local or world clock, weather, to-do list, local photo, system battery, or call timer.
  - Weather uses Open-Meteo with automatic IP geolocation or a custom city and supports °C and °F. The focus timer supports work, short breaks, and long breaks.
  - Ping sends one ICMP probe about every two seconds while its card is visible. The target defaults to `1.1.1.1` and accepts an IPv4 or IPv6 address from **Widgets & Reminders**.
  - **Settings → Widgets & Reminders** includes the optional compact performance strip, focus presets, and repeating in-game reminders.
- **Coding Agents**
  - The terminal tab shows tasks that need attention, are working, or recently finished. Cards show the task title and project when the agent reports them. **Clear** removes completed cards.
- **Quick App Launchers & Taskbar/Start Menu Integration**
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

Windows release builds embed the Skar icon in `skar.exe`, which also supplies the Start Menu shortcut icon.

### Browser playback setup

Use the separate `assets/browser-extension/playback/` extension with the updated Skar executable. It reads playback position, duration, and Media Session track metadata on supported sites and sends those values only to Skar on the same computer. Skar uses the readings when the track matches its current media session.

- **Firefox**: Open `about:debugging#/runtime/this-firefox`, choose **Load Temporary Add-on**, and select `assets/browser-extension/playback/manifest.json`. Firefox unloads the temporary add-on when you restart the browser.
- **Chrome or Edge**: Open `chrome://extensions` or `edge://extensions`, enable **Developer mode**, choose **Load unpacked**, and select `assets/browser-extension/playback/`.

Reload the music tab after loading the bridge. The extension covers YouTube and YouTube Music, Spotify Web, Apple Music Web, and SoundCloud pages that expose an HTML media player and Media Session metadata.

### Configuration & Data Paths
- **Linux**: `~/.config/skar/` (config & clipboard history), `~/.cache/skar/` (lyrics & image thumbnails)
- **Windows**: `%APPDATA%\skar\`, `%LOCALAPPDATA%\skar\`
