# Changelog

All notable changes to this project are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and this
project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html). Dates use
`YYYY-MM-DD`; an unreleased section carries the `Unreleased` marker instead of a date.

## [2.0.0-alpha.6] - 2026-12-03

- Native SSD support (`window_decorations` `auto` / `ssd` / `csd` / `none`, with legacy `on`/`off` compatibility) using Wayland `zxdg_decoration_manager_v1` probing without `sctk-adwaita` so compositors without SSD (such as GNOME/Mutter) fall back cleanly to Koral's CSD.
- Seven full UI presets (`ui_preset`: `koral`, `macos`, `windows`, `gnome`, `minimal`, `cmd`, `powershell`) transforming headerbar layout, window controls, tab styling, badge chrome, and panel radii while respecting the active color theme.
- Built-in GPU CSD rounded corners (`window_corner_radius`: `auto` or `0..=32` logical px, automatically zeroed under native SSD, maximized, or fullscreen), subtle CSD window outline, CSD edge resize (`drag_resize_window`), and double-click maximize on empty headerbar space.

## [2.0.0-alpha.5] - 2026-12-02

First public native Windows x64 preview. Linux x64 remains available in
this prerelease; Koral 1.2.1 remains the stable release.

- Native Windows ConPTY backend, GUI launcher, Windows PowerShell and
  PowerShell 7 session integration, and CMD passthrough.
- Local-only Named Pipes with protected DACL, SID/session/integrity verification,
  framed and bounded requests, concurrent clients and cancellable I/O.
- Platform paths, atomic persistence, private session directories, native
  clipboard, configuration watching, font discovery and Windows desktop links
  and notifications. Linux-specific integrations remain separate.
- Windows CI matrix and unsigned isolated preview ZIP/MSI packaging, Winget
  manifest generator, repeatable GUI/IPC smoke and performance harnesses.
- Bounded Windows PTY FIFO with explicit input rejection and control reserve;
  verified recovery under native child backpressure. Hardened Windows file
  URI handling, smoke shutdown gates and stale-build packaging rejection.
- Pinned Microsoft ConPTY redistributable preserves Kitty APC graphics;
  real transport tests cover image layout and animation. Native Windows
  packages include the verified runtime and its license.
- LF checkout rules for Unix shell integration and executable scripts;
  Arch WSL2 regression testing without requiring WSL for Windows users.
- Bash, Zsh and Fish emit bounded URL-encoded command metadata; Bash
   respects history exclusions and Zsh emits a real prompt-end escape sequence.
   PowerShell distinguishes new script failures
  from stale native exit codes. Command block folding and output reuse now
  account for explicit continuation lines as well as soft wraps.
- Reuse uniquely owned row projection buffers without mutating shared frame
  snapshots, and eliminate redundant header scans during folded projection.
- Supply accessibility TextRun character boundaries, line separation and
  word starts; retain combining marks and omit wide-character spacer cells
  in the accessible viewport transcript.
- Verify extracted portable archives against snapshot file hashes, serialize
  build and packaging operations, and retain local validation receipts.
  Add isolated Linux preview packaging and actual keyboard interaction fixtures.
- Windows initializes DX12 first, with DirectComposition for window alpha,
  and falls back to normal wgpu adapter selection on initialization failure.
  Explicit backend overrides remain available. Linux adapter selection is unchanged.
- Prevent terminal glyphs and images from bleeding through the modal block diff.
- Retry native clipboard initialization and report failed reads/writes;
  Windows PRIMARY selection is independent of the system clipboard.
- Deterministic ordinal source manifests across PowerShell versions, actual
  desktop mouse/selection/consent fixtures, visible-output timing, and a
  manual real-token IPC acceptance harness.
- Local development version 2.0.0-alpha.3 for distinct-version upgrade
  testing; derive isolated Linux preview package version from the executable.
  Published stable and nightly recipes remain unchanged.
- Windows preview validation is ongoing; complete protocol/desktop parity
  and release gates have not yet been satisfied.
- Local alpha.4: propagate asynchronous ConPTY writer failures immediately,
  preserve the OS error, reject later admissions, distinguish normal close
  and nonempty zero writes, and avoid probing the underlying sink with empty
  slices. This is not a downstream consumption acknowledgement or a claim
  that ConPTY memory use is bounded by Koral's FIFO.
- Retain CI validation diagnostics, pin preview toolchains, distinguish MSI
  mechanics from semantic upgrades, and validate Arch package content and
  metadata. The legacy Linux-only publication workflow requires explicit
   authorization and cannot publish 2.x.
- Treat failed surface configuration as a graphics initialization failure;
  try DX12 HWND after automatic DirectComposition initialization fails, then
  normal adapter selection. Respect explicit overrides, preserve opaque
   background colours, and return failure status for fatal startup errors.
   The Windows desktop launcher shows a native error dialog with the log
   path when a window or the renderer cannot start.
  Observe device-loss callbacks during surface initialization and stop retries
  after reported surface-configuration memory exhaustion.
- Local alpha.5 addresses operator findings from the frozen alpha.4 preview:
  background notification consent requests signal attention and retain a bounded
  confirmation window until focus, without weakening clipboard consent or
  changing existing policy defaults. Keep the trusted consent banner above
  terminal text and images.
- Embed the official multi-resolution icon and version metadata in native
  Windows executables, use the icon for window/taskbar/tray and MSI metadata.
  Windows SDK resource compilation is build-time only.
- Avoid drawing block status/duration over wrapped command text, and separate
  scrollbar/minimap hit and drawing lanes from the terminal grid.
  Alpha.4 local certification is historical; alpha.5 requires its own evidence.

## [2.0.0-alpha.2] - 2026-11-26

### Fixed

- Prevent a GPU validation crash when opening Settings from a terminal tab running a full-screen TUI.

## [2.0.0-alpha.1] - 2026-11-25

First `2.0.0` alpha / nightly pre-release, adding block-centric CLI and UI workflows while keeping `1.2.1` as the STABLE release (`koral-bin` stays on `1.2.1`; `koral-bin-nightly` tracks `2.0.0-alpha.1`).

### Added

- Block output reuse CLI shorthands: `koral @-1`, `koral @-N`, `koral @err`, and `koral @<id>`, plus `--block` selection on `koral ctl get-block-output`.
- Native block diff engine (`src/diff.rs`), `koral diff-blocks` CLI command, and scrollable inline diff overlay (`Ctrl+Shift+Y`).
- Block-scoped search (`Ctrl+Shift+B` / `Alt+B`), right-edge clickable block status minimap (`block_minimap on|off`), and `Ctrl+Shift+L` jump to the latest failed command.
- Smart opt-in auto-folding for long successful commands (`auto_fold_lines N`, `0` = off; failures stay expanded).
- Expanded scrollable Settings UI (`Section::Blocks`, `tab_bar`, `cursor_shape`, `cursor_blink`, `line_height`, `bold_italic_weight`, `present_mode`, `auto_fold_lines`, `block_minimap`) and 10 additional built-in themes (25 total, including `github-dark`, `github-dark-dimmed`, and `github-light`).
- Separate pre-release AUR recipe `packaging/aur/koral-bin-nightly/PKGBUILD` (`koral-bin-nightly`) while keeping `koral-bin` `1.2.1` as STABLE.
- Live `bash`, `zsh`, and `fish` PTY integration smoke tests in `tests/shell.rs`.
- Linux AT-SPI accessibility bridge via `accesskit_winit` (publishes window, terminal,
  and visible viewport line nodes lazily when an AT-SPI consumer is active).
- Arch Linux packaging recipe (`packaging/arch/PKGBUILD`) and compiled `xterm-koral`
  terminfo bundling in `flake.nix` and `.github/workflows/release.yml`.
- `koral ctl get-block-output [--pane ID] [--block ID] [--json]`, streaming
  `koral ctl watch [--pane ID] [--json]` NDJSON lifecycle hooks, and Linux `SO_PEERCRED`
  same-UID socket authentication.
- Kitty graphics protocol animation support (`a=f` frames, `a=a` playback/loop control,
  `a=c` frame composition) scheduled on the event loop without busy polling.
- `OSC 5522` extended clipboard protocol (`text/plain` and `image/png`, `clipboard` and
  `primary` targets) gated by `clipboard_write` / `clipboard_read` policies.
- `CSI ?2027` (grapheme clustering mode + `DECRQM` query) keeping ZWJ emoji, skin-tone
  modifiers, variation selectors, and regional indicator flags in single cell clusters.
- Extended `koral ctl` with `--pane ID` target selectors (`send-text`, `set-title`,
  `close-pane`, `list-blocks`) and `list-blocks [--json]` (`{"version":1,"blocks":[...]}`).
- Named session layout save/restore (`save-session`, `restore-session`,
  `list-sessions [--json]`) stored atomically (`0600` JSON `version: 1`) under
  `$XDG_STATE_HOME/koral/sessions` without scrollback or command history.
- Built-in `high-contrast` accessibility theme (WCAG AAA 21:1 foreground/background contrast).
- `koral +ssh [--bootstrap-terminfo] [SSH_ARGS...]` OpenSSH wrapper that falls back to
  `TERM=xterm-256color` by default and compiles `xterm-koral` remotely only when requested.
- `OSC 9;4` tab progress indicators and `OSC 22` pointer cursor shapes (automatically reset when leaving the alternate screen).
- `ligatures on|off` and `font_features` (`+tag`, `-tag`, `tag=N` OpenType tags) in `koral.conf`
  and **Settings → Typography → Font ligatures**.
- Linux X11 support (`WM_CLASS` via `WindowAttributesExtX11` and X11 runtime library
  packaging in `flake.nix`).
- `koral ctl --json list` for versioned JSON tab/pane inspection (`{"version":1,"tabs":[...]}`)
  and JSON error reporting.
- `xterm-koral` terminfo source (`assets/xterm-koral.terminfo`) and explicit
  `koral +terminfo install` command, with automatic fallback to `xterm-256color` when not
  installed locally.
- Automatic shell integration (`OSC 133` command marks and `OSC 7` working directory)
  for `bash`, `zsh`, and `fish` without modifying user startup files (`shell_integration
  on|off`, on by default).
- **Appearance → System title bar** requests native window decorations, including the system
  close button. Off by default. Config key: `window_decorations` (`on` or `off`).
- Pull-request CI configuration, security and contribution guides, and issue and PR templates.
- Fuzz targets for marks, graphics, IPC decoding, and config parsing. The stateful graphics
  target passed an instrumented smoke run: 1,703,276 executions in 61 seconds without a crash.
- Regression coverage for mixed render-cache hits and misses, scanner boundaries, and PTY
  staging limits.

### Changed

- Decoupled PTY reading from terminal parsing and optimized ASCII row fills and keystroke redraw skipping to lower input-to-photon latency and bulk throughput overhead.
- Configuration moved to `~/.config/koral/koral.conf` (kitty-style `key value`,
  `keybind shortcut=action`, `#` comments), dropping the `sharky-config` dependency.
  Existing `config.sharky` / `config.koral` files are converted once to `koral.conf` and
  left untouched.
- `present_mode auto|fifo|mailbox|immediate` selects the presentation mode at startup.
  `auto` defaults to FIFO, and unsupported requests fall back to FIFO.
- PTY burst pacing adapts to the monitor refresh rate (with 60 Hz fallback) and local
  keyboard input triggers an immediate redraw.
- Startup defers the full font inventory scan to the background loader and uses a fast
  monospace fallback lookup first.
- Clipboard writes and notifications use independent policies. Consent is visible in Settings,
  uses Ctrl+Shift+Enter to allow and Escape to deny, and leaves ordinary Enter available to the PTY.
- The benchmark isolates clean profiles, pins the executable, and rejects latency samples
  without confirmation of the expected input from inside the PTY.
- Each terminal owns its row projection. Rendering, scrolling, search, and block actions
  reuse it, and closing the terminal drops its cache.

### Fixed

- Confirmed and allowed notifications share the same delivery spacing.
- The stream scanner preserves bytes and new sequence starts at chunk and size boundaries.
- Reaching the PTY staging limit no longer ends an ongoing output burst.

## [1.2.1] - 2026-11-21

Maintenance release on the stable `1.2.x` line.

### Changed

- Bumped `sharky-config` to `v4.0.0-alpha.2` and refreshed the lockfile and the
  `koral-bin` Nix package checksum.
- Refreshed the README with the current v1.2.1 showcase and benchmark table.

## [1.2.0] - 2026-11-21

### Added

- Native split panes, configurable keybindings, the `koral ctl` IPC interface, and a live
  Settings tab.
- Fourteen built-in themes with surface mixing.
- Launch flags (`--cwd`, `--title`, `--class`, `-e`), inotify config reload, a search match
  counter, local path links, and a scrollback indicator.
- Fallback glyph alignment for missing or proportional fonts.

### Fixed

- Preserve image anchors on line erase, flush synchronized updates, and add Unicode
  placeholder support for Kitty graphics.
- Discard a suboptimal surface texture before reconfiguring the swap chain.

### Changed

- Simplified a nested let-chain in `main.rs`.

## [1.1.2] - 2026-11-18

Maintenance release; see `git log v1.1.1..v1.1.2` for the exact changes.

## [1.1.1] - 2026-11-18

### Changed

- Loaded fallback font faces before the first frame needed them.
- Split text shaping from preparation in the frame log and evicted old shaped lines instead
  of clearing the cache.
- Logged slow frames with per-phase costs.
- Bound each frame's pipeline state in every picture band.

### Fixed

- Kept or restored graphics behavior around stacked z placements, positional deletes,
  alternate-screen transitions, and synchronized updates.
- Reported mouse motion so a grabbed program can drag.

## [1.1.0] - 2026-11-18

### Added

- Nix package for the prebuilt release binary (`koral-bin`, the default flake package).
- Desktop entry, icon, and Nix wrapper for runtime dependencies.

### Changed

- Substituted a missing configured font with a Nerd Font.
- Evicted image placements without a client image ID before on-screen ones.
- Answered unsupported graphics actions and transmission modes.
- Drew pictures at the size requested by the protocol.

## [1.0.3] - 2026-11-01

Maintenance release; see `git log v1.0.2..v1.0.3` for the exact changes.

## [1.0.2] - 2026-11-01

Maintenance release; see `git log v1.0.1..v1.0.2` for the exact changes.

## [1.0.1] - 2026-11-01

Maintenance release; see `git log v1.0.0..v1.0.1` for the exact changes.

## [1.0.0] - 2026-11-01

Initial tagged release. See `git log v0.1.0..v1.0.0` for the full history.
