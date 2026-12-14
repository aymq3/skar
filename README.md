<p align="center">
  <img src="https://raw.githubusercontent.com/aymq3/skar/main/assets/icons/skar.png" width="64" alt="">
</p>

<h1 align="center">Skar</h1>

<p align="center">
  <strong>A desktop HUD and command palette for Windows and Linux.</strong><br>
  Hover to control your music. Type to launch an app. Arrange your favorite widgets.
</p>

<p align="center">
  <a href="https://github.com/aymq3/skar/releases/latest"><strong>Download Skar</strong></a> &nbsp;·&nbsp;
  <a href="#get-started">Get started</a> &nbsp;·&nbsp;
  <a href="#command-palette">Commands</a> &nbsp;·&nbsp;
  <a href="#inside-the-hud">Widgets &amp; tools</a> &nbsp;·&nbsp;
  <a href="#build-from-source">Build from source</a>
</p>

<p align="center">
  <img src="https://raw.githubusercontent.com/aymq3/skar/main/assets/screenshots/now-playing.png" width="100%" alt="Skar’s compact music bar above the expanded player with album art, playback controls and synced lyrics">
  <br>
  <sub>Now playing · Compact and expanded views of the same track. Screenshots use sample data.</sub>
</p>

## Get started

Choose a package from the [latest release](https://github.com/aymq3/skar/releases/latest). All builds target x86-64.

| Platform | Package | How to run |
| --- | --- | --- |
| Windows 10 or 11 | [Portable EXE](https://github.com/aymq3/skar/releases/latest/download/Skar-Windows-x86_64.exe) | Run the executable directly. |
| Windows 10 or 11 | [ZIP bundle](https://github.com/aymq3/skar/releases/latest/download/Skar-Windows-x86_64.zip) | Extract the archive. Run `skar.exe` or use `.\install-windows.ps1` in PowerShell to install a Start menu shortcut. |
| Linux | [AppImage](https://github.com/aymq3/skar/releases/latest/download/Skar-Linux-x86_64.AppImage) | Make the file executable with `chmod +x` and run it. |
| Debian or Ubuntu | [Debian package](https://github.com/aymq3/skar/releases/latest/download/Skar-Linux-x86_64.deb) | Run `sudo apt install ./Skar-Linux-x86_64.deb`. |
| Linux | [Tarball](https://github.com/aymq3/skar/releases/latest/download/Skar-Linux-x86_64.tar.gz) | Extract it, then run `./skar` or `bash install-linux.sh`. |

1. **Hover over the top center of your primary display** to expand Skar. Use the pin to keep it open.
2. **Open Settings** with the sliders icon. Pick a theme, switch between a notch and a floating island, and hide tabs you don’t use.
3. **Open the command palette** with <kbd>Ctrl</kbd> + <kbd>Alt</kbd> + <kbd>Space</kbd> on Windows or the magnifier in the Launcher tab on either platform.

Updating an existing installation? Quit Skar from the tray before replacing the executable. Your preferences live outside the installation folder.

### Custom Alt+Tab on Windows (WIP)

The custom switcher is **off by default**. To try it, open **Settings → Behavior → Alt+Tab (WIP)** and choose **Ring**, **Fan**, or **Flip 3D**. Select **Windows default** to turn it off again.

Tap **Alt+Tab** to switch quickly. Hold **Alt** to browse previews, press **Tab** or **Shift+Tab** to cycle, then release **Alt** to switch. You can also use the arrow keys, click a card, or press **Esc** to cancel. **Reduce motion** skips the transitions.

Skar takes temporary window snapshots when you switch. Minimized windows and unavailable previews show their titles. **Ctrl+Alt+Tab** with left Alt also uses Skar so the Windows switcher doesn't stay open.

### Reaching tabs under the notch

With **Always on top** enabled, both options are available in **Settings → Behavior**.

- **Hold to hide** makes Skar invisible and click-through while you hold **F8**. Choose F1–F12 or Off. The foreground app still receives the key.
- **Hide over maximized browsers** leaves a thin, click-through line while a recognized browser is active and maximized over Skar. Hover directly over the rounded bar to open it. Adjust its length (40–400 px), color, and reveal delay (0.1–2 seconds, default 0.5) in Behavior. Clicking or dragging restarts the delay. Pin expanded overrides automatic hiding.

Browser detection uses executable names on Windows and window classes on Linux/X11. Native Wayland windows may be unavailable to X11.

## Command palette

Start typing to search, or choose a category to browse. Use <kbd>↑</kbd> and <kbd>↓</kbd> to move through results, <kbd>Enter</kbd> to run an action, and <kbd>Esc</kbd> to go back.

![Skar’s command palette with Applications selected above Files, Windows, Virtual desktops, Clipboard and Snippets](https://raw.githubusercontent.com/aymq3/skar/main/assets/screenshots/commands.png)

| Try this | What happens |
| --- | --- |
| `18 km/h to m/s` | See `5 m/s` as you type. Press Enter to copy it and optionally save it to calculator history. |
| `Files` | Filter by file type. Use **Ctrl+Space** to preview text or images and **Ctrl+O** to open the containing folder. |
| `Clipboard` | Search saved clips without showing their contents in the main search results. |
| `Snippets` | Expand saved text with `{date}`, `{time}`, and `{query}` placeholders. |
| `volume 35` | Set Windows speaker volume to 35%. |
| `Windows` | Find an open window on the current Windows desktop and switch to it. |

Use **Ctrl+P** to pin a result or **Ctrl+E** to give it custom search keywords. Open **Settings → Command Palette** to change the shortcut, result density, folder depth, clipboard retention, and enabled sources.

Browser-tab switching, local AI chat, and script commands are **off by default**. Tab switching depends on Windows accessibility support. Chat requires a running Ollama server and an installed model. Scripts run with your user privileges, so only enable scripts you trust.

See the [command guide](COMMANDS.md) for quicklinks, emoji, font browsing, Windows dictation, virtual desktops, scripts, and the `skar dmenu` line picker.

## Inside the HUD

Open **Settings → Widgets & Reminders** to choose and arrange your cards. The layout below pairs a focus timer with a to-do list, system stats, and weather in the **Nord** theme.

![Nord dashboard with CPU and GPU graphs, a running focus timer, Lisbon weather and a to-do list](https://raw.githubusercontent.com/aymq3/skar/main/assets/screenshots/widgets.png)

Switch themes in **Settings → Appearance**. Choose Black, Liquid Glass, Midnight, Nord, Sakura, Pastel, or Custom. Under **Behavior**, adjust hover expansion and reduced motion.

<details>
<summary><strong>Explore all HUD tools and shortcuts</strong></summary>

| Feature | What you can do |
| --- | --- |
| Media | Control playback, follow synced lyrics, and see album art. On Windows, identify a track from player metadata or opt into AudD recognition. |
| File shelf | Drop files onto the collapsed HUD. Start QR Share to transfer files between your computer and phone over a local network. |
| Screen search | Select part of a display, save a PNG, extract text, decode a QR code, translate text, or search by image. |
| Widgets | Arrange clocks, weather, system stats, ping, battery, focus and call timers, a calculator, a photo, or a to-do list. |
| Clipboard | Filter text, links, images, and file lists. Pin items to retain them across restarts. |
| Downloads | Track files in Downloads. Add the optional browser bridge for transfer totals and pause, resume, and cancel controls. |
| Notifications and agents | Review desktop alerts, enable Do Not Disturb, and see which coding tasks need attention. |
| Microphone | Toggle mute with **Ctrl+Alt+M** on Windows or supported Linux X11 sessions. |

You can also set the ping target, focus intervals, and repeating reminders in **Widgets & Reminders**.

</details>

## Optional integrations

### Browser playback setup

If the Windows media session reports a missing duration or a stuck timer, install the optional **Playback Bridge**. It passes matching track metadata and timing to Skar on the same computer.

- **Chrome or Edge** — Open `chrome://extensions` or `edge://extensions`, enable Developer mode, choose **Load unpacked**, and select `browser-extension/playback/`.
- **Firefox** — Open `about:debugging#/runtime/this-firefox`, choose **Load Temporary Add-on**, and select `browser-extension/playback/manifest.json`. Firefox removes temporary add-ons when it restarts.

Reload the player tab. Supported sites include YouTube, YouTube Music, Spotify Web, Apple Music Web, and SoundCloud when they expose the required player metadata.

The separate **Downloads Bridge** lives one level up in `browser-extension/` and requests permission to manage downloads. Both extensions are included in the ZIP and tarball. In a source checkout, look under [assets/browser-extension](https://github.com/aymq3/skar/tree/main/assets/browser-extension).

### Linux desktop support

Linux integrations depend on the desktop session. Media uses MPRIS, microphone control uses PipeWire or PulseAudio, and some shortcuts need X11. Screen search requires a composited X11 desktop. Depending on your setup, install `playerctl`, `wpctl` or `pactl`, `xclip`, `xdotool`, `wmctrl`, and Tesseract for OCR.

## Data and privacy

| Platform | Settings and clipboard history | Cache |
| --- | --- | --- |
| Windows | `%APPDATA%\skar\` | `%LOCALAPPDATA%\skar\` |
| Linux | `~/.config/skar/` | `~/.cache/skar/` |

- Skar saves settings, custom commands, and clipboard history locally. Avoid storing secrets in snippets. Pause clipboard capture in **Settings → Command Palette → General**.
- QR Share uses a token-protected local HTTP link. Share it only on a trusted network and stop sharing when finished.
- Lyrics use LRCLIB. Weather uses Open-Meteo with a custom city or IP-based location. The ping widget contacts its configured target while visible.
- OCR runs locally. **Search with Google** sends the selected image to Google Lens. **Translate** opens the recognized text in Google Translate.
- **Listen with AudD** sends up to 10 seconds of playback for recognition. Supply an [AudD token](https://docs.audd.io/) for the session or set `AUDD_API_TOKEN` before starting Skar.

## Build from source

Skar is written in Rust with egui and eframe. Use stable Rust. On Windows, install the MSVC C++ build tools and Windows SDK. For Linux packages, see the [CI dependency list](https://github.com/aymq3/skar/blob/main/.github/workflows/ci.yml).

```sh
git clone https://github.com/aymq3/skar.git
cd skar
cargo build --release --locked
cargo test --locked
```

Run `target/release/skar.exe` on Windows or `target/release/skar` on Linux. To install with login startup enabled, run `.\scripts\install-windows.ps1 -Autostart` in PowerShell or `bash scripts/install-linux.sh --autostart` on Linux.

---

<p align="center">
  <a href="https://github.com/aymq3/skar/releases/latest">Download Skar</a> &nbsp;·&nbsp;
  <a href="COMMANDS.md">Command guide</a> &nbsp;·&nbsp;
  <a href="https://github.com/aymq3/skar/blob/main/LICENSE">MIT license</a>
</p>
