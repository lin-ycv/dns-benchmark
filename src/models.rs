use serde::{Deserialize, Serialize};
use std::net::IpAddr;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Protocol {
    Udp,
    Tcp,
    Dot,
    Doh,
    Doq,
}

impl Protocol {
    pub fn label(&self) -> &'static str {
        match self {
            Protocol::Udp => "DNS",
            Protocol::Tcp => "TCP",
            Protocol::Dot => "DoT",
            Protocol::Doh => "DoH",
            Protocol::Doq => "DoQ",
        }
    }

    pub fn default_port(&self) -> u16 {
        match self {
            Protocol::Udp | Protocol::Tcp => 53,
            Protocol::Dot | Protocol::Doq => 853,
            Protocol::Doh => 443,
        }
    }

    pub fn is_encrypted(&self) -> bool {
        matches!(self, Protocol::Dot | Protocol::Doh | Protocol::Doq)
    }

    /// Protocols exposed in the UI (Standard UDP with automatic TCP fallback, DoT, DoH, DoQ).
    /// `Protocol::Tcp` is retained only for backward-compatible JSON loading.
    pub fn selectable() -> [Protocol; 4] {
        [Protocol::Udp, Protocol::Dot, Protocol::Doh, Protocol::Doq]
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum IpMode {
    Both,
    Ipv4Only,
    Ipv6Only,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ThemeMode {
    Light,
    Dark,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NavTab {
    Results,
    Report,
    Servers,
    Domains,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SortField {
    Overall,
    Cached,
    Uncached,
    Dotcom,
    Jitter,
    Reliability,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ServerStatus {
    Ok,
    Degraded,
    Timeout,
    Unreachable,
    ProtocolError,
}

impl ServerStatus {
    pub fn classify(has_samples: bool, loss_pct: f64, last_error: Option<&str>) -> Self {
        if has_samples {
            if loss_pct > 0.0 {
                ServerStatus::Degraded
            } else {
                ServerStatus::Ok
            }
        } else {
            let err = last_error.unwrap_or("").to_ascii_lowercase();
            if err.contains("timeout") || err.contains("timed out") {
                ServerStatus::Timeout
            } else if err.contains("http")
                || err.contains("tls")
                || err.contains("certificate")
                || err.contains("cert")
                || err.contains("handshake")
                || err.contains("alpn")
                || err.contains("h2")
                || err.contains("doq")
                || err.contains("chunk")
                || err.contains("malformed")
                || err.contains("mismatch")
                || err.contains("not a response")
                || err.contains("too short")
                || err.contains("content-length")
                || err.contains("eof")
            {
                ServerStatus::ProtocolError
            } else {
                ServerStatus::Unreachable
            }
        }
    }

    pub fn csv_label(&self) -> &'static str {
        match self {
            ServerStatus::Ok => "OK",
            ServerStatus::Degraded => "DEGRADED",
            ServerStatus::Timeout => "TIMEOUT",
            ServerStatus::Unreachable => "UNREACHABLE",
            ServerStatus::ProtocolError => "PROTO_ERR",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DnsServer {
    pub name: String,
    pub provider: String,
    pub ip: IpAddr,
    pub protocol: Protocol,
    pub port: u16,
    #[serde(default)]
    pub hostname: Option<String>,
    #[serde(default)]
    pub doh_path: Option<String>,
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default)]
    pub is_system: bool,
    #[serde(default)]
    pub is_custom: bool,
}

fn default_true() -> bool {
    true
}

impl DnsServer {
    pub fn dedup_key(&self) -> (Protocol, IpAddr, u16, String) {
        let path = self
            .doh_path
            .as_deref()
            .unwrap_or("")
            .trim()
            .to_ascii_lowercase();
        (self.protocol, self.ip, self.port, path)
    }

    pub fn is_ipv6(&self) -> bool {
        self.ip.is_ipv6()
    }

    pub fn copyable_address(&self) -> String {
        match self.protocol {
            Protocol::Udp | Protocol::Tcp => self.ip.to_string(),
            Protocol::Dot | Protocol::Doq => self
                .hostname
                .clone()
                .unwrap_or_else(|| self.ip.to_string()),
            Protocol::Doh => {
                let host = self
                    .hostname
                    .as_deref()
                    .map(str::to_string)
                    .unwrap_or_else(|| self.ip.to_string());
                let path = self.doh_path.as_deref().unwrap_or("/dns-query");
                format!("https://{}{}", host, path)
            }
        }
    }

    pub fn endpoint_display(&self) -> String {
        match self.protocol {
            Protocol::Udp | Protocol::Tcp => format!("{}:{}", self.ip, self.port),
            Protocol::Dot | Protocol::Doq => {
                if let Some(host) = &self.hostname {
                    format!("{} ({})", host, self.ip)
                } else {
                    format!("{}:{}", self.ip, self.port)
                }
            }
            Protocol::Doh => {
                let host = self.hostname.as_deref().unwrap_or("");
                let path = self.doh_path.as_deref().unwrap_or("/dns-query");
                if !host.is_empty() {
                    format!("https://{}{} ({})", host, path, self.ip)
                } else {
                    format!("https://{}:{}{}", self.ip, self.port, path)
                }
            }
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DomainEntry {
    pub name: String,
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default)]
    pub is_custom: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BenchmarkConfig {
    pub ip_mode: IpMode,
    pub enable_udp: bool,
    pub enable_tcp: bool,
    pub enable_dot: bool,
    pub enable_doh: bool,
    #[serde(default = "default_true")]
    pub enable_doq: bool,
    pub timeout_ms: u64,
    pub rounds: usize,
    pub theme: ThemeMode,
    pub locale: String,
}

impl Default for BenchmarkConfig {
    fn default() -> Self {
        Self {
            ip_mode: IpMode::Both,
            enable_udp: true,
            enable_tcp: false,
            enable_dot: true,
            enable_doh: true,
            enable_doq: true,
            timeout_ms: 1500,
            rounds: 5,
            theme: ThemeMode::Light,
            locale: "en-US".to_string(),
        }
    }
}

impl BenchmarkConfig {
    pub fn protocol_enabled(&self, proto: Protocol) -> bool {
        match proto {
            Protocol::Udp => self.enable_udp,
            Protocol::Tcp => self.enable_tcp,
            Protocol::Dot => self.enable_dot,
            Protocol::Doh => self.enable_doh,
            Protocol::Doq => self.enable_doq,
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct TierStats {
    pub samples_ms: Vec<f64>,
    pub attempts: usize,
    pub min_ms: Option<f64>,
    pub avg_ms: Option<f64>,
    pub max_ms: Option<f64>,
    pub jitter_ms: Option<f64>,
}

impl TierStats {
    pub fn from_samples(samples_ms: Vec<f64>, attempts: usize) -> Self {
        if samples_ms.is_empty() {
            return Self {
                samples_ms,
                attempts,
                min_ms: None,
                avg_ms: None,
                max_ms: None,
                jitter_ms: None,
            };
        }
        let mut min = f64::INFINITY;
        let mut max = f64::NEG_INFINITY;
        let mut sum = 0.0;
        for &v in &samples_ms {
            if v < min {
                min = v;
            }
            if v > max {
                max = v;
            }
            sum += v;
        }
        let avg = sum / samples_ms.len() as f64;
        let variance = samples_ms
            .iter()
            .map(|&v| {
                let d = v - avg;
                d * d
            })
            .sum::<f64>()
            / samples_ms.len() as f64;
        Self {
            samples_ms,
            attempts,
            min_ms: Some(min),
            avg_ms: Some(avg),
            max_ms: Some(max),
            jitter_ms: Some(variance.sqrt()),
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct ReliabilityInfo {
    /// None = not tested/inconclusive, Some(true) = strictly validated (SERVFAIL on dnssec-failed.org)
    pub dnssec_validates: Option<bool>,
    /// AD=1 returned for signed domain (cloudflare.com)
    pub dnssec_ad_flag: Option<bool>,
    /// True if a random nonexistent .com returned NOERROR with ANCOUNT > 0
    pub nxdomain_hijack: Option<bool>,
    /// RTT of the DNSSEC-validated query (cloudflare.com with DO=1, AD=1)
    pub dnssec_ms: Option<f64>,
}

#[derive(Debug, Clone)]
pub struct ServerResult {
    pub server: DnsServer,
    pub handshake_ms: Option<f64>,
    pub cached: TierStats,
    pub uncached: TierStats,
    pub dotcom: TierStats,
    pub reliability: ReliabilityInfo,
    pub overall_min_ms: Option<f64>,
    pub overall_avg_ms: Option<f64>,
    pub overall_max_ms: Option<f64>,
    pub overall_jitter_ms: Option<f64>,
    pub success_rate: f64,
    pub loss_pct: f64,
    pub ok_count: usize,
    pub total_attempts: usize,
    /// Average TCP:443 connect RTT to CDN IPs returned by this resolver
    pub cdn_rtt_ms: Option<f64>,
    /// Controlled burst throughput (queries per second)
    pub qps: Option<f64>,
    pub status: ServerStatus,
    pub is_dead: bool,
    pub last_error: Option<String>,
}

impl ServerResult {
    #[allow(clippy::too_many_arguments)]
    pub fn build(
        server: DnsServer,
        handshake_ms: Option<f64>,
        cached: TierStats,
        uncached: TierStats,
        dotcom: TierStats,
        reliability: ReliabilityInfo,
        cdn_rtt_ms: Option<f64>,
        qps: Option<f64>,
        last_error: Option<String>,
    ) -> Self {
        let mut all_samples =
            Vec::with_capacity(cached.samples_ms.len() + uncached.samples_ms.len() + dotcom.samples_ms.len());
        all_samples.extend_from_slice(&cached.samples_ms);
        all_samples.extend_from_slice(&uncached.samples_ms);
        all_samples.extend_from_slice(&dotcom.samples_ms);

        let total_attempts = cached.attempts + uncached.attempts + dotcom.attempts;
        let combined = TierStats::from_samples(all_samples, total_attempts);
        let ok_count = combined.samples_ms.len();
        let success_rate = if total_attempts == 0 {
            0.0
        } else {
            (ok_count as f64 / total_attempts as f64) * 100.0
        };
        let loss_pct = (100.0 - success_rate).max(0.0);
        let has_samples = ok_count > 0;
        let status = ServerStatus::classify(has_samples, loss_pct, last_error.as_deref());
        let is_dead = !has_samples;

        Self {
            server,
            handshake_ms,
            cached,
            uncached,
            dotcom,
            reliability,
            overall_min_ms: combined.min_ms,
            overall_avg_ms: combined.avg_ms,
            overall_max_ms: combined.max_ms,
            overall_jitter_ms: combined.jitter_ms,
            success_rate,
            loss_pct,
            ok_count,
            total_attempts,
            cdn_rtt_ms,
            qps,
            status,
            is_dead,
            last_error,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_server_status_distinctly() {
        assert_eq!(ServerStatus::classify(true, 0.0, None), ServerStatus::Ok);
        assert_eq!(ServerStatus::classify(true, 20.0, Some("UDP timeout")), ServerStatus::Degraded);
        assert_eq!(ServerStatus::classify(false, 100.0, Some("DoH query timeout")), ServerStatus::Timeout);
        assert_eq!(ServerStatus::classify(false, 100.0, Some("DoH HTTP status: HTTP/1.1 505")), ServerStatus::ProtocolError);
        assert_eq!(ServerStatus::classify(false, 100.0, Some("TCP connect: connection refused")), ServerStatus::Unreachable);
    }
}

#[derive(Debug, Clone)]
pub enum BenchmarkEvent {
    Started {
        run_id: u64,
        total: usize,
        ipv6_available: bool,
    },
    Progress {
        run_id: u64,
        done: usize,
        total: usize,
        current_name: String,
    },
    ResultReady {
        run_id: u64,
        result: ServerResult,
    },
    Finished {
        run_id: u64,
        cancelled: bool,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppPersistState {
    pub config: BenchmarkConfig,
    pub servers: Vec<DnsServer>,
    pub domains: Vec<DomainEntry>,
}
