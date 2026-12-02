use base64::Engine;
use base64::engine::general_purpose::STANDARD_NO_PAD;

const ESC: u8 = 0x1b;
const BEL: u8 = 0x07;
const GRAPHICS: &[u8] = b"\x1b_G";
const STATUS: &[u8] = b"\x1bP$q";
const PREFIXES: [&[u8]; 8] = [
    b"\x1b]133;",
    b"\x1b]7;",
    b"\x1b]777;notify;",
    b"\x1b]9;",
    b"\x1b]22;",
    b"\x1b]5522;",
    GRAPHICS,
    STATUS,
];
// The stream is untrusted: an unterminated mark must not grow without bound.
pub const MAX_MARK: usize = 64 * 1024;
// Programs send images in 4096-byte chunks, this leaves room for the ones that do not.
pub const MAX_GRAPHICS: usize = 2 * 1024 * 1024;
pub const MAX_STATUS: usize = 32;

/// Clipboard target for `OSC 5522`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClipboardLoc {
    Clipboard,
    Primary,
}

/// Extended clipboard request from Kitty `OSC 5522`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClipboardOp {
    Write {
        loc: ClipboardLoc,
        mime: String,
        data: Vec<u8>,
    },
    Read {
        loc: ClipboardLoc,
        mime: String,
    },
}

/// Tab progress indicator from ConEmu `OSC 9;4;<state>;<percent>`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Progress {
    Clear,
    Normal(u8),
    Error(u8),
    Indeterminate,
    Paused(u8),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Mark {
    PromptStart,
    PromptEnd,
    CommandStart(Option<String>),
    CommandEnd(Option<i32>),
    Cwd(String),
    Notify { title: String, body: String },
    Progress(Progress),
    CursorShape(Option<String>),
    Clipboard(ClipboardOp),
}

#[derive(Debug, PartialEq, Eq)]
pub enum Piece<'a> {
    Bytes(&'a [u8]),
    Mark(Mark),
    Graphics(&'a [u8]),
    Status(&'a [u8]),
}

enum Step {
    Keep,
    Release,
    Found(Mark),
    Graphics,
    Status,
}

/// Takes OSC 133, OSC 7, notifications, image commands and status queries out of a PTY stream; vte would drop them.
// shortcut: marks inside DCS or tmux passthrough also match, harmless for now.
#[derive(Default)]
pub struct Scanner {
    pending: Vec<u8>,
}

impl Scanner {
    pub fn feed(&mut self, input: &[u8], sink: &mut impl FnMut(Piece<'_>)) {
        let mut rest = input;
        while !rest.is_empty() {
            if self.pending.is_empty() {
                let Some(start) = memchr::memchr(ESC, rest) else {
                    sink(Piece::Bytes(rest));
                    return;
                };
                if start > 0 {
                    sink(Piece::Bytes(&rest[..start]));
                }
                self.pending.push(ESC);
                rest = &rest[start + 1..];
                continue;
            }

            let byte = rest[0];
            // A non-terminating escape can start the next sequence.
            if !matches!(byte, b'\\' | BEL)
                && self.pending.len() > 1
                && self.pending.last() == Some(&ESC)
            {
                sink(Piece::Bytes(&self.pending[..self.pending.len() - 1]));
                self.pending.truncate(1);
            }
            if byte == ESC && self.pending.last() == Some(&ESC) {
                sink(Piece::Bytes(&self.pending));
                self.pending.clear();
            }
            rest = &rest[1..];
            self.pending.push(byte);
            match self.step() {
                Step::Keep => {}
                Step::Release if byte == ESC => {
                    sink(Piece::Bytes(&self.pending[..self.pending.len() - 1]));
                    self.pending.truncate(1);
                }
                Step::Release => {
                    sink(Piece::Bytes(&self.pending));
                    self.pending.clear();
                }
                Step::Found(mark) => {
                    sink(Piece::Mark(mark));
                    self.pending.clear();
                }
                Step::Graphics => {
                    let end = self.pending.len() - 2;
                    sink(Piece::Graphics(&self.pending[2..end]));
                    self.pending.clear();
                }
                Step::Status => {
                    let end = self.pending.len() - 2;
                    sink(Piece::Status(&self.pending[STATUS.len()..end]));
                    self.pending.clear();
                }
            }
        }
    }

    fn step(&self) -> Step {
        let seen = self.pending.as_slice();
        if !PREFIXES.iter().any(|prefix| seen.starts_with(prefix)) {
            return if PREFIXES.iter().any(|prefix| prefix.starts_with(seen)) {
                Step::Keep
            } else {
                Step::Release
            };
        }

        let byte = seen[seen.len() - 1];
        let after_escape = seen[seen.len() - 2] == ESC;
        if seen.starts_with(GRAPHICS) {
            return match byte {
                b'\\' if after_escape => Step::Graphics,
                _ if after_escape || seen.len() >= MAX_GRAPHICS => Step::Release,
                _ => Step::Keep,
            };
        }
        if seen.starts_with(STATUS) {
            return match byte {
                b'\\' if after_escape => Step::Status,
                _ if after_escape || seen.len() >= MAX_STATUS => Step::Release,
                _ => Step::Keep,
            };
        }
        let body = match byte {
            BEL => &seen[2..seen.len() - 1],
            b'\\' if after_escape => &seen[2..seen.len() - 2],
            _ if after_escape || (byte < 0x20 && byte != ESC) || seen.len() >= MAX_MARK => {
                return Step::Release;
            }
            _ => return Step::Keep,
        };
        parse(body).map_or(Step::Release, Step::Found)
    }
}

fn parse(body: &[u8]) -> Option<Mark> {
    let body = std::str::from_utf8(body).ok()?;
    if let Some(url) = body.strip_prefix("7;") {
        let (host, path) = url.strip_prefix("file://")?.split_once('/')?;
        let path = percent_decode(path)?;
        #[cfg(windows)]
        {
            let drive_path = path.as_bytes().get(1) == Some(&b':')
                && path.as_bytes().first().is_some_and(u8::is_ascii_alphabetic)
                && path.as_bytes().get(2) == Some(&b'/');
            if !host.is_empty() && (!host.eq_ignore_ascii_case("localhost") || !drive_path) {
                return Some(Mark::Cwd(format!("//{host}/{path}")));
            }
            if drive_path {
                return Some(Mark::Cwd(path));
            }
        }
        #[cfg(not(windows))]
        let _ = host;
        return Some(Mark::Cwd(format!("/{path}")));
    }

    if let Some(rest) = body.strip_prefix("777;notify;") {
        let (title, body) = rest.split_once(';')?;
        return Some(Mark::Notify {
            title: title.to_string(),
            body: body.to_string(),
        });
    }
    if let Some(text) = body.strip_prefix("9;") {
        // ConEmu `OSC 9;4;...` progress sequences are handled here rather than as notifications.
        if let Some(prog) = text.strip_prefix("4;") {
            return parse_progress(prog).map(Mark::Progress);
        }
        let digits = text.chars().take_while(char::is_ascii_digit).count();
        let numeric_sub = digits > 0 && text[digits..].starts_with(';');
        return (!numeric_sub).then(|| Mark::Notify {
            title: String::new(),
            body: text.to_string(),
        });
    }

    if let Some(shape) = body.strip_prefix("22;") {
        if shape.is_empty() || shape == "default" {
            return Some(Mark::CursorShape(None));
        }
        return (shape.len() <= 64
            && shape
                .bytes()
                .all(|b| b.is_ascii_graphic() || b == b'-' || b == b'_'))
        .then(|| Mark::CursorShape(Some(shape.to_string())));
    }

    if let Some(rest) = body.strip_prefix("5522;") {
        return parse_5522(rest).map(Mark::Clipboard);
    }

    let mut params = body.strip_prefix("133;")?.split(';');
    match params.next()? {
        "A" => Some(Mark::PromptStart),
        "B" => Some(Mark::PromptEnd),
        "C" => Some(Mark::CommandStart(
            params
                .find_map(|param| param.strip_prefix("cmdline_url="))
                .and_then(percent_decode),
        )),
        "D" => Some(Mark::CommandEnd(
            params.next().and_then(|status| status.parse().ok()),
        )),
        _ => None,
    }
}

fn percent_decode(text: &str) -> Option<String> {
    let mut decoded = Vec::with_capacity(text.len());
    let mut bytes = text.bytes();
    while let Some(byte) = bytes.next() {
        decoded.push(if byte == b'%' {
            let high = (bytes.next()? as char).to_digit(16)?;
            let low = (bytes.next()? as char).to_digit(16)?;
            (high * 16 + low) as u8
        } else {
            byte
        });
    }
    String::from_utf8(decoded).ok()
}

fn parse_progress(rest: &str) -> Option<Progress> {
    let mut parts = rest.split(';');
    let state = parts.next()?;
    let pct = match parts.next() {
        None | Some("") => 0,
        Some(raw) => raw.parse::<u16>().ok()?.min(100) as u8,
    };
    if parts.next().is_some() {
        return None;
    }
    match state {
        "0" => Some(Progress::Clear),
        "1" => Some(Progress::Normal(pct)),
        "2" => Some(Progress::Error(pct)),
        "3" => Some(Progress::Indeterminate),
        "4" => Some(Progress::Paused(pct)),
        _ => None,
    }
}

fn parse_5522(rest: &str) -> Option<ClipboardOp> {
    let (meta, payload) = match rest.split_once(';') {
        Some((m, p)) => (m, Some(p)),
        None => (rest, None),
    };
    let mut op_type = None;
    let mut mime = "text/plain";
    let mut loc = ClipboardLoc::Clipboard;

    for pair in meta.split(':').filter(|part| !part.is_empty()) {
        let (key, value) = pair.split_once('=')?;
        match key {
            "type" => op_type = Some(value),
            "mime" => mime = value,
            "loc" => {
                loc = match value {
                    "clipboard" => ClipboardLoc::Clipboard,
                    "primary" => ClipboardLoc::Primary,
                    _ => return None,
                };
            }
            _ => {}
        }
    }

    if !matches!(mime, "text/plain" | "image/png") && !mime.starts_with("text/plain;") {
        return None;
    }

    match op_type? {
        "read" => Some(ClipboardOp::Read {
            loc,
            mime: mime.to_string(),
        }),
        "write" | "wdata" => {
            let b64 = payload?;
            let clean: String = b64
                .chars()
                .filter(|ch| !ch.is_ascii_whitespace() && *ch != '=')
                .collect();
            let data = STANDARD_NO_PAD.decode(clean.as_bytes()).ok()?;
            Some(ClipboardOp::Write {
                loc,
                mime: mime.to_string(),
                data,
            })
        }
        _ => None,
    }
}
