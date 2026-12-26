use crate::defaults;
use crate::dns::analysis::{analyze_results, export_report_markdown};
use crate::dns::benchmark::spawn_benchmark_run;
use crate::i18n::I18n;
use crate::models::{
    AppPersistState, BenchmarkConfig, BenchmarkEvent, DnsServer, DomainEntry, IpMode, NavTab,
    ServerResult, SortField, ThemeMode,
};
use crate::platform::fonts::FontManager;
use crate::platform::sys_dns::detect_system_net;
use crate::storage::{
    self, export_results_csv, export_servers_json, merge_domains, merge_servers, parse_dns_list,
    StoragePaths,
};
use crate::ui::chart_view::render_chart_view;
use crate::ui::domains_view::render_domains_view;
use crate::ui::report_view::render_report_view;
use crate::ui::servers_view::{render_servers_view, should_prune, ServersViewState};
use crate::ui::theme::{apply_theme, Palette};
use crate::ui::toolbar::render_toolbar;
use egui::{CornerRadius, Margin, RichText, Stroke};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use std::time::Duration;

pub struct DnsBenchApp {
    paths: StoragePaths,
    config: BenchmarkConfig,
    servers: Vec<DnsServer>,
    domains: Vec<DomainEntry>,
    i18n: I18n,
    ipv6_available: bool,

    active_tab: NavTab,
    sort_field: SortField,
    servers_state: ServersViewState,
    domain_input: String,

    results: Vec<ServerResult>,
    is_running: bool,
    active_run_id: u64,
    cancel_flag: Arc<AtomicBool>,
    progress_done: usize,
    progress_total: usize,
    progress_current: String,
    rx: Receiver<BenchmarkEvent>,
    tx: Sender<BenchmarkEvent>,

    toast: Option<(String, bool)>, // (message, is_error)
}

impl DnsBenchApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let paths = StoragePaths::resolve();
        let saved = storage::load_state(&paths);
        let (config, mut servers, domains) = match saved {
            Some(st) => (st.config, st.servers, st.domains),
            None => (
                BenchmarkConfig::default(),
                defaults::default_servers(),
                defaults::default_domains(),
            ),
        };

        let sys_net = detect_system_net();
        let _ = merge_servers(&mut servers, sys_net.system_dns);

        let i18n = I18n::load(&paths.locales_dir, &config.locale);
        let fonts = FontManager::new();
        fonts.apply(&cc.egui_ctx);
        drop(fonts); // Release ~15-20 MB font buffer once uploaded to egui
        apply_theme(&cc.egui_ctx, config.theme);

        let (tx, rx) = channel();

        Self {
            paths,
            config,
            servers,
            domains,
            i18n,
            ipv6_available: sys_net.ipv6_available,
            active_tab: NavTab::Results,
            sort_field: SortField::Overall,
            servers_state: ServersViewState::default(),
            domain_input: String::new(),
            results: Vec::new(),
            is_running: false,
            active_run_id: 0,
            cancel_flag: Arc::new(AtomicBool::new(false)),
            progress_done: 0,
            progress_total: 0,
            progress_current: String::new(),
            rx,
            tx,
            toast: None,
        }
    }

    fn persist(&mut self) {
        let state = AppPersistState {
            config: self.config.clone(),
            servers: self.servers.clone(),
            domains: self.domains.clone(),
        };
        if let Err(e) = storage::save_state(&self.paths, &state) {
            self.toast = Some((self.i18n.tf("msg_error", &[("err", &e)]), true));
        }
    }

    fn start_benchmark(&mut self) {
        self.active_run_id = self.active_run_id.wrapping_add(1);
        let run_id = self.active_run_id;
        let cancel = Arc::new(AtomicBool::new(false));
        self.cancel_flag = Arc::clone(&cancel);
        self.results.clear();
        self.progress_done = 0;
        self.progress_total = 0;
        self.progress_current.clear();
        self.is_running = true;
        self.toast = None;

        // Re-check IPv6 connectivity quickly
        let sys_net = detect_system_net();
        self.ipv6_available = sys_net.ipv6_available;

        spawn_benchmark_run(
            run_id,
            self.config.clone(),
            self.servers.clone(),
            self.domains.clone(),
            self.ipv6_available,
            cancel,
            self.tx.clone(),
        );
    }

    fn stop_benchmark(&mut self) {
        self.cancel_flag.store(true, Ordering::Relaxed);
        self.is_running = false;
        self.toast = Some((self.i18n.t("status_cancelled").to_string(), false));
    }

    fn drain_events(&mut self) {
        while let Ok(evt) = self.rx.try_recv() {
            match evt {
                BenchmarkEvent::Started {
                    run_id,
                    total,
                    ipv6_available,
                } if run_id == self.active_run_id => {
                    self.progress_total = total;
                    self.ipv6_available = ipv6_available;
                }
                BenchmarkEvent::Progress {
                    run_id,
                    done,
                    total,
                    current_name,
                } if run_id == self.active_run_id => {
                    self.progress_done = done;
                    self.progress_total = total;
                    self.progress_current = current_name;
                }
                BenchmarkEvent::ResultReady { run_id, result }
                    if run_id == self.active_run_id =>
                {
                    self.results.push(result);
                }
                BenchmarkEvent::Finished { run_id, cancelled }
                    if run_id == self.active_run_id =>
                {
                    self.is_running = false;
                    let msg = if cancelled {
                        self.i18n.t("status_cancelled")
                    } else {
                        self.i18n.t("status_completed")
                    };
                    self.toast = Some((msg.to_string(), false));
                }
                _ => {
                    // Discard stale events from previous cancelled runs
                }
            }
        }
    }

    fn handle_import_servers(&mut self, raw: &str) {
        let (parsed, invalid) = parse_dns_list(raw, true);
        let report = merge_servers(&mut self.servers, parsed);
        let total_invalid = report.invalid + invalid;
        let msg = self.i18n.tf(
            "msg_import_result",
            &[
                ("added", &report.added.to_string()),
                ("merged", &report.merged.to_string()),
                ("invalid", &total_invalid.to_string()),
            ],
        );
        self.toast = Some((msg, false));
        if report.added > 0 || report.merged > 0 {
            self.persist();
        }
    }
}

impl eframe::App for DnsBenchApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.drain_events();
        if self.is_running {
            ctx.request_repaint_after(Duration::from_millis(33)); // ~30 FPS cap
        }

        let expected_theme = match self.config.theme {
            ThemeMode::Light => egui::Theme::Light,
            ThemeMode::Dark => egui::Theme::Dark,
        };
        if ctx.theme() != expected_theme {
            apply_theme(ctx, self.config.theme);
            ctx.request_repaint();
        }

        let p = Palette::for_mode(self.config.theme);

        // Top Toolbar
        egui::TopBottomPanel::top("top_toolbar")
            .frame(
                egui::Frame::new()
                    .fill(p.surface)
                    .stroke(Stroke::new(1.0_f32, p.border))
                    .inner_margin(Margin::symmetric(14, 10)),
            )
            .show(ctx, |ui| {
                let actions = render_toolbar(ui, &mut self.config, &self.i18n, p, self.is_running);
                if actions.start_clicked {
                    self.start_benchmark();
                }
                if actions.stop_clicked {
                    self.stop_benchmark();
                }
                if actions.theme_toggled {
                    apply_theme(ctx, self.config.theme);
                }
                if let Some(code) = actions.new_locale {
                    self.i18n.refresh_available();
                    self.i18n.set_locale(&code);
                    self.config.locale = code;
                    self.persist();
                } else if actions.config_changed {
                    self.persist();
                }
            });

        // Horizontal Navigation Tabs (locked height, no wrapping jitter)
        egui::TopBottomPanel::top("nav_tabs_bar")
            .exact_height(36.0)
            .frame(
                egui::Frame::new()
                    .fill(p.surface)
                    .stroke(Stroke::new(1.0_f32, p.border))
                    .inner_margin(Margin::symmetric(14, 0)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    let mut tab_item = |tab: NavTab, label: &str| {
                        let active = self.active_tab == tab;
                        let txt_c = if active { p.primary } else { p.text_muted };
                        let btn = egui::Button::new(
                            RichText::new(label).size(13.0).color(txt_c).strong(),
                        )
                        .fill(egui::Color32::TRANSPARENT)
                        .stroke(Stroke::NONE)
                        .corner_radius(CornerRadius::ZERO)
                        .min_size(egui::vec2(0.0, 34.0));
                        let resp = ui.add(btn);
                        if active {
                            let r = resp.rect;
                            ui.painter().rect_filled(
                                egui::Rect::from_min_max(
                                    egui::pos2(r.left() + 4.0, r.bottom() - 2.5),
                                    egui::pos2(r.right() - 4.0, r.bottom()),
                                ),
                                CornerRadius::same(1),
                                p.primary,
                            );
                        }
                        if resp.clicked() {
                            self.active_tab = tab;
                        }
                        ui.add_space(6.0);
                    };

                    tab_item(NavTab::Results, self.i18n.t("nav_results"));
                    tab_item(NavTab::Report, self.i18n.t("nav_report"));
                    tab_item(NavTab::Servers, self.i18n.t("nav_servers"));
                    tab_item(NavTab::Domains, self.i18n.t("nav_domains"));
                });
            });

        // Bottom Status Bar (locked height, egui::Sides prevents overlap with long toasts)
        egui::TopBottomPanel::bottom("bottom_status")
            .exact_height(28.0)
            .frame(
                egui::Frame::new()
                    .fill(p.surface)
                    .stroke(Stroke::new(1.0_f32, p.border))
                    .inner_margin(Margin::symmetric(14, 4)),
            )
            .show(ctx, |ui| {
                egui::Sides::new().show(
                    ui,
                    |ui| {
                        if self.is_running {
                            let frac = if self.progress_total > 0 {
                                self.progress_done as f32 / self.progress_total as f32
                            } else {
                                0.0
                            };
                            let lbl = self.i18n.tf(
                                "progress_label",
                                &[
                                    ("done", &self.progress_done.to_string()),
                                    ("total", &self.progress_total.to_string()),
                                ],
                            );
                            ui.add(
                                egui::ProgressBar::new(frac)
                                    .desired_width(170.0)
                                    .text(lbl),
                            );
                            ui.add(
                                egui::Label::new(
                                    RichText::new(&self.progress_current)
                                        .size(11.5)
                                        .color(p.text_muted),
                                )
                                .truncate(),
                            );
                        } else if let Some((msg, is_err)) = &self.toast {
                            let col = if *is_err { p.error } else { p.success };
                            ui.add(
                                egui::Label::new(RichText::new(msg).size(11.5).color(col))
                                    .truncate(),
                            );
                        } else {
                            ui.label(
                                RichText::new(self.i18n.t("status_ready"))
                                    .size(11.5)
                                    .color(p.text_muted),
                            );
                        }
                    },
                    |ui| {
                        ui.label(
                            RichText::new(format!("v{}", env!("CARGO_PKG_VERSION")))
                                .size(11.0)
                                .color(p.text_muted),
                        );
                    },
                );
            });

        // Main Content Area
        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(p.bg)
                    .inner_margin(Margin::same(14)),
            )
            .show(ctx, |ui| {
                // IPv6 connectivity info banner when IPv6 is requested but unavailable
                if !self.ipv6_available && self.config.ip_mode != IpMode::Ipv4Only {
                    egui::Frame::new()
                        .fill(p.warning_bg)
                        .stroke(Stroke::new(1.0_f32, p.warning))
                        .corner_radius(CornerRadius::same(8))
                        .inner_margin(Margin::symmetric(10, 6))
                        .show(ui, |ui| {
                            ui.set_min_width(ui.available_width());
                            ui.label(
                                RichText::new(self.i18n.t("status_ipv6_unavailable"))
                                    .size(12.0)
                                    .color(p.warning),
                            );
                        });
                    ui.add_space(8.0);
                }

                match self.active_tab {
                    NavTab::Results => {
                        if let Some(addr) = render_chart_view(
                            ui,
                            &self.results,
                            &mut self.sort_field,
                            &self.i18n,
                            p,
                        ) {
                            self.toast = Some((
                                self.i18n.tf("msg_copied", &[("addr", &addr)]),
                                false,
                            ));
                        }
                    }
                    NavTab::Report => {
                        let summary = analyze_results(&self.results);
                        let acts = render_report_view(ui, &summary, &self.results, &self.i18n, p);
                        if acts.export_md {
                            if let Some(path) = rfd::FileDialog::new()
                                .set_file_name("dns-benchmark-report.md")
                                .add_filter("Markdown", &["md"])
                                .save_file()
                            {
                                match export_report_markdown(&summary, &self.results, &path) {
                                    Ok(()) => {
                                        self.toast = Some((
                                            self.i18n.tf(
                                                "msg_exported",
                                                &[("path", &path.display().to_string())],
                                            ),
                                            false,
                                        ));
                                    }
                                    Err(e) => {
                                        self.toast =
                                            Some((self.i18n.tf("msg_error", &[("err", &e)]), true));
                                    }
                                }
                            }
                        }
                        if acts.export_csv {
                            if let Some(path) = rfd::FileDialog::new()
                                .set_file_name("dns-benchmark-results.csv")
                                .add_filter("CSV", &["csv"])
                                .save_file()
                            {
                                match export_results_csv(&self.results, &path) {
                                    Ok(()) => {
                                        self.toast = Some((
                                            self.i18n.tf(
                                                "msg_exported",
                                                &[("path", &path.display().to_string())],
                                            ),
                                            false,
                                        ));
                                    }
                                    Err(e) => {
                                        self.toast =
                                            Some((self.i18n.tf("msg_error", &[("err", &e)]), true));
                                    }
                                }
                            }
                        }
                    }
                    NavTab::Servers => {
                        let acts = render_servers_view(
                            ui,
                            &mut self.servers,
                            &self.results,
                            &mut self.servers_state,
                            &self.i18n,
                            p,
                        );
                        if acts.changed {
                            self.persist();
                        }
                        if acts.refresh_sys_dns {
                            let sys_net = detect_system_net();
                            self.ipv6_available = sys_net.ipv6_available;
                            let r = merge_servers(&mut self.servers, sys_net.system_dns);
                            self.toast = Some((
                                self.i18n.tf(
                                    "msg_import_result",
                                    &[
                                        ("added", &r.added.to_string()),
                                        ("merged", &r.merged.to_string()),
                                        ("invalid", "0"),
                                    ],
                                ),
                                false,
                            ));
                            self.persist();
                        }
                        if acts.reset_defaults {
                            self.servers = defaults::default_servers();
                            let sys_net = detect_system_net();
                            let _ = merge_servers(&mut self.servers, sys_net.system_dns);
                            self.persist();
                        }
                        if let Some(srv) = acts.add_server {
                            let r = merge_servers(&mut self.servers, vec![srv]);
                            self.toast = Some((
                                self.i18n.tf(
                                    "msg_import_result",
                                    &[
                                        ("added", &r.added.to_string()),
                                        ("merged", &r.merged.to_string()),
                                        ("invalid", "0"),
                                    ],
                                ),
                                false,
                            ));
                            self.persist();
                        }
                        if acts.import_open_file {
                            if let Some(path) = rfd::FileDialog::new()
                                .add_filter("DNS Lists", &["json", "csv", "txt"])
                                .pick_file()
                            {
                                if let Ok(text) = std::fs::read_to_string(&path) {
                                    self.handle_import_servers(&text);
                                    self.servers_state.show_import_modal = false;
                                }
                            }
                        }
                        if let Some(raw) = acts.import_apply_text {
                            self.handle_import_servers(&raw);
                        }
                        if acts.prune_confirm {
                            let map: HashMap<_, _> = self
                                .results
                                .iter()
                                .map(|r| (r.server.dedup_key(), r))
                                .collect();
                            let before = self.servers.len();
                            self.servers.retain(|s| {
                                !should_prune(
                                    s,
                                    map.get(&s.dedup_key()).copied(),
                                    &self.servers_state,
                                )
                            });
                            let removed = before - self.servers.len();
                            self.toast = Some((
                                self.i18n
                                    .tf("msg_pruned", &[("count", &removed.to_string())]),
                                false,
                            ));
                            self.persist();
                        }
                        if acts.export_list {
                            if let Some(path) = rfd::FileDialog::new()
                                .set_file_name("dns-servers.json")
                                .add_filter("JSON", &["json"])
                                .save_file()
                            {
                                match export_servers_json(&self.servers, &path) {
                                    Ok(()) => {
                                        self.toast = Some((
                                            self.i18n.tf(
                                                "msg_exported",
                                                &[("path", &path.display().to_string())],
                                            ),
                                            false,
                                        ));
                                    }
                                    Err(e) => {
                                        self.toast =
                                            Some((self.i18n.tf("msg_error", &[("err", &e)]), true));
                                    }
                                }
                            }
                        }
                    }
                    NavTab::Domains => {
                        let acts = render_domains_view(
                            ui,
                            &mut self.domains,
                            &mut self.domain_input,
                            &self.i18n,
                            p,
                        );
                        if acts.changed {
                            self.persist();
                        }
                        if let Some(raw) = acts.add_raw {
                            let r = merge_domains(&mut self.domains, &raw);
                            self.toast = Some((
                                self.i18n.tf(
                                    "msg_import_result",
                                    &[
                                        ("added", &r.added.to_string()),
                                        ("merged", &r.merged.to_string()),
                                        ("invalid", &r.invalid.to_string()),
                                    ],
                                ),
                                false,
                            ));
                            self.persist();
                        }
                        if acts.import_file {
                            if let Some(path) = rfd::FileDialog::new()
                                .add_filter("Text / CSV", &["txt", "csv"])
                                .pick_file()
                            {
                                if let Ok(text) = std::fs::read_to_string(&path) {
                                    let r = merge_domains(&mut self.domains, &text);
                                    self.toast = Some((
                                        self.i18n.tf(
                                            "msg_import_result",
                                            &[
                                                ("added", &r.added.to_string()),
                                                ("merged", &r.merged.to_string()),
                                                ("invalid", &r.invalid.to_string()),
                                            ],
                                        ),
                                        false,
                                    ));
                                    self.persist();
                                }
                            }
                        }
                        if acts.reset_defaults {
                            self.domains = defaults::default_domains();
                            self.persist();
                        }
                    }
                }
            });
    }
}
