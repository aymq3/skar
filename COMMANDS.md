# Skar Command Palette

Press **Ctrl+Alt+Space** on Windows or Linux (X11), or click the magnifier in Skar’s Launcher tab. The palette follows the active Skar theme. It opens on demand and does not replace any part of the desktop.

## Everyday use

| Shortcut | Action |
| --- | --- |
| ↑ / ↓ and Enter | Choose and run a result |
| Esc | Back out of a view or close the palette |
| Ctrl+, | Open Command Palette settings |
| Ctrl+P or right-click | Pin or unpin a supported result |
| Ctrl+E | Assign search keywords to a supported result |
| Ctrl+Space | Preview a selected local file |
| Ctrl+O | Open its containing folder |
| Ctrl+C with an empty search box | Copy the selected file path |

Try typing `sqrt(81) + 2^3`, `18 km/h to m/s`, `32 f to c`, or `volume 35`. Press Enter on a calculation to copy it. Skar can remember the last 50 copied calculations. Open Calculator to search them. Angles are in radians. The calculator supports arithmetic, percentages, powers, common functions, and a small set of length, speed, mass, time, and temperature conversions.

## Personalize the palette

Open **Settings → Command Palette**.

- **General** controls the shortcut, result count, spacing, focus behavior, fuzzy matching, decimal precision, volume increments, file search, clipboard capture, optional paste, and local model. If another program owns the shortcut, select a different one.
- **Sources** controls which categories appear. Turning off Clipboard hides that category. Use **Pause clipboard history** to stop new capture in Skar’s existing clipboard watcher. The retention limit applies to unpinned items when a new clip arrives. Palette pins and keywords are saved separately from the Clipboard tab’s retention pins.
- **Custom commands** lets you create and edit snippets, web links, and script entries. Use the Launcher tab for additional application commands.

### Search and switch

**Applications** combines the existing Launcher list with installed apps: Start Menu shortcuts on Windows, and desktop entries (including Flatpak and Snap) on Linux. Some Store apps do not create shortcuts. **Windows** focuses a window on the current desktop. **Virtual desktops** moves left or right.

**Browser tabs** is off by default. Once enabled, open that category to list your tabs, then select one to switch to it. On Windows, Skar reads tab names from the accessibility interfaces of supported Firefox and Chromium windows, so no extension is needed; availability depends on which controls the browser exposes. On Linux, load the **Skar Tab Bridge** extension from `browser-extension/tabs/` (see the README).

**Files** scans filenames on a background thread when the palette opens. Choose a folder or leave it blank for Desktop, Documents and Downloads. Each scan stops at 25,000 files. Dotted names, symlinks and common build directories are skipped. Search matches names. Filter the Files view by type. Ctrl+Space reads metadata, a short text excerpt or a supported image thumbnail. Opening a file uses its normal desktop action, which can run programs. Only open files you trust.

**Fonts** lists installed font files and opens the system preview. **Audio** supports volume changes, speaker mute, a target volume from 0 to 100, mic mute and media playback. On Linux, volume uses `wpctl` or `pactl`.

### Text, emoji and quicklinks

Search **Emoji** by keyword. The built-in list is curated. **More emoji and symbols** opens the Windows picker, or on Linux the first installed picker (Emote, GNOME Characters, IBus emoji, rofimoji, Smile, KCharSelect or gucharmap). **Dictation** invokes Windows voice typing, or [nerd-dictation](https://github.com/ideasman42/nerd-dictation) on Linux, which types into the palette and stops after three seconds of silence. Windows manages speech recognition and permissions. Select the dictated result to copy it.

Create a snippet such as `Meeting with {query} on {date} at {time}`. Open Snippets, type the argument and choose the snippet. Expansion happens in the palette. With optional paste enabled, Skar also tries to paste copied text into the previously focused window when opened with the global shortcut. On Linux this uses `xdotool`. If focus cannot be restored, use the clipboard.

Use an HTTP or HTTPS template such as `https://www.google.com/search?q={query}` for quicklinks. Query text is URL-encoded. Dynamic links appear below matches. They open only when selected.

### Optional local tools

- **Local AI chat** uses Ollama at `127.0.0.1:11434`. Start Ollama separately, choose an installed local model and optionally add instructions. Type in the chat view or choose Ask local AI below search results. The conversation stays in memory until cleared or Skar exits. Skar does not install models.
- **Script commands** runs commands with your user privileges. Enable it only for scripts you trust. Enter an absolute file path or configure a trusted directory. Discovery recognizes `@vicinae.schemaVersion 1` and `@vicinae.title` in leading comments, and equivalent Raycast tags. Python, Node and Windows PowerShell scripts use an installed interpreter. On Linux, other scripts run directly, so make them executable. The palette displays up to 32,768 output characters after completion. Closing the palette does not terminate a running script. Other directives, extension stores and React extensions are not supported.
- **Line picker** reads one option per line from standard input and prints the chosen line. It runs without starting the HUD services. For example, pipe text into `skar dmenu -p "Choose an item"`. Use `skar --commands` when starting the full app to request the palette on launch.

Configuration, keywords, custom entries and calculation history are saved in Skar’s existing JSON configuration. Do not store passwords or secrets there. The palette uses Skar’s existing clipboard storage.
