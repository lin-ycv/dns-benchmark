use crate::dns::analysis::RecommendationSummary;
use crate::i18n::I18n;
use crate::models::ServerResult;
use crate::ui::theme::{badge, card_frame, Palette};
use egui::{Color32, CornerRadius, Margin, RichText, Stroke};

pub struct ReportActions {
    pub export_md: bool,
    pub export_csv: bool,
}

pub fn render_report_view(
    ui: &mut egui::Ui,
    summary: &RecommendationSummary,
    results: &[ServerResult],
    i18n: &I18n,
    p: Palette,
) -> ReportActions {
    let mut actions = ReportActions {
        export_md: false,
        export_csv: false,
    };

    ui.label(
        RichText::new(i18n.t("report_title"))
            .size(17.0)
            .strong()
            .color(p.text),
    );
    ui.horizontal(|ui| {
        let enabled = !results.is_empty();
        ui.add_enabled_ui(enabled, |ui| {
            if ui.button(i18n.t("btn_export_report_md")).clicked() {
                actions.export_md = true;
            }
            if ui.button(i18n.t("btn_export_results_csv")).clicked() {
                actions.export_csv = true;
            }
        });
    });

    ui.add_space(6.0);

    if results.is_empty() {
        card_frame(p).show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.add_space(28.0);
            ui.vertical_centered(|ui| {
                ui.label(
                    RichText::new(i18n.t("report_empty"))
                        .color(p.text_muted)
                        .size(14.0),
                );
            });
            ui.add_space(28.0);
        });
        return actions;
    }

    // Compute responsive column mode from OUTER width BEFORE ScrollArea so scrollbars never oscillate it
    let two_col = ui.available_width() >= 680.0;

    egui::ScrollArea::vertical()
        .id_salt("report_scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            // === HERO CARD: Recommended Overall DNS (accent border makes it unmistakable) ===
            let hero_frame = egui::Frame::new()
                .fill(p.surface)
                .stroke(Stroke::new(2.0_f32, p.primary))
                .corner_radius(CornerRadius::same(12))
                .inner_margin(Margin::same(16));

            hero_frame.show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.horizontal(|ui| {
                    badge(
                        ui,
                        i18n.t("rec_overall_badge"),
                        p.on_primary,
                        p.primary,
                    );
                    ui.label(
                        RichText::new(i18n.t("rec_overall_title"))
                            .strong()
                            .size(15.0)
                            .color(p.text),
                    );
                });
                ui.add(
                    egui::Label::new(
                        RichText::new(i18n.t("rec_overall_desc"))
                            .size(12.0)
                            .color(p.text_muted),
                    )
                    .wrap(),
                );
                ui.add_space(8.0);

                if let Some(best) = &summary.best_overall {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(
                            RichText::new(&best.server.name)
                                .strong()
                                .size(20.0)
                                .color(p.text),
                        );
                        badge(
                            ui,
                            best.server.protocol.label(),
                            p.primary,
                            p.primary_container,
                        );
                        ui.label(
                            RichText::new(format!(
                                "{:.1} ms",
                                best.overall_avg_ms.unwrap_or(0.0)
                            ))
                            .strong()
                            .size(19.0)
                            .color(p.primary),
                        );
                    });

                    let mm = match (best.overall_min_ms, best.overall_max_ms) {
                        (Some(mn), Some(mx)) => format!("{:.1}/{:.1} ms", mn, mx),
                        _ => "—".to_string(),
                    };
                    ui.label(
                        RichText::new(format!(
                            "{}: {}  ·  {}: {:.1} ms  ·  {}: {:.0}%",
                            i18n.t("rec_metric_minmax"),
                            mm,
                            i18n.t("rec_metric_jitter"),
                            best.overall_jitter_ms.unwrap_or(0.0),
                            i18n.t("rec_metric_ok"),
                            best.success_rate
                        ))
                        .size(12.0)
                        .color(p.text_muted),
                    );

                    ui.add_space(8.0);

                    // Copyable address box
                    let addr = best.server.copyable_address();
                    egui::Frame::new()
                        .fill(p.surface_alt)
                        .stroke(Stroke::new(1.0_f32, p.border))
                        .corner_radius(CornerRadius::same(8))
                        .inner_margin(Margin::symmetric(10, 6))
                        .show(ui, |ui| {
                            ui.horizontal_wrapped(|ui| {
                                ui.label(
                                    RichText::new(i18n.t("rec_set_address_label"))
                                        .size(12.0)
                                        .color(p.text_muted),
                                );
                                ui.label(
                                    RichText::new(&addr)
                                        .monospace()
                                        .strong()
                                        .size(13.0)
                                        .color(p.text),
                                );
                                if ui.small_button(i18n.t("btn_copy")).clicked() {
                                    ui.ctx().copy_text(addr.clone());
                                }
                            });
                        });
                } else {
                    ui.label(RichText::new("—").color(p.text_muted));
                }

                ui.add_space(8.0);

                // System DNS Comparison line integrated inside the hero card
                match (
                    &summary.best_overall,
                    &summary.system_dns,
                    summary.speedup_pct,
                    summary.delta_ms,
                ) {
                    (Some(best), Some(sys), Some(pct), Some(delta))
                        if best.server.dedup_key() != sys.server.dedup_key()
                            && (pct > 3.0 || sys.success_rate < 80.0) =>
                    {
                        let msg = i18n.tf(
                            "report_sys_faster",
                            &[
                                ("best", &best.server.name),
                                (
                                    "best_ms",
                                    &format!("{:.1}", best.overall_avg_ms.unwrap_or(0.0)),
                                ),
                                ("sys", &sys.server.name),
                                (
                                    "sys_ms",
                                    &format!("{:.1}", sys.overall_avg_ms.unwrap_or(0.0)),
                                ),
                                ("pct", &format!("{:.0}", pct.max(0.0))),
                                ("delta", &format!("{:.1}", delta.max(0.0))),
                            ],
                        );
                        ui.add(
                            egui::Label::new(
                                RichText::new(msg).color(p.success).strong().size(12.0),
                            )
                            .wrap(),
                        );
                    }
                    (_, Some(sys), _, _) => {
                        let msg = i18n.tf(
                            "report_sys_already_best",
                            &[
                                ("sys", &sys.server.name),
                                (
                                    "sys_ms",
                                    &format!("{:.1}", sys.overall_avg_ms.unwrap_or(0.0)),
                                ),
                            ],
                        );
                        ui.add(
                            egui::Label::new(
                                RichText::new(msg).color(p.primary).strong().size(12.0),
                            )
                            .wrap(),
                        );
                    }
                    (_, None, _, _) => {
                        ui.label(
                            RichText::new(i18n.t("report_sys_none"))
                                .color(p.text_muted)
                                .size(12.0),
                        );
                    }
                }
                if let Some(sys) = &summary.system_dns {
                    if is_private_lan_ip(sys.server.ip) {
                        ui.add_space(2.0);
                        ui.add(
                            egui::Label::new(
                                RichText::new(i18n.t("report_sys_lan_note"))
                                    .size(11.5)
                                    .color(p.text_muted),
                            )
                            .wrap(),
                        );
                    }
                }
            });

            ui.add_space(14.0);

            // === SECTION HEADING: Scenario-Specific Picks ===
            ui.label(
                RichText::new(i18n.t("rec_use_cases_heading"))
                    .strong()
                    .size(14.0)
                    .color(p.text),
            );
            ui.add_space(6.0);

            let cards: Vec<(&str, &str, &Option<ServerResult>, Color32, Option<String>)> = {
                let mut list = vec![
                    (
                        i18n.t("rec_cached_title"),
                        i18n.t("rec_cached_desc"),
                        &summary.best_cached,
                        p.cached,
                        summary
                            .best_cached
                            .as_ref()
                            .and_then(|r| r.cached.avg_ms.map(|v| format!("{:.1} ms", v))),
                    ),
                    (
                        i18n.t("rec_uncached_title"),
                        i18n.t("rec_uncached_desc"),
                        &summary.best_uncached,
                        p.uncached,
                        summary
                            .best_uncached
                            .as_ref()
                            .and_then(|r| r.uncached.avg_ms.map(|v| format!("{:.1} ms", v))),
                    ),
                    (
                        i18n.t("rec_jitter_title"),
                        i18n.t("rec_jitter_desc"),
                        &summary.best_low_jitter,
                        p.dotcom,
                        summary
                            .best_low_jitter
                            .as_ref()
                            .and_then(|r| r.overall_jitter_ms.map(|v| format!("±{:.1} ms", v))),
                    ),
                    (
                        i18n.t("rec_privacy_title"),
                        i18n.t("rec_privacy_desc"),
                        &summary.best_privacy,
                        p.primary,
                        summary
                            .best_privacy
                            .as_ref()
                            .and_then(|r| r.overall_avg_ms.map(|v| format!("{:.1} ms", v))),
                    ),
                ];
                if summary.best_ipv6.is_some() {
                    list.push((
                        i18n.t("rec_ipv6_title"),
                        i18n.t("rec_ipv6_desc"),
                        &summary.best_ipv6,
                        p.primary,
                        summary
                            .best_ipv6
                            .as_ref()
                            .and_then(|r| r.overall_avg_ms.map(|v| format!("{:.1} ms", v))),
                    ));
                }
                list
            };

            if two_col {
                for pair in cards.chunks(2) {
                    ui.columns(2, |cols| {
                        let c = &pair[0];
                        render_rec_card(&mut cols[0], c.0, c.1, c.2, c.3, c.4.as_deref(), i18n, p);
                        if let Some(c2) = pair.get(1) {
                            render_rec_card(
                                &mut cols[1],
                                c2.0,
                                c2.1,
                                c2.2,
                                c2.3,
                                c2.4.as_deref(),
                                i18n,
                                p,
                            );
                        }
                    });
                    ui.add_space(10.0);
                }
            } else {
                for c in &cards {
                    render_rec_card(ui, c.0, c.1, c.2, c.3, c.4.as_deref(), i18n, p);
                    ui.add_space(10.0);
                }
            }

            // Supporting / Secondary Metrics Highlights (informational)
            card_frame(p).show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.label(
                    RichText::new(i18n.t("rec_secondary_title"))
                        .strong()
                        .size(14.0)
                        .color(p.text),
                );
                ui.add(
                    egui::Label::new(
                        RichText::new(i18n.t("rec_secondary_disclaimer"))
                            .size(11.5)
                            .color(p.text_muted),
                    )
                    .wrap(),
                );
                ui.add_space(6.0);

                if let Some(r) = &summary.best_cdn {
                    secondary_row(
                        ui,
                        i18n.t("rec_cdn_note"),
                        &format!("{} ({})", r.server.name, r.server.protocol.label()),
                        &format!("{:.1} ms", r.cdn_rtt_ms.unwrap_or(0.0)),
                        p,
                    );
                }
                if let Some(r) = &summary.highest_qps {
                    secondary_row(
                        ui,
                        i18n.t("rec_qps_note"),
                        &format!("{} ({})", r.server.name, r.server.protocol.label()),
                        &format!("{:.0} QPS", r.qps.unwrap_or(0.0)),
                        p,
                    );
                }
                if let Some(r) = &summary.fastest_dnssec {
                    secondary_row(
                        ui,
                        i18n.t("rec_dnssec_speed_note"),
                        &format!("{} ({})", r.server.name, r.server.protocol.label()),
                        &format!("{:.1} ms", r.reliability.dnssec_ms.unwrap_or(0.0)),
                        p,
                    );
                }
            });

            ui.add_space(10.0);

            // Methodology Notes
            card_frame(p).show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.label(
                    RichText::new(i18n.t("rec_methodology_title"))
                        .strong()
                        .size(14.0)
                        .color(p.text),
                );
                ui.add_space(4.0);
                ui.add(
                    egui::Label::new(
                        RichText::new(i18n.t("rec_methodology_body"))
                            .size(12.0)
                            .color(p.text_muted),
                    )
                    .wrap(),
                );
            });
        });

    actions
}

#[allow(clippy::too_many_arguments)]
fn render_rec_card(
    ui: &mut egui::Ui,
    title: &str,
    desc: &str,
    winner: &Option<ServerResult>,
    accent: Color32,
    primary_metric: Option<&str>,
    i18n: &I18n,
    p: Palette,
) {
    card_frame(p).show(ui, |ui| {
        ui.set_min_width(ui.available_width());

        ui.add(egui::Label::new(RichText::new(title).strong().size(13.5).color(accent)).wrap());
        ui.add(egui::Label::new(RichText::new(desc).size(11.5).color(p.text_muted)).wrap());
        ui.add_space(8.0);

        if let Some(r) = winner {
            ui.horizontal_wrapped(|ui| {
                ui.label(
                    RichText::new(&r.server.name)
                        .strong()
                        .size(15.5)
                        .color(p.text),
                );
                badge(ui, r.server.protocol.label(), p.primary, p.primary_container);
                if let Some(m) = primary_metric {
                    ui.label(RichText::new(m).strong().size(15.5).color(accent));
                }
            });
            let addr = r.server.copyable_address();
            ui.horizontal_wrapped(|ui| {
                ui.label(
                    RichText::new(&addr)
                        .monospace()
                        .size(11.5)
                        .color(p.text),
                );
                if ui.small_button(i18n.t("btn_copy")).clicked() {
                    ui.ctx().copy_text(addr.clone());
                }
            });
            ui.add_space(2.0);
            let mm = match (r.overall_min_ms, r.overall_max_ms) {
                (Some(mn), Some(mx)) => format!("{:.1}/{:.1} ms", mn, mx),
                _ => "—".to_string(),
            };
            ui.add(
                egui::Label::new(
                    RichText::new(format!(
                        "{}: {}  ·  {}: {:.1} ms  ·  {}: {:.0}%",
                        i18n.t("rec_metric_minmax"),
                        mm,
                        i18n.t("rec_metric_jitter"),
                        r.overall_jitter_ms.unwrap_or(0.0),
                        i18n.t("rec_metric_ok"),
                        r.success_rate
                    ))
                    .size(11.5)
                    .color(p.text_muted),
                )
                .wrap(),
            );
        } else {
            ui.label(RichText::new("—").color(p.text_muted));
        }
    });
}

fn secondary_row(ui: &mut egui::Ui, label: &str, name: &str, value: &str, p: Palette) {
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new(label).size(12.0).color(p.text_muted));
        ui.label(RichText::new("—").size(12.0).color(p.text_muted));
        ui.label(RichText::new(name).size(12.0).color(p.primary));
        ui.label(RichText::new(value).strong().size(12.5).color(p.text));
    });
}

fn is_private_lan_ip(ip: std::net::IpAddr) -> bool {
    match ip {
        std::net::IpAddr::V4(v4) => v4.is_private(),
        std::net::IpAddr::V6(v6) => {
            let s0 = v6.segments()[0];
            // ULA (fc00::/7) or link-local (fe80::/10 — common Windows IPv6 router DNS)
            (s0 & 0xfe00) == 0xfc00 || (s0 & 0xffc0) == 0xfe80
        }
    }
}
