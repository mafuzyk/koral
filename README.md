<div align="center">

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/brand/koral-mark-inverse.svg" />
  <img src="assets/brand/koral-mark.svg" width="185" alt="koral halftone sea coral mark" />
</picture>

<h1>koral</h1>

<p><strong>A shell-agnostic Linux terminal emulator (Wayland &amp; X11) with native <a href="https://github.com/mafuzyk/sharky-shell">sharky</a> support.</strong></p>

<p>
  Foldable command blocks, output reuse (`koral @-1` / `@err`), native block diffs, clickable status minimap, smart auto-fold, native tabs and split panes, 25 built-in themes, Kitty graphics, and scrollable live Settings — rendered on the GPU with <code>wgpu</code>.
</p>

<p>
  <a href="https://github.com/mafuzyk/koral/releases"><img src="https://img.shields.io/github/v/release/mafuzyk/koral?style=flat-square&color=35B8C5&labelColor=09202d" alt="Release" /></a>
  <a href="https://github.com/mafuzyk/koral/actions/workflows/release.yml"><img src="https://img.shields.io/github/actions/workflow/status/mafuzyk/koral/release.yml?style=flat-square&color=8CCFA8&labelColor=09202d&label=release" alt="Release workflow" /></a>
  <a href="https://aur.archlinux.org/packages/koral-bin"><img src="https://img.shields.io/aur/version/koral-bin?style=flat-square&color=35B8C5&labelColor=09202d&label=AUR" alt="AUR" /></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-GPL--3.0--only-7ea4b3?style=flat-square&labelColor=09202d" alt="License" /></a>
</p>

<img src="assets/screenshots/hero-koral.png" width="900" alt="koral terminal showing folded sharky commands, inline image rendering, splits, search bar, and clickable file paths" />

<p><em>Foldable command blocks, inline Kitty graphics, split panes, block-scoped search, and clickable file paths (v2.0.0-alpha.1)</em></p>

</div>

---

<h2 align="center">Installation</h2>

```sh
# Arch Linux stable (AUR)
paru -S koral-bin

# Arch Linux 2.0 alpha / nightly (packaging/aur/koral-bin-nightly/PKGBUILD)
paru -S koral-bin-nightly

# NixOS / Nix flakes
nix run github:mafuzyk/koral

# Prebuilt Linux x86_64 tarball (latest stable)
curl -fsSLO https://github.com/mafuzyk/koral/releases/latest/download/koral-x86_64-linux.tar.gz
# For the v2.0.0-alpha.6 Linux prerelease, use this download instead:
# curl -fsSLO https://github.com/mafuzyk/koral/releases/download/v2.0.0-alpha.6/koral-x86_64-linux.tar.gz
tar -xzf koral-x86_64-linux.tar.gz
install -Dm755 koral ~/.local/bin/koral
```

> [!NOTE]
> `koral` targets Linux on Wayland and X11 (`x86_64`), with `--class` setting both Wayland `app_id` and X11 `WM_CLASS`. Any POSIX/interactive shell works out of the box, with native support for `sharky` and standard OSC 133/7 prompt marks.

### Windows native preview

Download the portable ZIP or per-user MSI from the
[2.0.0-alpha.5 prerelease](https://github.com/mafuzyk/koral/releases/tag/v2.0.0-alpha.5).
The [2.0.0-alpha.6 prerelease](https://github.com/mafuzyk/koral/releases/tag/v2.0.0-alpha.6)
ships Linux binaries only.
For the portable ZIP, extract the whole archive and open `koral-gui.exe`.
This preview is a native x86-64 Windows build with ConPTY and the shared
GPU renderer. No WSL, MSYS2 or Sharky installation is required.

For Kitty graphics on Windows, prepare the pinned Microsoft ConPTY runtime
beside the binaries; the tested in-box ConPTY discards APC graphics bytes.
The verified preview packaging includes this runtime and its license.

Build from a Windows terminal with the Rust MSVC toolchain and Windows SDK:

~~~powershell
cargo build --release --locked --target x86_64-pc-windows-msvc --features windows-gui --bins
.\scripts\prepare-conpty.ps1 -OutputDir target/x86_64-pc-windows-msvc/release/conpty
.\target\x86_64-pc-windows-msvc\release\koral-gui.exe
~~~

Use `koral-gui.exe` for desktop launches and `koral.exe` for CLI commands,
including `ctl`, output reuse and `diff-blocks`. PowerShell 7 is preferred
when available, Windows PowerShell is the fallback, and CMD works as a
regular terminal without automatic structured command marks. The
`KORAL_SHELL` environment variable or `shell` configuration selects a shell.
PowerShell integration is session-scoped and uses PSReadLine; turn it off
with `shell_integration off` if it conflicts with a custom Enter binding.
Koral does not edit personal shell profiles.

- Config: `%APPDATA%\koral\koral.conf`; cache, logs and saved sessions:
  `%LOCALAPPDATA%\koral`. Native title bar and Consolas are default on Windows.
- Windows initializes DX12 DirectComposition first, then attempts the DX12
  HWND swapchain on initialization failure before normal wgpu backend selection.
  Explicit backend and presentation overrides are respected. An opaque swapchain
  preserves the background colour but cannot provide desktop transparency.
  On fatal window or graphics initialization errors, the desktop launcher
  displays an error dialog with the log path and exits with a nonzero status.
  Startup checks include reported device loss during surface configuration;
  runtime device recovery is not implied.
  DirectComposition enables premultiplied window alpha. For diagnostics, set `WGPU_BACKEND=dx12` or `vulkan` and
  `KORAL_PRESENT_LOG=1` in the launching process. The optional
  `WGPU_DX12_PRESENTATION_SYSTEM=Hwnd` override uses an opaque swapchain.
  Vulkan and OpenGL presentation on the tested Windows AMD driver did not
  produce visible test pixels, including in a minimal independent wgpu probe.
  Successful initialization does not prove visible presentation; other drivers,
  real automatic recovery and multi-GPU configurations need validation.
- IPC: local Named Pipes, same SID/session/integrity level, no remote
  connections. `KORAL_SOCKET` identifies the instance; use `--socket` to
  target a specific instance. The Windows framing is not a Unix socket.
- Text and image clipboard operations share Koral's consent policy; PRIMARY
  selection is local to Koral on Windows and does not initialize the system
  clipboard. Native clipboard errors are surfaced to the user. File links reveal the target in
  Explorer instead of executing its association. Matugen remains Linux-only.
- Notifications from the active focused pane are suppressed. With
  `notifications ask`, background requests signal window attention, wait
  up to 60 seconds for the operator, and give up to 15 seconds after first
  focus to confirm with Ctrl+Shift+Enter or deny with Esc. Neither changing
  focus again nor a later request extends the deadline. Clipboard consent
  keeps its independent three-second window. The existing notification
  default remains `allow`; choose `deny` to disable delivery.
- Preview packaging, verified local workflows, profiling and limitations:
  see [Windows preview validation](docs/WINDOWS_PREVIEW_VALIDATION.md).
  Windows builds use the multi-resolution official icon and version metadata
  embedded in both EXEs.
  The MSI uses the same icon for application and shortcut metadata.
  The ZIP and MSI are unsigned preview packages.
- See the [compatibility matrix](docs/COMPATIBILITY.md) for the distinction
  between implemented features, tested transport, virtual displays and
  outstanding physical desktop and release certification gates.
- Input admission is bounded in Koral's Windows FIFO; an accepted IPC request
  is not a receipt of child consumption. ConPTY can buffer input downstream.
  The writer now closes admissions and reports asynchronous transport errors
  even when its last message was already handed to the intermediate pipe.
  Large concurrent senders must not assume that admission bounds the console's
  total memory usage.

<details>
<summary>Nix flake outputs, building from source, and optional runtime dependencies</summary>

### Nix flake

`koral-bin` is the `default` package (`nix run .` or `nix build .#`); build directly from source with:

```sh
nix build .#koral
```

Both outputs wrap `koral` with `libnotify`, `xdg-utils`, `fontconfig`, `libxkbcommon`, `wayland`, `vulkan-loader`, and `libGL`.

### Build from source

Requires Rust >= 1.88 (`edition = 2024`):

```sh
cargo build --release --locked
./target/release/koral
```

### Runtime & optional dependencies

- **Default font:** `IosevkaTerm Nerd Font Mono` (missing or proportional fonts fall back automatically to a fixed-width system font via `fontconfig`, and the Settings tab reports the fallback).
- **Desktop notifications (`OSC 777` / `OSC 9`):** `libnotify`.
- **Opening clicked links and file paths:** `xdg-utils` (`xdg-open`).
- **Command-block integration:** works with [`sharky`](https://github.com/mafuzyk/sharky-shell) (`sharky-shell-bin` / `sharky-shell-git`) or any shell emitting `OSC 133` / `OSC 7`.

</details>

---

<h2 align="center">Benches</h2>

Historical results collected on 2026-11-22 with an earlier version of
[`scripts/bench.sh`](scripts/bench.sh): Linux 7.2.15-zen1, Wayland session on
Hyprland 0.57.1, AMD Ryzen 5 5600GT with Radeon Vega graphics, 1920x1080 @
60 Hz. The old harness did not isolate configuration consistently or prove
that injected keys reached the PTY. These figures are not evidence of clean
cross-terminal performance or input latency.

For new runs, `--config NONE` uses an empty XDG config directory for each
run and passes kitty's explicit `--config NONE` flag. Version reporting and
measurements use the same resolved executable. A latency sample is invalid
unless the process inside the PTY confirms the expected input. This method
measures synthetic input to frame capture, not physical input-to-photon latency.
The payload is a freshly generated 100,000,000-byte base64 file.
The script refuses to start on the real desktop session; use an isolated
virtual monitor (for example `WAYLAND_DISPLAY=wayland-koral-bench`) or pass
`--allow-real-desktop` deliberately. The JSON report records the effective
`wayland_display` and `display` targets under `environment.system`.

The suite was previously exercised with
`scripts/bench.sh --terminals koral,ghostty,alacritty,kitty --runs 5 --config NONE --json /tmp/bench.json`.
The table below contains **historical 1.2.1 data with mixed provenance**: `kitty 0.50.0` was
measured on 2026-11-22 in a preliminary run while `koral 1.2.1` comes from an older
release baseline and was **not** re-measured alongside it.

| Benchmark | kitty `0.50.0` (historical, 2026-11-22) | koral `1.2.1` (historical, mixed provenance) |
| --- | ---: | ---: |
| Cold launch-to-shell | 283 ms (3-run median) | 143 ms |
| 100 MB `cat` to PTY | 5 ms (shell-side clock) | 1,684 ms |
| Peak RSS (`VmHWM`) | 134,400 KiB / 131.25 MiB | 240 MiB |
| Colored TUI frame throughput | 426.04 frames/s | not measured |
| Historical synthetic-key figure (unverified) | 153.433 ms (one sample per run) | not measured |

<details>
<summary>Reproduce & raw 3-run observations</summary>

```sh
scripts/bench.sh --terminals koral,ghostty,alacritty,kitty --runs 5 --config NONE --json /tmp/bench.json
```

Kitty `0.50.0 created by Kovid Goyal`, three consecutive runs from
`/tmp/bench-baseline-current.json` (launch ms, cat ms, VmHWM KiB, TUI frames/s,
latency p50 ms):

- `356`, `4`, `134400`, `411.00`, `140.873`
- `283`, `5`, `134120`, `427.89`, `153.433`
- `270`, `6`, `134560`, `426.04`, `161.049`
- medians: `283 ms`, `5 ms`, `134400 KiB`, `426.04 fps`, `153.433 ms`

The `cat` figure is measured by `date +%s%N` inside the spawned shell, so it
excludes terminal rendering that continues after the producer finishes; treat
it as producer time, not end-to-end scroll completion. Latency p50/p99 above
come from one synthetic key per run and are intentionally reported as raw
single samples. `scripts/bench-latency.py` uses `grim` screencopy capture and
Hyprland's native key-state Lua dispatcher; see its module docstring for the
full methodology and its `--self-test` option for percentile checks.

</details>

---

<h2 align="center">Screenshots</h2>

<div align="center">

<table>
  <tr>
    <td align="center" width="50%">
      <img src="assets/screenshots/command-blocks-graphics.png" width="440" alt="Foldable sharky command blocks and Kitty graphics protocol rendering" />
      <br />
      <sub><b>Foldable command blocks &amp; Kitty graphics</b></sub>
    </td>
    <td align="center" width="50%">
      <img src="assets/screenshots/splits-remote-ctl.png" width="440" alt="Native split panes and koral ctl IPC over KORAL_SOCKET" />
      <br />
      <sub><b>Native split panes &amp; <code>koral ctl</code> IPC</b></sub>
    </td>
  </tr>
  <tr>
    <td align="center" width="50%">
      <img src="assets/screenshots/settings-themes.png" width="440" alt="Built-in Settings tab and 25 live-preview themes" />
      <br />
      <sub><b>Live Settings tab &amp; 25 built-in themes</b></sub>
    </td>
    <td align="center" width="50%">
      <img src="assets/screenshots/config-keybindings.png" width="440" alt="koral.conf settings and keybinds with inotify live reload and CLI flags" />
      <br />
      <sub><b>Declarative <code>koral.conf</code>, keybinds &amp; CLI flags</b></sub>
    </td>
  </tr>
</table>

</div>

---

## Command blocks & shell integration

`koral` treats each command as a structured unit rather than undifferentiated scrollback text, with built-in `OSC 133` / `OSC 7` integration for `bash`, `zsh`, `fish`, and `sharky`:

- **Foldable blocks & smart auto-fold:** click the marker beside any command or press `ctrl+shift+f` to collapse/expand long output with an automatic folded line count. Opt in via `auto_fold_lines N` (`0` = off) to collapse successful (`exit 0`) commands longer than `N` lines automatically while keeping failures expanded.
- **Output reuse (`koral @-1` / `@err` / `@<id>`):** pipe the exact stdout of any finished block straight into the next command without re-running (`koral @-1 | jq`, `koral @err | rg error`).
- **Native block diff (`ctrl+shift+y` / `koral diff-blocks`):** compare the last two blocks (or any two selectors like `koral diff-blocks @-2 @-1`) in a scrollable inline colored diff overlay or unified CLI diff without temporary files.
- **Block-scoped search & status minimap:** right-edge clickable status ticks (`block_minimap on`) show success/failure/running positions across scrollback; press `ctrl+shift+b` (or toggle `alt+b` inside search) to search only the block under the cursor, and `ctrl+shift+l` to jump straight to the latest failed command.
- **Status & duration:** blocks display completion status and elapsed duration
  in the vacant right-hand grid area. When a long command fills the row, the
  colored gutter marker remains visible and the text label is omitted rather
  than overpainting terminal cells. The minimap and scrollbar have separate
  reserved lanes outside the terminal grid.
- **Prompt navigation & output capture:** jump cleanly between commands (`ctrl+shift+z` / `ctrl+shift+x`) or copy an entire command's output (`ctrl+shift+g`).
- **Zero rc-file edits:** `shell_integration on` (default) injects `bash` (`--rcfile`), `zsh` (`ZDOTDIR`), and `fish` (`XDG_DATA_DIRS`) hooks from a private runtime directory without modifying your dotfiles. Shell resolution follows `$KORAL_SHELL` → `shell` in `koral.conf` → `sharky` on `PATH` → `$SHELL`.

---

## Tabs, splits & remote control

First-class tabs and split panes without `tmux`, paired with scriptable Unix socket control:

- **Launch flags:** `koral [--cwd|--working-directory PATH] [--title TEXT] [--class|--app-id ID] [-e|--command COMMAND [ARGS...]]`
- **Block shortcuts & CLI (`koral ctl`):** pipe prior block output (`koral @-1`, `koral @err`, `koral @42`) or control any window listening on `$KORAL_SOCKET` (`$XDG_RUNTIME_DIR/koral-<pid>.sock`, `0600` permissions):

```sh
koral @-1 | jq .                                  # reuse previous block stdout
koral @err | rg error                             # reuse latest failed block stdout
koral diff-blocks [@-2 @-1]                       # unified diff between two blocks
koral ctl new-tab --title logs --cwd /var/log -e tail -f syslog
koral ctl split right            # also: down | horizontal | vertical
koral ctl focus left             # also: right | up | down
koral ctl resize left            # also: right | up | down
koral ctl set-theme dracula
koral ctl send-text [--pane ID] "git status\n"
koral ctl set-title [--pane ID] logs
koral ctl close-pane [--pane ID]
koral ctl open-settings
koral ctl reload
koral ctl list [--json]
koral ctl list-blocks [--pane ID] [--json]
koral ctl get-block-output [--pane ID] [--block ID|SELECTOR] [--json]
koral ctl watch [--pane ID] [--json]
koral ctl save-session NAME
koral ctl restore-session NAME
koral ctl list-sessions [--json]
```

- **Navigation, search & links:** `ctrl+shift+s` opens smart-case scrollback search (`Enter`/`Up`/`Down` step matches with an `N/M` counter, `Shift+Enter` steps down, lowercase queries ignore case). Hold `ctrl` over URLs or local paths (`path/to/file.rs:42`) to preview their resolved target and click to open via `xdg-open` (`ctrl+shift+click` when mouse reporting is active; restricted to `http`, `https`, `mailto`, and `file`).
- **Mouse selection:** drag copies to primary selection (`middle-click` pastes), double-click selects a word, triple-click selects a line, and `ctrl+alt+drag` selects a rectangular block.

<details>
<summary>Default keybindings and rebindable action names</summary>

### Default shortcuts

| Keys | Action | Action ID (`bind`) |
| --- | --- | --- |
| `ctrl+shift+t` | New tab | `new_tab` |
| `ctrl+shift+w` | Close tab | `close_tab` |
| `ctrl+tab`, `ctrl+shift+tab` | Next / previous tab | `next_tab`, `prev_tab` |
| `alt+1` .. `alt+9` | Switch to tab 1–9 | `tab_1` .. `tab_9` |
| `ctrl+shift+d` | Split pane right | `split_right` |
| `ctrl+shift+e` | Split pane down | `split_down` |
| `ctrl+shift+q` | Close active pane | `close_pane` |
| `ctrl+shift+left/right/up/down` | Focus adjacent pane | `focus_left/right/up/down` |
| `ctrl+alt+shift+left/right/up/down` | Resize pane divider | `resize_left/right/up/down` |
| `ctrl+shift+c`, `ctrl+shift+v` | Copy / paste | `copy`, `paste` |
| `ctrl+shift+z`, `ctrl+shift+x` | Previous / next prompt | `prev_prompt`, `next_prompt` |
| `ctrl+shift+l` | Jump to latest failed block | `jump_last_error` |
| `ctrl+shift+f` | Fold or expand command block | `toggle_fold` |
| `ctrl+shift+g` | Copy command output | `copy_output` |
| `ctrl+shift+y` | Diff last two command blocks | `diff_blocks` |
| `ctrl+shift+s` | Search scrollback | `search` |
| `ctrl+shift+b` | Search active command block | `search_block` |
| `ctrl+=` / `ctrl+-` (also with `shift`), `ctrl+shift+0` | Zoom in / out / reset | `zoom_in`, `zoom_out`, `zoom_reset` |
| `shift+pageup`, `shift+pagedown` | Scroll one page | `page_up`, `page_down` |
| `ctrl+shift+,` | Open Settings tab | `settings` (`open_settings`) |

Pass `none` or `unbind` in `keybind <shortcut>=unbind` to disable a default shortcut. Click pane dividers to drag-resize or click any pane to focus it.

</details>

---

## Settings, themes & configuration

Open the scrollable **Settings tab** (`ctrl+shift+,` or click the `⚙` icon in the tab bar) to inspect fixed-width system fonts, preview all 25 themes live, tune appearance/typography/terminal/block options, and persist changes directly to `~/.config/koral/koral.conf`. Edits to `~/.config/koral/koral.conf` are watched with `inotify` and reload automatically. Existing `config.sharky` / `config.koral` files are converted once to `koral.conf` on startup and left untouched:

```conf
# ~/.config/koral/koral.conf
theme koral                             # or sharky, github-dark, catppuccin-mocha, ...
font IosevkaTerm Nerd Font Mono
font_size 13.5
line_height 1.0
font_weight 500
bold_weight 800
bold_italic_weight 900
italic_style oblique
ligatures on
# font_features +zero +ss01
tab_bar always                          # always | auto | hidden
cursor_shape block                      # block | underline | beam
cursor_blink on
opacity 0.8
padding 8
scrollback 10000
auto_fold_lines 0                       # 0 = off; >0 folds successful blocks >N lines
block_minimap on
clipboard_read off
clipboard_write ask
notifications allow
shell /usr/bin/bash
shell_integration on
matugen off
window_decorations off
present_mode auto
keybind ctrl+shift+n=new_tab
keybind ctrl+shift+t=unbind
```

- **25 built-in themes:** `koral`, `sharky` (reads `~/.config/sharky/theme.sharky`), `terminal`, `dracula`, `catppuccin-mocha`, `catppuccin-macchiato`, `catppuccin-frappe`, `catppuccin-latte`, `tokyo-night`, `gruvbox-dark`, `gruvbox-light`, `nord`, `rose-pine`, `rose-pine-dawn`, `one-dark`, `solarized-dark`, `solarized-light`, `github-dark`, `github-dark-dimmed`, `github-light`, `kanagawa`, `everforest-dark`, `ayu-dark`, `monokai-pro`, and `high-contrast`.
- **Matugen sync:** `matugen on` installs [`assets/koral.matugen`](assets/koral.matugen) into your matugen configuration and updates colours dynamically on wallpaper changes.

---

## Graphics, notifications & stack

- **Kitty graphics protocol:** supports inline images, frame-based Kitty animations (`a=f`/`a=a`/`a=c`) and video via `mpv --vo=kitty`, Unicode placeholders (`c=`, `r=`), `z`-index layering, and synchronized updates without screen tearing or lost image anchors.
- **Terminfo (`xterm-koral`) & SSH:** ships [`assets/xterm-koral.terminfo`](assets/xterm-koral.terminfo); run `koral +terminfo install` to compile it into `~/.terminfo`. `koral` sets `TERM=xterm-koral` only when the entry is installed locally and falls back to `xterm-256color` otherwise. Use `koral +ssh [SSH_ARGS...]` to fall back safely to `TERM=xterm-256color` over OpenSSH, or `koral +ssh --bootstrap-terminfo HOST` to install `xterm-koral` on the remote host.
- **Desktop integration:** handles `OSC 777` and `OSC 9` for window titles, terminal bell, and desktop notifications, `OSC 9;4` tab progress bars, `OSC 22` pointer cursor shapes, `OSC 5522` extended clipboard (gated by `clipboard_write` / `clipboard_read`), `CSI ?2027` grapheme clustering, Linux AT-SPI screen-reader tree via `accesskit_winit`, and `high-contrast` accessibility theme, plus [`assets/koral.desktop`](assets/koral.desktop) and [`assets/koral.svg`](assets/koral.svg).
- **Architecture:** pure Rust over `winit`, `wgpu`, `glyphon`, and `alacritty_terminal`.

---

## License

Released under the [GNU General Public License v3.0 only](LICENSE) (`GPL-3.0-only`).
