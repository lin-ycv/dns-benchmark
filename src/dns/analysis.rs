use crate::models::ServerResult;
use std::fs;
use std::path::Path;

#[derive(Debug, Clone)]
pub struct RecommendationSummary {
    pub best_cached: Option<ServerResult>,
    pub best_uncached: Option<ServerResult>,
    pub best_low_jitter: Option<ServerResult>,
    pub best_privacy: Option<ServerResult>,
    pub best_ipv6: Option<ServerResult>,
    #[allow(dead_code)]
    pub best_overall: Option<ServerResult>,
    pub system_dns: Option<ServerResult>,
    /// Positive value means `best_overall` is faster than System DNS
    pub speedup_pct: Option<f64>,
    pub delta_ms: Option<f64>,
    // Secondary / informational highlights
    pub best_cdn: Option<ServerResult>,
    pub highest_qps: Option<ServerResult>,
    pub fastest_dnssec: Option<ServerResult>,
}

pub fn analyze_results(results: &[ServerResult]) -> RecommendationSummary {
    let alive: Vec<&ServerResult> = results.iter().filter(|r| !r.is_dead).collect();

    let best_cached = alive
        .iter()
        .filter(|r| r.cached.avg_ms.is_some() && r.success_rate >= 80.0)
        .min_by(|a, b| f64_cmp(a.cached.avg_ms, b.cached.avg_ms))
        .map(|r| (*r).clone());

    let best_uncached = alive
        .iter()
        .filter(|r| r.uncached.avg_ms.is_some() && r.success_rate >= 80.0)
        .min_by(|a, b| f64_cmp(a.uncached.avg_ms, b.uncached.avg_ms))
        .map(|r| (*r).clone());

    let best_low_jitter = alive
        .iter()
        .filter(|r| r.overall_jitter_ms.is_some() && r.success_rate >= 95.0)
        .min_by(|a, b| {
            let sa = a.overall_jitter_ms.unwrap_or(9999.0) * 1.5
                + a.overall_avg_ms.unwrap_or(9999.0) * 0.35
                + a.loss_pct * 5.0;
            let sb = b.overall_jitter_ms.unwrap_or(9999.0) * 1.5
                + b.overall_avg_ms.unwrap_or(9999.0) * 0.35
                + b.loss_pct * 5.0;
            sa.partial_cmp(&sb).unwrap_or(std::cmp::Ordering::Equal)
        })
        .map(|r| (*r).clone());

    let best_privacy = alive
        .iter()
        .filter(|r| {
            r.server.protocol.is_encrypted()
                && r.success_rate >= 80.0
                && r.reliability.dnssec_validates != Some(false)
                && r.reliability.nxdomain_hijack != Some(true)
        })
        .min_by(|a, b| {
            // Prefer strictly validated DNSSEC, then lowest overall latency
            let va = a.reliability.dnssec_validates == Some(true);
            let vb = b.reliability.dnssec_validates == Some(true);
            vb.cmp(&va).then_with(|| f64_cmp(a.overall_avg_ms, b.overall_avg_ms))
        })
        .map(|r| (*r).clone());

    let best_ipv6 = alive
        .iter()
        .filter(|r| r.server.is_ipv6() && r.success_rate >= 80.0)
        .min_by(|a, b| f64_cmp(a.overall_avg_ms, b.overall_avg_ms))
        .map(|r| (*r).clone());

    let best_overall = alive
        .iter()
        .filter(|r| r.overall_avg_ms.is_some() && r.success_rate >= 80.0)
        .min_by(|a, b| f64_cmp(a.overall_avg_ms, b.overall_avg_ms))
        .map(|r| (*r).clone());

    let system_dns = alive
        .iter()
        .filter(|r| r.server.is_system)
        .min_by(|a, b| f64_cmp(a.overall_avg_ms, b.overall_avg_ms))
        .map(|r| (*r).clone());

    let (speedup_pct, delta_ms) = match (&best_overall, &system_dns) {
        (Some(best), Some(sys)) => match (best.overall_avg_ms, sys.overall_avg_ms) {
            (Some(b), Some(s)) if s > 0.0 => {
                let delta = s - b;
                let pct = (delta / s) * 100.0;
                (Some(pct), Some(delta))
            }
            _ => (None, None),
        },
        _ => (None, None),
    };

    // Secondary supporting highlights
    let best_cdn = alive
        .iter()
        .filter(|r| r.cdn_rtt_ms.is_some())
        .min_by(|a, b| f64_cmp(a.cdn_rtt_ms, b.cdn_rtt_ms))
        .map(|r| (*r).clone());

    let highest_qps = alive
        .iter()
        .filter(|r| r.qps.is_some())
        .max_by(|a, b| f64_cmp(a.qps, b.qps))
        .map(|r| (*r).clone());

    let fastest_dnssec = alive
        .iter()
        .filter(|r| r.reliability.dnssec_ms.is_some() && r.reliability.dnssec_validates == Some(true))
        .min_by(|a, b| f64_cmp(a.reliability.dnssec_ms, b.reliability.dnssec_ms))
        .map(|r| (*r).clone());

    RecommendationSummary {
        best_cached,
        best_uncached,
        best_low_jitter,
        best_privacy,
        best_ipv6,
        best_overall,
        system_dns,
        speedup_pct,
        delta_ms,
        best_cdn,
        highest_qps,
        fastest_dnssec,
    }
}

fn f64_cmp(a: Option<f64>, b: Option<f64>) -> std::cmp::Ordering {
    match (a, b) {
        (Some(x), Some(y)) => x.partial_cmp(&y).unwrap_or(std::cmp::Ordering::Equal),
        (Some(_), None) => std::cmp::Ordering::Less,
        (None, Some(_)) => std::cmp::Ordering::Greater,
        (None, None) => std::cmp::Ordering::Equal,
    }
}

pub fn export_report_markdown(
    summary: &RecommendationSummary,
    results: &[ServerResult],
    path: &Path,
) -> Result<(), String> {
    let mut md = String::from("# DNS Benchmark Report\n\n");

    let push_rec = |out: &mut String, title: &str, item: &Option<ServerResult>, metric: &str| {
        if let Some(r) = item {
            out.push_str(&format!(
                "- **{}**: {} (`{}` · `{}`) — {}\n",
                title,
                r.server.name,
                r.server.protocol.label(),
                r.server.endpoint_display(),
                metric
            ));
        }
    };

    md.push_str("## Primary Recommendations\n\n");
    if let Some(r) = &summary.best_cached {
        push_rec(
            &mut md,
            "Everyday Browsing (Cached)",
            &summary.best_cached,
            &format!("Cached avg {:.1} ms", r.cached.avg_ms.unwrap_or(0.0)),
        );
    }
    if let Some(r) = &summary.best_uncached {
        push_rec(
            &mut md,
            "New & Diverse Sites (Uncached)",
            &summary.best_uncached,
            &format!("Uncached avg {:.1} ms", r.uncached.avg_ms.unwrap_or(0.0)),
        );
    }
    if let Some(r) = &summary.best_low_jitter {
        push_rec(
            &mut md,
            "Gaming & Low Jitter",
            &summary.best_low_jitter,
            &format!(
                "Jitter {:.1} ms · Loss {:.1}%",
                r.overall_jitter_ms.unwrap_or(0.0),
                r.loss_pct
            ),
        );
    }
    if let Some(r) = &summary.best_privacy {
        push_rec(
            &mut md,
            "Encrypted & Verified (DoH/DoT/DoQ + DNSSEC)",
            &summary.best_privacy,
            &format!("Overall avg {:.1} ms", r.overall_avg_ms.unwrap_or(0.0)),
        );
    }
    if let Some(r) = &summary.best_ipv6 {
        push_rec(
            &mut md,
            "Best IPv6 Resolver",
            &summary.best_ipv6,
            &format!("Overall avg {:.1} ms", r.overall_avg_ms.unwrap_or(0.0)),
        );
    }

    md.push_str("\n## Supporting Metrics (Informational)\n\n");
    if let Some(r) = &summary.best_cdn {
        push_rec(
            &mut md,
            "Best CDN Accuracy",
            &summary.best_cdn,
            &format!("CDN TCP:443 RTT {:.1} ms", r.cdn_rtt_ms.unwrap_or(0.0)),
        );
    }
    if let Some(r) = &summary.highest_qps {
        push_rec(
            &mut md,
            "Highest Burst Throughput",
            &summary.highest_qps,
            &format!("{:.0} QPS", r.qps.unwrap_or(0.0)),
        );
    }
    if let Some(r) = &summary.fastest_dnssec {
        push_rec(
            &mut md,
            "Fastest DNSSEC Validation",
            &summary.fastest_dnssec,
            &format!("{:.1} ms", r.reliability.dnssec_ms.unwrap_or(0.0)),
        );
    }

    md.push_str("\n## Full Results\n\n");
    md.push_str("| Resolver | Proto | Cached | Uncached | Dotcom | Overall | Min/Max | Jitter | Loss% | CDN RTT | QPS | DNSSEC |\n");
    md.push_str("|---|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---|\n");
    let fmt = |v: Option<f64>| v.map(|x| format!("{:.1}", x)).unwrap_or_else(|| "—".to_string());
    for r in results {
        let mm = match (r.overall_min_ms, r.overall_max_ms) {
            (Some(mn), Some(mx)) => format!("{:.1}/{:.1}", mn, mx),
            _ => "—".to_string(),
        };
        let ds = match r.reliability.dnssec_validates {
            Some(true) => format!(
                "PASS ({})",
                r.reliability
                    .dnssec_ms
                    .map(|x| format!("{:.1}ms", x))
                    .unwrap_or_default()
            ),
            Some(false) => "FAIL".to_string(),
            None => "—".to_string(),
        };
        md.push_str(&format!(
            "| {} | {} | {} | {} | {} | {} | {} | {} | {:.1}% | {} | {} | {} |\n",
            r.server.name,
            r.server.protocol.label(),
            fmt(r.cached.avg_ms),
            fmt(r.uncached.avg_ms),
            fmt(r.dotcom.avg_ms),
            fmt(r.overall_avg_ms),
            mm,
            fmt(r.overall_jitter_ms),
            r.loss_pct,
            fmt(r.cdn_rtt_ms),
            r.qps.map(|q| format!("{:.0}", q)).unwrap_or_else(|| "—".to_string()),
            ds
        ));
    }

    fs::write(path, md).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{DnsServer, Protocol, ReliabilityInfo, TierStats};
    use std::net::IpAddr;

    fn mock_result(name: &str, proto: Protocol, ip: &str, cached: f64, uncached: f64, is_sys: bool) -> ServerResult {
        let s = DnsServer {
            name: name.to_string(),
            provider: "Test".to_string(),
            ip: ip.parse::<IpAddr>().unwrap(),
            protocol: proto,
            port: proto.default_port(),
            hostname: None,
            doh_path: None,
            enabled: true,
            is_system: is_sys,
            is_custom: false,
        };
        ServerResult::build(
            s,
            None,
            TierStats::from_samples(vec![cached, cached + 1.0], 2),
            TierStats::from_samples(vec![uncached, uncached + 2.0], 2),
            TierStats::from_samples(vec![uncached + 5.0], 1),
            ReliabilityInfo {
                dnssec_validates: Some(true),
                dnssec_ad_flag: Some(true),
                nxdomain_hijack: Some(false),
                dnssec_ms: Some(cached + 3.0),
            },
            Some(cached + 10.0),
            Some(250.0),
            None,
        )
    }

    #[test]
    fn analyzes_winners_and_system_comparison() {
        let results = vec![
            mock_result("Sys", Protocol::Udp, "192.168.1.1", 40.0, 60.0, true),
            mock_result("FastUDP", Protocol::Udp, "1.1.1.1", 8.0, 20.0, false),
            mock_result("FastDoQ", Protocol::Doq, "94.140.14.14", 12.0, 22.0, false),
        ];
        let summary = analyze_results(&results);
        assert_eq!(summary.best_cached.unwrap().server.name, "FastUDP");
        assert_eq!(summary.best_privacy.unwrap().server.name, "FastDoQ");
        assert!(summary.speedup_pct.unwrap() > 50.0);
        assert!(summary.delta_ms.unwrap() > 20.0);
    }
}
