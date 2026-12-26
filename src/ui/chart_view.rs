use crate::i18n::I18n;
use crate::models::{ServerResult, ServerStatus, SortField};
use crate::ui::theme::{badge, card_frame, Palette};
use egui::{Align2, FontId, Pos2, Rect, RichText, Sense, Stroke, Vec2};
use egui_extras::{Column, TableBuilder};

pub fn render_chart_view(
    ui: &mut egui::Ui,
    results: &[ServerResult],
    sort_field: &mut SortField,
    i18n: &I18n,
    p: Palette,
) -> Option<String> {
    let mut copied: Option<String> = None;
    let outer_w = ui.available_width();

    // Deterministic controls/legend layout (no horizontal_wrapped splitting label + ComboBox)
    if outer_w >= 780.0 {
        ui.horizontal(|ui| {
            render_sort_control(ui, sort_field, i18n, p);
            ui.add_space(6.0);
            ui.label(RichText::new("│").size(12.0).color(p.border));
            ui.add_space(6.0);
            render_legend(ui, i18n, p);
        });
    } else {
        ui.horizontal(|ui| {
            render_sort_control(ui, sort_field, i18n, p);
        });
        ui.horizontal(|ui| {
            render_legend(ui, i18n, p);
        });
    }

    ui.add_space(6.0);

    if results.is_empty() {
        card_frame(p).show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.add_space(32.0);
            ui.vertical_centered(|ui| {
                ui.label(
                    RichText::new(i18n.t("chart_empty"))
                        .size(14.0)
                        .color(p.text_muted),
                );
            });
            ui.add_space(32.0);
        });
        return None;
    }

    let mut sorted: Vec<&ServerResult> = results.iter().collect();
    sorted.sort_by(|a, b| compare_results(a, b, *sort_field));

    let max_scale = sorted
        .iter()
        .filter(|r| !r.is_dead)
        .flat_map(|r| {
            [
                r.cached.avg_ms,
                r.uncached.avg_ms,
                r.dotcom.avg_ms,
                r.overall_max_ms,
            ]
        })
        .flatten()
        .fold(20.0_f64, f64::max)
        * 1.08;

    // Compute compact mode from OUTER width BEFORE entering ScrollArea
    let compact = outer_w < 680.0;
    let row_step = if compact { 54.0 } else { 36.0 };

    // GRC-style Horizontal Latency Bar Chart Card
    card_frame(p).show(ui, |ui| {
        let total_height = (sorted.len() as f32 * row_step).clamp(110.0, 320.0);
        egui::ScrollArea::vertical()
            .id_salt("grc_chart_scroll")
            .auto_shrink([false, false])
            .max_height(total_height)
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                for (rank, r) in sorted.iter().enumerate() {
                    if let Some(addr) = draw_bar_row(ui, rank + 1, r, max_scale, compact, p, i18n) {
                        copied = Some(addr);
                    }
                }
            });
    });

    ui.add_space(10.0);

    // Full sortable metrics table (subtract header + hscroll + frame padding so it never overflows)
    card_frame(p).show(ui, |ui| {
        let header_h = 26.0;
        let body_h = (ui.available_height() - header_h - 18.0).max(120.0);
        egui::ScrollArea::horizontal()
            .id_salt("results_table_h")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                TableBuilder::new(ui)
                    .id_salt("results_table")
                    .striped(true)
                    .resizable(true)
                    .min_scrolled_height(0.0)
                    .max_scroll_height(body_h)
                    .column(Column::initial(34.0).at_least(28.0).clip(true))
                    .column(Column::initial(175.0).at_least(120.0).clip(true))
                    .column(Column::initial(50.0).clip(true))
                    .column(Column::initial(74.0).clip(true))
                    .column(Column::initial(78.0).clip(true))
                    .column(Column::initial(78.0).clip(true))
                    .column(Column::initial(104.0).clip(true))
                    .column(Column::initial(92.0).clip(true))
                    .column(Column::initial(64.0).clip(true))
                    .column(Column::initial(60.0).clip(true))
                    .column(Column::initial(68.0).clip(true))
                    .column(Column::initial(56.0).clip(true))
                    .column(Column::initial(96.0).clip(true))
                    .column(Column::initial(68.0).clip(true))
                    .header(header_h, |mut header| {
                        let cols = [
                            i18n.t("col_rank"),
                            i18n.t("col_name"),
                            i18n.t("col_proto"),
                            i18n.t("col_cached"),
                            i18n.t("col_uncached"),
                            i18n.t("col_dotcom"),
                            i18n.t("col_overall"),
                            i18n.t("col_minmax"),
                            i18n.t("col_jitter"),
                            i18n.t("col_loss"),
                            i18n.t("col_cdn"),
                            i18n.t("col_qps"),
                            i18n.t("col_dnssec"),
                            i18n.t("col_hijack"),
                        ];
                        for c in cols {
                            header.col(|ui| {
                                ui.label(
                                    RichText::new(c).size(11.5).strong().color(p.text_muted),
                                );
                            });
                        }
                    })
                    .body(|mut body| {
                        for (idx, r) in sorted.iter().enumerate() {
                            body.row(38.0, |mut row| {
                                row.col(|ui| {
                                    ui.label(
                                        RichText::new(format!("{}", idx + 1))
                                            .size(12.0)
                                            .color(p.text_muted),
                                    );
                                });
                                row.col(|ui| {
                                    ui.vertical(|ui| {
                                        ui.spacing_mut().item_spacing.y = 1.0;
                                        ui.horizontal(|ui| {
                                            if r.server.is_system {
                                                badge(
                                                    ui,
                                                    i18n.t("badge_system"),
                                                    p.primary,
                                                    p.system_badge_bg,
                                                );
                                            }
                                            ui.add(
                                                egui::Label::new(
                                                    RichText::new(&r.server.name).size(12.0),
                                                )
                                                .truncate(),
                                            );
                                        });
                                        ui.add(
                                            egui::Label::new(
                                                RichText::new(r.server.copyable_address())
                                                    .size(10.5)
                                                    .color(p.text_muted),
                                            )
                                            .truncate(),
                                        );
                                    })
                                    .response
                                    .on_hover_text(r.server.endpoint_display());
                                });
                                row.col(|ui| {
                                    ui.label(
                                        RichText::new(r.server.protocol.label())
                                            .size(11.5)
                                            .color(p.text_muted),
                                    );
                                });
                                row.col(|ui| {
                                    ui.label(fmt_ms(r.cached.avg_ms));
                                });
                                row.col(|ui| {
                                    ui.label(fmt_ms(r.uncached.avg_ms));
                                });
                                row.col(|ui| {
                                    ui.label(fmt_ms(r.dotcom.avg_ms));
                                });
                                row.col(|ui| match r.status {
                                    ServerStatus::Ok => {
                                        ui.label(
                                            RichText::new(fmt_ms(r.overall_avg_ms))
                                                .strong()
                                                .color(p.text),
                                        );
                                    }
                                    ServerStatus::Degraded => {
                                        ui.horizontal(|ui| {
                                            ui.label(
                                                RichText::new(fmt_ms(r.overall_avg_ms))
                                                    .strong()
                                                    .color(p.warning),
                                            );
                                            badge(
                                                ui,
                                                i18n.t("badge_degraded"),
                                                p.warning,
                                                p.warning_bg,
                                            );
                                        });
                                    }
                                    ServerStatus::Timeout => {
                                        badge(
                                            ui,
                                            i18n.t("badge_timeout"),
                                            p.warning,
                                            p.warning_bg,
                                        );
                                    }
                                    ServerStatus::Unreachable => {
                                        badge(
                                            ui,
                                            i18n.t("badge_unreachable"),
                                            p.error,
                                            p.error_bg,
                                        );
                                    }
                                    ServerStatus::ProtocolError => {
                                        let resp = ui.horizontal(|ui| {
                                            badge(
                                                ui,
                                                i18n.t("badge_proto_err"),
                                                p.proto_err,
                                                p.proto_err_bg,
                                            );
                                        });
                                        if let Some(err) = &r.last_error {
                                            resp.response.on_hover_text(err);
                                        }
                                    }
                                });
                                row.col(|ui| {
                                    let s = match (r.overall_min_ms, r.overall_max_ms) {
                                        (Some(mn), Some(mx)) => format!("{:.1} / {:.1}", mn, mx),
                                        _ => "—".to_string(),
                                    };
                                    ui.label(RichText::new(s).size(11.5).color(p.text_muted));
                                });
                                row.col(|ui| {
                                    ui.label(fmt_ms(r.overall_jitter_ms));
                                });
                                row.col(|ui| {
                                    let color = if r.loss_pct > 20.0 {
                                        p.error
                                    } else if r.loss_pct > 0.0 {
                                        p.warning
                                    } else {
                                        p.text_muted
                                    };
                                    ui.label(
                                        RichText::new(format!("{:.0}%", r.loss_pct))
                                            .size(11.5)
                                            .color(color),
                                    );
                                });
                                row.col(|ui| {
                                    ui.label(fmt_ms(r.cdn_rtt_ms));
                                });
                                row.col(|ui| {
                                    let s = r
                                        .qps
                                        .map(|q| format!("{:.0}", q))
                                        .unwrap_or_else(|| "—".to_string());
                                    ui.label(RichText::new(s).size(11.5));
                                });
                                row.col(|ui| match r.reliability.dnssec_validates {
                                    Some(true) => {
                                        let lbl = match r.reliability.dnssec_ms {
                                            Some(ms) => {
                                                format!("{} {:.0}ms", i18n.t("badge_pass"), ms)
                                            }
                                            None => i18n.t("badge_pass").to_string(),
                                        };
                                        badge(ui, &lbl, p.success, p.success_bg);
                                    }
                                    Some(false) => {
                                        badge(ui, i18n.t("badge_fail"), p.error, p.error_bg)
                                    }
                                    None => {
                                        ui.label(i18n.t("badge_na"));
                                    }
                                });
                                row.col(|ui| match r.reliability.nxdomain_hijack {
                                    Some(true) => {
                                        badge(ui, i18n.t("badge_warn"), p.warning, p.warning_bg)
                                    }
                                    Some(false) => {
                                        badge(ui, i18n.t("badge_clean"), p.success, p.success_bg)
                                    }
                                    None => {
                                        ui.label(i18n.t("badge_na"));
                                    }
                                });
                            });
                        }
                    });
            });
    });

    copied
}

fn render_sort_control(ui: &mut egui::Ui, sort_field: &mut SortField, i18n: &I18n, p: Palette) {
    ui.label(RichText::new(i18n.t("sort_by")).color(p.text_muted).size(12.0));
    let sort_label = match *sort_field {
        SortField::Overall => i18n.t("sort_overall"),
        SortField::Cached => i18n.t("sort_cached"),
        SortField::Uncached => i18n.t("sort_uncached"),
        SortField::Dotcom => i18n.t("sort_dotcom"),
        SortField::Jitter => i18n.t("sort_jitter"),
        SortField::Reliability => i18n.t("sort_reliability"),
    };
    egui::ComboBox::from_id_salt("sort_combo")
        .selected_text(sort_label)
        .show_ui(ui, |ui| {
            ui.selectable_value(sort_field, SortField::Overall, i18n.t("sort_overall"));
            ui.selectable_value(sort_field, SortField::Cached, i18n.t("sort_cached"));
            ui.selectable_value(sort_field, SortField::Uncached, i18n.t("sort_uncached"));
            ui.selectable_value(sort_field, SortField::Dotcom, i18n.t("sort_dotcom"));
            ui.selectable_value(sort_field, SortField::Jitter, i18n.t("sort_jitter"));
            ui.selectable_value(
                sort_field,
                SortField::Reliability,
                i18n.t("sort_reliability"),
            );
        });
}

fn render_legend(ui: &mut egui::Ui, i18n: &I18n, p: Palette) {
    let swatch = |ui: &mut egui::Ui, col: egui::Color32, label: &str| {
        let (rect, _) = ui.allocate_exact_size(Vec2::splat(10.0), Sense::hover());
        ui.painter().rect_filled(rect, 2.0, col);
        ui.label(RichText::new(label).size(11.5).color(p.text));
        ui.add_space(4.0);
    };
    swatch(ui, p.cached, i18n.t("tier_cached"));
    swatch(ui, p.uncached, i18n.t("tier_uncached"));
    swatch(ui, p.dotcom, i18n.t("tier_dotcom"));
    ui.add(
        egui::Label::new(
            RichText::new(i18n.t("chart_legend_whisker"))
                .size(11.0)
                .color(p.text_muted),
        )
        .truncate(),
    );
}

fn truncate_chars(s: &str, max_chars: usize) -> String {
    let mut it = s.chars();
    let head: String = it.by_ref().take(max_chars).collect();
    if it.next().is_some() {
        format!("{}…", head)
    } else {
        head
    }
}

fn draw_bar_row(
    ui: &mut egui::Ui,
    rank: usize,
    r: &ServerResult,
    max_scale: f64,
    compact: bool,
    p: Palette,
    i18n: &I18n,
) -> Option<String> {
    let desired_w = ui.available_width().max(240.0);
    let row_h = if compact { 52.0 } else { 34.0 };
    let (rect, response) = ui.allocate_exact_size(Vec2::new(desired_w, row_h), Sense::click());
    let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
    let copy_addr = r.server.copyable_address();
    let clicked = response.clicked();
    let painter = ui.painter();

    if response.hovered() {
        painter.rect_filled(rect, 4.0, p.primary_container.linear_multiply(0.35));
    } else if rank % 2 == 0 {
        painter.rect_filled(rect, 4.0, p.surface_alt.linear_multiply(0.55));
    }

    let value_w = if r.status == ServerStatus::Degraded {
        112.0
    } else {
        78.0
    };

    let title = if r.server.is_system {
        format!("{}. [SYS] {} · {}", rank, r.server.name, r.server.protocol.label())
    } else {
        format!("{}. {} · {}", rank, r.server.name, r.server.protocol.label())
    };
    let name_color = if r.server.is_system { p.primary } else { p.text };

    let (avg_text, avg_color) = if r.status == ServerStatus::Degraded {
        (
            format!(
                "{:.1} ms ({:.0}%)",
                r.overall_avg_ms.unwrap_or(0.0),
                r.loss_pct
            ),
            p.warning,
        )
    } else {
        (format!("{:.1} ms", r.overall_avg_ms.unwrap_or(0.0)), p.text)
    };

    let dead_label = || -> (String, egui::Color32) {
        match r.status {
            ServerStatus::Timeout => (i18n.t("badge_timeout").to_string(), p.warning),
            ServerStatus::ProtocolError => {
                let detail = r.last_error.as_deref().unwrap_or("");
                if !detail.is_empty() {
                    (
                        format!("{} ({})", i18n.t("badge_proto_err"), truncate_chars(detail, 42)),
                        p.proto_err,
                    )
                } else {
                    (i18n.t("badge_proto_err").to_string(), p.proto_err)
                }
            }
            _ => (i18n.t("badge_unreachable").to_string(), p.error),
        }
    };

    if compact {
        // Line 1: Server title (clipped away from ms readout) + right-aligned ms
        let line1_cy = rect.top() + 12.0;
        let title_clip = Rect::from_min_max(
            rect.min,
            Pos2::new((rect.right() - value_w - 8.0).max(rect.left() + 40.0), rect.top() + 24.0),
        );
        painter.with_clip_rect(title_clip).text(
            Pos2::new(rect.left() + 8.0, line1_cy),
            Align2::LEFT_CENTER,
            title,
            FontId::proportional(12.0),
            name_color,
        );
        if !r.is_dead {
            painter.text(
                Pos2::new(rect.right() - 8.0, line1_cy),
                Align2::RIGHT_CENTER,
                avg_text,
                FontId::proportional(12.0),
                avg_color,
            );
        }

        // Line 2: Full-width bars OR dead/error status label
        let bar_left = rect.left() + 8.0;
        let bar_right = rect.right() - 8.0;
        let bar_w = (bar_right - bar_left).max(40.0);
        let bar_top = rect.top() + 24.0;
        if r.is_dead {
            let (lbl, col) = dead_label();
            let err_clip = Rect::from_min_max(
                Pos2::new(bar_left, bar_top),
                Pos2::new(bar_right, rect.bottom()),
            );
            painter.with_clip_rect(err_clip).text(
                Pos2::new(bar_left, bar_top + 11.0),
                Align2::LEFT_CENTER,
                lbl,
                FontId::proportional(11.5),
                col,
            );
        } else {
            draw_tier_bars(painter, r, max_scale, bar_left, bar_w, bar_top, p);
        }
    } else {
        // Wide single-line layout with strict clip rects so title & bars never overlap
        let label_w = (desired_w * 0.30).clamp(160.0, 260.0);
        let bar_left = rect.left() + label_w;
        let bar_right = rect.right() - value_w;
        let bar_w = (bar_right - bar_left).max(60.0);

        let title_clip = Rect::from_min_max(
            rect.min,
            Pos2::new((bar_left - 8.0).max(rect.left() + 40.0), rect.bottom()),
        );
        painter.with_clip_rect(title_clip).text(
            Pos2::new(rect.left() + 8.0, rect.center().y),
            Align2::LEFT_CENTER,
            title,
            FontId::proportional(12.0),
            name_color,
        );

        if r.is_dead {
            let (lbl, col) = dead_label();
            let err_clip = Rect::from_min_max(
                Pos2::new(bar_left, rect.top()),
                Pos2::new(rect.right() - 8.0, rect.bottom()),
            );
            painter.with_clip_rect(err_clip).text(
                Pos2::new(bar_left + 8.0, rect.center().y),
                Align2::LEFT_CENTER,
                lbl,
                FontId::proportional(11.5),
                col,
            );
        } else {
            draw_tier_bars(painter, r, max_scale, bar_left, bar_w, rect.top() + 5.0, p);
            painter.text(
                Pos2::new(rect.right() - 8.0, rect.center().y),
                Align2::RIGHT_CENTER,
                avg_text,
                FontId::proportional(12.0),
                avg_color,
            );
        }
    }

    response.on_hover_ui(|ui| {
        ui.label(RichText::new(&r.server.name).strong().color(p.text));
        ui.label(
            RichText::new(r.server.endpoint_display())
                .size(11.0)
                .color(p.text_muted),
        );
        ui.label(
            RichText::new(i18n.tf(
                "tooltip_queries_ok",
                &[
                    ("ok", &r.ok_count.to_string()),
                    ("total", &r.total_attempts.to_string()),
                    ("loss", &format!("{:.0}", r.loss_pct)),
                ],
            ))
            .size(11.5)
            .color(if r.loss_pct > 0.0 { p.warning } else { p.success }),
        );
        if let Some(hs) = r.handshake_ms {
            ui.label(format!("{}: {:.1} ms", i18n.t("col_handshake"), hs));
        }
        ui.label(format!(
            "{}: {} ms ({}/{})",
            i18n.t("tier_cached"),
            fmt_ms(r.cached.avg_ms),
            r.cached.samples_ms.len(),
            r.cached.attempts
        ));
        ui.label(format!(
            "{}: {} ms ({}/{})",
            i18n.t("tier_uncached"),
            fmt_ms(r.uncached.avg_ms),
            r.uncached.samples_ms.len(),
            r.uncached.attempts
        ));
        ui.label(format!(
            "{}: {} ms ({}/{})",
            i18n.t("tier_dotcom"),
            fmt_ms(r.dotcom.avg_ms),
            r.dotcom.samples_ms.len(),
            r.dotcom.attempts
        ));
        ui.label(format!(
            "{}: {:.1} ms · {}: {:.1}%",
            i18n.t("col_jitter"),
            r.overall_jitter_ms.unwrap_or(0.0),
            i18n.t("col_loss"),
            r.loss_pct
        ));
        if let Some(cdn) = r.cdn_rtt_ms {
            ui.label(format!("{}: {:.1} ms", i18n.t("col_cdn"), cdn));
        }
        if let Some(qps) = r.qps {
            ui.label(format!("{}: {:.0}", i18n.t("col_qps"), qps));
        }
        if let Some(err) = &r.last_error {
            ui.label(
                RichText::new(i18n.tf("tooltip_last_error", &[("err", err)]))
                    .color(p.error)
                    .size(11.0),
            );
        }
        ui.add_space(2.0);
        ui.label(
            RichText::new(i18n.tf("tooltip_click_copy", &[("addr", &copy_addr)]))
                .color(p.primary)
                .size(11.0),
        );
    });

    if clicked {
        ui.ctx().copy_text(copy_addr.clone());
        Some(copy_addr)
    } else {
        None
    }
}

fn draw_tier_bars(
    painter: &egui::Painter,
    r: &ServerResult,
    max_scale: f64,
    bar_left: f32,
    bar_w: f32,
    top_y: f32,
    p: Palette,
) {
    let to_x = |ms: f64| bar_left + ((ms / max_scale).clamp(0.01, 1.0) as f32) * bar_w;
    let bar_h = 6.5;

    let draw_tier = |val: Option<f64>, y: f32, col: egui::Color32| {
        if let Some(ms) = val {
            let b = Rect::from_min_max(Pos2::new(bar_left, y), Pos2::new(to_x(ms), y + bar_h));
            painter.rect_filled(b, 2.0, col);
        }
    };

    draw_tier(r.cached.avg_ms, top_y, p.cached);
    draw_tier(r.uncached.avg_ms, top_y + bar_h + 2.0, p.uncached);
    draw_tier(r.dotcom.avg_ms, top_y + (bar_h + 2.0) * 2.0, p.dotcom);

    if let (Some(mn), Some(mx)) = (r.overall_min_ms, r.overall_max_ms) {
        let x1 = to_x(mn);
        let x2 = to_x(mx);
        let wy = top_y + 11.75; // vertical center of the 3-bar band
        let wc = p.text.linear_multiply(0.45);
        painter.line_segment([Pos2::new(x1, wy), Pos2::new(x2, wy)], Stroke::new(1.2_f32, wc));
        painter.line_segment(
            [Pos2::new(x1, wy - 4.0), Pos2::new(x1, wy + 4.0)],
            Stroke::new(1.2_f32, wc),
        );
        painter.line_segment(
            [Pos2::new(x2, wy - 4.0), Pos2::new(x2, wy + 4.0)],
            Stroke::new(1.2_f32, wc),
        );
    }
}

fn fmt_ms(v: Option<f64>) -> String {
    v.map(|x| format!("{:.1}", x))
        .unwrap_or_else(|| "—".to_string())
}

fn compare_results(a: &ServerResult, b: &ServerResult, field: SortField) -> std::cmp::Ordering {
    if a.is_dead != b.is_dead {
        return a.is_dead.cmp(&b.is_dead);
    }
    let cmp_opt = |x: Option<f64>, y: Option<f64>| match (x, y) {
        (Some(m), Some(n)) => m.partial_cmp(&n).unwrap_or(std::cmp::Ordering::Equal),
        (Some(_), None) => std::cmp::Ordering::Less,
        (None, Some(_)) => std::cmp::Ordering::Greater,
        (None, None) => std::cmp::Ordering::Equal,
    };
    match field {
        SortField::Overall => cmp_opt(a.overall_avg_ms, b.overall_avg_ms),
        SortField::Cached => cmp_opt(a.cached.avg_ms, b.cached.avg_ms),
        SortField::Uncached => cmp_opt(a.uncached.avg_ms, b.uncached.avg_ms),
        SortField::Dotcom => cmp_opt(a.dotcom.avg_ms, b.dotcom.avg_ms),
        SortField::Jitter => cmp_opt(a.overall_jitter_ms, b.overall_jitter_ms),
        SortField::Reliability => b
            .success_rate
            .partial_cmp(&a.success_rate)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| cmp_opt(a.overall_avg_ms, b.overall_avg_ms)),
    }
}
