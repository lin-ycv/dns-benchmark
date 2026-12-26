use crate::dns::transport::{
    build_doh_tls_config, build_doq_client_config, build_tls_config, doh_h2_exchange,
    doq_stream_exchange, tcp_connect_rtt_ms, udp_query, DnsSession,
};
use crate::dns::wire::{self, QTYPE_A, RCODE_NOERROR, RCODE_NXDOMAIN, RCODE_SERVFAIL};
use crate::models::{
    BenchmarkConfig, BenchmarkEvent, DnsServer, DomainEntry, IpMode, Protocol, ReliabilityInfo,
    ServerResult, TierStats,
};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::Semaphore;

const GLOBAL_CONCURRENCY: usize = 6;
const QPS_BURST_COUNT: usize = 12;
const CDN_PROBE_DOMAINS: &[&str] = &["www.youtube.com", "www.cloudflare.com"];

pub fn spawn_benchmark_run(
    run_id: u64,
    config: BenchmarkConfig,
    servers: Vec<DnsServer>,
    domains: Vec<DomainEntry>,
    ipv6_available: bool,
    cancel: Arc<AtomicBool>,
    tx: Sender<BenchmarkEvent>,
) {
    let targets: Vec<DnsServer> = servers
        .into_iter()
        .filter(|s| {
            if !s.enabled || !config.protocol_enabled(s.protocol) {
                return false;
            }
            match config.ip_mode {
                IpMode::Both => true,
                IpMode::Ipv4Only => !s.is_ipv6(),
                IpMode::Ipv6Only => s.is_ipv6(),
            }
        })
        .collect();

    let active_domains: Vec<String> = domains
        .into_iter()
        .filter(|d| d.enabled)
        .map(|d| d.name)
        .collect();

    let total = targets.len();
    std::thread::spawn(move || {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("tokio current_thread runtime");

        rt.block_on(async move {
            let _ = tx.send(BenchmarkEvent::Started {
                run_id,
                total,
                ipv6_available,
            });

            if targets.is_empty() || active_domains.is_empty() {
                let _ = tx.send(BenchmarkEvent::Finished {
                    run_id,
                    cancelled: false,
                });
                return;
            }

            let tls_cfg = build_tls_config();
            let doh_tls_cfg = build_doh_tls_config(&tls_cfg);
            let doq_cfg = build_doq_client_config(&tls_cfg).ok();
            let semaphore = Arc::new(Semaphore::new(GLOBAL_CONCURRENCY));
            let timeout_dur = Duration::from_millis(config.timeout_ms.clamp(200, 15_000));
            let rounds = config.rounds.clamp(1, 20);
            let done_counter = Arc::new(std::sync::atomic::AtomicUsize::new(0));

            let mut handles = Vec::with_capacity(targets.len());
            for (idx, server) in targets.into_iter().enumerate() {
                let sem = Arc::clone(&semaphore);
                let cancel_flag = Arc::clone(&cancel);
                let tx_clone = tx.clone();
                let tls = Arc::clone(&tls_cfg);
                let doh_tls = Arc::clone(&doh_tls_cfg);
                let doq = doq_cfg.clone();
                let doms = active_domains.clone();
                let done_c = Arc::clone(&done_counter);

                let h = tokio::spawn(async move {
                    if cancel_flag.load(Ordering::Relaxed) {
                        return;
                    }
                    let permit = match sem.acquire_owned().await {
                        Ok(p) => p,
                        Err(_) => return,
                    };
                    if cancel_flag.load(Ordering::Relaxed) {
                        drop(permit);
                        return;
                    }

                    let res = benchmark_single_server(
                        server.clone(),
                        idx,
                        &doms,
                        rounds,
                        timeout_dur,
                        tls,
                        doh_tls,
                        doq,
                        &cancel_flag,
                    )
                    .await;
                    drop(permit);

                    if cancel_flag.load(Ordering::Relaxed) {
                        return;
                    }
                    let _ = tx_clone.send(BenchmarkEvent::ResultReady {
                        run_id,
                        result: res,
                    });
                    let done = done_c.fetch_add(1, Ordering::Relaxed) + 1;
                    let _ = tx_clone.send(BenchmarkEvent::Progress {
                        run_id,
                        done,
                        total,
                        current_name: server.name,
                    });
                });
                handles.push(h);
            }

            for h in handles {
                let _ = h.await;
            }

            let cancelled = cancel.load(Ordering::Relaxed);
            let _ = tx.send(BenchmarkEvent::Finished { run_id, cancelled });
        });
    });
}

#[allow(clippy::too_many_arguments)]
async fn benchmark_single_server(
    server: DnsServer,
    server_idx: usize,
    domains: &[String],
    rounds: usize,
    timeout_dur: Duration,
    tls_cfg: Arc<rustls::ClientConfig>,
    doh_tls_cfg: Arc<rustls::ClientConfig>,
    doq_cfg: Option<quinn::ClientConfig>,
    cancel: &AtomicBool,
) -> ServerResult {
    let mut session = DnsSession::new(server.clone(), tls_cfg, doh_tls_cfg, doq_cfg, timeout_dur);
    let mut last_error: Option<String> = None;

    // 1. Pre-warm persistent connection (DoT/DoH/DoQ)
    if let Err(e) = session.connect_if_needed().await {
        last_error = Some(e);
        return ServerResult::build(
            server,
            session.handshake_ms,
            TierStats::from_samples(vec![], rounds),
            TierStats::from_samples(vec![], rounds),
            TierStats::from_samples(vec![], rounds),
            ReliabilityInfo::default(),
            None,
            None,
            last_error,
        );
    }

    // 2. Cached tier: 1 unmeasured warm-up on top domain, then N measured queries
    let popular_slice = domains.len().min(5).max(1);
    let _ = session.query(&domains[0], QTYPE_A, false).await;

    let mut cached_samples = Vec::with_capacity(rounds);
    for r in 0..rounds {
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        let d = &domains[r % popular_slice];
        match session.query(d, QTYPE_A, false).await {
            Ok(out) => cached_samples.push(out.rtt_ms),
            Err(e) => last_error = Some(e),
        }
    }

    // 3. Uncached tier: distinct real domains spread across the enabled list (RRL-safe)
    let mut uncached_samples = Vec::with_capacity(rounds);
    let spread_start = popular_slice.min(domains.len().saturating_sub(1));
    let spread_len = domains.len().saturating_sub(spread_start).max(1);
    for r in 0..rounds {
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        let idx = spread_start + ((server_idx * 7 + r) % spread_len);
        let d = &domains[idx.min(domains.len() - 1)];
        match session.query(d, QTYPE_A, false).await {
            Ok(out) => uncached_samples.push(out.rtt_ms),
            Err(e) => last_error = Some(e),
        }
    }

    // 4. Dotcom / TLD & NXDOMAIN Hijack tier
    let mut dotcom_samples = Vec::with_capacity(rounds);
    let mut hijack_detected = false;
    let mut nx_checked = false;
    for _ in 0..rounds {
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        let fake = format!("dnstest-{:08x}.com", fastrand::u32(..));
        match session.query(&fake, QTYPE_A, false).await {
            Ok(out) => {
                dotcom_samples.push(out.rtt_ms);
                nx_checked = true;
                if out.response.rcode == RCODE_NOERROR && out.response.ancount > 0 {
                    hijack_detected = true;
                } else if out.response.rcode == RCODE_NXDOMAIN {
                    // Healthy NXDOMAIN
                }
            }
            Err(e) => last_error = Some(e),
        }
    }

    let cached_stats = TierStats::from_samples(cached_samples, rounds);
    let uncached_stats = TierStats::from_samples(uncached_samples, rounds);
    let dotcom_stats = TierStats::from_samples(dotcom_samples, rounds);

    let alive = !cached_stats.samples_ms.is_empty()
        || !uncached_stats.samples_ms.is_empty()
        || !dotcom_stats.samples_ms.is_empty();

    let mut reliability = ReliabilityInfo {
        nxdomain_hijack: nx_checked.then_some(hijack_detected),
        ..Default::default()
    };

    let mut cdn_rtt_ms = None;
    let mut qps = None;

    if alive && !cancel.load(Ordering::Relaxed) {
        // 5. DNSSEC Validation & Speed (dedicated DO=1 + AD=1 probes)
        if let Ok(bad) = session.query("dnssec-failed.org", QTYPE_A, true).await {
            reliability.dnssec_validates = Some(bad.response.rcode == RCODE_SERVFAIL);
        }
        if let Ok(good) = session.query("cloudflare.com", QTYPE_A, true).await {
            reliability.dnssec_ad_flag = Some(good.response.authentic_data);
            reliability.dnssec_ms = Some(good.rtt_ms);
        }

        // 6. CDN Accuracy: TCP:443 connect RTT to returned CDN IPs
        let mut cdn_samples = Vec::new();
        for &cdn_host in CDN_PROBE_DOMAINS {
            if cancel.load(Ordering::Relaxed) {
                break;
            }
            if let Ok(out) = session.query(cdn_host, QTYPE_A, false).await {
                if let Some(ip) = out.response.first_ip {
                    if let Some(rtt) = tcp_connect_rtt_ms(ip, Duration::from_millis(1200)).await {
                        cdn_samples.push(rtt);
                    }
                }
            }
        }
        if !cdn_samples.is_empty() {
            cdn_rtt_ms = Some(cdn_samples.iter().sum::<f64>() / cdn_samples.len() as f64);
        }

        // 7. Controlled Burst Throughput (QPS)
        if !cancel.load(Ordering::Relaxed) {
            qps = measure_burst_qps(&mut session, &server, &domains[0], timeout_dur).await;
        }
    }

    let handshake = session.handshake_ms;
    session.close();

    ServerResult::build(
        server,
        handshake,
        cached_stats,
        uncached_stats,
        dotcom_stats,
        reliability,
        cdn_rtt_ms,
        qps,
        last_error,
    )
}

async fn measure_burst_qps(
    session: &mut DnsSession,
    server: &DnsServer,
    domain: &str,
    timeout_dur: Duration,
) -> Option<f64> {
    let start = Instant::now();
    let mut ok_count = 0usize;

    match server.protocol {
        Protocol::Udp => {
            let mut tasks = Vec::with_capacity(QPS_BURST_COUNT);
            for _ in 0..QPS_BURST_COUNT {
                let d = domain.to_string();
                let ip = server.ip;
                let port = server.port;
                tasks.push(tokio::spawn(async move {
                    udp_query(ip, port, &d, QTYPE_A, false, timeout_dur).await.is_ok()
                }));
            }
            for t in tasks {
                if let Ok(true) = t.await {
                    ok_count += 1;
                }
            }
        }
        Protocol::Doq => {
            if let Some(conn) = session.doq_connection() {
                if let Ok(pkt) = wire::build_query(domain, QTYPE_A, 0, false) {
                    let mut tasks = Vec::with_capacity(QPS_BURST_COUNT);
                    for _ in 0..QPS_BURST_COUNT {
                        let c = conn.clone();
                        let p = pkt.clone();
                        tasks.push(tokio::spawn(async move {
                            tokio::time::timeout(timeout_dur, doq_stream_exchange(&c, &p))
                                .await
                                .map(|r| r.is_ok())
                                .unwrap_or(false)
                        }));
                    }
                    for t in tasks {
                        if let Ok(true) = t.await {
                            ok_count += 1;
                        }
                    }
                }
            }
        }
        Protocol::Doh => {
            if let Some(sender) = session.h2_sender() {
                let host = server
                    .hostname
                    .clone()
                    .unwrap_or_else(|| server.ip.to_string());
                let path = server
                    .doh_path
                    .clone()
                    .unwrap_or_else(|| "/dns-query".to_string());
                let mut tasks = Vec::with_capacity(QPS_BURST_COUNT);
                for _ in 0..QPS_BURST_COUNT {
                    let txid = fastrand::u16(..);
                    if let Ok(pkt) = wire::build_query(domain, QTYPE_A, txid, false) {
                        let s = sender.clone();
                        let h = host.clone();
                        let p = path.clone();
                        tasks.push(tokio::spawn(async move {
                            tokio::time::timeout(timeout_dur, doh_h2_exchange(s, &h, &p, pkt, txid))
                                .await
                                .map(|r| r.is_ok())
                                .unwrap_or(false)
                        }));
                    }
                }
                for t in tasks {
                    if let Ok(true) = t.await {
                        ok_count += 1;
                    }
                }
            } else {
                for _ in 0..QPS_BURST_COUNT {
                    if session.query(domain, QTYPE_A, false).await.is_ok() {
                        ok_count += 1;
                    }
                }
            }
        }
        Protocol::Tcp | Protocol::Dot => {
            // Sequential warm-connection burst (conservative to avoid head-of-line errors)
            for _ in 0..QPS_BURST_COUNT {
                if session.query(domain, QTYPE_A, false).await.is_ok() {
                    ok_count += 1;
                }
            }
        }
    }

    let elapsed = start.elapsed().as_secs_f64();
    if ok_count == 0 || elapsed <= 0.0 {
        None
    } else {
        Some(ok_count as f64 / elapsed)
    }
}
