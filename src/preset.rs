use crate::config::UiPreset;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ControlsPlacement {
    None,
    Left,
    Right,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ControlsKind {
    None,
    MacOs,
    Windows,
    Gnome,
    Classic,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TabStyle {
    KoralCutout,
    MacOsUnified,
    WindowsFluent,
    GnomeAdwaita,
    MinimalFlat,
    CmdClassic,
    PowerShellBar,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PresetStyle {
    pub strip_height: f32,
    pub tab_top: f32,
    pub tab_radius: f32,
    pub default_corner_radius: f32,
    pub panel_radius: f32,
    pub control_radius: f32,
    pub controls_placement: ControlsPlacement,
    pub controls_kind: ControlsKind,
    pub tab_style: TabStyle,
    pub window_border_alpha: f32,
    pub header_separator: bool,
    pub center_single_title: bool,
    pub badge: Option<&'static str>,
    pub divider_thickness: f32,
}

pub fn style(preset: UiPreset) -> PresetStyle {
    match preset {
        UiPreset::Koral => PresetStyle {
            strip_height: 38.0,
            tab_top: 6.0,
            tab_radius: 10.0,
            default_corner_radius: 0.0,
            panel_radius: 10.0,
            control_radius: 6.0,
            controls_placement: ControlsPlacement::None,
            controls_kind: ControlsKind::None,
            tab_style: TabStyle::KoralCutout,
            window_border_alpha: 0.0,
            header_separator: false,
            center_single_title: false,
            badge: None,
            divider_thickness: 2.0,
        },
        UiPreset::MacOs => PresetStyle {
            strip_height: 38.0,
            tab_top: 6.0,
            tab_radius: 8.0,
            default_corner_radius: 12.0,
            panel_radius: 12.0,
            control_radius: 7.0,
            controls_placement: ControlsPlacement::Left,
            controls_kind: ControlsKind::MacOs,
            tab_style: TabStyle::MacOsUnified,
            window_border_alpha: 0.14,
            header_separator: true,
            center_single_title: true,
            badge: None,
            divider_thickness: 1.0,
        },
        UiPreset::Windows => PresetStyle {
            strip_height: 36.0,
            tab_top: 6.0,
            tab_radius: 8.0,
            default_corner_radius: 8.0,
            panel_radius: 8.0,
            control_radius: 4.0,
            controls_placement: ControlsPlacement::Right,
            controls_kind: ControlsKind::Windows,
            tab_style: TabStyle::WindowsFluent,
            window_border_alpha: 0.14,
            header_separator: false,
            center_single_title: false,
            badge: None,
            divider_thickness: 1.0,
        },
        UiPreset::Gnome => PresetStyle {
            strip_height: 40.0,
            tab_top: 6.0,
            tab_radius: 8.0,
            default_corner_radius: 12.0,
            panel_radius: 12.0,
            control_radius: 8.0,
            controls_placement: ControlsPlacement::Right,
            controls_kind: ControlsKind::Gnome,
            tab_style: TabStyle::GnomeAdwaita,
            window_border_alpha: 0.15,
            header_separator: true,
            center_single_title: true,
            badge: None,
            divider_thickness: 1.0,
        },
        UiPreset::Minimal => PresetStyle {
            strip_height: 28.0,
            tab_top: 0.0,
            tab_radius: 0.0,
            default_corner_radius: 0.0,
            panel_radius: 4.0,
            control_radius: 2.0,
            controls_placement: ControlsPlacement::None,
            controls_kind: ControlsKind::None,
            tab_style: TabStyle::MinimalFlat,
            window_border_alpha: 0.0,
            header_separator: true,
            center_single_title: false,
            badge: None,
            divider_thickness: 1.0,
        },
        UiPreset::Cmd => PresetStyle {
            strip_height: 32.0,
            tab_top: 3.0,
            tab_radius: 0.0,
            default_corner_radius: 0.0,
            panel_radius: 0.0,
            control_radius: 0.0,
            controls_placement: ControlsPlacement::Right,
            controls_kind: ControlsKind::Classic,
            tab_style: TabStyle::CmdClassic,
            window_border_alpha: 0.30,
            header_separator: true,
            center_single_title: false,
            badge: Some("C:\\>"),
            divider_thickness: 2.0,
        },
        UiPreset::PowerShell => PresetStyle {
            strip_height: 34.0,
            tab_top: 4.0,
            tab_radius: 4.0,
            default_corner_radius: 4.0,
            panel_radius: 4.0,
            control_radius: 3.0,
            controls_placement: ControlsPlacement::Right,
            controls_kind: ControlsKind::Classic,
            tab_style: TabStyle::PowerShellBar,
            window_border_alpha: 0.22,
            header_separator: true,
            center_single_title: false,
            badge: Some("PS>"),
            divider_thickness: 1.5,
        },
    }
}

/// Effective CSD corner radius in logical pixels; disabled automatically under native SSD or when maximized/fullscreen.
pub fn effective_corner_radius(
    preset: UiPreset,
    override_radius: Option<f32>,
    native_ssd: bool,
    maximized_or_fullscreen: bool,
) -> f32 {
    if native_ssd || maximized_or_fullscreen {
        return 0.0;
    }
    override_radius
        .unwrap_or_else(|| style(preset).default_corner_radius)
        .clamp(0.0, 32.0)
}
