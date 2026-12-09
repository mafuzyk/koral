<div align="center">

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/brand/koral-mark-inverse.svg" />
  <img src="assets/brand/koral-mark.svg" width="185" alt="koral halftone sea coral mark" />
</picture>

<h1>koral</h1>

<p>A GPU-rendered terminal that lets you fold the last command, compare two runs, or pipe a failed command's output into the next one.</p>

<p><a href="https://github.com/mafuzyk/koral/releases/tag/v2.0.0-alpha.6">Linux alpha.6</a> · <a href="https://github.com/mafuzyk/koral/releases/tag/v2.0.0-alpha.5">Windows alpha.5</a> · <a href="https://github.com/mafuzyk/koral/tree/stable">Looking for stable?</a></p>

<img src="assets/screenshots/hero-koral.png" width="900" alt="Koral with a folded command, an inline image and split panes" />

<sub>Command blocks and Kitty graphics in the 2.0 alpha.1 preview.</sub>

</div>

## Get Koral

Choose the build for your desktop. The Linux and Windows previews do not share a release number.

| Platform | Download | What you get |
| --- | --- | --- |
| Linux x86-64, Wayland or X11 | [alpha.6 tarball](https://github.com/mafuzyk/koral/releases/download/v2.0.0-alpha.6/koral-x86_64-linux.tar.gz) · [SHA256SUMS](https://github.com/mafuzyk/koral/releases/download/v2.0.0-alpha.6/SHA256SUMS) | 2.0 preview with seven window styles |
| Windows x64 | [alpha.5 portable ZIP](https://github.com/mafuzyk/koral/releases/download/v2.0.0-alpha.5/koral-2.0.0-alpha.5-x86_64-windows-preview.zip) · [per-user MSI](https://github.com/mafuzyk/koral/releases/download/v2.0.0-alpha.5/koral-2.0.0-alpha.5-x86_64-windows-preview.msi) | Unsigned native preview; no WSL or Sharky required |
| Linux x86-64, stable | [1.2.2 release and instructions](https://github.com/mafuzyk/koral/tree/stable) | 1.x terminal with native Sharky support |

**Linux:** download the tarball and checksum file for the same release into an empty directory. From there:

```sh
sha256sum -c SHA256SUMS
tar -xzf koral-x86_64-linux.tar.gz koral
install -Dm755 koral "$HOME/.local/bin/koral"
"$HOME/.local/bin/koral" --version
```

For the preview, expect `koral 2.0.0-alpha.6`. Run it without `--version` to open a window. On Arch, [`koral-bin-nightly`](https://aur.archlinux.org/packages/koral-bin-nightly) packages the preview; [`koral-bin`](https://aur.archlinux.org/packages/koral-bin) packages stable.

**Windows:** extract the entire ZIP, then open `koral-gui.exe`, or run the MSI. Keep the bundled ConPTY runtime with the executables for Kitty graphics. Use `koral.exe` for CLI commands. PowerShell supports command blocks; CMD works as a plain terminal. See the [compatibility matrix](docs/COMPATIBILITY.md) and [Windows preview notes](docs/WINDOWS_PREVIEW_VALIDATION.md) for tested drivers, clipboard behaviour, build steps and remaining limits.

## Try a command block

Open a Koral pane with Bash, Zsh, Fish or [Sharky](https://github.com/mafuzyk/sharky-shell). With `koral` on your `PATH`, try these lines in order:

```sh
printf '%s\n' coral kelp
koral @-1 | sort -r
```

You should see `kelp` followed by `coral`. `@-1` reads the previous finished block from the terminal grid. It returns displayed **text**, not the program's original stdout bytes. Use `@err` for the last failed command, or `koral diff-blocks @-2 @-1` to compare your last two results.

Click the marker next to a command to fold it. `Ctrl+Shift+L` jumps to the last failure, and `Ctrl+Shift+B` searches only the active block. Shell hooks for Bash, Zsh and Fish live in a private runtime directory; Koral doesn't write to your shell profiles. Other shells can still use the terminal without command marks.

## Make it yours

Open Settings with `Ctrl+Shift+,`. In Linux alpha.6, a **UI preset** controls the title bar, tabs and window buttons, independently of the colour theme. For example, edit `~/.config/koral/koral.conf`:

```conf
ui_preset gnome
theme catppuccin-mocha
window_decorations csd
auto_fold_lines 80
```

This uses GNOME-style controls and folds successful commands longer than 80 lines. Failed commands stay open. Set `auto_fold_lines 0` to turn that off. Linux config changes reload automatically.

Choose from `koral`, `macos`, `windows`, `gnome`, `minimal`, `cmd` and `powershell` presets. On Wayland, `window_decorations auto` can use the compositor's title bar; choose `csd` to see Koral's own controls. The Windows alpha.5 preview predates these presets and reads `%APPDATA%\koral\koral.conf`.

## Tabs, splits and scripting

`Ctrl+Shift+T` opens a tab. Split a pane to the right with `Ctrl+Shift+D` or down with `Ctrl+Shift+E`. From a shell running inside Koral, you can also control the current instance:

```sh
koral ctl split right
koral ctl list --json
koral ctl set-theme dracula
```

`KORAL_SOCKET` identifies the instance: a Unix socket on Linux or a local named pipe on Windows. Run `koral --help` for the launch syntax, output selectors and available command families.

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


## Gallery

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


## Further reading

- [Changelog](CHANGELOG.md): features by release, including which builds gained the seven presets.
- [Contribution guide](CONTRIBUTING.md), [Cargo manifest](Cargo.toml) and [Nix flake](flake.nix): Linux source builds use Rust 1.88+ and edition 2024. In a checkout of this branch, run `cargo build --release --locked` or `nix build .#koral` for the source package. The default Nix output targets stable, not the alpha.
- [Terminfo entry](assets/xterm-koral.terminfo): `koral +terminfo install` installs it locally. `koral +ssh` substitutes `xterm-256color` when your local TERM is `xterm-koral`, so the remote host need not have the entry.
- [Benchmark harness](scripts/bench.sh): run on an isolated display. Historical 1.2.1 and Kitty measurements came from separate runs; they are not a comparison of the current release.

## License

[GPL-3.0-only](LICENSE).
