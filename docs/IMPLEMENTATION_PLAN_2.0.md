# Koral 2.0 — implementation plan

Baseline: main at d9f4808 (2.0.0-alpha.2). Development branch:
development/koral-2.0-cross-platform. Status: native Windows preview
implemented and exercised; historical Arch WSL2 regression and virtual
X11/Wayland smoke passed. RC gates remain open. No release authorization.
The updated evidence ledger and compatibility matrix distinguish snapshots
and mandatory gates; this plan is not a certification receipt.

Local development version: 2.0.0-alpha.5 (unreleased). Frozen alpha.3
6c2e7b57efc04bb5b1c35d0910f26403 passed 610 Windows and 589 Linux release
tests. Those historical receipts remain valid for their own source inventory.
Alpha.4 fixes a delayed asynchronous input failure notification and revises
CI/packaging; it requires independent native Windows/Linux gates against one
new source inventory. Real distinct-token tests, physical Linux desktops,
IME/DPI, clean Windows optional-feature lifecycle, signing and remote CI/SSH
still require appropriate environments.

Frozen alpha.4 44707ffa (181 source files) has local certification V5
b795d443c1ba4be28ed1862cfdd78578 (614 Windows and 590 Linux tests, 39 Linux
summaries, exact dependency inventories); preserve its evidence as historical.
Operator testing of matching alpha.4 executables confirmed native notification
delivery with allow, but identified unusable background ask consent, missing
Windows app icons and status glyph collisions. Alpha.5 corrects these defects
and requires new affected gates and artifact-specific validation. No old
snapshot receipt constitutes acceptance of the new build.

## Scope and constraints

- One Rust codebase for Linux (Wayland/X11) and native Windows x64 (MSVC); preserve Linux 1.2.1 stable distribution until a new stable is authorized.
- Keep wgpu/glyphon, terminal parser, blocks, renderer, tabs, splits, themes, and settings shared. Isolate OS-dependent services at narrow interfaces; avoid a renderer rewrite or separate permanent Windows fork.
- No WSL/MSYS dependency for native Windows operation. PowerShell 7 when installed, Windows PowerShell fallback, CMD and explicitly selected shells. Sharky is optional until its own Windows port works.
- Preserve existing config syntax and CLI/IPC semantics; document platform-specific capabilities explicitly. No automatic changes to user shell profiles, system security, or file associations.
- Work on a dedicated branch after agreement; no publishing, tagging, AUR updates or merging without explicit authorization.

## Phases and acceptance gates

### 0 — Environment and reference baseline (P0)
- Install official Rust stable MSVC toolchain and Visual Studio C++ Build Tools with Windows SDK after user approval. Git is installed; current CoS process PATH is stale.
- Record rustc/cargo/linker versions, GPU driver and Windows version; verify clean checkout and locked dependency graph.
- Capture Linux CI baseline, preserve existing test coverage and reference screenshots. Add Windows CI compile job initially, then make it required as soon as green.
- Run cargo check --locked --target x86_64-pc-windows-msvc and inventory actual errors (currently static inspection only).
- Gate: reproducible environment, recorded failures and baseline; no claims of Windows support yet.

### 1 — Platform boundaries and build (P0)
- Introduce focused platform services for paths, shell discovery, clipboard, IPC, watchers, external opening, notifications, window metadata and font discovery. Keep shared algorithms in place.
- config.rs: APPDATA for config; LOCALAPPDATA for caches/state/logs; explicit per-instance runtime endpoint; preserve XDG on Linux. Safe atomic replacements on Windows, including existing files. workspace.rs and shell.rs need platform-appropriate file permissions.
- main.rs: gate Wayland/X11 extensions and Linux clipboard imports; native window decorations default on Windows; no unsupported setting silently enabled.
- matugen.rs: split inotify from config watching; implement Windows change notifications with debouncing/atomic rename handling; matugen Linux-only initially.
- fonts.rs: use fontdb/system discovery or native font enumeration on Windows; fallback to installed fixed-width fonts; preserve glyph metrics, fallback and shaping. Avoid external fc-list/fc-match on Windows.
- Gate: cargo check and clippy pass for supported targets (including portable tests); Linux regression suite remains green.

### 2 — Real Windows terminal (P0)
- vendor/alacritty_terminal already has ConPTY; src/pty.rs calls Unix-only Pty::file().try_clone() and constructs Options without Windows escape_args.
- Separate native writer/readiness/lifecycle implementation as needed; preserve existing Linux writer. Use vendor's Windows read/write abstraction, verify readiness/re-registration, partial writes, backpressure and child exit/drain semantics. Do not block GUI thread on I/O or shutdown.
- Fix Windows executable/argument quoting, Unicode paths, working directories, environment, Ctrl+C, resize, EOF, exit codes, rapid tab close, process ownership/cleanup.
- Validate DX12/wgpu on Vega and DPI/scaling, clipboard text, selection, input/IME, tabs/splits and Settings while a fullscreen TUI runs.
- Gate: native Windows EXE runs PowerShell/CMD, real PTY smoke tests with input echoed by child, resize and cleanup under load; screenshots and no obvious Linux regressions. No release claim.

### 3 — Secure IPC and shell integration (P0/P1)
- ipc.rs: keep request/response codec and NDJSON watch semantics; replace Unix transport only on Windows with local-only named pipes. Restrict DACL to intended identity, reject remote clients and authenticate client SID/session; fail closed (do not reuse non-Linux verify_peer returning true). Consider same-user elevated context explicitly. Define endpoint discovery, cleanup and timeouts; preserve KORAL_SOCKET contract as an endpoint identifier.
- Bound requests, queues, watcher lifetime and cancellation; test cross-user denial and concurrent sessions.
- PowerShell OSC 133/7 hooks with opt-in session-scoped integration; preserve existing prompt and history, actual exit status and cwd. CMD supports basic terminal first; do not claim block parity until tested. External shell integration must not modify user profiles.
- Gate: native ctl, output reuse, watch, block diff, sessions, prompt marks and security tests pass on supported shells; unsupported capabilities documented.

### 4 — Desktop integration and protocol parity (P1)
- arboard Windows clipboard, text/images, consent for OSC 52/5522. Primary selection absent on Windows: use explicit local emulation or report unsupported; never silently substitute system clipboard.
- Native safe URL/path opening (no shell interpolation), Windows path/drive/UNC tests, notifications (toast integration), accessibility via AccessKit/UI Automation, DPI, IME, keyboard layouts.
- Validate Kitty graphics, animation, Unicode placeholders, synchronized updates, CSI ?2027, bracketed paste, mouse modes and alternate screen on ConPTY; record limitations imposed by ConPTY rather than claiming Linux-equivalent protocol behavior.
- SSH and terminfo: use native OpenSSH where available; terminfo bootstrap optional, no local Unix tic assumption. Keep Matugen Linux-only until equivalent exists.
- Gate: capability matrix, protocol regression tests, manual UI/accessibility checks and screen captures on both platforms.

### 5 — Koral 2.0 performance and stability (P1)
- README benchmark data is historical/mixed provenance; do not use it as a current cross-terminal comparison.
- Establish same-host, same-OS workloads, fixed dimensions, fonts, scrollback, profiles, shell payload, warm/cold repetitions and executable versions. Compare Linux against Kitty/Alacritty/Ghostty as available; Windows against Windows Terminal and Alacritty.
- Measure cold launch-to-ready prompt, producer and end-to-end throughput separately, verified synthetic input-to-visible-frame latency p50/p95/p99, idle CPU/wakeups, working set/private bytes, GPU memory, sustained scrolling and long-run memory.
- Profile PTY parsing/batching, row projection, shaping/cache, texture upload, frame scheduling, memory retention and shutdown first; optimize measured bottlenecks rather than rearchitecting blindly.
- Regression budgets established from reproducible baselines before optimization; no unsupported claims of surpassing competitors.
- Gate: documented benchmark artifacts, repeated correctness tests, no growth/leaks under defined workload, no material regression without explicit signoff.

### 6 — Distribution and release candidate (P1/P2)
- Native portable ZIP/EXE first, then MSI (evaluate installer tooling), uninstall and upgrade, icons/version metadata, appropriate Windows Terminal/OS integration optional; preserve configuration on upgrade.
- Separate GUI launch from CLI console/pipe behavior: verify ctl and output reuse when launched from PowerShell and cmd. No console window flash for GUI launch; preserve stdout/stderr for CLI.
- CI matrix Linux/Windows, locked builds, tests, signing/provenance/checksums. No secrets committed; don't turn off Defender or SmartScreen. Assess Authenticode feasibility.
- README and CHANGELOG, troubleshooting, compatibility matrix, migration guides, Windows packaging and eventual Winget submission only after user approval.
- Gate: clean Windows machine installation/uninstall, real UI/PTY/IPC smoke, Linux packages regression, release candidate ready for explicit authorization.

## Evidence and next action

Static blockers confirmed in src/pty.rs, src/ipc.rs, src/main.rs, src/config.rs, src/fonts.rs, src/matugen.rs, src/shell.rs, src/workspace.rs, src/links.rs, src/notify.rs and Linux-only CI/release workflows. Existing Windows vendor backend is a starting point, not proof of support.

The original static inventory has been superseded by actual Windows builds
and runtime evidence. See [Windows preview validation](WINDOWS_PREVIEW_VALIDATION.md)
for the current phase/gate status, reproducible commands and limitations.
Do not promote the branch or modify stable packaging until all mandatory
gates pass and the user explicitly authorizes release.
