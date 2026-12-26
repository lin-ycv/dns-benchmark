use crate::models::{DnsServer, Protocol};
use std::net::{IpAddr, Ipv6Addr};

#[derive(Debug, Clone)]
pub struct SystemNetInfo {
    pub system_dns: Vec<DnsServer>,
    pub ipv6_available: bool,
}

pub fn detect_system_net() -> SystemNetInfo {
    #[cfg(windows)]
    {
        detect_windows()
    }
    #[cfg(not(windows))]
    {
        detect_unix()
    }
}

fn is_valid_dns_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => !v4.is_unspecified() && !v4.is_loopback(),
        IpAddr::V6(v6) => {
            if v6.is_unspecified() || v6.is_loopback() || is_ipv6_link_local(v6) {
                return false;
            }
            // Filter deprecated Windows RFC 3879 site-local placeholders (fec0:0:0:ffff::1..3)
            let seg = v6.segments();
            if seg[0] == 0xfec0 && seg[1] == 0 && seg[2] == 0 && seg[3] == 0xffff {
                return false;
            }
            true
        }
    }
}

fn is_global_unicast_ipv6(v6: Ipv6Addr) -> bool {
    let seg = v6.segments();
    // Global unicast: 2000::/3
    (seg[0] & 0xe000) == 0x2000
}

fn is_ipv6_link_local(v6: Ipv6Addr) -> bool {
    (v6.segments()[0] & 0xffc0) == 0xfe80
}

#[cfg(windows)]
fn detect_windows() -> SystemNetInfo {
    let mut dns_servers = Vec::new();
    let mut seen = std::collections::HashSet::new();
    let mut ipv6_available = false;

    if let Ok(adapters) = ipconfig::get_adapters() {
        for adapter in adapters {
            if adapter.oper_status() != ipconfig::OperStatus::IfOperStatusUp {
                continue;
            }
            if adapter.gateways().is_empty() {
                continue;
            }
            // Check if adapter has a global unicast IPv6 address + IPv6 gateway
            let has_global_v6 = adapter.ip_addresses().iter().any(|ip| match ip {
                IpAddr::V6(v6) => is_global_unicast_ipv6(*v6),
                _ => false,
            });
            let has_v6_gw = adapter
                .gateways()
                .iter()
                .any(|ip| matches!(ip, IpAddr::V6(_)));
            if has_global_v6 && has_v6_gw {
                ipv6_available = true;
            }

            let adapter_name = adapter.friendly_name();
            for &ip in adapter.dns_servers() {
                if !is_valid_dns_ip(ip) || !seen.insert(ip) {
                    continue;
                }
                dns_servers.push(DnsServer {
                    name: format!("System DNS ({})", ip),
                    provider: format!("System · {}", adapter_name),
                    ip,
                    protocol: Protocol::Udp,
                    port: 53,
                    hostname: None,
                    doh_path: None,
                    enabled: true,
                    is_system: true,
                    is_custom: false,
                });
            }
        }
    }

    SystemNetInfo {
        system_dns: dns_servers,
        ipv6_available,
    }
}

#[cfg(not(windows))]
fn detect_unix() -> SystemNetInfo {
    let mut dns_servers = Vec::new();
    let mut seen = std::collections::HashSet::new();
    if let Ok(content) = std::fs::read_to_string("/etc/resolv.conf") {
        for line in content.lines() {
            let line = line.trim();
            if let Some(rest) = line.strip_prefix("nameserver") {
                if let Ok(ip) = rest.trim().parse::<IpAddr>() {
                    if is_valid_dns_ip(ip) && seen.insert(ip) {
                        dns_servers.push(DnsServer {
                            name: format!("System DNS ({})", ip),
                            provider: "System".to_string(),
                            ip,
                            protocol: Protocol::Udp,
                            port: 53,
                            hostname: None,
                            doh_path: None,
                            enabled: true,
                            is_system: true,
                            is_custom: false,
                        });
                    }
                }
            }
        }
    }
    SystemNetInfo {
        system_dns: dns_servers,
        ipv6_available: true,
    }
}
