# Koral 2.0 development preview compatibility

Status: RC gates open. One Rust codebase; Windows x86-64 MSVC and Linux
x86-64 targets. Windows does not depend on WSL, MSYS2 or Sharky.

| Capability | Windows | Linux |
|---|---|---|
| Native PTY | ConPTY, native tests; alpha.3 bounded FIFO and instrumented saturation/recovery verified, receiver-credit transport verified separately; downstream memory pressure and uncredited 60 MiB loss remain unresolved; alpha.4 adds immediate sink failure reporting | Unix PTY, Arch WSL2 tests |
| GPU renderer | Shared renderer; DX12 DirectComposition pixels/alpha and explicit opaque HWND pixels verified on AMD Vega in historical snapshots; automatic initialization fallback now attempts HWND before general adapter selection. Vulkan/GL visible output failed even in a minimal independent wgpu probe; actual automatic recovery, other adapters and physical pacing not certified | Xvfb X11 and nested Weston Wayland smoke; physical desktop pending |
| Structured shell integration | Windows PowerShell and portable PS7; CMD passthrough | Bash, Zsh and Fish; Sharky integration retained |
| OSC 133/7, block output, diff, watch, layout restore | Native IPC smoke; multiline unit regressions | Shell PTY tests and virtual display smoke, exact multiline output and Ctrl+C status 130 |
| Kitty graphics | Pinned Microsoft runtime required for verified APC transport; system fallback loses APC on tested host | Shared parser/renderer; no Windows runtime dependency |
| Clipboard and consent | Alpha.3 release real mouse selection, PRIMARY paste, OSC5522 allow/deny, native system text/image clipboard and oversize recovery passed on controlled empty clipboard | Existing implementation; desktop exercise pending |
| IPC isolation | DACL and peer SID/session/integrity checks; real same-token baseline passed; distinct real accounts and integrity levels pending | Same-UID Unix sockets |
| Keyboard, IME, DPI, accessibility | Release keyboard command/fold/search/diff/new-tab/Settings, both splits (horizontal via alternate fixture binding), mouse focus/scroll/minimap, auto-fold and UIA transcript passed; default Ctrl+Shift+D not delivered; DPI 96 only, IME and complete accessible controls pending | Shared code; actual physical layout/IME/AT-SPI verification pending |
| Links, notification delivery, SSH | Alpha.3 Explorer reveal and native tray registration/removal passed; operator observed a native banner with matching alpha.4 installed binaries and allow policy. Alpha.5 fixes background ask focus/expiry and icon metadata; physical consent/banner revalidation and remote SSH pending | Shared notification consent correction; native Linux integration retained; physical/remote gate pending |
| Matugen | Linux-only | Retained |
| Distribution | Alpha.4 V5 local unsigned ZIP/MSI and semantic Core-only upgrade evidence preserved; alpha.5 embeds icon/version metadata and requires its own package checks. Clean optional features and signing pending | Stable 1.2.1 untouched; isolated preview package validation separate |

See [validation ledger](WINDOWS_PREVIEW_VALIDATION.md) for dated evidence and
limitations. A passing unit or transport test does not imply real desktop
parity. Post-build receipts, logs and captures live outside the hashed source
snapshot in the ignored local evidence directory or package output.
