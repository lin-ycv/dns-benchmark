use crate::i18n::I18n;
use crate::models::{BenchmarkConfig, IpMode, ThemeMode};
use crate::ui::theme::Palette;
use egui::{CornerRadius, RichText, Stroke};

pub struct ToolbarActions {
    pub start_clicked: bool,
    pub stop_clicked: bool,
    pub config_changed: bool,
    pub theme_toggled: bool,
    pub new_locale: Option<String>,
}

pub fn render_toolbar(
    ui: &mut egui::Ui,
    config: &mut BenchmarkConfig,
    i18n: &I18n,
    p: Palette,
    is_running: bool,
) -> ToolbarActions {
    let mut actions = ToolbarActions {
        start_clicked: false,
        stop_clicked: false,
        config_changed: false,
        theme_toggled: false,
        new_locale: None,
    };

    ui.vertical(|ui| {
        // Row 1: egui::Sides avoids right_to_left 1-frame resize jitter & collisions
        egui::Sides::new().show(
            ui,
            |ui| {
                ui.add(
                    egui::Label::new(
                        RichText::new(i18n.t("app_title"))
                            .size(16.0)
                            .strong()
                            .color(p.text),
                    )
                    .truncate(),
                );
                ui.add_space(6.0);

                if is_running {
                    let btn = egui::Button::new(
                        RichText::new(format!("■  {}", i18n.t("btn_stop")))
                            .color(p.error)
                            .strong(),
                    )
                    .fill(p.error_bg)
                    .stroke(Stroke::new(1.0_f32, p.error))
                    .corner_radius(CornerRadius::same(7));
                    if ui.add(btn).clicked() {
                        actions.stop_clicked = true;
                    }
                } else {
                    let btn = egui::Button::new(
                        RichText::new(format!("▶  {}", i18n.t("btn_start")))
                            .color(p.on_primary)
                            .strong(),
                    )
                    .fill(p.primary)
                    .stroke(Stroke::NONE)
                    .corner_radius(CornerRadius::same(7));
                    if ui.add(btn).clicked() {
                        actions.start_clicked = true;
                    }
                }
            },
            |ui| {
                let theme_text = match config.theme {
                    ThemeMode::Light => i18n.t("btn_theme_dark"),
                    ThemeMode::Dark => i18n.t("btn_theme_light"),
                };
                if ui.button(theme_text).clicked() {
                    config.theme = match config.theme {
                        ThemeMode::Light => ThemeMode::Dark,
                        ThemeMode::Dark => ThemeMode::Light,
                    };
                    actions.theme_toggled = true;
                    actions.config_changed = true;
                }

                let current_code = i18n.active_code().to_string();
                let current_display = i18n
                    .available()
                    .iter()
                    .find(|l| l.code == current_code)
                    .map(|l| l.display_name.as_str())
                    .unwrap_or(&current_code);

                egui::ComboBox::from_id_salt("locale_combo")
                    .selected_text(current_display)
                    .width(134.0)
                    .show_ui(ui, |ui| {
                        for loc in i18n.available() {
                            if ui
                                .selectable_label(loc.code == current_code, &loc.display_name)
                                .clicked()
                                && loc.code != current_code
                            {
                                actions.new_locale = Some(loc.code.clone());
                            }
                        }
                    });
            },
        );

        ui.add_space(6.0);

        // Row 2: Greedy bin-packing of indivisible (label + control) groups.
        // Groups never split mid-pair; breaks happen strictly between groups.
        let avail = ui.available_width();
        #[derive(Clone, Copy)]
        enum ControlGroup {
            Protocols,
            IpMode,
            Timeout,
            Rounds,
        }
        let groups: [(ControlGroup, f32); 4] = [
            (ControlGroup::Protocols, 290.0),
            (ControlGroup::IpMode, 185.0),
            (ControlGroup::Timeout, 150.0),
            (ControlGroup::Rounds, 108.0),
        ];
        let divider_w = 18.0;
        let mut rows: Vec<Vec<ControlGroup>> = Vec::new();
        let mut cur_row: Vec<ControlGroup> = Vec::new();
        let mut cur_w = 0.0_f32;
        for (g, w) in groups {
            let needed = if cur_row.is_empty() { w } else { divider_w + w };
            if !cur_row.is_empty() && cur_w + needed > avail {
                rows.push(cur_row);
                cur_row = vec![g];
                cur_w = w;
            } else {
                cur_row.push(g);
                cur_w += needed;
            }
        }
        if !cur_row.is_empty() {
            rows.push(cur_row);
        }

        ui.add_enabled_ui(!is_running, |ui| {
            for row in rows {
                ui.horizontal(|ui| {
                    for (i, g) in row.into_iter().enumerate() {
                        if i > 0 {
                            dot_divider(ui, p);
                        }
                        match g {
                            ControlGroup::Protocols => {
                                render_protocol_group(ui, config, i18n, p, &mut actions)
                            }
                            ControlGroup::IpMode => {
                                render_ip_mode_group(ui, config, i18n, p, &mut actions)
                            }
                            ControlGroup::Timeout => {
                                render_timeout_group(ui, config, i18n, p, &mut actions)
                            }
                            ControlGroup::Rounds => {
                                render_rounds_group(ui, config, i18n, p, &mut actions)
                            }
                        }
                    }
                });
            }
        });
    });

    actions
}

fn dot_divider(ui: &mut egui::Ui, p: Palette) {
    ui.add_space(2.0);
    ui.label(RichText::new("│").size(12.0).color(p.border));
    ui.add_space(2.0);
}

fn render_protocol_group(
    ui: &mut egui::Ui,
    config: &mut BenchmarkConfig,
    i18n: &I18n,
    p: Palette,
    actions: &mut ToolbarActions,
) {
    ui.label(
        RichText::new(i18n.t("label_protocol"))
            .size(12.0)
            .color(p.text_muted),
    );
    let mut chip = |flag: &mut bool, label: &str, tip: &str| {
        let fill = if *flag {
            p.primary_container
        } else {
            p.surface_alt
        };
        let stroke_c = if *flag { p.primary } else { p.border };
        let txt_c = if *flag { p.primary } else { p.text_muted };
        let btn = egui::Button::new(RichText::new(label).size(11.5).color(txt_c).strong())
            .fill(fill)
            .stroke(Stroke::new(1.0_f32, stroke_c))
            .corner_radius(CornerRadius::same(6));
        if ui.add(btn).on_hover_text(tip).clicked() {
            *flag = !*flag;
            actions.config_changed = true;
        }
    };
    chip(
        &mut config.enable_udp,
        i18n.t("proto_standard"),
        i18n.t("proto_tip_udp"),
    );
    chip(&mut config.enable_dot, "DoT", i18n.t("proto_tip_dot"));
    chip(&mut config.enable_doh, "DoH", i18n.t("proto_tip_doh"));
    chip(&mut config.enable_doq, "DoQ", i18n.t("proto_tip_doq"));
}

fn render_ip_mode_group(
    ui: &mut egui::Ui,
    config: &mut BenchmarkConfig,
    i18n: &I18n,
    p: Palette,
    actions: &mut ToolbarActions,
) {
    ui.label(
        RichText::new(i18n.t("label_ip_mode"))
            .size(12.0)
            .color(p.text_muted),
    );
    let ip_label = match config.ip_mode {
        IpMode::Both => i18n.t("ip_both"),
        IpMode::Ipv4Only => i18n.t("ip_v4_only"),
        IpMode::Ipv6Only => i18n.t("ip_v6_only"),
    };
    egui::ComboBox::from_id_salt("ip_mode_combo")
        .selected_text(ip_label)
        .width(102.0)
        .show_ui(ui, |ui| {
            if ui
                .selectable_value(&mut config.ip_mode, IpMode::Both, i18n.t("ip_both"))
                .changed()
            {
                actions.config_changed = true;
            }
            if ui
                .selectable_value(
                    &mut config.ip_mode,
                    IpMode::Ipv4Only,
                    i18n.t("ip_v4_only"),
                )
                .changed()
            {
                actions.config_changed = true;
            }
            if ui
                .selectable_value(
                    &mut config.ip_mode,
                    IpMode::Ipv6Only,
                    i18n.t("ip_v6_only"),
                )
                .changed()
            {
                actions.config_changed = true;
            }
        });
}

fn render_timeout_group(
    ui: &mut egui::Ui,
    config: &mut BenchmarkConfig,
    i18n: &I18n,
    p: Palette,
    actions: &mut ToolbarActions,
) {
    ui.label(
        RichText::new(i18n.t("label_timeout"))
            .size(12.0)
            .color(p.text_muted),
    );
    let mut t_ms = config.timeout_ms;
    if ui
        .add(egui::DragValue::new(&mut t_ms).range(200..=15_000).speed(50))
        .changed()
    {
        config.timeout_ms = t_ms;
        actions.config_changed = true;
    }
}

fn render_rounds_group(
    ui: &mut egui::Ui,
    config: &mut BenchmarkConfig,
    i18n: &I18n,
    p: Palette,
    actions: &mut ToolbarActions,
) {
    ui.label(
        RichText::new(i18n.t("label_rounds"))
            .size(12.0)
            .color(p.text_muted),
    );
    let mut rds = config.rounds;
    if ui
        .add(egui::DragValue::new(&mut rds).range(1..=20).speed(1))
        .changed()
    {
        config.rounds = rds;
        actions.config_changed = true;
    }
}
