use crate::models::ThemeMode;
use egui::{Color32, CornerRadius, Margin, Shadow, Stroke, Style, Theme, ThemePreference, Visuals};

#[derive(Debug, Clone, Copy)]
pub struct Palette {
    pub bg: Color32,
    pub surface: Color32,
    pub surface_alt: Color32,
    pub border: Color32,
    pub primary: Color32,
    pub primary_container: Color32,
    pub on_primary: Color32,
    pub text: Color32,
    pub text_muted: Color32,
    pub cached: Color32,
    pub uncached: Color32,
    pub dotcom: Color32,
    pub success: Color32,
    pub success_bg: Color32,
    pub warning: Color32,
    pub warning_bg: Color32,
    pub error: Color32,
    pub error_bg: Color32,
    pub proto_err: Color32,
    pub proto_err_bg: Color32,
    pub system_badge_bg: Color32,
}

impl Palette {
    pub fn for_mode(mode: ThemeMode) -> Self {
        match mode {
            ThemeMode::Light => Self {
                bg: Color32::from_rgb(248, 249, 250),                // #F8F9FA
                surface: Color32::from_rgb(255, 255, 255),           // #FFFFFF
                surface_alt: Color32::from_rgb(241, 243, 244),       // #F1F3F4
                border: Color32::from_rgb(218, 220, 224),            // #DADCE0
                primary: Color32::from_rgb(26, 115, 232),            // #1A73E8
                primary_container: Color32::from_rgb(210, 227, 252), // #D2E3FC
                on_primary: Color32::WHITE,
                text: Color32::from_rgb(32, 33, 36),                 // #202124
                text_muted: Color32::from_rgb(95, 99, 104),          // #5F6368
                cached: Color32::from_rgb(26, 115, 232),             // Google Blue
                uncached: Color32::from_rgb(19, 115, 51),            // Google Green
                dotcom: Color32::from_rgb(227, 116, 0),              // Amber
                success: Color32::from_rgb(19, 115, 51),
                success_bg: Color32::from_rgb(230, 244, 234),
                warning: Color32::from_rgb(176, 96, 0),
                warning_bg: Color32::from_rgb(254, 247, 224),
                error: Color32::from_rgb(197, 34, 31),
                error_bg: Color32::from_rgb(252, 232, 230),
                proto_err: Color32::from_rgb(118, 39, 187),
                proto_err_bg: Color32::from_rgb(243, 232, 253),
                system_badge_bg: Color32::from_rgb(210, 227, 252),
            },
            ThemeMode::Dark => Self {
                bg: Color32::from_rgb(18, 19, 22),                   // #121316
                surface: Color32::from_rgb(30, 31, 36),              // #1E1F24
                surface_alt: Color32::from_rgb(40, 42, 48),          // #282A30
                border: Color32::from_rgb(60, 64, 67),               // #3C4043
                primary: Color32::from_rgb(138, 180, 248),           // #8AB4F8
                primary_container: Color32::from_rgb(29, 58, 95),    // #1D3A5F
                on_primary: Color32::from_rgb(18, 19, 22),
                text: Color32::from_rgb(232, 234, 237),              // #E8EAED
                text_muted: Color32::from_rgb(154, 160, 166),        // #9AA0A6
                cached: Color32::from_rgb(138, 180, 248),            // Light Blue
                uncached: Color32::from_rgb(129, 201, 149),          // Light Green
                dotcom: Color32::from_rgb(253, 214, 99),             // Light Amber
                success: Color32::from_rgb(129, 201, 149),
                success_bg: Color32::from_rgb(26, 56, 36),
                warning: Color32::from_rgb(253, 214, 99),
                warning_bg: Color32::from_rgb(66, 52, 18),
                error: Color32::from_rgb(242, 139, 130),
                error_bg: Color32::from_rgb(76, 34, 34),
                proto_err: Color32::from_rgb(215, 174, 251),
                proto_err_bg: Color32::from_rgb(62, 34, 92),
                system_badge_bg: Color32::from_rgb(29, 58, 95),
            },
        }
    }
}

pub fn build_style(mode: ThemeMode) -> Style {
    let p = Palette::for_mode(mode);
    let mut visuals = match mode {
        ThemeMode::Light => Visuals::light(),
        ThemeMode::Dark => Visuals::dark(),
    };

    visuals.panel_fill = p.bg;
    visuals.window_fill = p.surface;
    visuals.extreme_bg_color = p.surface_alt;
    visuals.faint_bg_color = p.surface_alt;
    visuals.code_bg_color = p.surface_alt;
    visuals.hyperlink_color = p.primary;
    visuals.warn_fg_color = p.warning;
    visuals.error_fg_color = p.error;
    visuals.override_text_color = Some(p.text);
    visuals.selection.bg_fill = p.primary_container;
    visuals.selection.stroke = Stroke::new(1.0_f32, p.primary);
    visuals.striped = true;

    visuals.widgets.noninteractive.bg_fill = p.surface;
    visuals.widgets.noninteractive.weak_bg_fill = p.surface;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, p.border);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, p.text);
    visuals.widgets.noninteractive.corner_radius = CornerRadius::same(7);

    visuals.widgets.inactive.bg_fill = p.surface_alt;
    visuals.widgets.inactive.weak_bg_fill = p.surface_alt;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, p.border);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, p.text);
    visuals.widgets.inactive.corner_radius = CornerRadius::same(7);

    visuals.widgets.hovered.bg_fill = p.primary_container;
    visuals.widgets.hovered.weak_bg_fill = p.primary_container;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, p.primary);
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, p.text);
    visuals.widgets.hovered.corner_radius = CornerRadius::same(7);

    visuals.widgets.active.bg_fill = p.primary_container;
    visuals.widgets.active.weak_bg_fill = p.primary_container;
    visuals.widgets.active.bg_stroke = Stroke::new(1.0_f32, p.primary);
    // egui::Visuals::strong_text_color() reads widgets.active.text_color() — must match p.text!
    visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, p.text);
    visuals.widgets.active.corner_radius = CornerRadius::same(7);

    visuals.widgets.open.bg_fill = p.primary_container;
    visuals.widgets.open.weak_bg_fill = p.primary_container;
    visuals.widgets.open.bg_stroke = Stroke::new(1.0_f32, p.primary);
    visuals.widgets.open.fg_stroke = Stroke::new(1.0_f32, p.text);
    visuals.widgets.open.corner_radius = CornerRadius::same(7);

    visuals.window_corner_radius = CornerRadius::same(10);
    visuals.window_stroke = Stroke::new(1.0_f32, p.border);
    visuals.popup_shadow = Shadow {
        offset: [0, 4],
        blur: 12,
        spread: 0,
        color: match mode {
            ThemeMode::Light => Color32::from_black_alpha(28),
            ThemeMode::Dark => Color32::from_black_alpha(120),
        },
    };
    visuals.window_shadow = visuals.popup_shadow;

    let mut style = Style {
        visuals,
        ..Default::default()
    };
    // Keep spacing and padding identical across both themes and from frame 1
    style.spacing.item_spacing = egui::vec2(8.0, 6.0);
    style.spacing.button_padding = egui::vec2(10.0, 4.0);
    style.spacing.window_margin = Margin::same(14);
    style.spacing.interact_size = egui::vec2(32.0, 24.0);
    style.spacing.scroll = egui::style::ScrollStyle::floating();
    style
}

pub fn apply_theme(ctx: &egui::Context, mode: ThemeMode) {
    let pref = match mode {
        ThemeMode::Light => ThemePreference::Light,
        ThemeMode::Dark => ThemePreference::Dark,
    };
    // Register both Light and Dark styles explicitly and let egui switch between them
    // without calling ctx.set_style(...) (which would overwrite the PREVIOUS theme slot!).
    ctx.set_style_of(Theme::Light, build_style(ThemeMode::Light));
    ctx.set_style_of(Theme::Dark, build_style(ThemeMode::Dark));
    ctx.set_theme(pref);
}

pub fn card_frame(p: Palette) -> egui::Frame {
    egui::Frame::new()
        .fill(p.surface)
        .stroke(Stroke::new(1.0_f32, p.border))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::same(12))
}

pub fn badge(ui: &mut egui::Ui, text: &str, fg: Color32, bg: Color32) {
    egui::Frame::new()
        .fill(bg)
        .corner_radius(CornerRadius::same(5))
        .inner_margin(Margin::symmetric(6, 2))
        .show(ui, |ui| {
            ui.label(egui::RichText::new(text).color(fg).size(10.5).strong());
        });
}
