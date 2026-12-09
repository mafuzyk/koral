<div align="center">

<h1>Koral</h1>

<p>A Wayland terminal that lets you fold one command's output without losing the next prompt.</p>

<p><a href="https://github.com/mafuzyk/koral/releases/tag/v1.2.2">Stable 1.2.2 · Linux</a> · <a href="https://github.com/mafuzyk/koral/tree/main">2.0 preview</a></p>

<img src="assets/screenshot.png" alt="A folded Sharky command above an inline image, with exit status beside the output" />

</div>

## Start here

With [Sharky](https://github.com/mafuzyk/sharky-shell), each command gets a marker and a duration. Click the marker to fold a long build log, or press `Ctrl+Shift+G` to copy just that command's output. If you use another shell, you still get tabs, splits, scrollback search and inline images. Command navigation needs the marks Sharky emits.

### Install on Linux x86-64

On Arch, install [`koral-bin`](https://aur.archlinux.org/packages/koral-bin) with your AUR helper. Or download the [stable tarball](https://github.com/mafuzyk/koral/releases/download/v1.2.2/koral-x86_64-linux.tar.gz) and its [SHA256SUMS](https://github.com/mafuzyk/koral/releases/download/v1.2.2/SHA256SUMS) into an empty directory. From that directory:

```sh
sha256sum -c SHA256SUMS
tar -xzf koral-x86_64-linux.tar.gz koral
install -Dm755 koral "$HOME/.local/bin/koral"
"$HOME/.local/bin/koral" --version
```

The last command should print `koral 1.2.2`. Run the binary without `--version` to open a terminal in your Wayland session.

<details>
<summary>Build the stable source instead (Rust or Nix)</summary>

Use a checkout of [the stable branch](https://github.com/mafuzyk/koral/tree/stable). The [manifest](Cargo.toml) specifies Rust 1.88 or newer, edition 2024.

```sh
cargo build --release --locked
./target/release/koral
```

The [Nix flake](flake.nix) also provides the source package as `nix build .#koral` on x86-64 Linux.

</details>

## Shortcuts

| Keys | Action |
| --- | --- |
| `ctrl+shift+t` | New tab |
| `ctrl+shift+w` | Close tab |
| `ctrl+tab`, `ctrl+shift+tab` | Next and previous tab |
| `alt+1` to `alt+9` | Go to a tab |
| `ctrl+shift+d` | Split pane right |
| `ctrl+shift+e` | Split pane down |
| `ctrl+shift+q` | Close pane |
| `ctrl+shift+left/right/up/down` | Focus adjacent pane |
| `ctrl+alt+shift+left/right/up/down` | Resize pane divider |
| `ctrl+shift+c`, `ctrl+shift+v` | Copy and paste |
| `ctrl+shift+z`, `ctrl+shift+x` | Previous and next prompt |
| `ctrl+shift+f` | Fold or open a command |
| `ctrl+shift+g` | Copy a command's output |
| `ctrl+shift+s` | Search the scrollback |
| `ctrl+=`, `ctrl+-`, also with `shift`; `ctrl+shift+0` | Zoom in, out and back |
| `shift+pageup`, `shift+pagedown` | Scroll a page |
| `ctrl+shift+,` | Settings tab |

Click the marker to the left of a command to fold it. Drag pane dividers or click a pane to focus it. Selecting text copies it to
the primary selection, and the middle button pastes it. Double-click selects a
word, triple-click a line, and `ctrl+alt` with a drag a block.

In the search bar, Enter (or `up`/`down`) steps through matches with an `N/M` counter, `shift+enter` goes downward, and
Esc closes it. Lowercase queries ignore case.

Hold `ctrl` over a link or local file path (`path/to/file.rs:42`) to see its real target, and `ctrl`+click to open it. When a
program uses the mouse, `ctrl+shift`+click opens it. Only `http`, `https`, `mailto`
and `file` links open, through `xdg-open`.

## Configuration

The default font is IosevkaTerm Nerd Font Mono. If it is missing or proportional, Settings shows which fixed-width font Koral uses instead.

Use the gear in the tab strip (`ctrl+shift+,`) to open the Settings tab, or edit `~/.config/koral/config.sharky` (changes reload automatically):

```
polyp theme "catppuccin-mocha"
polyp font "IosevkaTerm Nerd Font Mono"
polyp font_size 13.5
polyp font_weight 500
polyp bold_weight 800
polyp bold_italic_weight 900
polyp italic_style oblique
polyp opacity 0.8
polyp padding 8
polyp scrollback 10000
polyp clipboard_read off
polyp shell /usr/bin/sharky
polyp matugen off
bind ctrl+shift+n new_tab
bind ctrl+shift+t unbind
```

On Wayland, `polyp window_decorations auto` lets Koral choose the title bar. You can request `ssd` (compositor), `csd` (Koral) or `none`. If the compositor cannot draw a requested title bar, Koral draws its own.

Built-in themes (`koral`, `sharky`, `terminal`, `dracula`, `catppuccin-mocha`, `catppuccin-macchiato`, `catppuccin-frappe`, `catppuccin-latte`, `tokyo-night`, `gruvbox-dark`, `nord`, `rose-pine`, `one-dark`, `solarized-dark`) can be selected in the Settings tab with a live preview palette or set with `polyp theme`. `font_weight` goes from 100 to 900, `scrollback` from `0` to `1000000`, `clipboard_read` controls OSC 52 clipboard reads, and `bind <shortcut> <action>` overrides or unbinds shortcuts. With `polyp theme sharky` (default), colours come from `theme.sharky`.

With `polyp matugen on`, Koral adds its template to your matugen config and takes its
colours from the next wallpaper change.

## CLI & Remote Control

```sh
koral --cwd ~/projects --title work --class dev.koral -e fish
koral ctl split right
koral ctl focus left
koral ctl new-tab --title logs --cwd /var/log -e tail -f syslog
koral ctl set-theme dracula
koral ctl open-settings
koral ctl list
```

Running terminals listen on `$KORAL_SOCKET` (`$XDG_RUNTIME_DIR/koral-<pid>.sock`) with `0600` permissions.

To pick your shell, set `KORAL_SHELL` or the `shell` option in your config. Otherwise, Koral looks for Sharky on `PATH` or in `~/.local/bin` before falling back to `$SHELL`.

## Images and video

Koral speaks the kitty graphics protocol, so `mpv --vo=kitty` and other programs
that use it work.

Programs can set the tab title, ring the bell and send desktop notifications with
`OSC 777` or `OSC 9`. Notifications need `libnotify`, and links need `xdg-utils`.

## Licence

GPL-3.0-only. See [LICENSE](LICENSE).
