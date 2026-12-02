# Koral 2.0 Windows preview — validation ledger

Date: 2026-11-30 (America/Fortaleza).
Starting commit: d9f4808, version 2.0.0-alpha.2.
Development branch: development/koral-2.0-cross-platform.
Status: **native Windows development preview; not RC-ready**.
No merge, push, release, tag, stable package replacement or publication.

## 2026-12-01 continuation evidence (distinct snapshots)

- Recovered historical Windows release suite: 602/0/0, `test-review-snapshot-release.log`.
- Linux regression after metadata/history fixes: 586/0/0, strict Clippy,
  build and Xvfb/Weston smoke with exact command metadata, terminal color
  fixture and graceful shutdown; `linux-wsl-final-test.log` and
  `linux-display-final/result.json`. This precedes the new multiline block
  boundary logic. An earlier 585/1/0 run exposed a fixture discarding Bash
  stderr; the test now captures both streams without weakening assertions.
- Windows full debug suite after multiline boundary implementation: 608/0/0,
  pinned ConPTY and mandatory Kitty transport; `test-multiline-debug.log`.
  Subsequent Linux Clippy found duplicated branches; merged those branches,
  retaining behavior. Revalidation is required on the resulting snapshot.
- The initial Windows keyboard fixture selected a zero-sized auxiliary HWND;
  selecting the visible terminal window fixed actual keyboard delivery.
  Both command outputs, fold/unfold and new tab were observed through the
  model; search/diff were captured. A real UI Automation consumer exposed
  empty text until TextRuns supplied UTF-8 character lengths. The corrected
  provider returns the fixture transcript via UIA DocumentRange and Value.
  Split shortcut and the remaining GUI gates require separate verification.
- New Linux targeted regression: 114/0/0 (blocks, session, shell, view_perf),
  strict Clippy and X11/nested Weston smoke passed. The latter verifies exact
  multiline output, exact next-command metadata, Ctrl+C status 130, rendered
  color fixture, layout and graceful shutdown. The Bash hook now extracts
  metadata from the same history record it compared, avoiding stale fc output.
  Evidence: `linux-wsl-multiline-test.log`, `linux-display-multiline/result.json`.
- Prior native four-producer transport: 262144 exact bytes, 81 rejected
  admissions retried, 1576 ms; raw debug receipt interval yielded 43.95 MiB/s
  for 4198400 producer bytes. Neither measures presentation latency.
- Historical comparable 40k-line workload: 7070.51 to 5189.78 ms, one run each,
  not an isolated optimization effect. Row projection debug microbenchmark:
  80.96 to 73.88 ms unfolded, 184.17 to 135.70 ms folded, one sample each.
- Earlier MSI upgrade replaced distinct executable hashes and passed installed
  smoke, runtime verification and uninstall; both application versions were
  2.0.0-alpha.2 (MSI product versions 2.0.0 and 2.0.1), not a true semantic
  application-version upgrade. Core-only, PATH unchanged.

See [compatibility matrix](COMPATIBILITY.md). Final build/package receipts
must be tied to the actual source manifest and executable hashes; local
post-build evidence stays outside the frozen source manifest. Historical
results below remain scoped to their respective earlier snapshots.

### Frozen Windows release and subsequent renderer correction

- Snapshot `db6818d2ee6b4b53a23a48cdb9439023`, source SHA-256
  `cc4d3bdbe65bd7bdcce68eceec737e46e476d132efe43b28f226f9ebfa6bffb8`:
  native release build, 609/0/0 tests and targeted PowerShell 7 1/0/0.
  Receipts, logs and executable hashes are retained in the snapshot directory.
- Unsigned ZIP and MSI in `target/dist/windows-snapshot-db6818d2` verified
  against the source receipt. Extracted portable executable and installed
  executable completed native IPC smoke; MSI 2.0.1 to 2.0.2 replaced distinct
  executable bytes, then uninstalled. Application version remained alpha.2.
- Actual client-area screenshots exposed white Vulkan output despite a
  working PTY and UIA. DX12 HWND rendered but exposed opaque alpha only.
  Subsequent debug code uses wgpu DirectComposition, premultiplied alpha,
  and prefers a compatible DX12 adapter matching the selected GPU model
  (not a unique physical-device identity). Explicit backend overrides remain.
  Actual terminal pixels, color swatch and live opacity changes were observed.
- `ui-native-dcomp-alternate/result.json` and captures record real keyboard
  commands, fold/unfold, block search, diff, new tab, both splits, Settings,
  UIA text and graceful exit. The modal diff no longer paints underlying
  terminal glyphs/images. Default horizontal Ctrl+Shift+D remains unverified:
  temporary event tracing showed no D event reaching Koral, although other
  chords were delivered. Alternate fixture Ctrl+Shift+J verified the same
  action without changing the product default. No user clipboard was touched.
- These renderer changes postdate the frozen release and require a new
  snapshot, release tests and visual/package revalidation. Neither the older
  receipts nor the debug interaction result certifies the current release.

### Subsequent alpha.2 release and alpha.3 work

- Frozen snapshot `30c697b043da43ff92a1084d9108b253`:
  manifest SHA-256 `1e07f24b69b51e3c415b25074eb740d44b1b3c43a88bf2103121708d9aaf30c5`;
  609/0/0 native release tests, strict Clippy and fmt, targeted PS7 1/0/0.
  Release ZIP/MSI 2.0.3 retained under `target/dist/windows-snapshot-30c697b0`.
- Real release GUI evidence: `ui-extended-release-30c697b0/result.json`.
  DX12/DirectComposition rendered terminal pixels; keyboard, mouse drag,
  local PRIMARY paste, consent allow/deny, auto-fold success versus failure,
  scrollback, minimap and pane focus were exercised. UIA returns real
  terminal text. Horizontal split uses an explicit alternate fixture binding;
  default Ctrl+Shift+D and non-96 DPI/IME remain open.
- Same-token named pipe baseline passed, including raw request and CLI
  before/after, process identity and graceful shutdown; see
  `identity-baseline-30c697b0/server-result.json`. Distinct real tokens are
  mandatory; use `scripts/test-windows-real-identity.ps1` on an authorized
  Windows test account/environment. Do not treat baseline as negative proof.
- Eight actual injected-Enter-to-visible-swatch observations per terminal:
  Koral median first capture 154.59 ms, Windows Terminal 154.90 ms.
  Capture overhead about 67–70 ms, unequal client sizes (960x600 vs
  1113x627), DPI 96. These coarse observations do not establish superiority.
  Raw data: `visible-latency-30c697b0/result.json`.
- Three 40k-line runs with 30s retention: alpha.2 corrected DX12 idle
  working set about 247 MiB, private 428 MiB, workload 5276–5396 ms.
  Earlier Vulkan snapshot idle working set about 132 MiB, private 324 MiB,
  workload 4931–5684 ms; Vulkan had white-window output, not equivalent
  visual functionality. Forced DX12 on the corrected snapshot reduced
  idle working set to about 177 MiB and private bytes to about 340 MiB.
  Source now initializes only DX12 first, avoiding unnecessary backend
  initialization, with fallback on failure. This change needs release
  benchmark revalidation; internal frame-cost traces are not input latency.
- Alpha.3 development source adds retryable clipboard initialization,
  independent PRIMARY and visible clipboard errors, ordinal source
  manifests, real-token fixture and actual application-version MSI upgrade
  preservation checks. Native debug build, strict Clippy, targeted local
  text/image PRIMARY test and integrated GUI smoke passed. Final
  source receipts and all subsequent evidence are separate from the above.

### Frozen Linux preview package

- Isolated Linux snapshot `snapshot.toeBTmF6` passed 589/0/0 release tests,
  formatting, strict Clippy and Xvfb/nested Weston rendering with terminal
  color fixture. The local tarball and Arch binary package passed extraction,
  executable byte comparison, terminfo and SHA256 verification.
- `target/dist/linux-preview/preview-cI2YWTtZ` contains both packages, receipts,
  logs and captures. Source manifest SHA-256:
  `184ce94891cd3345b8207f81a6d5550bb14a7d13e4cd6e2735849996699068cf`.
  This is the earlier Linux snapshot, not the final post-renderer source.
- The minimal Arch WSL distro lacked diffutils and fakeroot; those build-only
  dependencies were installed there, not on the Windows host. The distribution
  was terminated after exporting and verifying the packages.

## Implementation and boundaries

- Shared GPU renderer, terminal parser, tabs/splits, command blocks, search,
  folding, minimap, workspace serialization, settings and theme logic retained.
  Linux-specific APIs are isolated by cfg and platform modules. Native Linux
  builds, Clippy and 583 tests (zero failures or ignored) have passed in the
  authorized Arch WSL2 environment; the
  physical Linux desktop remains a distinct validation target.
- Windows supports system ConPTY for bare developer builds and a pinned
  Microsoft ConPTY 1.25.261109001 runtime beside the executable in conpty/.
  The latter preserves Kitty APC bytes that the tested system ConPTY drops.
  The runtime is hash-checked and loaded by absolute path, not a DLL search
  of the current directory. Redistribution includes the MIT license.
  Asynchronous read/write buffering, WouldBlock vs EOF, process handles,
  attribute-list lifetime, quoting, cancellation, resize and exit drain were
  addressed. GUI and console executables have separate Windows subsystems.
- Named Pipes: protected DACL for current SID, remote clients rejected,
  identity verified from peer token and process (SID, session, integrity),
  first-instance protection, maximum 16 concurrent workers, 64-event watcher
  queues, 64 KiB request cap, 64 MiB response cap, overlapped cancellation
  and two-second request deadlines. Windows transport uses length framing
  and acknowledgement, while shared request/response/NDJSON contracts remain.
  Same-user same-session same-integrity processes are trusted by design.
  Windows PTY input queue has a byte and message bound (8 MiB/4096 ordinary,
  plus 1 MiB/256 control reserve), including in-flight writes. Atomic enqueue
  rejects an entire event at the hard limit. GUI input reports rejection
  visibly and IPC returns an error instead of claiming success. All accepted
  events retain FIFO order. A real child verified 262151 exact bytes after
  forced saturation and recovery; no automatic retry of rejected GUI events.
- User config under APPDATA; cache/log/state under LOCALAPPDATA. Atomic
  writes use unique same-directory temporary files; private paths receive
  explicit DACLs; DOS device names are rejected for session files.
- PowerShell hooks are per-session, embedded, and use PSReadLine Enter
  integration; no user profile files are edited. CMD is basic terminal
  passthrough (no automatic command marks). Custom PSReadLine handlers,
  multiline/cancelled commands and complex mixed PowerShell/native failure
  semantics need further verification.
- Windows PRIMARY is emulated locally, not redirected to the system clipboard.
  Native file links are percent-encoded, avoid UNC network probing on hover,
  and reveal the target in Explorer instead of running its file association.
  Win32 desktop notification implementation is present, delivery not verified.
  Matugen remains Linux-only.

## Quality gates

| Phase | Evidence / status | Remaining mandatory gate |
|---|---|---|
| 0 Baseline | MSVC toolchain, d9f4808, dedicated branch; historical 20 compile errors superseded | Linux baseline and original Linux screenshots |
| 1 Foundation | Windows builds, formatting, strict Clippy and native unit/integration tests; Arch WSL2 fmt/Clippy and 583 tests passed | Final Windows snapshot regression and physical Linux desktop |
| 2 Windows MVP | Optimized native GUI and console builds; CMD, Windows PowerShell and PS 7 live; actual PTY resize, exit, cancel under load; visual captures | Full keyboard/IME/DPI/manual UI coverage and process-tree/soak testing |
| 3 IPC & shell | Same-context concurrent clients, duplicate server denial, kernel DACL denial, malformed/stalled connections and shutdown; real GUI/CLI output reuse, diff, watch and session save/restore | Cross-account/elevation test using distinct real Windows tokens; complex shell status/history cases |
| 4 Protocols/desktop | Shared protocol suites; VT color and UTF-8 capture; pinned ConPTY preserves Kitty APC, placement and animation through real transport; images visible in Windows GUI; X11 and Weston Wayland GUI/PTY/IPC smoke passed in WSL2 | synchronized-update timing, OSC8 activation, clipboard text/image consent on actual desktop, IME, accessibility consumer and native notifications not fully verified; SSH remote and physical Linux desktop |
| 5 Performance | Reproducible startup, command workload, idle CPU, RAM, GPU counters and frame-cost traces | Raw PTY throughput, input-to-visible latency, frame pacing, prolonged stability, comparable other terminals and regression budgets |
| 6 Distribution | Local unsigned EXEs, ZIP, per-user preview MSI; Core install/upgrade/uninstall; Winget schema validation; CI source | Clean machine and true cross-version upgrade, shortcuts/PATH lifecycle, signing, Windows CI execution, Linux packages; release authorization |

No phase with an outstanding mandatory gate is complete. No RC declaration.

Historical Windows optimized suite: **594 passed, 0 failed, 0 ignored**,
including the GUI binary's duplicated unit tests. Cargo formatting and
Clippy with -D warnings passed. The earlier complete debug suite had
589 passes; an intermediate review debug suite passed 601 tests. These
counts are not the final current snapshot gate.

## Reproduction

Toolchain observed: rustc 1.100.1 (20ddd0171, LLVM 23.1.5),
cargo 1.100.1, x86_64-pc-windows-msvc. Host Windows NT 10.0.26300,
Ryzen 5 5600GT, AMD Radeon Graphics driver 31.0.12027.9001.
Use the existing MSVC toolchain and Windows SDK.

~~~powershell
cargo fmt --check
cargo clippy --locked --target x86_64-pc-windows-msvc --all-targets --features windows-gui -- -D warnings
cargo test --locked --target x86_64-pc-windows-msvc --features windows-gui --no-fail-fast
cargo test --release --locked --target x86_64-pc-windows-msvc --features windows-gui --no-fail-fast
cargo build --release --locked --target x86_64-pc-windows-msvc --features windows-gui --bins
.\scripts\smoke-windows.ps1
.\scripts\bench-windows.ps1 -Runs 3 -Lines 2000
.\scripts\bench-windows.ps1 -Runs 3 -Lines 2000 -ProfileFrames
~~~

Script execution follows the host policy; the local validation used
process-scoped RemoteSigned on locally authored scripts. No machine or
user execution policy was changed. Smoke/bench use isolated AppData
directories and close their own process. A captured GUI screenshot is
visual evidence, not an automated accessibility/interaction certification.

PowerShell 7.4.13 was tested from a portable official GitHub release ZIP,
extracted under target/test-tools (not installed system-wide).
Verified ZIP SHA256:
8fb52d2172d285b230c2857a90ba4dd28ecf6477ba4a91f91b6854a647b33b65.
Both Windows PowerShell and 7.4.13 smoke runs captured command outputs,
status 7, unified diff, 14 NDJSON events, split, save, close, restore
(append rather than overwrite existing tabs), CMD tab and Settings.

The native protocol fixture produced red/green VT colors and rendered CJK
and emoji once its producer explicitly selected UTF-8. The first fixture
used the system legacy codepage and emitted replacement question marks.
The initial Kitty APC fixture showed no image despite shared parser tests.
Raw transport isolation subsequently established that system ConPTY discarded
the APC. The verified redistributable runtime preserves it byte for byte.
Native tests check layout, synchronized placement and animation frame change;
the GUI capture confirms visible images, and frame traces show repeated
texture uploads. A static screenshot cannot prove synchronized
update timing or OSC8 activation. Native GUI clicks attempted through
the desktop adapter did not reliably change tabs; verified tab changes
were made through CLI IPC instead.

## Measured performance — local preview, not cross-terminal comparison

Three instrumented runs of 2,000 generated 79-character lines with
confirmed command completion and block output. Each uses a fresh isolated
application profile, but the OS filesystem cache is not flushed.

| Metric | Run 1 | Run 2 | Run 3 |
|---|---:|---:|---:|
| IPC ready (ms) | 604.64 | 570.10 | 565.29 |
| First completed command (ms) | 1809.80 | 1637.65 | 1648.39 |
| Workload completion (ms) | 261.44 | 250.06 | 251.93 |
| Idle working set (bytes) | 139124736 | 139345920 | 138915840 |
| Idle private bytes | 334995456 | 335179776 | 334823424 |
| Idle CPU, percent of one core | 0 | 0 | 0.782 |
| GPU dedicated bytes (OS counter) | 210477056 | 210477056 | 210509824 |
| GPU shared bytes (OS counter) | 32264192 | 32264192 | 39211008 |
| Frame samples | 30 | 29 | 28 |
| Frame CPU/draw cost p50 (ms) | 0.9 | 1.0 | 1.0 |
| Frame CPU/draw cost p95 (ms) | 16.3 | 12.0 | 12.0 |
| Frame CPU/draw cost max (ms) | 16.5 | 17.0 | 16.2 |

Traces record grid, lock wait, shaping, preparation, pictures, present,
surface acquire, lines/glyphs, cache misses/evictions, uploads and monotonic
timestamps. GPU memory figures on an integrated GPU are Windows accounting,
not physical discrete VRAM. The draw cost is not frame interval, display
presentation timing or input-to-photon latency. The command workload includes
PowerShell, IPC, polling and block capture, not isolated raw PTY throughput.
No comparison or optimization superiority claim is warranted. The earlier
non-instrumented snapshot is retained separately.

## Review hardening and Linux reproduction

Run the native Windows transport tests with KORAL_TEST_CONPTY_RUNTIME set
to the absolute prepared runtime directory and KORAL_REQUIRE_KITTY_TRANSPORT=1.
The raw producer fixture also writes 4198400 bytes through the PTY; elapsed
time includes process startup and termination, not a pure throughput rate.
scripts/test-smoke-process.ps1 exercises clean exit, refused WM_CLOSE,
stalled watcher and stale PASS invalidation. A kept-open window is inspection
only, never PASS. Windows file-URI tests include localhost UNC and DOS names.

For Linux use an isolated copy on a Linux filesystem, with CARGO_BUILD_JOBS=2,
RUST_TEST_THREADS=2 and KORAL_REQUIRE_POSIX_SHELLS=1; install Bash, Zsh and Fish
and run cargo fmt --check, cargo clippy --locked --all-targets -- -D warnings,
and cargo test --locked --no-fail-fast. Shell assets and Unix scripts have
explicit LF checkout rules. The first WSL2 test run exposed CRLF corruption
and a missing which command; shell detection now invokes --version directly.
The corrected Linux run passed 583 tests with no failures or ignored tests,
including real Bash, Zsh and Fish PTY smoke. Local transcript:
docs/evidence/windows/linux-wsl-test-review.log.
scripts/smoke-linux-display.py passed both Xvfb X11 and nested Weston Wayland
with software rendering. It verified actual Bash output in a completed block,
split, session save, Settings, screenshots and graceful exit/socket removal.
The Bash block's command metadata was null for the IPC-injected fixture;
the smoke checks its actual output rather than falsely requiring a command
label. Investigate command label fidelity separately. Evidence:
docs/evidence/windows/linux-display/result.json and the PNG captures.
Neither environment is a hardware desktop or cross-terminal benchmark.
WSL is not a Windows runtime dependency.

## Packaging

WiX 6.0.2 package downloaded to target/packaging-tools; SHA512:
B4536ECE74DC7EA01D5C809813456914F650D02607A70FEEC0875742D34756514673016659317788410BC54D47AEBA1B131F1367ACCC7F2AE81BD07FE43560E6.

~~~powershell
.\scripts\build-windows-snapshot.ps1
.\scripts\package-windows.ps1 -WixDll <local-wix.dll>
.\scripts\package-windows.ps1 -WixDll <local-wix.dll> -MsiVersion 2.0.1 -OutputDir target/dist/windows-upgrade-test
.\scripts\test-windows-installer.ps1 -Msi <preview.msi> -UpgradeMsi <upgrade-test.msi>
.\scripts\winget-manifest.ps1 -Msi <preview.msi> -PackageVersion 2.0.0-alpha.2 -InstallerUrl <authorized-HTTPS-URL>
winget validate --manifest target/dist/windows/winget-draft
~~~

MSI family is isolated from stable: per-user, Koral Preview installation
directory and separate UpgradeCode; CLI PATH feature opt-in. Tested Core-only
install, major upgrade from MSI 2.0.0 to 2.0.1, uninstall and unchanged user
PATH. Both installers used the same application binaries, not distinct app
versions. Test installed only to an isolated test directory and cleaned up.
Winget manifest validated locally against the draft, prospective release URL;
that URL does not establish a published artifact or authorize an upload.
The new packaging path consumes a verified build receipt and byte-checked
source snapshot; it rejects stale source and binary/runtime hash mismatches.
Historical artifacts are not evidence for the updated build. Microsoft runtime
files have valid Microsoft Authenticode signatures; Koral itself is unsigned.
CI workflows are source changes only, not executed on GitHub. No Koral signing
certificate; SHA256 and local build metadata are not signed provenance.

## Local evidence locations

Raw outputs remain in ignored local docs/evidence/windows; do not publish
raw logs, isolated user-profile directories or installer logs by default.

- test-debug.log, test-final-debug.log, test-final-release.log (test transcripts).
- bench-release.json (earlier release snapshot), bench-profile.json and frames-*.log.
- smoke-release/result.json, smoke-pwsh7/result.json, events.ndjson.
- smoke-release/settings.png, cmd-confirmed.png, split-confirmed.png.
- protocol-smoke/protocol.png and utf8.png; fixture.ps1.
- installer/result.json and install/upgrade/uninstall logs.
- target/dist/windows: local EXE staging, ZIP, MSI, SHA256SUMS,
  provenance.json, winget-draft/mafuzyk.Koral.Preview.yaml.

Next: finish current snapshot regression and packaging, complete desktop
interaction and real cross-account/elevation cases, profile sustained workloads
under comparable conditions, then revalidate distribution on a clean machine.
