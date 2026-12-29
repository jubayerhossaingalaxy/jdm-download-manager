//! Pure packet parsing (no OS calls): IPv4/IPv6 + TCP/UDP headers, plus
//! the two payload shapes JDM cares about for capture hints — a plain
//! HTTP request line + Host header, and the TLS ClientHello SNI.
//! Everything is bounds-checked; truncated or hostile packets return
//! `None`, never panic. This is what makes the crate testable on Linux
//! even though WinDivert itself is Windows-only.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Transport {
    Tcp,
    Udp,
    Other(u8),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PacketInfo {
    pub src: IpAddr,
    pub dst: IpAddr,
    pub transport: Transport,
    pub src_port: Option<u16>,
    pub dst_port: Option<u16>,
    /// Byte range of the transport payload inside the original packet.
    pub payload_range: (usize, usize),
}

impl PacketInfo {
    pub fn payload<'a>(&self, packet: &'a [u8]) -> &'a [u8] {
        &packet[self.payload_range.0..self.payload_range.1]
    }
}

/// Parse one raw IP packet as delivered by WinDivert (network layer,
/// no Ethernet header).
pub fn parse_packet(packet: &[u8]) -> Option<PacketInfo> {
    match packet.first()? >> 4 {
        4 => parse_ipv4(packet),
        6 => parse_ipv6(packet),
        _ => None,
    }
}

fn parse_ipv4(packet: &[u8]) -> Option<PacketInfo> {
    if packet.len() < 20 {
        return None;
    }
    let ihl = (packet[0] & 0x0f) as usize * 4;
    if ihl < 20 || packet.len() < ihl {
        return None;
    }
    let total_len = u16::from_be_bytes([packet[2], packet[3]]) as usize;
    let end = if total_len >= ihl && total_len <= packet.len() {
        total_len
    } else {
        packet.len()
    };
    let protocol = packet[9];
    let src = IpAddr::V4(Ipv4Addr::new(
        packet[12], packet[13], packet[14], packet[15],
    ));
    let dst = IpAddr::V4(Ipv4Addr::new(
        packet[16], packet[17], packet[18], packet[19],
    ));
    // Fragmented packets (MF set or offset != 0) have no reliable
    // transport header in later fragments; report ports as unknown.
    let frag = u16::from_be_bytes([packet[6], packet[7]]);
    let fragmented = frag & 0x2000 != 0 || frag & 0x1fff != 0;
    Some(transport_info(
        packet, ihl, end, protocol, src, dst, fragmented,
    ))
}

fn parse_ipv6(packet: &[u8]) -> Option<PacketInfo> {
    if packet.len() < 40 {
        return None;
    }
    let payload_len = u16::from_be_bytes([packet[4], packet[5]]) as usize;
    let end = (40 + payload_len).min(packet.len());
    let mut next_header = packet[6];
    let mut offset = 40usize;
    let src = IpAddr::V6(Ipv6Addr::from(<[u8; 16]>::try_from(&packet[8..24]).ok()?));
    let dst = IpAddr::V6(Ipv6Addr::from(<[u8; 16]>::try_from(&packet[24..40]).ok()?));
    // Walk the common extension headers.
    loop {
        match next_header {
            // Hop-by-hop, routing, destination options: len in 8-byte units.
            0 | 43 | 60 => {
                if offset + 2 > end {
                    return None;
                }
                let ext_len = (packet[offset + 1] as usize + 1) * 8;
                next_header = packet[offset];
                offset += ext_len;
                if offset > end {
                    return None;
                }
            }
            // Fragment header: fixed 8 bytes, ports unreliable.
            44 => {
                return Some(PacketInfo {
                    src,
                    dst,
                    transport: Transport::Other(44),
                    src_port: None,
                    dst_port: None,
                    payload_range: (end, end),
                });
            }
            _ => break,
        }
    }
    Some(transport_info(
        packet,
        offset,
        end,
        next_header,
        src,
        dst,
        false,
    ))
}

fn transport_info(
    packet: &[u8],
    offset: usize,
    end: usize,
    protocol: u8,
    src: IpAddr,
    dst: IpAddr,
    fragmented: bool,
) -> PacketInfo {
    let (transport, header_len) = match protocol {
        6 => (Transport::Tcp, {
            if !fragmented && offset + 13 <= end {
                ((packet[offset + 12] >> 4) as usize * 4).max(20)
            } else {
                20
            }
        }),
        17 => (Transport::Udp, 8),
        other => (Transport::Other(other), 0),
    };
    let (src_port, dst_port) = if !fragmented && offset + 4 <= end && header_len > 0 {
        (
            Some(u16::from_be_bytes([packet[offset], packet[offset + 1]])),
            Some(u16::from_be_bytes([packet[offset + 2], packet[offset + 3]])),
        )
    } else {
        (None, None)
    };
    let payload_start = (offset + header_len).min(end);
    PacketInfo {
        src,
        dst,
        transport,
        src_port,
        dst_port,
        payload_range: (payload_start, end),
    }
}

/// A plain-HTTP request hint: method, path and Host header.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HttpRequestHint {
    pub method: String,
    pub path: String,
    pub host: Option<String>,
}

pub fn parse_http_request(payload: &[u8]) -> Option<HttpRequestHint> {
    let text = std::str::from_utf8(payload.get(..payload.len().min(8192))?).ok()?;
    let mut lines = text.split("\r\n");
    let request_line = lines.next()?;
    let mut parts = request_line.split(' ');
    let method = parts.next()?;
    if !matches!(method, "GET" | "POST" | "HEAD" | "PUT" | "PATCH" | "DELETE") {
        return None;
    }
    let path = parts.next()?;
    if !path.starts_with('/') && !path.starts_with("http") {
        return None;
    }
    if !parts.next()?.starts_with("HTTP/1.") {
        return None;
    }
    let host = lines
        .take_while(|line| !line.is_empty())
        .find_map(|line| {
            let (name, value) = line.split_once(':')?;
            name.eq_ignore_ascii_case("host")
                .then(|| value.trim().to_string())
        })
        .filter(|h| !h.is_empty() && h.len() <= 255);
    Some(HttpRequestHint {
        method: method.to_string(),
        path: path.to_string(),
        host,
    })
}

/// Extract the SNI host name from a TLS ClientHello payload, if present.
/// Read-only inspection of the first handshake message; no decryption.
pub fn parse_tls_sni(payload: &[u8]) -> Option<String> {
    // TLS record: type 0x16, version 2, length 2.
    if payload.len() < 5 || payload[0] != 0x16 {
        return None;
    }
    let record_len = u16::from_be_bytes([payload[3], payload[4]]) as usize;
    let record = payload.get(5..5 + record_len.min(payload.len() - 5))?;
    // Handshake: type 0x01 (ClientHello), length 3.
    if record.len() < 4 || record[0] != 0x01 {
        return None;
    }
    let mut pos = 4usize;
    // client_version(2) + random(32)
    pos += 34;
    // session_id
    let session_len = *record.get(pos)? as usize;
    pos += 1 + session_len;
    // cipher_suites
    let suites_len = u16::from_be_bytes([*record.get(pos)?, *record.get(pos + 1)?]) as usize;
    pos += 2 + suites_len;
    // compression_methods
    let compression_len = *record.get(pos)? as usize;
    pos += 1 + compression_len;
    // extensions
    let extensions_len = u16::from_be_bytes([*record.get(pos)?, *record.get(pos + 1)?]) as usize;
    pos += 2;
    let extensions_end = (pos + extensions_len).min(record.len());
    while pos + 4 <= extensions_end {
        let ext_type = u16::from_be_bytes([record[pos], record[pos + 1]]);
        let ext_len = u16::from_be_bytes([record[pos + 2], record[pos + 3]]) as usize;
        let ext_start = pos + 4;
        let ext_end = (ext_start + ext_len).min(record.len());
        if ext_type == 0 {
            // server_name: list_len(2), name_type(1)=0, name_len(2), name
            let data = record.get(ext_start..ext_end)?;
            if data.len() < 5 || data[2] != 0 {
                return None;
            }
            let name_len = u16::from_be_bytes([data[3], data[4]]) as usize;
            let name = std::str::from_utf8(data.get(5..5 + name_len)?).ok()?;
            if name.is_empty()
                || name.len() > 255
                || !name
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-'))
            {
                return None;
            }
            return Some(name.to_ascii_lowercase());
        }
        pos = ext_end;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ipv4_tcp(dst_port: u16, payload: &[u8]) -> Vec<u8> {
        let total = 20 + 20 + payload.len();
        let mut p = vec![0u8; total];
        p[0] = 0x45;
        p[2..4].copy_from_slice(&(total as u16).to_be_bytes());
        p[8] = 64;
        p[9] = 6;
        p[12..16].copy_from_slice(&[192, 168, 1, 5]);
        p[16..20].copy_from_slice(&[93, 184, 216, 34]);
        p[20..22].copy_from_slice(&51000u16.to_be_bytes());
        p[22..24].copy_from_slice(&dst_port.to_be_bytes());
        p[32] = 0x50; // TCP data offset 5
        p[40..].copy_from_slice(payload);
        p
    }

    #[test]
    fn ipv4_tcp_and_http_hint() {
        let packet = ipv4_tcp(
            80,
            b"GET /files/a.zip HTTP/1.1\r\nHost: example.com\r\nAccept: */*\r\n\r\n",
        );
        let info = parse_packet(&packet).unwrap();
        assert_eq!(info.dst_port, Some(80));
        assert_eq!(info.transport, Transport::Tcp);
        let hint = parse_http_request(info.payload(&packet)).unwrap();
        assert_eq!(hint.method, "GET");
        assert_eq!(hint.path, "/files/a.zip");
        assert_eq!(hint.host.as_deref(), Some("example.com"));
    }

    #[test]
    fn ipv6_udp_and_garbage() {
        let mut p = vec![0u8; 40 + 8 + 4];
        p[0] = 0x60;
        p[4..6].copy_from_slice(&12u16.to_be_bytes());
        p[6] = 17;
        p[7] = 64;
        p[39] = 1; // dst ::1
        p[40..42].copy_from_slice(&53000u16.to_be_bytes());
        p[42..44].copy_from_slice(&53u16.to_be_bytes());
        let info = parse_packet(&p).unwrap();
        assert_eq!(info.transport, Transport::Udp);
        assert_eq!(info.dst_port, Some(53));
        assert!(parse_packet(&[]).is_none());
        assert!(parse_packet(&[0x45, 0, 0]).is_none());
        assert!(parse_http_request(b"not http at all").is_none());
        assert!(parse_tls_sni(b"\x16\x03\x01\x00\x00").is_none());
    }

    #[test]
    fn tls_sni_extraction() {
        // Hand-built minimal ClientHello with one SNI extension.
        let host = b"cdn.example.com";
        let mut ext = Vec::new();
        ext.extend_from_slice(&0u16.to_be_bytes()); // type server_name
        let list_len = 1 + 2 + host.len();
        ext.extend_from_slice(&((2 + list_len) as u16).to_be_bytes());
        ext.extend_from_slice(&(list_len as u16).to_be_bytes());
        ext.push(0);
        ext.extend_from_slice(&(host.len() as u16).to_be_bytes());
        ext.extend_from_slice(host);

        let mut body = Vec::new();
        body.extend_from_slice(&[0x03, 0x03]); // client version
        body.extend_from_slice(&[7u8; 32]); // random
        body.push(0); // session id len
        body.extend_from_slice(&2u16.to_be_bytes()); // cipher suites len
        body.extend_from_slice(&[0x13, 0x01]);
        body.push(1); // compression len
        body.push(0);
        body.extend_from_slice(&(ext.len() as u16).to_be_bytes());
        body.extend_from_slice(&ext);

        let mut handshake = vec![0x01];
        handshake.extend_from_slice(&(body.len() as u32).to_be_bytes()[1..]);
        handshake.extend_from_slice(&body);

        let mut record = vec![0x16, 0x03, 0x01];
        record.extend_from_slice(&(handshake.len() as u16).to_be_bytes());
        record.extend_from_slice(&handshake);

        assert_eq!(parse_tls_sni(&record).as_deref(), Some("cdn.example.com"));
        // Truncations must fail cleanly, never panic.
        for cut in 0..record.len() {
            let _ = parse_tls_sni(&record[..cut]);
        }
    }
}
