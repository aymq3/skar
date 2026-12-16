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
2. **Follow the setup** that opens on the first start: choose where Skar sits, a theme and your tabs. On Linux it also lists missing tools. Change anything later with the sliders icon, or run setup again from **Settings → System**.
3. **Open the command palette** with <kbd>Ctrl</kbd> + <kbd>Alt</kbd> + <kbd>Space</kbd>. You can pick a different shortcut in **Settings → Command palette**.

Updating an existing installation? Quit Skar from the tray before replacing the executable. Your preferences live outside the installation folder.

### Windows and Linux at a glance

Skar works the same way on both platforms. Everything in this README is available on Windows and Linux:
- The HUD, widgets, themes, file shelf, QR Share, clipboard, downloads, notifications and agents.
- Interface sounds, controller vibration and the custom Alt+Tab switcher.
- The command palette, including the global shortcut, window and browser-tab switching, virtual desktops, speaker volume, dictation, the extra emoji picker and optional paste.

Some features use different tools on each platform:

| Feature | Windows | Linux |
| --- | --- | --- |
| Dictation | Windows voice typing | [nerd-dictation](https://github.com/ideasman42/nerd-dictation) with a VOSK model |
| More emoji and symbols | Windows emoji panel | Emote, GNOME Characters, IBus emoji, rofimoji, Smile, KCharSelect, or gucharmap |
| Controller vibration | XInput controllers | Any gamepad with force-feedback rumble |
| Browser tabs | Windows accessibility, no extension needed | The [Skar Tab Bridge](#browser-tabs-on-linux) extension |
| Custom Alt+Tab (WIP) | Replaces the Windows switcher | Your window manager must release Alt+Tab first |

On Linux, shortcuts, window switching and screen search need an **X11 (Xorg)** session. If your desktop uses Wayland and these features don't work, choose an X11 or Xorg session on your login screen.

### App language

In **Settings → General → System → App language**, select English, Spanish, Simplified Chinese, German, Japanese, French, Brazilian Portuguese, Arabic, Russian or Hindi. Changes apply immediately and are saved locally. **System default** follows your operating system at startup and falls back to English.

Translations are bundled for offline use. Some status messages and advanced controls still use English. Arabic and Hindi labels use pre-shaped text in the current left-to-right layout.

### Custom Alt+Tab (WIP)

The custom switcher is **off by default**. To try it, open **Settings → System → Alt+Tab switcher** and choose **Ring**, **Fan**, or **Flip 3D**. Select **Windows default** (**System default** on Linux) to turn it off again.

On Linux, your desktop usually owns Alt+Tab. If it does, Settings shows a warning under the style picker. Remove the Alt+Tab and Shift+Alt+Tab shortcuts in your desktop's keyboard settings and Skar takes over within a few seconds; on XFCE they are under **Window Manager → Keyboard**. Add them back to return to your desktop's switcher.

Tap **Alt+Tab** to switch quickly. Hold **Alt** to browse previews, press **Tab** or **Shift+Tab** to cycle, then release **Alt** to switch. You can also use the arrow keys, click a card, or press **Esc** to cancel. **Reduce motion** skips the transitions.

Skar takes temporary window snapshots when you switch. Minimized windows and unavailable previews show their titles. On Windows, **Ctrl+Alt+Tab** with left Alt also uses Skar so the Windows switcher doesn't stay open.

### Reaching tabs under the notch

With **Always on top** enabled, both options are available in **Settings → Opening & hiding**.

- **Hold to hide** makes Skar invisible and click-through while you hold **F8**. Choose F1–F12 or Off. The foreground app still receives the key.
- **Hide over maximized browsers** leaves a thin, click-through line while a recognized browser is active and maximized over Skar. Hover directly over the rounded bar to open it. Adjust its length (40–400 px), color, and reveal delay (0.1–2 seconds, default 0.5). Clicking or dragging restarts the delay. Pin expanded overrides automatic hiding.

Browser detection uses executable names on Windows and window classes on Linux/X11. Native Wayland windows may be unavailable to X11.

Use **Settings → General → Tabs** to show or hide any of the nine HUD tabs, including Clipboard and Recording.

## Command palette

Start typing to search, or choose a category to browse. Use <kbd>↑</kbd> and <kbd>↓</kbd> to move through results, <kbd>Enter</kbd> to run an action, and <kbd>Esc</kbd> to go back.

![Skar’s command palette with Applications selected above Files, Windows, Virtual desktops, Clipboard and Snippets](https://raw.githubusercontent.com/aymq3/skar/main/assets/screenshots/commands.png)

| Try this | What happens |
| --- | --- |
| `18 km/h to m/s` | See `5 m/s` as you type. Press Enter to copy it and optionally save it to calculator history. |
| `Files` | Filter by file type. Use **Ctrl+Space** to preview text or images and **Ctrl+O** to open the containing folder. |
| `Clipboard` | Search saved clips without showing their contents in the main search results. |
| `Snippets` | Expand saved text with `{date}`, `{time}`, and `{query}` placeholders. |
| `volume 35` | Set speaker volume to 35%. |
| `Windows` | Find an open window on the current virtual desktop and switch to it. |

Use **Ctrl+P** to pin a result or **Ctrl+E** to give it custom search keywords. Open **Settings → Command palette** to change the shortcut, result density, folder depth, clipboard retention, and enabled sources.

Browser-tab switching, local AI chat, and script commands are **off by default**. On Windows, tab switching uses Windows accessibility support. On Linux it needs the [Skar Tab Bridge](#browser-tabs-on-linux) extension. Chat requires a running Ollama server and an installed model. Scripts run with your user privileges, so only enable scripts you trust.

<details>
<summary><strong>Full command guide</strong>: all shortcuts, quicklinks, emoji, dictation, scripts and the <code>skar dmenu</code> line picker</summary>

### Everyday use

| Shortcut | Action |
| --- | --- |
| ↑ / ↓ and Enter | Choose and run a result |
| Page Up / Page Down | Move a page at a time |
| Esc | Back out of a view or close the palette |
| Backspace in an empty search box | Go back to all categories |
| Tab | Move between buttons, or between file types in Files |
| Ctrl+, | Open Command Palette settings |
| Ctrl+P or right-click | Pin or unpin a supported result |
| Ctrl+E | Assign search keywords to a supported result |
| Ctrl+Space | Preview a selected local file |
| Ctrl+O | Open its containing folder |
| Ctrl+C with an empty search box | Copy the selected file path |

Try typing `sqrt(81) + 2^3`, `18 km/h to m/s`, `32 f to c`, or `volume 35`. Press Enter on a calculation to copy it. Skar can remember the last 50 copied calculations. Open Calculator to search them. Angles are in radians. The calculator supports arithmetic, percentages, powers, common functions, and a small set of length, speed, mass, time, and temperature conversions.

### Personalize the palette

Open **Settings → Command palette**.

- **General** controls the shortcut, result count, spacing, focus behavior, fuzzy matching, decimal precision, volume increments, file search, optional paste, and local model. If another program owns the shortcut, select a different one.
- **Sources** controls which categories appear. Turning off Clipboard hides that category. To stop new capture, turn on **Pause history** in **Settings → Files & clipboard**. The retention limit applies to unpinned items when a new clip arrives. Palette pins and keywords are saved separately from the Clipboard tab’s retention pins.
- **Custom commands** lets you create and edit snippets, web links, and script entries.

#### Search and switch

**Applications** searches saved shortcuts and installed apps including Start Menu shortcuts on Windows, and desktop entries (including Flatpak and Snap) on Linux. Some Store apps do not create shortcuts. **Windows** focuses a window on the current desktop. **Virtual desktops** moves left or right.

**Browser tabs** is off by default. Once enabled, open that category to list your tabs, then select one to switch to it. On Windows, Skar reads tab names from the accessibility interfaces of supported Firefox and Chromium windows, so no extension is needed; availability depends on which controls the browser exposes. On Linux, load the **Skar Tab Bridge** extension from `browser-extension/tabs/` (see [Browser tabs on Linux](#browser-tabs-on-linux)).

**Files** scans filenames on a background thread when the palette opens. Choose a folder or leave it blank for Desktop, Documents and Downloads. Each scan stops at 25,000 files. Dotted names, symlinks and common build directories are skipped. Search matches names. Filter the Files view by type. Ctrl+Space reads metadata, a short text excerpt or a supported image thumbnail. Opening a file uses its normal desktop action, which can run programs. Only open files you trust.

**Fonts** lists installed font files and opens the system preview. **Audio** supports volume changes, speaker mute, a target volume from 0 to 100, mic mute and media playback. On Linux, volume uses `wpctl` or `pactl`.

#### Text, emoji and quicklinks

Search **Emoji** by keyword. The built-in list is curated. **More emoji and symbols** opens the Windows picker, or on Linux the first installed picker (Emote, GNOME Characters, IBus emoji, rofimoji, Smile, KCharSelect or gucharmap). **Dictation** invokes Windows voice typing, or [nerd-dictation](https://github.com/ideasman42/nerd-dictation) on Linux, which types into the palette and stops after three seconds of silence. Windows manages speech recognition and permissions. Select the dictated result to copy it.

Create a snippet such as `Meeting with {query} on {date} at {time}`. Open Snippets, type the argument and choose the snippet. Expansion happens in the palette. With optional paste enabled, Skar also tries to paste a copied snippet, emoji, clip or dictation into the previously focused window when opened with the global shortcut. On Linux this uses `xdotool`. If focus cannot be restored, use the clipboard.

Use an HTTP or HTTPS template such as `https://www.google.com/search?q={query}` for quicklinks. Query text is URL-encoded. Dynamic links appear below matches. They open only when selected.

#### Optional local tools

- **Local AI chat** uses Ollama at `127.0.0.1:11434`. Start Ollama separately, choose an installed local model in **General** (the refresh button finds them) and optionally add instructions. Type in the chat view or choose Ask local AI below search results. The conversation stays in memory until cleared or Skar exits. Skar does not install models.
- **Script commands** runs commands with your user privileges. Enable it only for scripts you trust. Enter an absolute file path or configure a trusted directory. Discovery looks at `.py`, `.js`, `.sh` and `.ps1` files, plus any other executable file on Linux. It recognizes `@vicinae.schemaVersion 1` and `@vicinae.title` in leading comments, and equivalent Raycast tags. Python, Node and Windows PowerShell scripts use an installed interpreter. On Linux, other scripts run directly, so make them executable. The palette displays up to 32,768 output characters after completion. Closing the palette does not terminate a running script. Other directives, extension stores and React extensions are not supported.
- **Line picker** reads one option per line from standard input and prints the chosen line. It runs without starting the HUD services. For example, pipe text into `skar dmenu -p "Choose an item"`. Use `skar --commands` when starting the full app to request the palette on launch.

Configuration, keywords, custom entries and calculation history are saved in Skar’s existing JSON configuration. Do not store passwords or secrets there. The palette uses Skar’s existing clipboard storage.

</details>

## Inside the HUD

Open **Settings → Widgets** to choose and arrange your cards. The layout below pairs a focus timer with a to-do list, system stats, and weather in the **Nord** theme.

![Nord dashboard with CPU and GPU graphs, a running focus timer, Lisbon weather and a to-do list](https://raw.githubusercontent.com/aymq3/skar/main/assets/screenshots/widgets.png)

Switch themes in **Settings → Appearance**. Choose Black, Liquid Glass, Midnight, Nord, Sakura, Pastel, or Custom. Under **Position & size**, put Skar at the top, bottom, a side or a corner, and choose one monitor, the one with your pointer, or all of them at once. On the sides the collapsed bar turns upright.

<details>
<summary><strong>Explore all HUD tools and shortcuts</strong></summary>

| Feature | What you can do |
| --- | --- |
| Media | Control playback, follow synced lyrics, and see album art. While music plays, the collapsed notch shows a visualizer driven by the real sound, and can show the lyrics a few words at a time (**Settings → Collapsed bar → Playing text**). |
| Controls | Show a volume and brightness pop-up in the HUD (optionally hiding the system one on Windows and Xfce), adjust both, switch audio outputs, toggle Wi-Fi, Bluetooth, Do Not Disturb, mic mute, keep awake, screen off, and dark mode, and view connected Bluetooth device batteries. |
| File shelf | Drag files onto the HUD to keep them in the shelf or send them to your phone. Start QR Share to transfer files between your computer and phone over a local network. |
| Recording | Record the whole screen with system sound and, if you turn it on, the microphone. Windows release builds include FFmpeg. Linux needs `ffmpeg` and an X11 session. Recordings are saved in Videos/Recordings unless you choose another folder in **Settings → Capture & recording**. On Windows, WASAPI captures the default output and optional default microphone. Allow desktop microphone access in Windows privacy settings to record your voice. |
| Screen search | Press **Print Screen** (record any key or combination in **Settings → Capture & recording**) or open from the HUD/tray to select part of a display, annotate (pen, arrow, rectangle, text), copy (**Ctrl+C** / **Enter**), save (**Ctrl+S**), extract text, decode a QR code, translate text, or search by image. |
| Widgets | Arrange clocks, a calendar, weather, system stats, disks, network, ping, battery, timers, a calculator, a photo, or a to-do list. Click the clock for a month view. Add ICS calendars and world clock cities in **Settings → Widgets**. |
| Clipboard | Filter text, links, images, and file lists. Pin items to retain them across restarts. |
| Downloads | Track files in Downloads. Add the optional browser bridge for transfer totals and pause, resume, and cancel controls. |
| Notifications and agents | Review desktop alerts, silence all Skar banners (including urgent alerts and reminders) with Do Not Disturb, and see which coding agents are open, working, done or waiting for you. Connect Claude Code, Codex, Grok Build (formerly Cursor), OpenCode, Copilot CLI, Gemini CLI or Antigravity in **Settings → AI agents** for instant updates. |
| Microphone | Toggle mute with **Ctrl+Alt+M**, the HUD's mic button, or the tray menu. Record another shortcut in **Settings → Controls**. If another app already uses it (XFCE uses Ctrl+Alt+M for Find Cursor), Skar tells you in Notifications. |

You can also set the ping target, focus intervals, and repeating reminders in **Widgets & Reminders**.

</details>

## Optional integrations

### Browser playback setup

If your player reports a missing duration or a stuck timer, install the optional **Playback Bridge**. It passes matching track metadata and timing to Skar on the same computer. If you loaded an older copy, reload it once so it uses its new local port.

- **Chrome or Edge** — Open `chrome://extensions` or `edge://extensions`, enable Developer mode, choose **Load unpacked**, and select `browser-extension/playback/`.
- **Firefox** — Open `about:debugging#/runtime/this-firefox`, choose **Load Temporary Add-on**, and select `browser-extension/playback/manifest.json`. Firefox removes temporary add-ons when it restarts.

Reload the player tab. Supported sites include YouTube, YouTube Music, Spotify Web, Apple Music Web, and SoundCloud when they expose the required player metadata.

### Browser tabs on Linux

To list and switch browser tabs from the palette on Linux, load the **Skar Tab Bridge** from `browser-extension/tabs/` the same way. It asks to read your tabs and talks only to Skar on this computer. Then enable **Browser tabs** in **Settings → Command palette** and open that category.

The separate **Downloads Bridge** lives one level up in `browser-extension/` and requests permission to manage downloads. All three extensions are included in the ZIP and tarball. In a source checkout, look under [assets/browser-extension](https://github.com/aymq3/skar/tree/main/assets/browser-extension).

### Windows desktop support

The Windows portable EXE and ZIP include a recording-only [FFmpeg](https://ffmpeg.org/) executable with x264. On first use Skar extracts the helper and license files under `%LOCALAPPDATA%\skar\ffmpeg`. No separate installation, internet access or PATH change is required. FFmpeg runs as a separate process under GPL v2 or later. Download `Skar-FFmpeg-source.tar` from the same release for the corresponding sources and build instructions.

Wi-Fi names, Bluetooth batteries and notifications depend on Windows privacy settings, device drivers and package permissions. Windows may deny notification access to an unpackaged build. Clicking a notification launches its registered app. Skar uses priority hints and explicit urgent titles when the listener omits the original toast priority.

The output picker uses the undocumented Windows PolicyConfig interface. GPU load and dedicated memory use NVIDIA telemetry where available and Windows GPU counters otherwise. CPU temperature requires a CPU sensor exposed by Windows, LibreHardwareMonitor or OpenHardwareMonitor.

### Linux desktop support

Linux integrations depend on the desktop session. Media uses MPRIS, audio uses PipeWire or PulseAudio, and global shortcuts, window switching, and paste need X11. Screen search requires a composited X11 desktop. Depending on your setup, install:

| Package or tool | Used for |
| --- | --- |
| `playerctl` | Media controls |
| `parec` (in `pulseaudio-utils`) | Music visualizer |
| `ffmpeg` | Screen recording |
| `wpctl` (PipeWire) or `pactl` (PulseAudio) | Speaker volume and microphone mute |
| `pw-play`, `paplay`, or `aplay` | Interface sounds |
| `xclip` | Copied files in the clipboard history |
| `xdotool` | **Paste into previous app**, dictation typing, and the App Menu action |
| `nerd-dictation` | Dictation in the command palette |
| GNOME Characters or Emote (package or Flatpak) | **More emoji and symbols** |
| `wmctrl` | **Always on top** and Show Desktop |
| Tesseract | Reading text from screenshots (OCR) in screen search |

On Debian or Ubuntu: `sudo apt install playerctl pulseaudio-utils xclip xdotool wmctrl tesseract-ocr`.

## Data and privacy

| Platform | Settings and clipboard history | Cache |
| --- | --- | --- |
| Windows | `%APPDATA%\skar\` | `%LOCALAPPDATA%\skar\` |
| Linux | `~/.config/skar/` | `~/.cache/skar/` |

- Skar saves settings, custom commands, and clipboard history locally. Avoid storing secrets in snippets. Pause clipboard capture in **Settings → Files & clipboard**.
- **Settings → System → Report a problem** makes a zip with Skar's log, basic system details and your settings with personal values removed, and opens its folder. Nothing is sent anywhere.
- QR Share uses a token-protected local HTTP link. Share it only on a trusted network and stop sharing when finished.
- Lyrics use LRCLIB. Weather uses Open-Meteo with a custom city or IP-based location. The ping widget contacts its configured target while visible.
- OCR runs locally. **Search with Google** sends the selected image to Google Lens. **Translate** opens the recognized text in Google Translate.

## Build from source

Skar is written in Rust with egui and eframe. Use stable Rust. On Windows, install the MSVC C++ build tools and Windows SDK. For Linux packages, see the [CI dependency list](https://github.com/aymq3/skar/blob/main/.github/workflows/ci.yml).

```sh
git clone https://github.com/aymq3/skar.git
cd skar
cargo build --release --locked
cargo test --locked
```

To reproduce the Windows release with FFmpeg, run `bash scripts/build-ffmpeg-windows.sh target/ffmpeg` from Ubuntu or WSL in this checkout with the tools listed in [the notice](scripts/FFmpeg-NOTICE.txt). In Windows PowerShell set `$env:SKAR_FFMPEG_BUNDLE = "target/ffmpeg/ffmpeg.zip"` before the Cargo build. Development builds without that variable use FFmpeg from PATH.

Run `target/release/skar.exe` on Windows or `target/release/skar` on Linux. To install with login startup enabled, run `.\scripts\install-windows.ps1 -Autostart` in PowerShell or `bash scripts/install-linux.sh --autostart` on Linux.

---

<p align="center">
  <a href="https://github.com/aymq3/skar/releases/latest">Download Skar</a> &nbsp;·&nbsp;
  <a href="#command-palette">Command guide</a> &nbsp;·&nbsp;
  <a href="https://github.com/aymq3/skar/blob/main/LICENSE">MIT license</a>
</p>
