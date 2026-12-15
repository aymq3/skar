# Skar design rules

Read this before adding or changing anything a user can see. Skar is a small desktop HUD, a command palette and a Settings window, written in Rust with egui, for Linux (X11) and Windows.

## The idea

1. **Quiet.** Icons with tooltips. Text only where an icon can't say it.
2. **One look.** Use the shared widgets and theme colours. If it can't be built from them, improve the shared widget instead of making a one-off.
3. **Neat in the small things.** Same edges, same gaps, related things grouped, unrelated things separated.
4. **Light.** It runs all day on weak laptops.
5. **Same on Windows and Linux.** Anything missing on one goes in `WINDOWS-GAPS.md`.

## Building blocks

| Need | Use | Where |
| --- | --- | --- |
| Colours | `ThemePalette` (HUD, palette), `SettingsPalette` (Settings) | `src/theme.rs`, `settings_window/layout.rs` |
| Text | `rich_medium`, `rich_semibold`, `font_medium`, `font_semibold` | `src/theme.rs` |
| Icon | `Icon` with `paint_icon` | `src/hud/icons.rs` |
| Icon button | `icon_btn` | `src/hud/widgets.rs` |
| Text button | `pill_button` | `src/hud/widgets.rs` |
| On/off | `ios_switch` | `src/hud/widgets.rs` |
| Pick one of a few | `segmented_control` | `src/hud/widgets.rs` |
| Text field | `sleek_input` | `src/hud/widgets.rs` |
| Card | `glass_card` | `src/hud/widgets.rs` |
| HUD tab | `icon_tab` | `src/hud/widgets.rs` |
| Settings page | `page_header`, `group`, `Group::row`, `toggle`, `slider`, `note` | `settings_window/layout.rs` |

## Icons

- **Lucide only**, from the bundled `assets/fonts/lucide.ttf`. Add the code to `Icon::glyph()` and the icon to the test in `icons.rs`. Never draw icons by hand or use emoji as icons.
- One icon, one meaning, everywhere. Look for an existing one first.
- Every icon button has a tooltip. If it has a shortcut, the tooltip shows it, as in "Pin (Ctrl+P)". Don't print shortcuts beside the button.
- Off or idle icons use `text_secondary`; on uses `accent`.

## Colour

- Never hard-code a colour for text, surfaces or state. Take it from the palette so all seven themes work.
- `accent` means selected or active. `danger`, `warning` and `success` are only for those meanings.
- A selected row is a soft fill with a 3 px accent bar at its left edge, never a solid accent block. Grey text on it uses `text_on_selection()`.
- Thin lines use `hairline()`. Don't use `from_white_alpha` or a faint `from_rgba_unmultiplied` white: they come out mid grey.
- A window with nothing blurred behind it uses `ThemePalette::standalone()`, or Liquid Glass is unreadable.
- Never show state by colour alone. Change the icon or the tooltip too.

## Type

Inter for text, JetBrains Mono for code and raw values.

| Use | Size |
| --- | --- |
| Page title in Settings | 20 semibold |
| Row title | 13 medium |
| Body and control text | 11.5–12.5 |
| Descriptions and group titles | 11.5, `text_secondary` |
| Small labels in HUD cards | 9.5–10.5, nothing important |

- Long text ends in "…" on one line. Show the full text in a tooltip.
- Show the home folder as `~`.

## Spacing and shape

- Space in steps of 4: 4 inside a group, 8 between controls, 12 around a panel, 14–16 between sections.
- Everything in a panel shares the same left and right edge.
- Things that act together sit together. Between groups put a 1 px, 14 px high `hairline()` with 7 px on each side. Never run unrelated items together in one line.
- Corner radius: cards and groups 10–11, text buttons 8–10, fields 8, keycaps 5, small hover fills 4–6. An inner corner is never rounder than the one around it.
- Anything clickable is at least 24 px (`widgets::hit_area` does this without drawing it bigger).
- At most one main button per view, on the right.

## Each surface

**Collapsed bar:** only what is useful at a glance. Nothing that changes its size all the time. It must also work upright on the sides (`compact_vertical.rs`) and in the copies on other monitors (`mirrors.rs`).

**HUD tabs:** 432 px wide. The header is full when all ten tabs are on, so another button means removing one. A new tab needs an entry in `HudTab` and `EnabledTabs`, a switch in Settings and a place in setup.

**Widgets:** cards 98 px high with 8 px gaps, two rows. One main number or action per card. They can be reordered and hidden.

**Command palette:**
- Rows have an icon, a name and one grey line under it. Apps show what they do, files show their path.
- Footer: result count and ↑ ↓ keycaps on the left; icon groups, then the Enter button on the right. New actions join an icon group.
- The panel shrinks to its content, and the search field never moves.
- Esc goes back one step, then closes. Everything works without a mouse.

**Settings:**
- Each setting lives on one page only, as a row inside a `group`. Title in plain words, description only if the title isn't enough.
- Changes apply at once. There is no Save button. Sliders get a reset button.
- Every row needs an entry in `settings_window/search.rs`; a test checks it.
- Hide what can't work on this system, or say why in one short line. Never show a switch that does nothing.

**Screen capture:** a small icon toolbar attached to the selection, with no text labels.

## Words

- Short, plain sentences in sentence case. Say what happens, not how it works.
- Errors say what went wrong and what to do: "Ollama isn't running. Start it and try again."
- Empty lists say so in one line, with the next step if there is one.
- New text in the HUD header, Settings navigation, setup and help goes in `locales/en.yml` and is used through `t!`.

## Motion

- Short and useful: about 0.14 s for moving highlights, egui's default for hover. Pressed buttons shrink slightly; the shared widgets do this already.
- Respect `config.reduce_motion`: jump to the end state.
- No endless animation, spinners included. Show a still icon with "Thinking…".

## Keyboard and access

- Tab reaches every control in order, with a visible focus ring (`paint_focus_ring`).
- Custom-drawn buttons set `widget_info` so screen readers can name them.
- Never take focus from the app the user is typing in, unless they opened a Skar window.

## Performance

- Repaint only when something changed. Finished background work calls `request_repaint_of(ViewportId::ROOT)`.
- Slow work (files, network, other programs) never runs on the UI thread.
- A service stops or slows down when nobody can see its result. Prefer system events to polling.

## Rules that prevent known bugs

- **Never call `state.lock()` in drawing code that already holds the state.** The app freezes. Pass the locked state in.
- The HUD window never changes size: it's a fixed canvas, and the shape inside it grows. `set_window_clip` lets clicks through the rest. Geometry lives in `placement.rs`.
- A box painted behind a `TextEdit` must not share its id, or the field can't be typed in. `sleek_input` handles this.
- Ctrl+C arrives as `egui::Event::Copy`, not as a key press.
- The visualizer shows real sound or stays flat. Never fake it. Call `spectrum::levels()` only while drawing the bars.
- Helper programs that keep running must end with Skar (`PR_SET_PDEATHSIG` on Linux).
- Never log or report anything personal: no names, paths, links or text the user wrote.
- Features that need an outside tool are listed in `services/dependencies.rs` and explain what to install.
- Risky, experimental or online features start switched off.

## Before calling it done

- [ ] Built from the shared widgets, with Lucide icons and tooltips
- [ ] Edges line up and groups are separated, checked in a screenshot
- [ ] Looks right in Black, Liquid Glass and Pastel (light), and with very long and empty content
- [ ] Works by keyboard alone and with Reduce motion on
- [ ] No extra CPU while idle
- [ ] In Settings search, if it has a setting
- [ ] Works on Windows too, or is listed in `WINDOWS-GAPS.md`
- [ ] `cargo clippy --all-targets --locked -- -D warnings` and `cargo test --locked` pass
