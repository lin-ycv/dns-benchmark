use crate::models::{AppPersistState, DnsServer, DomainEntry, Protocol, ServerResult};
use std::collections::HashSet;
use std::fs;
use std::net::{IpAddr, ToSocketAddrs};
use std::path::{Path, PathBuf};

const CONFIG_FILENAME: &str = "dns-bench.json";

#[derive(Debug, Clone)]
pub struct StoragePaths {
    pub config_path: PathBuf,
    pub locales_dir: PathBuf,
}

impl StoragePaths {
    pub fn resolve() -> Self {
        let exe_dir = std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(Path::to_path_buf))
            .unwrap_or_else(|| PathBuf::from("."));

        if is_dir_writable(&exe_dir) {
            let locales_dir = exe_dir.join("locales");
            let config_path = exe_dir.join(CONFIG_FILENAME);
            return Self {
                config_path,
                locales_dir,
            };
        }

        let fallback = fallback_config_dir();
        let _ = fs::create_dir_all(&fallback);
        let locales_dir = fallback.join("locales");
        let config_path = fallback.join(CONFIG_FILENAME);
        Self {
            config_path,
            locales_dir,
        }
    }
}

fn is_dir_writable(dir: &Path) -> bool {
    let probe = dir.join(".dns-bench-write-probe");
    match fs::write(&probe, b"ok") {
        Ok(()) => {
            let _ = fs::remove_file(&probe);
            true
        }
        Err(_) => false,
    }
}

fn fallback_config_dir() -> PathBuf {
    #[cfg(windows)]
    {
        if let Ok(appdata) = std::env::var("APPDATA") {
            return PathBuf::from(appdata).join("DNS-Benchmark");
        }
    }
    if let Ok(xdg) = std::env::var("XDG_CONFIG_HOME") {
        return PathBuf::from(xdg).join("dns-benchmark");
    }
    if let Ok(home) = std::env::var("HOME") {
        return PathBuf::from(home).join(".config").join("dns-benchmark");
    }
    PathBuf::from(".")
}

pub fn load_state(paths: &StoragePaths) -> Option<AppPersistState> {
    let text = fs::read_to_string(&paths.config_path).ok()?;
    serde_json::from_str::<AppPersistState>(&text).ok()
}

pub fn save_state(paths: &StoragePaths, state: &AppPersistState) -> Result<(), String> {
    if let Some(parent) = paths.config_path.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let json = serde_json::to_string_pretty(state).map_err(|e| e.to_string())?;
    fs::write(&paths.config_path, json).map_err(|e| e.to_string())
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct MergeReport {
    pub added: usize,
    pub merged: usize,
    pub invalid: usize,
}

/// Merge a list of incoming servers into `existing`, deduplicating by `(protocol, ip, port, doh_path)`.
pub fn merge_servers(existing: &mut Vec<DnsServer>, incoming: Vec<DnsServer>) -> MergeReport {
    let mut index_by_key = std::collections::HashMap::new();
    for (idx, srv) in existing.iter().enumerate() {
        index_by_key.insert(srv.dedup_key(), idx);
    }

    let mut report = MergeReport::default();
    for srv in incoming {
        let key = srv.dedup_key();
        if let Some(&idx) = index_by_key.get(&key) {
            let target = &mut existing[idx];
            if srv.is_system {
                target.is_system = true;
            }
            if target.hostname.is_none() && srv.hostname.is_some() {
                target.hostname = srv.hostname;
            }
            if target.doh_path.is_none() && srv.doh_path.is_some() {
                target.doh_path = srv.doh_path;
            }
            if srv.enabled {
                target.enabled = true;
            }
            report.merged += 1;
        } else {
            let idx = existing.len();
            index_by_key.insert(key, idx);
            existing.push(srv);
            report.added += 1;
        }
    }
    report
}

/// Parse DNS servers from pasted text or file contents (JSON array, plain IPs, CSV, `https://`, `tls://`).
/// Set `allow_dns_resolve` to false in deterministic unit tests.
pub fn parse_dns_list(raw: &str, allow_dns_resolve: bool) -> (Vec<DnsServer>, usize) {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return (Vec::new(), 0);
    }

    // Try JSON format first (matches our Export List format)
    if trimmed.starts_with('[') {
        if let Ok(mut list) = serde_json::from_str::<Vec<DnsServer>>(trimmed) {
            for s in &mut list {
                s.is_custom = true;
            }
            return (list, 0);
        }
    }

    let mut parsed = Vec::new();
    let mut invalid = 0usize;

    for line in trimmed.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with("//") {
            continue;
        }
        // Skip common CSV header line
        let lower = line.to_ascii_lowercase();
        if lower.starts_with("name,ip") || lower.starts_with("ip,protocol") {
            continue;
        }

        if let Some(srv) = parse_single_line(line, allow_dns_resolve) {
            parsed.push(srv);
        } else {
            invalid += 1;
        }
    }

    (parsed, invalid)
}

fn parse_single_line(line: &str, allow_dns_resolve: bool) -> Option<DnsServer> {
    // DoH URL: https://host[:port]/path[,ip]
    if line.starts_with("https://") {
        let (url_part, explicit_ip) = split_optional_ip(line);
        let after_scheme = &url_part["https://".len()..];
        let (authority, path) = match after_scheme.find('/') {
            Some(i) => (&after_scheme[..i], &after_scheme[i..]),
            None => (after_scheme, "/dns-query"),
        };
        let (host, port) = parse_host_port(authority, 443)?;
        let ip = explicit_ip
            .or_else(|| host.parse::<IpAddr>().ok())
            .or_else(|| {
                if allow_dns_resolve {
                    resolve_host_once(&host, port)
                } else {
                    None
                }
            })?;
        let hostname = if host.parse::<IpAddr>().is_err() {
            Some(host.clone())
        } else {
            None
        };
        return Some(DnsServer {
            name: format!("{} DoH", host),
            provider: "Custom".to_string(),
            ip,
            protocol: Protocol::Doh,
            port,
            hostname,
            doh_path: Some(path.to_string()),
            enabled: true,
            is_system: false,
            is_custom: true,
        });
    }

    // DoT URI: tls://host[:port][,ip]
    if line.starts_with("tls://") {
        let (uri_part, explicit_ip) = split_optional_ip(line);
        let after_scheme = &uri_part["tls://".len()..];
        let authority = after_scheme.split('/').next()?;
        let (host, port) = parse_host_port(authority, 853)?;
        let ip = explicit_ip
            .or_else(|| host.parse::<IpAddr>().ok())
            .or_else(|| {
                if allow_dns_resolve {
                    resolve_host_once(&host, port)
                } else {
                    None
                }
            })?;
        let hostname = if host.parse::<IpAddr>().is_err() {
            Some(host.clone())
        } else {
            None
        };
        return Some(DnsServer {
            name: format!("{} DoT", host),
            provider: "Custom".to_string(),
            ip,
            protocol: Protocol::Dot,
            port,
            hostname,
            doh_path: None,
            enabled: true,
            is_system: false,
            is_custom: true,
        });
    }

    // DoQ URI: quic://host[:port][,ip]
    if line.starts_with("quic://") {
        let (uri_part, explicit_ip) = split_optional_ip(line);
        let after_scheme = &uri_part["quic://".len()..];
        let authority = after_scheme.split('/').next()?;
        let (host, port) = parse_host_port(authority, 853)?;
        let ip = explicit_ip
            .or_else(|| host.parse::<IpAddr>().ok())
            .or_else(|| {
                if allow_dns_resolve {
                    resolve_host_once(&host, port)
                } else {
                    None
                }
            })?;
        let hostname = if host.parse::<IpAddr>().is_err() {
            Some(host.clone())
        } else {
            None
        };
        return Some(DnsServer {
            name: format!("{} DoQ", host),
            provider: "Custom".to_string(),
            ip,
            protocol: Protocol::Doq,
            port,
            hostname,
            doh_path: None,
            enabled: true,
            is_system: false,
            is_custom: true,
        });
    }

    // CSV: name,ip[,protocol[,port[,hostname[,doh_path]]]]
    if line.contains(',') {
        let cols: Vec<&str> = line.split(',').map(|s| s.trim()).collect();
        if cols.len() >= 2 {
            if let Ok(ip) = cols[1].parse::<IpAddr>() {
                let name = if cols[0].is_empty() {
                    ip.to_string()
                } else {
                    cols[0].to_string()
                };
                let proto = cols
                    .get(2)
                    .map(|p| match p.to_ascii_lowercase().as_str() {
                        "tcp" => Protocol::Tcp,
                        "dot" | "tls" => Protocol::Dot,
                        "doh" | "https" => Protocol::Doh,
                        "doq" | "quic" => Protocol::Doq,
                        _ => Protocol::Udp,
                    })
                    .unwrap_or(Protocol::Udp);
                let port = cols
                    .get(3)
                    .and_then(|s| s.parse::<u16>().ok())
                    .unwrap_or_else(|| proto.default_port());
                let hostname = cols
                    .get(4)
                    .filter(|s| !s.is_empty())
                    .map(|s| (*s).to_string());
                let doh_path = cols
                    .get(5)
                    .filter(|s| !s.is_empty())
                    .map(|s| (*s).to_string())
                    .or_else(|| (proto == Protocol::Doh).then(|| "/dns-query".to_string()));
                return Some(DnsServer {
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
            }
            // Also handle "ip,name" shorthand
            if let Ok(ip) = cols[0].parse::<IpAddr>() {
                return Some(DnsServer {
                    name: if cols[1].is_empty() {
                        ip.to_string()
                    } else {
                        cols[1].to_string()
                    },
                    provider: "Custom".to_string(),
                    ip,
                    protocol: Protocol::Udp,
                    port: 53,
                    hostname: None,
                    doh_path: None,
                    enabled: true,
                    is_system: false,
                    is_custom: true,
                });
            }
        }
        return None;
    }

    // Plain IP (with optional whitespace-separated label)
    let mut parts = line.split_whitespace();
    let first = parts.next()?;
    if let Ok(ip) = first.parse::<IpAddr>() {
        let rest: Vec<&str> = parts.collect();
        let name = if rest.is_empty() {
            ip.to_string()
        } else {
            rest.join(" ")
        };
        return Some(DnsServer {
            name,
            provider: "Custom".to_string(),
            ip,
            protocol: Protocol::Udp,
            port: 53,
            hostname: None,
            doh_path: None,
            enabled: true,
            is_system: false,
            is_custom: true,
        });
    }

    None
}

fn split_optional_ip(line: &str) -> (&str, Option<IpAddr>) {
    if let Some((a, b)) = line.split_once(',') {
        let ip = b.trim().parse::<IpAddr>().ok();
        (a.trim(), ip)
    } else {
        (line.trim(), None)
    }
}

fn parse_host_port(authority: &str, default_port: u16) -> Option<(String, u16)> {
    let authority = authority.trim();
    if authority.is_empty() {
        return None;
    }
    if let Some(rest) = authority.strip_prefix('[') {
        let end = rest.find(']')?;
        let host = rest[..end].to_string();
        let after = &rest[end + 1..];
        let port = if let Some(p) = after.strip_prefix(':') {
            p.parse::<u16>().ok()?
        } else {
            default_port
        };
        return Some((host, port));
    }
    if let Some((h, p)) = authority.rsplit_once(':') {
        if let Ok(port) = p.parse::<u16>() {
            return Some((h.to_string(), port));
        }
    }
    Some((authority.to_string(), default_port))
}

pub fn resolve_host_once(host: &str, port: u16) -> Option<IpAddr> {
    (host, port).to_socket_addrs().ok()?.next().map(|a| a.ip())
}

/// Merge new domain names (comma/newline/space separated), deduplicating case-insensitively.
pub fn merge_domains(existing: &mut Vec<DomainEntry>, raw: &str) -> MergeReport {
    let mut seen: HashSet<String> = existing
        .iter()
        .map(|d| d.name.trim().to_ascii_lowercase())
        .collect();
    let mut report = MergeReport::default();

    for token in raw.split(|c: char| c == '\n' || c == '\r' || c == ',' || c == ';' || c.is_whitespace()) {
        let mut s = token.trim().to_ascii_lowercase();
        if s.is_empty() || s.starts_with('#') {
            continue;
        }
        // Strip scheme/path if user pastes a URL
        if let Some(rest) = s.strip_prefix("https://") {
            s = rest.to_string();
        } else if let Some(rest) = s.strip_prefix("http://") {
            s = rest.to_string();
        }
        if let Some((host, _)) = s.split_once('/') {
            s = host.to_string();
        }
        s = s.trim_end_matches('.').to_string();

        if s.is_empty() || !s.contains('.') || s.len() > 253 {
            report.invalid += 1;
            continue;
        }
        if seen.contains(&s) {
            report.merged += 1;
        } else {
            seen.insert(s.clone());
            existing.push(DomainEntry {
                name: s,
                enabled: true,
                is_custom: true,
            });
            report.added += 1;
        }
    }
    report
}

pub fn export_servers_json(servers: &[DnsServer], path: &Path) -> Result<(), String> {
    let json = serde_json::to_string_pretty(servers).map_err(|e| e.to_string())?;
    fs::write(path, json).map_err(|e| e.to_string())
}

pub fn export_results_csv(results: &[ServerResult], path: &Path) -> Result<(), String> {
    let mut out = String::from(
        "name,protocol,ip,port,hostname,is_system,status,cached_avg_ms,uncached_avg_ms,dotcom_avg_ms,overall_avg_ms,min_ms,max_ms,jitter_ms,handshake_ms,success_pct,loss_pct,cdn_rtt_ms,qps,dnssec_validates,dnssec_ad,dnssec_ms,nxdomain_hijack,error\n",
    );
    let fmt_opt = |v: Option<f64>| v.map(|x| format!("{:.2}", x)).unwrap_or_default();
    let fmt_bool = |v: Option<bool>| match v {
        Some(true) => "true",
        Some(false) => "false",
        None => "",
    };
    for r in results {
        let name = r.server.name.replace(',', " ");
        let host = r.server.hostname.as_deref().unwrap_or("");
        let err = r.last_error.as_deref().unwrap_or("").replace([',', '\n', '\r'], " ");
        out.push_str(&format!(
            "{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{:.1},{:.1},{},{},{},{},{},{},{}\n",
            name,
            r.server.protocol.label(),
            r.server.ip,
            r.server.port,
            host,
            r.server.is_system,
            r.status.csv_label(),
            fmt_opt(r.cached.avg_ms),
            fmt_opt(r.uncached.avg_ms),
            fmt_opt(r.dotcom.avg_ms),
            fmt_opt(r.overall_avg_ms),
            fmt_opt(r.overall_min_ms),
            fmt_opt(r.overall_max_ms),
            fmt_opt(r.overall_jitter_ms),
            fmt_opt(r.handshake_ms),
            r.success_rate,
            r.loss_pct,
            fmt_opt(r.cdn_rtt_ms),
            fmt_opt(r.qps),
            fmt_bool(r.reliability.dnssec_validates),
            fmt_bool(r.reliability.dnssec_ad_flag),
            fmt_opt(r.reliability.dnssec_ms),
            fmt_bool(r.reliability.nxdomain_hijack),
            err,
        ));
    }
    fs::write(path, out).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_plain_csv_doh_dot_and_dedup() {
        let input = "\
# comment
1.1.1.1
8.8.8.8 Google DNS
Quad9,9.9.9.9,dot,853,dns.quad9.net
https://dns.google/dns-query,8.8.8.8
tls://one.one.one.one:853,1.1.1.1
quic://dns.adguard-dns.com:853,94.140.14.14
not-an-ip
";
        let (list, invalid) = parse_dns_list(input, false);
        assert_eq!(list.len(), 6);
        assert_eq!(invalid, 1);
        assert_eq!(list[2].protocol, Protocol::Dot);
        assert_eq!(list[2].hostname.as_deref(), Some("dns.quad9.net"));
        assert_eq!(list[3].protocol, Protocol::Doh);
        assert_eq!(list[3].doh_path.as_deref(), Some("/dns-query"));
        assert_eq!(list[4].protocol, Protocol::Dot);
        assert_eq!(list[5].protocol, Protocol::Doq);

        let mut existing = vec![list[0].clone()];
        let report = merge_servers(&mut existing, list);
        assert_eq!(report.merged, 1);
        assert_eq!(report.added, 5);
        assert_eq!(existing.len(), 6);
    }

    #[test]
    fn merge_domains_dedup_and_strip_url() {
        let mut domains = Vec::new();
        let r = merge_domains(&mut domains, "https://GitHub.com/user, github.com, example.org bad");
        assert_eq!(r.added, 2);
        assert_eq!(r.merged, 1);
        assert_eq!(r.invalid, 1);
        assert_eq!(domains[0].name, "github.com");
    }
}
