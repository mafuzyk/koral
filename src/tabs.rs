use crate::blocks::{Activity, BlockStore};
use crate::config::UiPreset;

const MAX_TAB: f32 = 220.0;
const LEFT_INSET: f32 = 8.0;
pub const CLOSE_ZONE: f32 = 28.0;

pub struct Tabs<T> {
    items: Vec<T>,
    active: usize,
}

impl<T> Tabs<T> {
    pub fn new(first: T) -> Self {
        Self {
            items: vec![first],
            active: 0,
        }
    }
    pub fn len(&self) -> usize {
        self.items.len()
    }
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }
    pub fn active_index(&self) -> usize {
        self.active
    }
    pub fn active(&self) -> Option<&T> {
        self.items.get(self.active)
    }
    pub fn active_mut(&mut self) -> Option<&mut T> {
        self.items.get_mut(self.active)
    }
    pub fn push(&mut self, item: T) {
        self.items.push(item);
        self.active = self.items.len() - 1;
    }
    pub fn close(&mut self, index: usize) -> Option<T> {
        if index >= self.items.len() {
            return None;
        }
        let item = self.items.remove(index);
        if index < self.active {
            self.active -= 1;
        }
        self.active = self.active.min(self.items.len().saturating_sub(1));
        Some(item)
    }
    pub fn select(&mut self, index: usize) {
        if index < self.items.len() {
            self.active = index;
        }
    }
    pub fn next(&mut self) {
        if self.items.is_empty() {
            return;
        }
        self.active = (self.active + 1) % self.items.len();
    }
    pub fn previous(&mut self) {
        if self.items.is_empty() {
            return;
        }
        self.active = (self.active + self.items.len() - 1) % self.items.len();
    }
    pub fn move_tab(&mut self, from: usize, to: usize) {
        if from >= self.items.len() || to >= self.items.len() {
            return;
        }
        let item = self.items.remove(from);
        self.items.insert(to, item);
        self.active = match self.active {
            active if active == from => to,
            active if from < active && to >= active => active - 1,
            active if from > active && to <= active => active + 1,
            active => active,
        };
    }
    pub fn iter(&self) -> impl Iterator<Item = &T> {
        self.items.iter()
    }
    pub fn iter_mut(&mut self) -> impl Iterator<Item = &mut T> {
        self.items.iter_mut()
    }
}

const TITLE_LIMIT: usize = 256;

pub fn title(blocks: &BlockStore, program: Option<&str>, home: Option<&str>) -> String {
    let Some(latest) = blocks.latest() else {
        return program.unwrap_or("koral").to_string();
    };
    if blocks.activity() == Activity::Running {
        let command = latest
            .command
            .as_deref()
            .and_then(|command| command.lines().next());
        if let Some(name) = program.or(command) {
            return name.to_string();
        }
    }
    match latest.cwd.as_deref() {
        None => "koral".to_string(),
        Some(cwd) if Some(cwd) == home => "~".to_string(),
        Some(cwd) => cwd
            .rsplit('/')
            .next()
            .filter(|name| !name.is_empty())
            .unwrap_or("/")
            .to_string(),
    }
}

/// A title a program asked for, safe to show. None when nothing printable is left.
pub fn clean_title(text: &str) -> Option<String> {
    let title: String = text
        .chars()
        .filter(|ch| !ch.is_control())
        .take(TITLE_LIMIT)
        .collect();
    (!title.trim().is_empty()).then_some(title)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Ring {
    pub mark: bool,
    pub urgent: bool,
}

pub fn ring(active: bool, focused: bool) -> Ring {
    Ring {
        mark: !active,
        urgent: !focused,
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindowControl {
    Close,
    Minimize,
    Maximize,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ControlButton {
    pub kind: WindowControl,
    pub rect: Rect,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Bar {
    pub tabs: Vec<Rect>,
    pub new_tab: Rect,
    pub settings: Rect,
    pub controls: Vec<ControlButton>,
    pub badge: Option<Rect>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hit {
    Control(WindowControl),
    Tab(usize),
    Close(usize),
    New,
    Settings,
    Empty,
}

impl Rect {
    pub fn contains(&self, x: f32, y: f32) -> bool {
        (self.x..self.x + self.width).contains(&x) && (self.y..self.y + self.height).contains(&y)
    }
}

// shortcut: tabs keep shrinking past legibility, add scrolling if that ever hurts.
pub fn layout(count: usize, width: f32, height: f32) -> Bar {
    let settings = Rect {
        x: width - height,
        y: 0.0,
        width: height,
        height,
    };
    let room = (width - LEFT_INSET - height * 2.0).max(0.0);
    let tab = (room / count.max(1) as f32).min(MAX_TAB);
    let tabs: Vec<Rect> = (0..count)
        .map(|index| Rect {
            x: LEFT_INSET + index as f32 * tab,
            y: 0.0,
            width: tab,
            height,
        })
        .collect();
    let new_tab = Rect {
        x: LEFT_INSET + count as f32 * tab,
        y: 0.0,
        width: height,
        height,
    };
    Bar {
        tabs,
        new_tab,
        settings,
        controls: Vec::new(),
        badge: None,
    }
}

pub fn layout_with_style(
    count: usize,
    width: f32,
    height: f32,
    scale: f32,
    preset: UiPreset,
    show_controls: bool,
) -> Bar {
    match preset {
        UiPreset::Koral => layout(count, width, height),
        UiPreset::MacOs => layout_macos(count, width, height, scale, show_controls),
        UiPreset::Gnome => layout_gnome(count, width, height, scale, show_controls),
        UiPreset::Windows => {
            layout_right_controls(count, width, height, scale, 46.0 * scale, None, show_controls)
        }
        UiPreset::Cmd => layout_right_controls(
            count,
            width,
            height,
            scale,
            36.0 * scale,
            Some(48.0 * scale),
            show_controls,
        ),
        UiPreset::PowerShell => layout_right_controls(
            count,
            width,
            height,
            scale,
            42.0 * scale,
            Some(44.0 * scale),
            show_controls,
        ),
        UiPreset::Minimal => layout_minimal(count, width, height, scale),
    }
}

fn layout_macos(
    count: usize,
    width: f32,
    height: f32,
    scale: f32,
    show_controls: bool,
) -> Bar {
    let mut controls = Vec::new();
    let left_end = if show_controls {
        let start_x = 12.0 * scale;
        let btn_w = 20.0 * scale;
        for (i, kind) in [
            WindowControl::Close,
            WindowControl::Minimize,
            WindowControl::Maximize,
        ]
        .into_iter()
        .enumerate()
        {
            controls.push(ControlButton {
                kind,
                rect: Rect {
                    x: start_x + i as f32 * btn_w,
                    y: 0.0,
                    width: btn_w,
                    height,
                },
            });
        }
        start_x + 3.0 * btn_w + 8.0 * scale
    } else {
        10.0 * scale
    };
    let settings = Rect {
        x: (width - height).max(left_end),
        y: 0.0,
        width: height,
        height,
    };
    let new_tab = Rect {
        x: (settings.x - height).max(left_end),
        y: 0.0,
        width: height,
        height,
    };
    let room = (new_tab.x - left_end - 4.0 * scale).max(0.0);
    let max_tab = MAX_TAB * scale;
    let tabs = if count <= 1 {
        let tab_w = room.min(max_tab);
        let centered_x = ((width - tab_w) * 0.5).clamp(left_end, (new_tab.x - tab_w).max(left_end));
        (0..count)
            .map(|_| Rect {
                x: centered_x,
                y: 0.0,
                width: tab_w,
                height,
            })
            .collect()
    } else {
        let tab_w = (room / count as f32).min(max_tab);
        (0..count)
            .map(|i| Rect {
                x: left_end + i as f32 * tab_w,
                y: 0.0,
                width: tab_w,
                height,
            })
            .collect()
    };
    Bar {
        tabs,
        new_tab,
        settings,
        controls,
        badge: None,
    }
}

fn layout_gnome(
    count: usize,
    width: f32,
    height: f32,
    scale: f32,
    show_controls: bool,
) -> Bar {
    let margin = 6.0 * scale;
    let new_tab = Rect {
        x: margin,
        y: 0.0,
        width: height,
        height,
    };
    let left_end = new_tab.x + new_tab.width + margin;
    let mut controls = Vec::new();
    let right_limit = if show_controls {
        let btn_w = 30.0 * scale;
        let gap = 4.0 * scale;
        let total = 3.0 * btn_w + 2.0 * gap + margin;
        let start_x = (width - total).max(left_end);
        for (i, kind) in [
            WindowControl::Minimize,
            WindowControl::Maximize,
            WindowControl::Close,
        ]
        .into_iter()
        .enumerate()
        {
            controls.push(ControlButton {
                kind,
                rect: Rect {
                    x: start_x + i as f32 * (btn_w + gap),
                    y: 0.0,
                    width: btn_w,
                    height,
                },
            });
        }
        start_x - 2.0 * scale
    } else {
        (width - margin).max(left_end)
    };
    let settings = Rect {
        x: (right_limit - height).max(left_end),
        y: 0.0,
        width: height,
        height,
    };
    let room = (settings.x - left_end - margin).max(0.0);
    let max_tab = MAX_TAB * scale;
    let tabs = if count <= 1 {
        let tab_w = room.min(max_tab);
        let centered_x = ((width - tab_w) * 0.5)
            .clamp(left_end, (settings.x - margin - tab_w).max(left_end));
        (0..count)
            .map(|_| Rect {
                x: centered_x,
                y: 0.0,
                width: tab_w,
                height,
            })
            .collect()
    } else {
        let tab_w = (room / count as f32).min(max_tab);
        (0..count)
            .map(|i| Rect {
                x: left_end + i as f32 * tab_w,
                y: 0.0,
                width: tab_w,
                height,
            })
            .collect()
    };
    Bar {
        tabs,
        new_tab,
        settings,
        controls,
        badge: None,
    }
}

fn layout_right_controls(
    count: usize,
    width: f32,
    height: f32,
    scale: f32,
    btn_w: f32,
    badge_w: Option<f32>,
    show_controls: bool,
) -> Bar {
    let badge = badge_w.map(|bw| Rect {
        x: 6.0 * scale,
        y: 0.0,
        width: bw,
        height,
    });
    let left_end = badge.map_or(LEFT_INSET * scale, |b| b.x + b.width + 6.0 * scale);
    let mut controls = Vec::new();
    let controls_start = if show_controls {
        let start_x = (width - 3.0 * btn_w).max(left_end);
        for (i, kind) in [
            WindowControl::Minimize,
            WindowControl::Maximize,
            WindowControl::Close,
        ]
        .into_iter()
        .enumerate()
        {
            controls.push(ControlButton {
                kind,
                rect: Rect {
                    x: start_x + i as f32 * btn_w,
                    y: 0.0,
                    width: btn_w,
                    height,
                },
            });
        }
        start_x
    } else {
        width.max(left_end)
    };
    let settings = Rect {
        x: (controls_start - height).max(left_end),
        y: 0.0,
        width: height,
        height,
    };
    let room = (settings.x - left_end - height).max(0.0);
    let tab_w = (room / count.max(1) as f32).min(MAX_TAB * scale);
    let tabs: Vec<Rect> = (0..count)
        .map(|i| Rect {
            x: left_end + i as f32 * tab_w,
            y: 0.0,
            width: tab_w,
            height,
        })
        .collect();
    let new_tab = Rect {
        x: left_end + count as f32 * tab_w,
        y: 0.0,
        width: height,
        height,
    };
    Bar {
        tabs,
        new_tab,
        settings,
        controls,
        badge,
    }
}

fn layout_minimal(count: usize, width: f32, height: f32, scale: f32) -> Bar {
    let left_end = 4.0 * scale;
    let settings = Rect {
        x: (width - height).max(left_end),
        y: 0.0,
        width: height,
        height,
    };
    let room = (settings.x - left_end - height).max(0.0);
    let tab_w = (room / count.max(1) as f32).min(MAX_TAB * scale);
    let tabs: Vec<Rect> = (0..count)
        .map(|i| Rect {
            x: left_end + i as f32 * tab_w,
            y: 0.0,
            width: tab_w,
            height,
        })
        .collect();
    let new_tab = Rect {
        x: left_end + count as f32 * tab_w,
        y: 0.0,
        width: height,
        height,
    };
    Bar {
        tabs,
        new_tab,
        settings,
        controls: Vec::new(),
        badge: None,
    }
}

pub fn hit(bar: &Bar, x: f32, y: f32) -> Hit {
    for control in &bar.controls {
        if control.rect.contains(x, y) {
            return Hit::Control(control.kind);
        }
    }
    if bar.new_tab.contains(x, y) {
        return Hit::New;
    }
    if bar.settings.contains(x, y) {
        return Hit::Settings;
    }
    match bar.tabs.iter().position(|tab| tab.contains(x, y)) {
        Some(index) => {
            let tab = bar.tabs[index];
            // A narrow tab keeps its middle clickable: the zone never takes more than a third.
            if x >= tab.x + tab.width - CLOSE_ZONE.min(tab.width / 3.0) {
                Hit::Close(index)
            } else {
                Hit::Tab(index)
            }
        }
        None => Hit::Empty,
    }
}
