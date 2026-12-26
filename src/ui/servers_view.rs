use crate::i18n::I18n;
use crate::models::{DnsServer, Protocol, ServerResult, ServerStatus};
use crate::ui::theme::{badge, card_frame, Palette};
use egui::RichText;
use egui_extras::{Column, TableBuilder};
use std::collections::HashMap;
use std::net::IpAddr;

#[derive(Default)]
pub struct ServersViewState {
    pub search: String,
    pub ip_filter: IpFilter,
    pub show_add_modal: bool,
    pub add_name: String,
    pub add_ip: String,
    pub add_proto: Option<Protocol>,
    pub add_port: String,
    pub add_host: String,
    pub add_path: String,
    pub add_error: Option<String>,
    pub show_import_modal: bool,
    pub import_text: String,
    pub show_prune_modal: bool,
    pub prune_dead: bool,
    pub prune_proto_err: bool,
    pub prune_slow: bool,
    pub prune_threshold_ms: f64,
    pub prune_keep_system: bool,
}

#[derive(Default, PartialEq, Eq)]
pub enum IpFilter {
    #[default]
    All,
    Ipv4,
    Ipv6,
}

pub struct ServersActions {
    pub changed: bool,
    pub refresh_sys_dns: bool,
    pub reset_defaults: bool,
    pub export_list: bool,
    pub import_open_file: bool,
    pub import_apply_text: Option<String>,
    pub add_server: Option<DnsServer>,
    pub prune_confirm: bool,
}

pub fn render_servers_view(
    ui: &mut egui::Ui,
    servers: &mut Vec<DnsServer>,
    results: &[ServerResult],
    state: &mut ServersViewState,
    i18n: &I18n,
    p: Palette,
) -> ServersActions {
    let mut actions = ServersActions {
        changed: false,
        refresh_sys_dns: false,
        reset_defaults: false,
        export_list: false,
        import_open_file: false,
        import_apply_text: None,
        add_server: None,
        prune_confirm: false,
    };

    if state.add_proto.is_none() {
        state.add_proto = Some(Protocol::Udp);
        state.add_port = "53".to_string();
        state.add_path = "/dns-query".to_string();
        state.prune_dead = true;
        state.prune_proto_err = false;
        state.prune_slow = true;
        state.prune_threshold_ms = 250.0;
        state.prune_keep_system = true;
    }

    let enabled_count = servers.iter().filter(|s| s.enabled).count();
    let count_str = i18n.tf(
        "servers_count",
        &[
            ("enabled", &enabled_count.to_string()),
            ("total", &servers.len().to_string()),
        ],
    );

    ui.horizontal(|ui| {
        ui.label(RichText::new(i18n.t("servers_title")).size(18.0).strong());
        ui.label(RichText::new(count_str).size(12.0).color(p.text_muted));
    });
    ui.horizontal_wrapped(|ui| {
        if ui.button(i18n.t("btn_detect_sys_dns")).clicked() {
            actions.refresh_sys_dns = true;
        }
        if ui
            .button(RichText::new(format!("+ {}", i18n.t("btn_add_server"))).strong())
            .clicked()
        {
            state.show_add_modal = true;
            state.add_error = None;
        }
        if ui.button(i18n.t("btn_import_servers")).clicked() {
            state.show_import_modal = true;
        }
        if ui.button(i18n.t("btn_prune_servers")).clicked() {
            state.show_prune_modal = true;
        }
        if ui.button(i18n.t("btn_export_servers")).clicked() {
            actions.export_list = true;
        }
        if ui.button(i18n.t("btn_reset_servers")).clicked() {
            actions.reset_defaults = true;
        }
    });

    ui.add_space(6.0);

    // Deterministic search + IP filter + bulk toggle rows (no horizontal_wrapped splitting)
    let filter_w = ui.available_width();
    if filter_w >= 660.0 {
        ui.horizontal(|ui| {
            ui.add(
                egui::TextEdit::singleline(&mut state.search)
                    .hint_text(i18n.t("servers_search"))
                    .desired_width(210.0),
            );
            ui.selectable_value(&mut state.ip_filter, IpFilter::All, i18n.t("filter_all"));
            ui.selectable_value(&mut state.ip_filter, IpFilter::Ipv4, i18n.t("filter_ipv4"));
            ui.selectable_value(&mut state.ip_filter, IpFilter::Ipv6, i18n.t("filter_ipv6"));
            ui.add_space(4.0);
            ui.label(RichText::new("│").size(12.0).color(p.border));
            ui.add_space(4.0);
            if ui.button(i18n.t("btn_enable_all")).clicked() {
                for s in servers.iter_mut() {
                    s.enabled = true;
                }
                actions.changed = true;
            }
            if ui.button(i18n.t("btn_disable_all")).clicked() {
                for s in servers.iter_mut() {
                    s.enabled = false;
                }
                actions.changed = true;
            }
        });
    } else {
        ui.horizontal(|ui| {
            ui.add(
                egui::TextEdit::singleline(&mut state.search)
                    .hint_text(i18n.t("servers_search"))
                    .desired_width((filter_w - 180.0).max(120.0)),
            );
            ui.selectable_value(&mut state.ip_filter, IpFilter::All, i18n.t("filter_all"));
            ui.selectable_value(&mut state.ip_filter, IpFilter::Ipv4, i18n.t("filter_ipv4"));
            ui.selectable_value(&mut state.ip_filter, IpFilter::Ipv6, i18n.t("filter_ipv6"));
        });
        ui.horizontal(|ui| {
            if ui.button(i18n.t("btn_enable_all")).clicked() {
                for s in servers.iter_mut() {
                    s.enabled = true;
                }
                actions.changed = true;
            }
            if ui.button(i18n.t("btn_disable_all")).clicked() {
                for s in servers.iter_mut() {
                    s.enabled = false;
                }
                actions.changed = true;
            }
        });
    }

    ui.add_space(6.0);

    let last_map: HashMap<_, _> = results
        .iter()
        .map(|r| (r.server.dedup_key(), r))
        .collect();

    let query = state.search.trim().to_ascii_lowercase();
    let mut remove_idx: Option<usize> = None;

    card_frame(p).show(ui, |ui| {
        let header_h = 24.0;
        let body_h = (ui.available_height() - header_h - 18.0).max(140.0);
        egui::ScrollArea::horizontal()
            .id_salt("servers_table_h")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                TableBuilder::new(ui)
                    .id_salt("servers_table")
                    .striped(true)
                    .min_scrolled_height(0.0)
                    .max_scroll_height(body_h)
                    .column(Column::exact(30.0))
                    .column(Column::initial(180.0).at_least(120.0).clip(true))
                    .column(Column::exact(52.0))
                    .column(Column::remainder().at_least(160.0).clip(true))
                    .column(Column::exact(92.0))
                    .column(Column::exact(70.0))
                    .header(header_h, |mut h| {
                h.col(|ui| { ui.label(""); });
                h.col(|ui| { ui.label(RichText::new(i18n.t("col_name")).size(11.5).strong().color(p.text_muted)); });
                h.col(|ui| { ui.label(RichText::new(i18n.t("col_proto")).size(11.5).strong().color(p.text_muted)); });
                h.col(|ui| { ui.label(RichText::new(i18n.t("col_endpoint")).size(11.5).strong().color(p.text_muted)); });
                h.col(|ui| { ui.label(RichText::new(i18n.t("col_overall")).size(11.5).strong().color(p.text_muted)); });
                h.col(|ui| { ui.label(""); });
            })
            .body(|mut body| {
                for (idx, srv) in servers.iter_mut().enumerate() {
                    if state.ip_filter == IpFilter::Ipv4 && srv.is_ipv6() {
                        continue;
                    }
                    if state.ip_filter == IpFilter::Ipv6 && !srv.is_ipv6() {
                        continue;
                    }
                    if !query.is_empty() {
                        let hay = format!(
                            "{} {} {} {}",
                            srv.name,
                            srv.provider,
                            srv.ip,
                            srv.hostname.as_deref().unwrap_or("")
                        )
                        .to_ascii_lowercase();
                        if !hay.contains(&query) {
                            continue;
                        }
                    }

                    body.row(26.0, |mut row| {
                        row.col(|ui| {
                            if ui.checkbox(&mut srv.enabled, "").changed() {
                                actions.changed = true;
                            }
                        });
                        row.col(|ui| {
                            ui.horizontal(|ui| {
                                if srv.is_system {
                                    badge(ui, i18n.t("badge_system"), p.primary, p.system_badge_bg);
                                }
                                ui.add(egui::Label::new(RichText::new(&srv.name).size(12.0)).truncate());
                            });
                        });
                        row.col(|ui| {
                            ui.label(RichText::new(srv.protocol.label()).size(11.5).color(p.text_muted));
                        });
                        row.col(|ui| {
                            ui.add(
                                egui::Label::new(
                                    RichText::new(srv.endpoint_display()).size(11.5).color(p.text_muted),
                                )
                                .truncate(),
                            );
                        });
                        row.col(|ui| {
                            if let Some(res) = last_map.get(&srv.dedup_key()) {
                                match res.status {
                                    ServerStatus::Timeout => {
                                        ui.label(RichText::new(i18n.t("badge_timeout")).size(11.5).color(p.warning));
                                    }
                                    ServerStatus::Unreachable => {
                                        ui.label(RichText::new(i18n.t("badge_unreachable")).size(11.5).color(p.error));
                                    }
                                    ServerStatus::ProtocolError => {
                                        let lbl = ui.label(RichText::new(i18n.t("badge_proto_err")).size(11.5).color(p.proto_err));
                                        if let Some(err) = &res.last_error {
                                            lbl.on_hover_text(err);
                                        }
                                    }
                                    ServerStatus::Ok | ServerStatus::Degraded => {
                                        ui.label(
                                            RichText::new(format!("{:.1} ms", res.overall_avg_ms.unwrap_or(0.0)))
                                                .size(11.5),
                                        );
                                    }
                                }
                            } else {
                                ui.label(RichText::new("—").color(p.text_muted));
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
    });

    if let Some(idx) = remove_idx {
        servers.remove(idx);
        actions.changed = true;
    }

    // Add Server Modal
    if state.show_add_modal {
        egui::Window::new(i18n.t("add_server_title"))
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ui.ctx(), |ui| {
                let mut proto = state.add_proto.unwrap_or(Protocol::Udp);
                egui::Grid::new("add_srv_grid").num_columns(2).spacing([10.0, 8.0]).show(ui, |ui| {
                    ui.label(i18n.t("field_name"));
                    ui.text_edit_singleline(&mut state.add_name);
                    ui.end_row();

                    ui.label(i18n.t("field_ip"));
                    ui.text_edit_singleline(&mut state.add_ip);
                    ui.end_row();

                    ui.label(i18n.t("field_proto"));
                    egui::ComboBox::from_id_salt("add_proto_combo")
                        .selected_text(proto.label())
                        .show_ui(ui, |ui| {
                            for pr in Protocol::selectable() {
                                if ui.selectable_value(&mut proto, pr, pr.label()).changed() {
                                    state.add_port = pr.default_port().to_string();
                                }
                            }
                        });
                    state.add_proto = Some(proto);
                    ui.end_row();

                    ui.label(i18n.t("field_port"));
                    ui.text_edit_singleline(&mut state.add_port);
                    ui.end_row();

                    if proto.is_encrypted() {
                        ui.label(i18n.t("field_host"));
                        ui.text_edit_singleline(&mut state.add_host);
                        ui.end_row();
                    }
                    if proto == Protocol::Doh {
                        ui.label(i18n.t("field_path"));
                        ui.text_edit_singleline(&mut state.add_path);
                        ui.end_row();
                    }
                });

                if let Some(err) = &state.add_error {
                    ui.label(RichText::new(err).color(p.error).size(12.0));
                }

                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if ui.button(i18n.t("btn_save")).clicked() {
                        match state.add_ip.trim().parse::<IpAddr>() {
                            Ok(ip) => {
                                let port = state
                                    .add_port
                                    .trim()
                                    .parse::<u16>()
                                    .unwrap_or_else(|_| proto.default_port());
                                let name = if state.add_name.trim().is_empty() {
                                    format!("{} {}", ip, proto.label())
                                } else {
                                    state.add_name.trim().to_string()
                                };
                                let hostname = if proto.is_encrypted() && !state.add_host.trim().is_empty() {
                                    Some(state.add_host.trim().to_string())
                                } else {
                                    None
                                };
                                let doh_path = if proto == Protocol::Doh {
                                    let path = state.add_path.trim();
                                    Some(if path.is_empty() { "/dns-query".to_string() } else { path.to_string() })
                                } else {
                                    None
                                };
                                actions.add_server = Some(DnsServer {
                                    name,
                                    provider: "Custom".to_string(),
                                    ip,
                                    protocol: proto,
                                    port,
                                    hostname,
                                    doh_path,
                                    enabled: true,
                                    is_system: false,
                                    is_custom: true,
                                });
                                state.show_add_modal = false;
                                state.add_name.clear();
                                state.add_ip.clear();
                                state.add_host.clear();
                                state.add_error = None;
                            }
                            Err(_) => {
                                state.add_error = Some("Please enter a valid IPv4 or IPv6 address.".to_string());
                            }
                        }
                    }
                    if ui.button(i18n.t("btn_cancel")).clicked() {
                        state.show_add_modal = false;
                    }
                });
            });
    }

    // Import Modal
    if state.show_import_modal {
        egui::Window::new(i18n.t("import_title"))
            .collapsible(false)
            .resizable(true)
            .default_width(480.0)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ui.ctx(), |ui| {
                ui.label(RichText::new(i18n.t("import_hint")).size(11.5).color(p.text_muted));
                ui.add_space(4.0);
                ui.add(
                    egui::TextEdit::multiline(&mut state.import_text)
                        .desired_rows(10)
                        .desired_width(f32::INFINITY)
                        .hint_text("1.1.1.1\nhttps://dns.google/dns-query,8.8.8.8\nquic://dns.adguard-dns.com:853,94.140.14.14"),
                );
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if ui.button(i18n.t("btn_open_file")).clicked() {
                        actions.import_open_file = true;
                    }
                    if ui.button(i18n.t("btn_import_apply")).clicked() {
                        actions.import_apply_text = Some(state.import_text.clone());
                        state.import_text.clear();
                        state.show_import_modal = false;
                    }
                    if ui.button(i18n.t("btn_cancel")).clicked() {
                        state.show_import_modal = false;
                    }
                });
            });
    }

    // Prune Dead / Slow Modal
    if state.show_prune_modal {
        let preview_count = count_prune_matches(servers, results, state);
        egui::Window::new(i18n.t("prune_title"))
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ui.ctx(), |ui| {
                ui.label(RichText::new(i18n.t("prune_desc")).size(12.0).color(p.text_muted));
                ui.add_space(6.0);
                ui.checkbox(&mut state.prune_dead, i18n.t("prune_include_dead"));
                ui.checkbox(&mut state.prune_proto_err, i18n.t("prune_include_proto_err"));
                ui.horizontal(|ui| {
                    ui.checkbox(&mut state.prune_slow, i18n.t("prune_include_slow"));
                    ui.add(
                        egui::DragValue::new(&mut state.prune_threshold_ms)
                            .range(10.0..=5000.0)
                            .speed(10.0)
                            .suffix(" ms"),
                    );
                });
                ui.checkbox(&mut state.prune_keep_system, i18n.t("prune_keep_system"));
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    let confirm_lbl = i18n.tf("btn_confirm_prune", &[("count", &preview_count.to_string())]);
                    if ui
                        .add_enabled(preview_count > 0, egui::Button::new(confirm_lbl))
                        .clicked()
                    {
                        actions.prune_confirm = true;
                        state.show_prune_modal = false;
                    }
                    if ui.button(i18n.t("btn_cancel")).clicked() {
                        state.show_prune_modal = false;
                    }
                });
            });
    }

    actions
}

pub fn should_prune(srv: &DnsServer, res: Option<&ServerResult>, state: &ServersViewState) -> bool {
    if state.prune_keep_system && srv.is_system {
        return false;
    }
    let Some(r) = res else {
        return false;
    };
    if state.prune_dead && matches!(r.status, ServerStatus::Timeout | ServerStatus::Unreachable) {
        return true;
    }
    if state.prune_proto_err && r.status == ServerStatus::ProtocolError {
        return true;
    }
    if state.prune_slow {
        if let Some(avg) = r.overall_avg_ms {
            if avg > state.prune_threshold_ms {
                return true;
            }
        }
    }
    false
}

fn count_prune_matches(servers: &[DnsServer], results: &[ServerResult], state: &ServersViewState) -> usize {
    let map: HashMap<_, _> = results.iter().map(|r| (r.server.dedup_key(), r)).collect();
    servers
        .iter()
        .filter(|s| should_prune(s, map.get(&s.dedup_key()).copied(), state))
        .count()
}
