use crate::i18n::I18n;
use crate::models::DomainEntry;
use crate::ui::theme::{badge, card_frame, Palette};
use egui::RichText;
use egui_extras::{Column, TableBuilder};

pub struct DomainsActions {
    pub changed: bool,
    pub add_raw: Option<String>,
    pub import_file: bool,
    pub reset_defaults: bool,
}

pub fn render_domains_view(
    ui: &mut egui::Ui,
    domains: &mut Vec<DomainEntry>,
    input: &mut String,
    i18n: &I18n,
    p: Palette,
) -> DomainsActions {
    let mut actions = DomainsActions {
        changed: false,
        add_raw: None,
        import_file: false,
        reset_defaults: false,
    };

    let active_count = domains.iter().filter(|d| d.enabled).count();
    let count_str = i18n.tf(
        "domains_count",
        &[
            ("enabled", &active_count.to_string()),
            ("total", &domains.len().to_string()),
        ],
    );

    ui.horizontal(|ui| {
        ui.label(RichText::new(i18n.t("domains_title")).size(18.0).strong());
        ui.label(RichText::new(count_str).size(12.0).color(p.text_muted));
    });
    ui.horizontal_wrapped(|ui| {
        if ui.button(i18n.t("btn_enable_all")).clicked() {
            for d in domains.iter_mut() {
                d.enabled = true;
            }
            actions.changed = true;
        }
        if ui.button(i18n.t("btn_disable_all")).clicked() {
            for d in domains.iter_mut() {
                d.enabled = false;
            }
            actions.changed = true;
        }
        if ui.button(i18n.t("btn_import_domains")).clicked() {
            actions.import_file = true;
        }
        if ui.button(i18n.t("btn_reset_domains")).clicked() {
            actions.reset_defaults = true;
        }
    });

    ui.label(RichText::new(i18n.t("domains_desc")).size(12.0).color(p.text_muted));
    ui.add_space(6.0);

    ui.horizontal(|ui| {
        let input_w = (ui.available_width() - 80.0).clamp(160.0, 360.0);
        let resp = ui.add(
            egui::TextEdit::singleline(input)
                .hint_text(i18n.t("domains_add_hint"))
                .desired_width(input_w),
        );
        let enter_pressed = resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        if (ui.button(i18n.t("btn_add_domain")).clicked() || enter_pressed) && !input.trim().is_empty() {
            actions.add_raw = Some(input.clone());
            input.clear();
        }
    });

    ui.add_space(8.0);

    let mut remove_idx: Option<usize> = None;
    card_frame(p).show(ui, |ui| {
        let body_h = (ui.available_height() - 12.0).max(160.0);
        TableBuilder::new(ui)
            .id_salt("domains_table")
            .striped(true)
            .min_scrolled_height(0.0)
            .max_scroll_height(body_h)
            .column(Column::exact(32.0))
            .column(Column::remainder().at_least(140.0).clip(true))
            .column(Column::exact(76.0))
            .column(Column::exact(72.0))
            .body(|mut body| {
                for (idx, d) in domains.iter_mut().enumerate() {
                    body.row(24.0, |mut row| {
                        row.col(|ui| {
                            if ui.checkbox(&mut d.enabled, "").changed() {
                                actions.changed = true;
                            }
                        });
                        row.col(|ui| {
                            ui.label(RichText::new(&d.name).size(12.0));
                        });
                        row.col(|ui| {
                            if d.is_custom {
                                badge(ui, i18n.t("tag_custom"), p.primary, p.primary_container);
                            } else {
                                ui.label(RichText::new(i18n.t("tag_default")).size(11.0).color(p.text_muted));
                            }
                        });
                        row.col(|ui| {
                            if ui.small_button(i18n.t("btn_remove")).clicked() {
                                remove_idx = Some(idx);
                            }
                        });
                    });
                }
            });
    });

    if let Some(idx) = remove_idx {
        domains.remove(idx);
        actions.changed = true;
    }

    actions
}
