use std::sync::Arc;

use egui::{Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Stroke, TextStyle, Visuals};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Skin {
    /// 1-to-1 FastStone Windows Classic / Win10 crisp light gray & white aesthetic
    #[default]
    ClassicLight,
    /// FastStone Silver-Blue office skin
    SilverBlue,
    /// Modern dark mode
    Dark,
}

impl Skin {
    pub fn label_ru(self) -> &'static str {
        match self {
            Skin::ClassicLight => "Классическая (FastStone)",
            Skin::SilverBlue => "Серебристо-синяя",
            Skin::Dark => "Тёмная",
        }
    }

    pub fn label_en(self) -> &'static str {
        match self {
            Skin::ClassicLight => "Classic Light (FastStone)",
            Skin::SilverBlue => "Silver Blue",
            Skin::Dark => "Dark",
        }
    }
}

pub struct Palette {
    pub panel_bg: Color32,
    pub toolbar_bg: Color32,
    pub surface_bg: Color32,
    pub header_bg: Color32,
    pub border: Color32,
    pub accent: Color32,
    pub selection_bg: Color32,
    pub selection_border: Color32,
    pub text: Color32,
    pub text_muted: Color32,
    pub button_bg: Color32,
    pub button_hover: Color32,
    pub status_bg: Color32,
}

pub fn palette(skin: Skin) -> Palette {
    match skin {
        Skin::ClassicLight => Palette {
            panel_bg: Color32::from_rgb(240, 240, 240),
            toolbar_bg: Color32::from_rgb(245, 246, 247),
            surface_bg: Color32::WHITE,
            header_bg: Color32::from_rgb(230, 232, 236),
            border: Color32::from_rgb(176, 178, 184),
            accent: Color32::from_rgb(0, 120, 215),
            selection_bg: Color32::from_rgb(204, 232, 255),
            selection_border: Color32::from_rgb(0, 120, 215),
            text: Color32::from_rgb(24, 24, 24),
            text_muted: Color32::from_rgb(95, 98, 105),
            button_bg: Color32::from_rgb(225, 225, 225),
            button_hover: Color32::from_rgb(229, 241, 251),
            status_bg: Color32::from_rgb(236, 236, 236),
        },
        Skin::SilverBlue => Palette {
            panel_bg: Color32::from_rgb(227, 234, 243),
            toolbar_bg: Color32::from_rgb(235, 241, 249),
            surface_bg: Color32::WHITE,
            header_bg: Color32::from_rgb(209, 222, 238),
            border: Color32::from_rgb(148, 168, 194),
            accent: Color32::from_rgb(24, 96, 178),
            selection_bg: Color32::from_rgb(193, 219, 249),
            selection_border: Color32::from_rgb(49, 106, 197),
            text: Color32::from_rgb(20, 28, 38),
            text_muted: Color32::from_rgb(80, 96, 116),
            button_bg: Color32::from_rgb(218, 228, 242),
            button_hover: Color32::from_rgb(202, 222, 247),
            status_bg: Color32::from_rgb(217, 226, 238),
        },
        Skin::Dark => Palette {
            panel_bg: Color32::from_rgb(30, 33, 38),
            toolbar_bg: Color32::from_rgb(36, 40, 47),
            surface_bg: Color32::from_rgb(22, 25, 29),
            header_bg: Color32::from_rgb(42, 46, 54),
            border: Color32::from_rgb(68, 74, 84),
            accent: Color32::from_rgb(66, 153, 245),
            selection_bg: Color32::from_rgb(33, 73, 115),
            selection_border: Color32::from_rgb(76, 158, 245),
            text: Color32::from_rgb(232, 236, 242),
            text_muted: Color32::from_rgb(150, 158, 170),
            button_bg: Color32::from_rgb(48, 53, 62),
            button_hover: Color32::from_rgb(58, 69, 86),
            status_bg: Color32::from_rgb(26, 29, 34),
        },
    }
}

/// Load native OS Tahoma / Segoe UI / SFNS / Arial font so Cyrillic and Latin match
/// desktop FastStone typography cleanly across macOS and Windows.
pub fn install_system_fonts(ctx: &egui::Context) {
    let candidates: &[&str] = &[
        // macOS classic Tahoma (closest to Windows FastStone), SFNS, Arial
        "/System/Library/Fonts/Supplemental/Tahoma.ttf",
        "/System/Library/Fonts/Supplemental/Arial.ttf",
        "/System/Library/Fonts/SFNS.ttf",
        // Windows Segoe UI / Tahoma / Arial
        "C:\\Windows\\Fonts\\segoeui.ttf",
        "C:\\Windows\\Fonts\\tahoma.ttf",
        "C:\\Windows\\Fonts\\arial.ttf",
        // Linux fallback
        "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
    ];

    for path in candidates {
        if let Ok(bytes) = std::fs::read(path) {
            let mut fonts = FontDefinitions::default();
            fonts.font_data.insert(
                "faststone_ui".to_owned(),
                Arc::new(FontData::from_owned(bytes)),
            );
            fonts
                .families
                .entry(FontFamily::Proportional)
                .or_default()
                .insert(0, "faststone_ui".to_owned());
            fonts
                .families
                .entry(FontFamily::Monospace)
                .or_default()
                .push("faststone_ui".to_owned());
            ctx.set_fonts(fonts);
            return;
        }
    }
}

pub fn apply_skin(ctx: &egui::Context, skin: Skin) {
    let p = palette(skin);
    let mut visuals = match skin {
        Skin::Dark => Visuals::dark(),
        Skin::ClassicLight | Skin::SilverBlue => Visuals::light(),
    };

    visuals.panel_fill = p.panel_bg;
    visuals.window_fill = p.panel_bg;
    visuals.extreme_bg_color = p.surface_bg;
    visuals.faint_bg_color = p.header_bg;
    visuals.override_text_color = Some(p.text);

    visuals.selection.bg_fill = p.selection_bg;
    visuals.selection.stroke = Stroke::new(1.0, p.selection_border);

    let r2 = CornerRadius::same(2);
    visuals.window_corner_radius = CornerRadius::same(3);
    visuals.menu_corner_radius = CornerRadius::same(2);
    visuals.window_stroke = Stroke::new(1.0, p.border);

    visuals.widgets.noninteractive.bg_fill = p.panel_bg;
    visuals.widgets.noninteractive.weak_bg_fill = p.panel_bg;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, p.border);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0, p.text);
    visuals.widgets.noninteractive.corner_radius = r2;

    visuals.widgets.inactive.bg_fill = p.button_bg;
    visuals.widgets.inactive.weak_bg_fill = p.button_bg;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0, p.border);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0, p.text);
    visuals.widgets.inactive.corner_radius = r2;

    visuals.widgets.hovered.bg_fill = p.button_hover;
    visuals.widgets.hovered.weak_bg_fill = p.button_hover;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0, p.accent);
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0, p.text);
    visuals.widgets.hovered.corner_radius = r2;

    visuals.widgets.active.bg_fill = p.selection_bg;
    visuals.widgets.active.weak_bg_fill = p.selection_bg;
    visuals.widgets.active.bg_stroke = Stroke::new(1.0, p.accent);
    visuals.widgets.active.fg_stroke = Stroke::new(1.0, p.text);
    visuals.widgets.active.corner_radius = r2;

    visuals.widgets.open.bg_fill = p.selection_bg;
    visuals.widgets.open.weak_bg_fill = p.selection_bg;
    visuals.widgets.open.bg_stroke = Stroke::new(1.0, p.accent);
    visuals.widgets.open.corner_radius = r2;

    let target_theme = match skin {
        Skin::Dark => egui::Theme::Dark,
        Skin::ClassicLight | Skin::SilverBlue => egui::Theme::Light,
    };
    ctx.set_theme(match target_theme {
        egui::Theme::Dark => egui::ThemePreference::Dark,
        egui::Theme::Light => egui::ThemePreference::Light,
    });

    let mut style = (*ctx.style_of(target_theme)).clone();
    style.visuals = visuals;
    style.spacing.item_spacing = egui::vec2(5.0, 4.0);
    style.spacing.button_padding = egui::vec2(7.0, 3.0);
    style.spacing.indent = 16.0;
    style.spacing.interact_size = egui::vec2(34.0, 20.0);
    style.spacing.slider_width = 130.0;
    style.spacing.combo_width = 140.0;

    style.text_styles.insert(TextStyle::Body, FontId::proportional(12.5));
    style.text_styles.insert(TextStyle::Button, FontId::proportional(12.5));
    style.text_styles.insert(TextStyle::Small, FontId::proportional(11.0));
    style.text_styles.insert(TextStyle::Heading, FontId::proportional(14.0));
    style.text_styles.insert(TextStyle::Monospace, FontId::monospace(12.0));

    ctx.set_style_of(target_theme, style);
}
