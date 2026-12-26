use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

pub const QTYPE_A: u16 = 1;
pub const QTYPE_AAAA: u16 = 28;
pub const QCLASS_IN: u16 = 1;

pub const RCODE_NOERROR: u8 = 0;
pub const RCODE_SERVFAIL: u8 = 2;
pub const RCODE_NXDOMAIN: u8 = 3;

/// 11-byte EDNS0 OPT pseudo-record: UDP payload size 1232 (DNS Flag Day 2020), DO=1.
const EDNS0_OPT_DO1: [u8; 11] = [
    0x00, // Root name
    0x00, 0x29, // TYPE = OPT (41)
    0x04, 0xd0, // UDP payload size = 1232
    0x00, // Extended RCODE
    0x00, // EDNS version 0
    0x80, 0x00, // Z flags: DO = 1
    0x00, 0x00, // RDLENGTH = 0
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DnsResponse {
    pub id: u16,
    pub rcode: u8,
    pub truncated: bool,
    pub recursion_available: bool,
    pub authentic_data: bool,
    pub qdcount: u16,
    pub ancount: u16,
    pub first_ip: Option<IpAddr>,
}

/// Build an RFC 1035 DNS query packet.
/// When `dnssec` is true, sets AD=1 in the header and appends an EDNS0 OPT RR with DO=1.
/// Pass `txid = 0` for DoQ (RFC 9250 §4.2.1).
pub fn build_query(domain: &str, qtype: u16, txid: u16, dnssec: bool) -> Result<Vec<u8>, String> {
    let trimmed = domain.trim().trim_end_matches('.');
    if trimmed.is_empty() || trimmed.len() > 253 {
        return Err("invalid domain length".to_string());
    }

    let mut pkt = Vec::with_capacity(trimmed.len() + 32);
    // Header (12 bytes)
    pkt.extend_from_slice(&txid.to_be_bytes());
    let flags: u16 = if dnssec { 0x0120 } else { 0x0100 }; // RD=1 (+ AD=1 when dnssec)
    pkt.extend_from_slice(&flags.to_be_bytes());
    pkt.extend_from_slice(&1u16.to_be_bytes()); // QDCOUNT = 1
    pkt.extend_from_slice(&0u16.to_be_bytes()); // ANCOUNT = 0
    pkt.extend_from_slice(&0u16.to_be_bytes()); // NSCOUNT = 0
    let arcount: u16 = if dnssec { 1 } else { 0 };
    pkt.extend_from_slice(&arcount.to_be_bytes());

    // QNAME
    for label in trimmed.split('.') {
        if label.is_empty() || label.len() > 63 {
            return Err("invalid domain label".to_string());
        }
        pkt.push(label.len() as u8);
        pkt.extend_from_slice(label.as_bytes());
    }
    pkt.push(0x00);

    // QTYPE & QCLASS
    pkt.extend_from_slice(&qtype.to_be_bytes());
    pkt.extend_from_slice(&QCLASS_IN.to_be_bytes());

    if dnssec {
        pkt.extend_from_slice(&EDNS0_OPT_DO1);
    }

    Ok(pkt)
}

/// Strictly parse a DNS response header and safely extract the first A/AAAA answer IP if present.
pub fn parse_response(buf: &[u8], expected_txid: u16) -> Result<DnsResponse, String> {
    if buf.len() < 12 {
        return Err("dns packet too short".to_string());
    }
    let id = u16::from_be_bytes([buf[0], buf[1]]);
    if id != expected_txid {
        return Err("transaction id mismatch".to_string());
    }
    let flags = u16::from_be_bytes([buf[2], buf[3]]);
    let qr = (flags & 0x8000) != 0;
    if !qr {
        return Err("packet is not a response".to_string());
    }
    let truncated = (flags & 0x0200) != 0;
    let recursion_available = (flags & 0x0080) != 0;
    let authentic_data = (flags & 0x0020) != 0;
    let rcode = (flags & 0x000F) as u8;

    let qdcount = u16::from_be_bytes([buf[4], buf[5]]);
    let ancount = u16::from_be_bytes([buf[6], buf[7]]);

    let first_ip = extract_first_ip(buf, qdcount, ancount);

    Ok(DnsResponse {
        id,
        rcode,
        truncated,
        recursion_available,
        authentic_data,
        qdcount,
        ancount,
        first_ip,
    })
}

/// Safely skip a DNS wire name (with compression-pointer loop guard) and return the offset after it.
fn skip_name(buf: &[u8], start: usize) -> Option<usize> {
    let mut pos = start;
    let mut jumps = 0usize;
    let mut jumped = false;
    let mut next_after_first_jump = 0usize;

    loop {
        let len_byte = *buf.get(pos)?;
        if len_byte == 0 {
            return Some(if jumped { next_after_first_jump } else { pos + 1 });
        }
        if (len_byte & 0xC0) == 0xC0 {
            let low = *buf.get(pos + 1)?;
            let target = (((len_byte & 0x3F) as usize) << 8) | (low as usize);
            if target >= buf.len() {
                return None;
            }
            if !jumped {
                next_after_first_jump = pos + 2;
                jumped = true;
            }
            jumps += 1;
            if jumps > 16 {
                return None; // Protect against compression-pointer loops
            }
            pos = target;
        } else if (len_byte & 0xC0) != 0 {
            return None; // Reserved label type
        } else {
            pos = pos.checked_add(1 + len_byte as usize)?;
            if pos > buf.len() {
                return None;
            }
        }
    }
}

fn extract_first_ip(buf: &[u8], qdcount: u16, ancount: u16) -> Option<IpAddr> {
    if ancount == 0 {
        return None;
    }
    let mut pos = 12usize;
    for _ in 0..qdcount {
        pos = skip_name(buf, pos)?;
        pos = pos.checked_add(4)?; // QTYPE + QCLASS
        if pos > buf.len() {
            return None;
        }
    }

    for _ in 0..ancount {
        pos = skip_name(buf, pos)?;
        if pos + 10 > buf.len() {
            return None;
        }
        let rtype = u16::from_be_bytes([buf[pos], buf[pos + 1]]);
        let rclass = u16::from_be_bytes([buf[pos + 2], buf[pos + 3]]);
        let rdlength = u16::from_be_bytes([buf[pos + 8], buf[pos + 9]]) as usize;
        pos += 10;
        let rdata_end = pos.checked_add(rdlength)?;
        if rdata_end > buf.len() {
            return None;
        }
        if rclass == QCLASS_IN {
            if rtype == QTYPE_A && rdlength == 4 {
                let ip = Ipv4Addr::new(buf[pos], buf[pos + 1], buf[pos + 2], buf[pos + 3]);
                return Some(IpAddr::V4(ip));
            }
            if rtype == QTYPE_AAAA && rdlength == 16 {
                let octets: [u8; 16] = buf[pos..pos + 16].try_into().ok()?;
                return Some(IpAddr::V6(Ipv6Addr::from(octets)));
            }
        }
        pos = rdata_end;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encode_standard_and_dnssec_queries() {
        let q = build_query("example.com", QTYPE_A, 0x1234, false).unwrap();
        assert_eq!(&q[0..2], &[0x12, 0x34]);
        assert_eq!(&q[2..4], &[0x01, 0x00]); // RD=1, AD=0
        assert_eq!(&q[10..12], &[0x00, 0x00]); // ARCOUNT=0

        let qd = build_query("cloudflare.com", QTYPE_A, 0x0000, true).unwrap();
        assert_eq!(&qd[0..2], &[0x00, 0x00]); // DoQ txid=0
        assert_eq!(&qd[2..4], &[0x01, 0x20]); // RD=1, AD=1
        assert_eq!(&qd[10..12], &[0x00, 0x01]); // ARCOUNT=1
        assert_eq!(&qd[qd.len() - 11..], &EDNS0_OPT_DO1);
    }

    #[test]
    fn decode_a_response_with_compression_pointer() {
        let mut resp = vec![
            0xab, 0xcd, // ID
            0x81, 0xa0, // QR=1, RD=1, RA=1, AD=1, NOERROR
            0x00, 0x01, // QDCOUNT=1
            0x00, 0x01, // ANCOUNT=1
            0x00, 0x00, // NSCOUNT=0
            0x00, 0x00, // ARCOUNT=0
            // Question: example.com A IN
            7, b'e', b'x', b'a', b'm', b'p', b'l', b'e',
            3, b'c', b'o', b'm',
            0,
            0x00, 0x01, 0x00, 0x01,
            // Answer: pointer to offset 12, A IN, TTL 60, len 4, 93.184.216.34
            0xc0, 0x0c,
            0x00, 0x01, 0x00, 0x01,
            0x00, 0x00, 0x00, 0x3c,
            0x00, 0x04,
            93, 184, 216, 34,
        ];
        let parsed = parse_response(&resp, 0xabcd).unwrap();
        assert_eq!(parsed.rcode, RCODE_NOERROR);
        assert!(parsed.authentic_data);
        assert_eq!(parsed.ancount, 1);
        assert_eq!(parsed.first_ip, Some(IpAddr::V4(Ipv4Addr::new(93, 184, 216, 34))));

        // Cyclic pointer must not loop or panic
        resp[29] = 0xc0;
        resp[30] = 0x1d;
        let safe = parse_response(&resp, 0xabcd).unwrap();
        assert_eq!(safe.first_ip, None);
    }

    #[test]
    fn reject_short_and_mismatched_packets() {
        assert!(parse_response(&[0; 5], 0x1234).is_err());
        let mut wrong_id = [0u8; 12];
        wrong_id[2] = 0x80; // QR=1
        assert!(parse_response(&wrong_id, 0x1234).is_err());
    }
}
