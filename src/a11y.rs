use accesskit::{Node, NodeId, Role, TreeId, TreeInfo, TreeUpdate};
use alacritty_terminal::event::EventListener;
use alacritty_terminal::grid::Dimensions;
use alacritty_terminal::index::Column;
use alacritty_terminal::term::Term;
use alacritty_terminal::term::cell::Flags;

use crate::frame;
use crate::view::{Row, without_anchors};

pub const ROOT_ID: NodeId = NodeId(0);
pub const TERMINAL_ID: NodeId = NodeId(1);
pub const MAX_VISIBLE_LINES: usize = 256;

/// Builds a bounded AccessKit snapshot of the active window and terminal pane.
pub fn build_tree(
    window_title: &str,
    active_tab_title: &str,
    visible_lines: &[String],
    focused: bool,
) -> TreeUpdate {
    let mut line_ids = Vec::with_capacity(visible_lines.len().min(MAX_VISIBLE_LINES));
    let mut line_nodes = Vec::with_capacity(visible_lines.len().min(MAX_VISIBLE_LINES));

    let count = visible_lines.len().min(MAX_VISIBLE_LINES);
    for (idx, text) in visible_lines.iter().take(count).enumerate() {
        let id = NodeId((idx + 2) as u64);
        let mut line = Node::new(Role::TextRun);
        // Text providers need UTF-8 character boundaries; a value alone
        // exposes an empty document range through Windows UI Automation.
        let mut value = text.clone();
        if idx + 1 < count {
            value.push('\n');
        }
        let lengths: Vec<u8> = value.chars().map(|ch| ch.len_utf8() as u8).collect();
        let starts: Vec<u8> = value
            .chars()
            .enumerate()
            .scan(true, |space, (i, ch)| {
                let start = *space && !ch.is_whitespace();
                *space = ch.is_whitespace();
                Some(start.then_some(i))
            })
            .flatten()
            .filter_map(|index| u8::try_from(index).ok())
            .collect();
        line.set_character_lengths(lengths);
        line.set_word_starts(starts);
        line.set_value(value);
        line_nodes.push((id, line));
        line_ids.push(id);
    }

    let mut terminal = Node::new(Role::Terminal);
    terminal.set_label(active_tab_title);
    terminal.set_read_only();
    terminal.set_children(line_ids);

    let mut root = Node::new(Role::Window);
    root.set_label(window_title);
    root.set_children(vec![TERMINAL_ID]);

    let mut nodes = Vec::with_capacity(line_nodes.len() + 2);
    nodes.push((ROOT_ID, root));
    nodes.push((TERMINAL_ID, terminal));
    nodes.extend(line_nodes);

    let mut info = TreeInfo::new(ROOT_ID);
    info.toolkit_name = Some("koral".to_string());
    info.toolkit_version = Some(env!("CARGO_PKG_VERSION").to_string());

    TreeUpdate {
        nodes,
        tree: Some(info),
        tree_id: TreeId::ROOT,
        focus: if focused { TERMINAL_ID } else { ROOT_ID },
    }
}

/// Extracts plain visible lines for the active viewport without private-use anchor codepoints.
pub fn visible_lines<L: EventListener>(
    term: &Term<L>,
    rows: &[Row],
    scroll: usize,
    lines: usize,
) -> Vec<String> {
    let top = frame::visible_top(rows, lines, scroll);
    let end = rows.len().min(top + lines);
    let cols = term.columns();
    let grid = term.grid();
    rows[top..end]
        .iter()
        .map(|row| {
            let mut text = String::with_capacity(cols);
            for col in 0..cols {
                let cell = &grid[row.line][Column(col)];
                if cell
                    .flags
                    .intersects(Flags::WIDE_CHAR_SPACER | Flags::LEADING_WIDE_CHAR_SPACER)
                {
                    continue;
                }
                text.push(cell.c);
                if let Some(extra) = cell.zerowidth() {
                    text.extend(extra.iter().copied());
                }
            }
            let cleaned = without_anchors(&text);
            cleaned.trim_end().to_string()
        })
        .collect()
}
