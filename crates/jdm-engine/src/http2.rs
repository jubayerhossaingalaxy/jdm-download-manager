//! Minimal own HTTP/2 client (RFC 7540) + HPACK (RFC 7541), clean-room.
//!
//! Scope, honestly: exactly one request per connection (stream 1), no
//! request body (GET/HEAD only), no multiplexing, no server push
//! (ENABLE_PUSH=0; a PUSH_PROMISE is refused with RST_STREAM), no
//! priorities. That matches how the engine already uses HTTP/1.1
//! (`Connection: close`, one Range per connection), so probe / segmented
//! workers / single-stream all work unchanged over h2.
//!
//! HPACK encoding is deliberately plain: literal header fields without
//! indexing, new name, raw (non-Huffman) strings — always valid, a few
//! bytes larger. Decoding is complete: indexed fields, all literal
//! forms, dynamic table with eviction, table-size updates, and Huffman
//! strings (real servers Huffman-encode), using the RFC 7541 Appendix B
//! code table. Flow control: 1 MiB initial stream window, connection
//! window raised up front, consumed DATA payload is credited back with
//! WINDOW_UPDATE on receipt (we buffer at most one frame, so memory
//! stays bounded and a slow consumer still back-pressures via TCP).

use crate::{EngineError, Result};
use std::collections::VecDeque;
use std::io::{Read, Write};

const PREFACE: &[u8; 24] = b"PRI * HTTP/2.0\r\n\r\nSM\r\n\r\n";
pub(crate) const FRAME_DATA: u8 = 0x0;
pub(crate) const FRAME_HEADERS: u8 = 0x1;
pub(crate) const FRAME_RST_STREAM: u8 = 0x3;
pub(crate) const FRAME_SETTINGS: u8 = 0x4;
pub(crate) const FRAME_PUSH_PROMISE: u8 = 0x5;
pub(crate) const FRAME_PING: u8 = 0x6;
pub(crate) const FRAME_GOAWAY: u8 = 0x7;
pub(crate) const FRAME_WINDOW_UPDATE: u8 = 0x8;
pub(crate) const FRAME_CONTINUATION: u8 = 0x9;

pub(crate) const FLAG_END_STREAM: u8 = 0x1;
pub(crate) const FLAG_ACK: u8 = 0x1;
pub(crate) const FLAG_END_HEADERS: u8 = 0x4;
pub(crate) const FLAG_PADDED: u8 = 0x8;
pub(crate) const FLAG_PRIORITY: u8 = 0x20;

/// Largest frame payload we accept (we advertise this as MAX_FRAME_SIZE).
const MAX_FRAME_PAYLOAD: usize = 1 << 20;
/// Header block cap: far above any real response head, stops abuse.
const MAX_HEADER_BLOCK: usize = 256 * 1024;

fn proto(msg: impl Into<String>) -> EngineError {
    EngineError::Protocol(format!("http2: {}", msg.into()))
}

pub(crate) fn encode_frame(out: &mut Vec<u8>, ty: u8, flags: u8, stream_id: u32, payload: &[u8]) {
    let len = payload.len() as u32;
    out.extend_from_slice(&len.to_be_bytes()[1..]);
    out.push(ty);
    out.push(flags);
    out.extend_from_slice(&(stream_id & 0x7fff_ffff).to_be_bytes());
    out.extend_from_slice(payload);
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Frame {
    pub ty: u8,
    pub flags: u8,
    pub stream_id: u32,
    pub payload: Vec<u8>,
}

/// Read one frame. `Ok(None)` = clean EOF exactly at a frame boundary.
pub(crate) fn read_frame<R: Read>(reader: &mut R) -> Result<Option<Frame>> {
    let mut head = [0u8; 9];
    let mut filled = 0;
    while filled < head.len() {
        let n = reader.read(&mut head[filled..])?;
        if n == 0 {
            if filled == 0 {
                return Ok(None);
            }
            return Err(proto("connection closed inside frame header"));
        }
        filled += n;
    }
    let len = ((head[0] as usize) << 16) | ((head[1] as usize) << 8) | head[2] as usize;
    if len > MAX_FRAME_PAYLOAD {
        return Err(proto(format!("frame payload too large: {len}")));
    }
    let mut payload = vec![0u8; len];
    reader.read_exact(&mut payload).map_err(|e| {
        if e.kind() == std::io::ErrorKind::UnexpectedEof {
            proto("connection closed inside frame payload")
        } else {
            EngineError::Io(e)
        }
    })?;
    Ok(Some(Frame {
        ty: head[3],
        flags: head[4],
        stream_id: u32::from_be_bytes([head[5], head[6], head[7], head[8]]) & 0x7fff_ffff,
        payload,
    }))
}

// ---------------------------------------------------------------- HPACK

/// RFC 7541 Appendix A static table (index 1..=61).
const STATIC_TABLE: [(&str, &str); 61] = [
    (":authority", ""),
    (":method", "GET"),
    (":method", "POST"),
    (":path", "/"),
    (":path", "/index.html"),
    (":scheme", "http"),
    (":scheme", "https"),
    (":status", "200"),
    (":status", "204"),
    (":status", "206"),
    (":status", "304"),
    (":status", "400"),
    (":status", "404"),
    (":status", "500"),
    ("accept-charset", ""),
    ("accept-encoding", "gzip, deflate"),
    ("accept-language", ""),
    ("accept-ranges", ""),
    ("accept", ""),
    ("access-control-allow-origin", ""),
    ("age", ""),
    ("allow", ""),
    ("authorization", ""),
    ("cache-control", ""),
    ("content-disposition", ""),
    ("content-encoding", ""),
    ("content-language", ""),
    ("content-length", ""),
    ("content-location", ""),
    ("content-range", ""),
    ("content-type", ""),
    ("cookie", ""),
    ("date", ""),
    ("etag", ""),
    ("expect", ""),
    ("expires", ""),
    ("from", ""),
    ("host", ""),
    ("if-match", ""),
    ("if-modified-since", ""),
    ("if-none-match", ""),
    ("if-range", ""),
    ("if-unmodified-since", ""),
    ("last-modified", ""),
    ("link", ""),
    ("location", ""),
    ("max-forwards", ""),
    ("proxy-authenticate", ""),
    ("proxy-authorization", ""),
    ("range", ""),
    ("referer", ""),
    ("refresh", ""),
    ("retry-after", ""),
    ("server", ""),
    ("set-cookie", ""),
    ("strict-transport-security", ""),
    ("transfer-encoding", ""),
    ("user-agent", ""),
    ("vary", ""),
    ("via", ""),
    ("www-authenticate", ""),
];

/// RFC 7541 Appendix B Huffman codes: (code, bit length) for symbols
/// 0..=256 (256 = EOS). Standard table from the specification.
const HUFFMAN_CODES: [(u32, u8); 257] = [
    (0x1ff8, 13),
    (0x7fffd8, 23),
    (0xfffffe2, 28),
    (0xfffffe3, 28),
    (0xfffffe4, 28),
    (0xfffffe5, 28),
    (0xfffffe6, 28),
    (0xfffffe7, 28),
    (0xfffffe8, 28),
    (0xffffea, 24),
    (0x3ffffffc, 30),
    (0xfffffe9, 28),
    (0xfffffea, 28),
    (0x3ffffffd, 30),
    (0xfffffeb, 28),
    (0xfffffec, 28),
    (0xfffffed, 28),
    (0xfffffee, 28),
    (0xfffffef, 28),
    (0xffffff0, 28),
    (0xffffff1, 28),
    (0xffffff2, 28),
    (0x3ffffffe, 30),
    (0xffffff3, 28),
    (0xffffff4, 28),
    (0xffffff5, 28),
    (0xffffff6, 28),
    (0xffffff7, 28),
    (0xffffff8, 28),
    (0xffffff9, 28),
    (0xffffffa, 28),
    (0xffffffb, 28),
    (0x14, 6),
    (0x3f8, 10),
    (0x3f9, 10),
    (0xffa, 12),
    (0x1ff9, 13),
    (0x15, 6),
    (0xf8, 8),
    (0x7fa, 11),
    (0x3fa, 10),
    (0x3fb, 10),
    (0xf9, 8),
    (0x7fb, 11),
    (0xfa, 8),
    (0x16, 6),
    (0x17, 6),
    (0x18, 6),
    (0x0, 5),
    (0x1, 5),
    (0x2, 5),
    (0x19, 6),
    (0x1a, 6),
    (0x1b, 6),
    (0x1c, 6),
    (0x1d, 6),
    (0x1e, 6),
    (0x1f, 6),
    (0x5c, 7),
    (0xfb, 8),
    (0x7ffc, 15),
    (0x20, 6),
    (0xffb, 12),
    (0x3fc, 10),
    (0x1ffa, 13),
    (0x21, 6),
    (0x5d, 7),
    (0x5e, 7),
    (0x5f, 7),
    (0x60, 7),
    (0x61, 7),
    (0x62, 7),
    (0x63, 7),
    (0x64, 7),
    (0x65, 7),
    (0x66, 7),
    (0x67, 7),
    (0x68, 7),
    (0x69, 7),
    (0x6a, 7),
    (0x6b, 7),
    (0x6c, 7),
    (0x6d, 7),
    (0x6e, 7),
    (0x6f, 7),
    (0x70, 7),
    (0x71, 7),
    (0x72, 7),
    (0xfc, 8),
    (0x73, 7),
    (0xfd, 8),
    (0x1ffb, 13),
    (0x7fff0, 19),
    (0x1ffc, 13),
    (0x3ffc, 14),
    (0x22, 6),
    (0x7ffd, 15),
    (0x3, 5),
    (0x23, 6),
    (0x4, 5),
    (0x24, 6),
    (0x5, 5),
    (0x25, 6),
    (0x26, 6),
    (0x27, 6),
    (0x6, 5),
    (0x74, 7),
    (0x75, 7),
    (0x28, 6),
    (0x29, 6),
    (0x2a, 6),
    (0x7, 5),
    (0x2b, 6),
    (0x76, 7),
    (0x2c, 6),
    (0x8, 5),
    (0x9, 5),
    (0x2d, 6),
    (0x77, 7),
    (0x78, 7),
    (0x79, 7),
    (0x7a, 7),
    (0x7b, 7),
    (0x7ffe, 15),
    (0x7fc, 11),
    (0x3ffd, 14),
    (0x1ffd, 13),
    (0xffffffc, 28),
    (0xfffe6, 20),
    (0x3fffd2, 22),
    (0xfffe7, 20),
    (0xfffe8, 20),
    (0x3fffd3, 22),
    (0x3fffd4, 22),
    (0x3fffd5, 22),
    (0x7fffd9, 23),
    (0x3fffd6, 22),
    (0x7fffda, 23),
    (0x7fffdb, 23),
    (0x7fffdc, 23),
    (0x7fffdd, 23),
    (0x7fffde, 23),
    (0xffffeb, 24),
    (0x7fffdf, 23),
    (0xffffec, 24),
    (0xffffed, 24),
    (0x3fffd7, 22),
    (0x7fffe0, 23),
    (0xffffee, 24),
    (0x7fffe1, 23),
    (0x7fffe2, 23),
    (0x7fffe3, 23),
    (0x7fffe4, 23),
    (0x1fffdc, 21),
    (0x3fffd8, 22),
    (0x7fffe5, 23),
    (0x3fffd9, 22),
    (0x7fffe6, 23),
    (0x7fffe7, 23),
    (0xffffef, 24),
    (0x3fffda, 22),
    (0x1fffdd, 21),
    (0xfffe9, 20),
    (0x3fffdb, 22),
    (0x3fffdc, 22),
    (0x7fffe8, 23),
    (0x7fffe9, 23),
    (0x1fffde, 21),
    (0x7fffea, 23),
    (0x3fffdd, 22),
    (0x3fffde, 22),
    (0xfffff0, 24),
    (0x1fffdf, 21),
    (0x3fffdf, 22),
    (0x7fffeb, 23),
    (0x7fffec, 23),
    (0x1fffe0, 21),
    (0x1fffe1, 21),
    (0x3fffe0, 22),
    (0x1fffe2, 21),
    (0x7fffed, 23),
    (0x3fffe1, 22),
    (0x7fffee, 23),
    (0x7fffef, 23),
    (0xfffea, 20),
    (0x3fffe2, 22),
    (0x3fffe3, 22),
    (0x3fffe4, 22),
    (0x7ffff0, 23),
    (0x3fffe5, 22),
    (0x3fffe6, 22),
    (0x7ffff1, 23),
    (0x3ffffe0, 26),
    (0x3ffffe1, 26),
    (0xfffeb, 20),
    (0x7fff1, 19),
    (0x3fffe7, 22),
    (0x7ffff2, 23),
    (0x3fffe8, 22),
    (0x1ffffec, 25),
    (0x3ffffe2, 26),
    (0x3ffffe3, 26),
    (0x3ffffe4, 26),
    (0x7ffffde, 27),
    (0x7ffffdf, 27),
    (0x3ffffe5, 26),
    (0xfffff1, 24),
    (0x1ffffed, 25),
    (0x7fff2, 19),
    (0x1fffe3, 21),
    (0x3ffffe6, 26),
    (0x7ffffe0, 27),
    (0x7ffffe1, 27),
    (0x3ffffe7, 26),
    (0x7ffffe2, 27),
    (0xfffff2, 24),
    (0x1fffe4, 21),
    (0x1fffe5, 21),
    (0x3ffffe8, 26),
    (0x3ffffe9, 26),
    (0xffffffd, 28),
    (0x7ffffe3, 27),
    (0x7ffffe4, 27),
    (0x7ffffe5, 27),
    (0xfffec, 20),
    (0xfffff3, 24),
    (0xfffed, 20),
    (0x1fffe6, 21),
    (0x3fffe9, 22),
    (0x1fffe7, 21),
    (0x1fffe8, 21),
    (0x7ffff3, 23),
    (0x3fffea, 22),
    (0x3fffeb, 22),
    (0x1ffffee, 25),
    (0x1ffffef, 25),
    (0xfffff4, 24),
    (0xfffff5, 24),
    (0x3ffffea, 26),
    (0x7ffff4, 23),
    (0x3ffffeb, 26),
    (0x7ffffe6, 27),
    (0x3ffffec, 26),
    (0x3ffffed, 26),
    (0x7ffffe7, 27),
    (0x7ffffe8, 27),
    (0x7ffffe9, 27),
    (0x7ffffea, 27),
    (0x7ffffeb, 27),
    (0xffffffe, 28),
    (0x7ffffec, 27),
    (0x7ffffed, 27),
    (0x7ffffee, 27),
    (0x7ffffef, 27),
    (0x7fffff0, 27),
    (0x3ffffee, 26),
    (0x3fffffff, 30),
];

/// Huffman-decode one HPACK string. Padding must be all-ones and shorter
/// than 8 bits; the EOS symbol inside a string is an error (RFC 7541 §5.2).
pub(crate) fn huffman_decode(data: &[u8]) -> Result<Vec<u8>> {
    let mut out = Vec::with_capacity(data.len() * 2);
    let mut acc: u64 = 0;
    let mut acc_bits: u32 = 0;
    for &byte in data {
        acc = (acc << 8) | byte as u64;
        acc_bits += 8;
        loop {
            // Find a symbol whose code is a prefix of the pending bits.
            let mut matched: Option<(usize, u8)> = None;
            for (sym, &(code, len)) in HUFFMAN_CODES.iter().enumerate() {
                let len = len as u32;
                if len <= acc_bits && (acc >> (acc_bits - len)) as u32 == code {
                    matched = Some((sym, len as u8));
                    break;
                }
            }
            match matched {
                Some((256, _)) => return Err(proto("huffman EOS inside string")),
                Some((sym, len)) => {
                    out.push(sym as u8);
                    acc_bits -= len as u32;
                    acc &= (1u64 << acc_bits) - 1;
                }
                None => {
                    if acc_bits >= 30 {
                        return Err(proto("invalid huffman code"));
                    }
                    break;
                }
            }
        }
    }
    // Remaining bits are padding: <8 bits, all ones.
    if acc_bits >= 8 || acc != (1u64 << acc_bits) - 1 {
        return Err(proto("bad huffman padding"));
    }
    Ok(out)
}

fn encode_integer(out: &mut Vec<u8>, prefix_bits: u8, prefix_value: u8, mut value: u64) {
    let max_prefix = (1u64 << prefix_bits) - 1;
    if value < max_prefix {
        out.push(prefix_value | value as u8);
        return;
    }
    out.push(prefix_value | max_prefix as u8);
    value -= max_prefix;
    while value >= 128 {
        out.push((value % 128) as u8 | 0x80);
        value /= 128;
    }
    out.push(value as u8);
}

fn encode_string(out: &mut Vec<u8>, s: &str) {
    // Raw string, H=0, 7-bit length prefix.
    encode_integer(out, 7, 0, s.len() as u64);
    out.extend_from_slice(s.as_bytes());
}

/// Encode headers as literal-without-indexing, new name (0x00 prefix).
/// Valid for pseudo-headers too; slightly larger than indexed form.
pub(crate) fn encode_headers(headers: &[(String, String)]) -> Vec<u8> {
    let mut out = Vec::new();
    for (name, value) in headers {
        out.push(0x00);
        encode_string(&mut out, name);
        encode_string(&mut out, value);
    }
    out
}

struct Cursor<'a> {
    data: &'a [u8],
    pos: usize,
}
impl<'a> Cursor<'a> {
    fn byte(&mut self) -> Result<u8> {
        let b = *self
            .data
            .get(self.pos)
            .ok_or_else(|| proto("truncated header block"))?;
        self.pos += 1;
        Ok(b)
    }
    fn integer(&mut self, first: u8, prefix_bits: u8) -> Result<u64> {
        let max_prefix = (1u64 << prefix_bits) - 1;
        let mut value = (first as u64) & max_prefix;
        if value < max_prefix {
            return Ok(value);
        }
        let mut shift = 0u32;
        loop {
            let b = self.byte()?;
            value = value
                .checked_add(((b & 0x7f) as u64) << shift)
                .ok_or_else(|| proto("hpack integer overflow"))?;
            shift += 7;
            if shift > 56 {
                return Err(proto("hpack integer too long"));
            }
            if b & 0x80 == 0 {
                return Ok(value);
            }
        }
    }
    fn string(&mut self) -> Result<String> {
        let first = self.byte()?;
        let huffman = first & 0x80 != 0;
        let len = self.integer(first, 7)? as usize;
        if self.pos + len > self.data.len() {
            return Err(proto("truncated hpack string"));
        }
        let raw = &self.data[self.pos..self.pos + len];
        self.pos += len;
        let bytes = if huffman {
            huffman_decode(raw)?
        } else {
            raw.to_vec()
        };
        // Header values are bytes; lossy UTF-8 is fine for our use
        // (status/length/range/disposition), never panics.
        Ok(String::from_utf8_lossy(&bytes).into_owned())
    }
}

/// HPACK decoder with dynamic table (one per connection).
pub(crate) struct HpackDecoder {
    dynamic: VecDeque<(String, String)>,
    dynamic_size: usize,
    max_size: usize,
}

impl HpackDecoder {
    pub fn new() -> Self {
        Self {
            dynamic: VecDeque::new(),
            dynamic_size: 0,
            max_size: 4096,
        }
    }

    fn entry_size(name: &str, value: &str) -> usize {
        name.len() + value.len() + 32
    }

    fn lookup(&self, index: u64) -> Result<(String, String)> {
        if index == 0 {
            return Err(proto("hpack index 0"));
        }
        if index <= STATIC_TABLE.len() as u64 {
            let (n, v) = STATIC_TABLE[(index - 1) as usize];
            return Ok((n.to_string(), v.to_string()));
        }
        let i = (index as usize) - STATIC_TABLE.len() - 1;
        self.dynamic
            .get(i)
            .cloned()
            .ok_or_else(|| proto(format!("hpack index {index} out of range")))
    }

    fn insert(&mut self, name: String, value: String) {
        let size = Self::entry_size(&name, &value);
        while self.dynamic_size + size > self.max_size {
            match self.dynamic.pop_back() {
                Some((n, v)) => self.dynamic_size -= Self::entry_size(&n, &v),
                None => break,
            }
        }
        if size <= self.max_size {
            self.dynamic_size += size;
            self.dynamic.push_front((name, value));
        }
    }

    pub fn decode(&mut self, block: &[u8]) -> Result<Vec<(String, String)>> {
        let mut cur = Cursor {
            data: block,
            pos: 0,
        };
        let mut out = Vec::new();
        while cur.pos < block.len() {
            let first = cur.byte()?;
            if first & 0x80 != 0 {
                // Indexed header field.
                let index = cur.integer(first, 7)?;
                out.push(self.lookup(index)?);
            } else if first & 0xc0 == 0x40 {
                // Literal with incremental indexing.
                let index = cur.integer(first, 6)?;
                let name = if index == 0 {
                    cur.string()?
                } else {
                    self.lookup(index)?.0
                };
                let value = cur.string()?;
                self.insert(name.clone(), value.clone());
                out.push((name, value));
            } else if first & 0xe0 == 0x20 {
                // Dynamic table size update.
                let size = cur.integer(first, 5)?;
                if size > 1 << 20 {
                    return Err(proto("hpack table size update too large"));
                }
                self.max_size = size as usize;
                while self.dynamic_size > self.max_size {
                    match self.dynamic.pop_back() {
                        Some((n, v)) => self.dynamic_size -= Self::entry_size(&n, &v),
                        None => break,
                    }
                }
            } else {
                // Literal without indexing (0000xxxx) or never indexed
                // (0001xxxx): same wire shape, 4-bit name index prefix.
                let index = cur.integer(first, 4)?;
                let name = if index == 0 {
                    cur.string()?
                } else {
                    self.lookup(index)?.0
                };
                let value = cur.string()?;
                out.push((name, value));
            }
        }
        Ok(out)
    }
}

// ------------------------------------------------------------- client

/// Response body of the single stream; `Read` pulls DATA frames,
/// answers PING/SETTINGS, and credits flow-control windows back.
pub(crate) struct H2Body<S> {
    stream: S,
    decoder: HpackDecoder,
    buf: Vec<u8>,
    pos: usize,
    ended: bool,
    /// DATA payload bytes received but not yet credited back.
    pending_credit: u32,
}

impl<S: Read + Write> H2Body<S> {
    fn send(&mut self, ty: u8, flags: u8, stream_id: u32, payload: &[u8]) -> Result<()> {
        let mut out = Vec::with_capacity(9 + payload.len());
        encode_frame(&mut out, ty, flags, stream_id, payload);
        self.stream.write_all(&out)?;
        self.stream.flush()?;
        Ok(())
    }

    /// Handle a non-DATA frame; returns true when the stream has ended.
    fn handle_control(&mut self, frame: &Frame) -> Result<bool> {
        match frame.ty {
            FRAME_SETTINGS => {
                if frame.flags & FLAG_ACK == 0 {
                    self.send(FRAME_SETTINGS, FLAG_ACK, 0, &[])?;
                }
                Ok(false)
            }
            FRAME_PING => {
                if frame.flags & FLAG_ACK == 0 && frame.payload.len() == 8 {
                    let payload = frame.payload.clone();
                    self.send(FRAME_PING, FLAG_ACK, 0, &payload)?;
                }
                Ok(false)
            }
            FRAME_HEADERS => {
                // Trailers (or a late header block): consume + decode so
                // the dynamic table stays in sync, then end if flagged.
                let block = header_block_fragment(frame)?;
                let _ = self.decoder.decode(&block)?;
                Ok(frame.flags & FLAG_END_STREAM != 0)
            }
            FRAME_RST_STREAM => Err(proto(format!(
                "stream reset by server (code {})",
                frame
                    .payload
                    .get(..4)
                    .map(|b| u32::from_be_bytes([b[0], b[1], b[2], b[3]]))
                    .unwrap_or(0)
            ))),
            FRAME_GOAWAY => Ok(true),
            FRAME_PUSH_PROMISE => {
                // Push is disabled in our SETTINGS; refuse the stream.
                if frame.payload.len() >= 4 {
                    let promised = u32::from_be_bytes([
                        frame.payload[0],
                        frame.payload[1],
                        frame.payload[2],
                        frame.payload[3],
                    ]) & 0x7fff_ffff;
                    let _ = self.send(FRAME_RST_STREAM, 0, promised, &7u32.to_be_bytes());
                }
                Ok(false)
            }
            // WINDOW_UPDATE (we send no body), CONTINUATION outside a
            // header block, and unknown types are ignored per RFC 7540.
            _ => Ok(false),
        }
    }
}

impl<S: Read + Write> Read for H2Body<S> {
    fn read(&mut self, out: &mut [u8]) -> std::io::Result<usize> {
        loop {
            if self.pos < self.buf.len() {
                let n = (self.buf.len() - self.pos).min(out.len());
                out[..n].copy_from_slice(&self.buf[self.pos..self.pos + n]);
                self.pos += n;
                if self.pos == self.buf.len() {
                    self.buf.clear();
                    self.pos = 0;
                }
                return Ok(n);
            }
            if self.ended {
                return Ok(0);
            }
            let frame = read_frame(&mut self.stream)
                .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e.to_string()))?;
            let Some(frame) = frame else {
                self.ended = true;
                return Ok(0);
            };
            if frame.ty == FRAME_DATA {
                let end = frame.flags & FLAG_END_STREAM != 0;
                let payload_len = frame.payload.len() as u32;
                self.buf = data_payload(&frame).map_err(|e| {
                    std::io::Error::new(std::io::ErrorKind::InvalidData, e.to_string())
                })?;
                self.pos = 0;
                if end {
                    self.ended = true;
                } else if payload_len > 0 {
                    // Credit received payload (padding counts for flow
                    // control) on both windows, batched at 64KiB so we
                    // do not flood the peer with tiny WINDOW_UPDATEs.
                    // We hold one frame max, so memory stays bounded.
                    self.pending_credit += payload_len;
                    if self.pending_credit >= 64 * 1024 {
                        let credit = self.pending_credit;
                        self.pending_credit = 0;
                        let mut upd = Vec::with_capacity(26);
                        encode_frame(&mut upd, FRAME_WINDOW_UPDATE, 0, 0, &credit.to_be_bytes());
                        encode_frame(&mut upd, FRAME_WINDOW_UPDATE, 0, 1, &credit.to_be_bytes());
                        let _ = self.stream.write_all(&upd);
                        let _ = self.stream.flush();
                    }
                }
                if self.buf.is_empty() && !self.ended {
                    continue;
                }
            } else if self
                .handle_control(&frame)
                .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e.to_string()))?
            {
                self.ended = true;
                return Ok(0);
            }
        }
    }
}

/// Strip DATA padding, returning the data bytes.
fn data_payload(frame: &Frame) -> Result<Vec<u8>> {
    let p = &frame.payload;
    if frame.flags & FLAG_PADDED != 0 {
        let pad = *p
            .first()
            .ok_or_else(|| proto("padded DATA without pad length"))? as usize;
        if 1 + pad > p.len() {
            return Err(proto("DATA padding larger than frame"));
        }
        Ok(p[1..p.len() - pad].to_vec())
    } else {
        Ok(p.clone())
    }
}

/// Extract the header block fragment from a HEADERS frame payload
/// (skipping pad-length / priority fields when flagged).
fn header_block_fragment(frame: &Frame) -> Result<Vec<u8>> {
    let p = &frame.payload;
    let mut start = 0usize;
    let mut end = p.len();
    if frame.flags & FLAG_PADDED != 0 {
        let pad = *p
            .first()
            .ok_or_else(|| proto("padded HEADERS without pad length"))? as usize;
        start = 1;
        if pad > end.saturating_sub(start) {
            return Err(proto("HEADERS padding larger than frame"));
        }
        end -= pad;
    }
    if frame.flags & FLAG_PRIORITY != 0 {
        start += 5;
        if start > end {
            return Err(proto("HEADERS priority field truncated"));
        }
    }
    Ok(p[start..end].to_vec())
}

/// Send one GET/HEAD request on a fresh connection and read the response
/// head. `headers` are extra fields (range, authorization, user-agent…)
/// after the pseudo-headers. Returns (status, headers, body).
pub(crate) type H2Response<S> = (u16, Vec<(String, String)>, H2Body<S>);

pub(crate) fn request<S: Read + Write>(
    mut stream: S,
    method: &str,
    scheme: &str,
    authority: &str,
    path: &str,
    headers: &[(String, String)],
) -> Result<H2Response<S>> {
    let mut all: Vec<(String, String)> = vec![
        (":method".into(), method.into()),
        (":scheme".into(), scheme.into()),
        (":authority".into(), authority.into()),
        (":path".into(), path.into()),
    ];
    all.extend(headers.iter().cloned());
    let block = encode_headers(&all);

    let mut out = Vec::new();
    out.extend_from_slice(PREFACE);
    // SETTINGS: HEADER_TABLE_SIZE=4096, ENABLE_PUSH=0,
    // INITIAL_WINDOW_SIZE=1MiB, MAX_FRAME_SIZE=1MiB.
    let mut settings = Vec::new();
    for (id, value) in [
        (1u16, 4096u32),
        (2, 0),
        (4, 1 << 20),
        (5, MAX_FRAME_PAYLOAD as u32),
    ] {
        settings.extend_from_slice(&id.to_be_bytes());
        settings.extend_from_slice(&value.to_be_bytes());
    }
    encode_frame(&mut out, FRAME_SETTINGS, 0, 0, &settings);
    // Raise the connection window from 65535 to ~16MiB.
    encode_frame(
        &mut out,
        FRAME_WINDOW_UPDATE,
        0,
        0,
        &((16u32 << 20) - 65535).to_be_bytes(),
    );
    // HEADERS (+ CONTINUATIONs if the block exceeds the peer's default
    // 16KiB frame limit, which we have not yet seen raised).
    let mut chunks = block.chunks(16 * 1024).peekable();
    let mut first = true;
    while let Some(chunk) = chunks.next() {
        let last = chunks.peek().is_none();
        let mut flags = 0u8;
        if first {
            flags |= FLAG_END_STREAM; // no request body
        }
        if last {
            flags |= FLAG_END_HEADERS;
        }
        let ty = if first {
            FRAME_HEADERS
        } else {
            FRAME_CONTINUATION
        };
        encode_frame(&mut out, ty, flags, 1, chunk);
        first = false;
    }
    stream.write_all(&out)?;
    stream.flush()?;

    let mut decoder = HpackDecoder::new();
    let mut body = H2Body {
        stream,
        decoder: HpackDecoder::new(),
        buf: Vec::new(),
        pos: 0,
        ended: false,
        pending_credit: 0,
    };
    // Read frames until the (final, non-1xx) response HEADERS.
    loop {
        let frame = read_frame(&mut body.stream)?
            .ok_or_else(|| proto("connection closed before response headers"))?;
        match frame.ty {
            FRAME_HEADERS => {
                let mut block = header_block_fragment(&frame)?;
                let end_stream = frame.flags & FLAG_END_STREAM != 0;
                let mut end_headers = frame.flags & FLAG_END_HEADERS != 0;
                while !end_headers {
                    let cont = read_frame(&mut body.stream)?
                        .ok_or_else(|| proto("connection closed inside header block"))?;
                    if cont.ty != FRAME_CONTINUATION {
                        return Err(proto("expected CONTINUATION frame"));
                    }
                    block.extend_from_slice(&cont.payload);
                    if block.len() > MAX_HEADER_BLOCK {
                        return Err(proto("header block too large"));
                    }
                    end_headers = cont.flags & FLAG_END_HEADERS != 0;
                }
                let headers = decoder.decode(&block)?;
                let status = headers
                    .iter()
                    .find(|(n, _)| n == ":status")
                    .and_then(|(_, v)| v.parse::<u16>().ok())
                    .ok_or_else(|| proto("response without :status"))?;
                if (100..200).contains(&status) && status != 101 {
                    continue; // informational; final head follows
                }
                body.decoder = decoder;
                body.ended = end_stream;
                let headers: Vec<(String, String)> = headers
                    .into_iter()
                    .filter(|(n, _)| !n.starts_with(':'))
                    .collect();
                return Ok((status, headers, body));
            }
            FRAME_DATA => return Err(proto("DATA before response headers")),
            FRAME_GOAWAY => return Err(proto("server sent GOAWAY before response")),
            FRAME_RST_STREAM => return Err(proto("stream reset before response headers")),
            _ => {
                // SETTINGS/PING/etc. before headers: same handling as body.
                let ended = body.handle_control(&frame)?;
                if ended {
                    return Err(proto("connection ended before response headers"));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex(s: &str) -> Vec<u8> {
        let s: String = s.chars().filter(|c| !c.is_whitespace()).collect();
        (0..s.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap())
            .collect()
    }

    #[test]
    fn frame_roundtrip() {
        let mut out = Vec::new();
        encode_frame(&mut out, FRAME_DATA, FLAG_END_STREAM, 1, b"hello");
        encode_frame(&mut out, FRAME_PING, 0, 0, &[1, 2, 3, 4, 5, 6, 7, 8]);
        let mut cur = std::io::Cursor::new(out);
        let f = read_frame(&mut cur).unwrap().unwrap();
        assert_eq!(
            f,
            Frame {
                ty: FRAME_DATA,
                flags: FLAG_END_STREAM,
                stream_id: 1,
                payload: b"hello".to_vec()
            }
        );
        let f = read_frame(&mut cur).unwrap().unwrap();
        assert_eq!(f.ty, FRAME_PING);
        assert!(read_frame(&mut cur).unwrap().is_none(), "clean EOF");
        // Truncated payload is an error, not EOF.
        let mut bad = Vec::new();
        encode_frame(&mut bad, FRAME_DATA, 0, 1, b"hello");
        bad.truncate(bad.len() - 2);
        assert!(read_frame(&mut std::io::Cursor::new(bad)).is_err());
    }

    #[test]
    fn hpack_integer_and_literal_roundtrip() {
        let headers = vec![
            (":method".to_string(), "GET".to_string()),
            (":path".to_string(), "/a/b.zip?x=1".to_string()),
            ("range".to_string(), "bytes=0-99".to_string()),
            ("x-long".to_string(), "v".repeat(300)),
        ];
        let block = encode_headers(&headers);
        let mut dec = HpackDecoder::new();
        assert_eq!(dec.decode(&block).unwrap(), headers);
    }

    #[test]
    fn hpack_rfc7541_examples_without_huffman() {
        // RFC 7541 C.3: three requests on one connection (dynamic table).
        let mut dec = HpackDecoder::new();
        let h = dec
            .decode(&hex("8286 8441 0f77 7777 2e65 7861 6d70 6c65 2e63 6f6d"))
            .unwrap();
        assert_eq!(
            h,
            vec![
                (":method", "GET"),
                (":scheme", "http"),
                (":path", "/"),
                (":authority", "www.example.com")
            ]
            .into_iter()
            .map(|(n, v)| (n.to_string(), v.to_string()))
            .collect::<Vec<_>>()
        );
        let h = dec
            .decode(&hex("8286 84be 5808 6e6f 2d63 6163 6865"))
            .unwrap();
        assert_eq!(h[3], (":authority".into(), "www.example.com".into()));
        assert_eq!(h[4], ("cache-control".into(), "no-cache".into()));
        let h = dec
            .decode(&hex(
                "8287 85bf 400a 6375 7374 6f6d 2d6b 6579 0c63 7573 746f 6d2d 7661 6c75 65",
            ))
            .unwrap();
        assert_eq!(h[0], (":method".into(), "GET".into()));
        assert_eq!(h[1], (":scheme".into(), "https".into()));
        assert_eq!(h[2], (":path".into(), "/index.html".into()));
        assert_eq!(h[4], ("custom-key".into(), "custom-value".into()));
    }

    #[test]
    fn hpack_rfc7541_example_with_huffman() {
        // RFC 7541 C.4.1: same request, Huffman-coded authority.
        let mut dec = HpackDecoder::new();
        let h = dec
            .decode(&hex("8286 8441 8cf1 e3c2 e5f2 3a6b a0ab 90f4 ff"))
            .unwrap();
        assert_eq!(h[3], (":authority".into(), "www.example.com".into()));
        // RFC 7541 C.6.1 response: 302, cache-control private, date,
        // location https://www.example.com — all Huffman.
        let mut dec = HpackDecoder::new();
        let h = dec
            .decode(&hex(
                "4882 6402 5885 aec3 771a 4b61 96d0 7abe 9410 54d4 44a8 2005 9504 0b81 66e0 82a6 2d1b ff6e 919d 29ad 1718 63c7 8f0b 97c8 e9ae 82ae 43d3",
            ))
            .unwrap();
        assert_eq!(h[0], (":status".into(), "302".into()));
        assert_eq!(h[1], ("cache-control".into(), "private".into()));
        assert_eq!(h[2].0, "date");
        assert_eq!(h[3], ("location".into(), "https://www.example.com".into()));
    }

    #[test]
    fn huffman_table_is_complete_prefix_code() {
        // Kraft sum == 1 and no code is a prefix of another: catches
        // transcription slips in the Appendix B table.
        let mut kraft: u64 = 0;
        for &(_, len) in &HUFFMAN_CODES {
            assert!((5..=30).contains(&len));
            kraft += 1u64 << (30 - len);
        }
        assert_eq!(kraft, 1u64 << 30);
        for (i, &(code_i, len_i)) in HUFFMAN_CODES.iter().enumerate() {
            for (j, &(code_j, len_j)) in HUFFMAN_CODES.iter().enumerate() {
                if i != j && len_i <= len_j {
                    assert_ne!(
                        code_j >> (len_j - len_i),
                        code_i,
                        "symbol {i} code is prefix of {j}"
                    );
                }
            }
        }
        // EOS inside a string and bad padding are errors.
        assert!(huffman_decode(&[0xff, 0xff, 0xff, 0xff]).is_err());
        assert!(huffman_decode(&[0x00]).is_err() || huffman_decode(&[0x00]).unwrap() == b"00");
    }

    #[test]
    fn hpack_dynamic_table_eviction_and_size_update() {
        let mut dec = HpackDecoder::new();
        // Shrink table to 64 bytes, then insert two entries: first evicted.
        let mut block = Vec::new();
        encode_integer(&mut block, 5, 0x20, 64);
        // Literal incremental indexing, new name "a"="1" (33 bytes).
        block.extend_from_slice(&[0x40, 0x01, b'a', 0x01, b'1']);
        block.extend_from_slice(&[0x40, 0x01, b'b', 0x01, b'2']);
        let h = dec.decode(&block).unwrap();
        assert_eq!(h.len(), 2);
        // Index 62 = newest ("b"); index 63 would be evicted "a".
        assert_eq!(dec.decode(&[0xbe]).unwrap()[0], ("b".into(), "2".into()));
        assert!(dec.decode(&[0xbf]).is_err());
        // Bad index / truncated string error, never panic.
        assert!(dec.decode(&[0xff]).is_err());
        assert!(dec.decode(&[0x40, 0x05, b'a']).is_err());
    }
}

#[cfg(test)]
mod tests_cov {
    use super::*;
    use std::io::Cursor;

    /// In-memory duplex stream: scripted server frames in, client
    /// frames captured for assertion.
    struct Mock {
        read: Cursor<Vec<u8>>,
        written: Vec<u8>,
    }
    impl Read for Mock {
        fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
            self.read.read(buf)
        }
    }
    impl Write for Mock {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            self.written.extend_from_slice(buf);
            Ok(buf.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    fn frame(ty: u8, flags: u8, stream_id: u32, payload: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        encode_frame(&mut out, ty, flags, stream_id, payload);
        out
    }
    fn head_block(status: &str) -> Vec<u8> {
        encode_headers(&[
            (":status".into(), status.into()),
            ("content-length".into(), "5".into()),
        ])
    }
    fn mock(server_frames: Vec<u8>) -> Mock {
        Mock {
            read: Cursor::new(server_frames),
            written: Vec::new(),
        }
    }
    fn do_request(server: Vec<u8>) -> Result<H2Response<Mock>> {
        request(mock(server), "GET", "https", "example.com", "/f", &[])
    }
    /// Frames the client wrote after the 24-byte preface.
    fn client_frames(written: &[u8]) -> Vec<Frame> {
        assert!(written.starts_with(PREFACE));
        let mut cur = Cursor::new(written[PREFACE.len()..].to_vec());
        let mut out = Vec::new();
        while let Some(f) = read_frame(&mut cur).unwrap() {
            out.push(f);
        }
        out
    }

    #[test]
    fn request_settings_ping_1xx_then_final_and_body() {
        let mut server = Vec::new();
        server.extend(frame(FRAME_SETTINGS, 0, 0, &[0, 3, 0, 0, 0, 100]));
        server.extend(frame(FRAME_PING, 0, 0, b"12345678"));
        server.extend(frame(
            FRAME_HEADERS,
            FLAG_END_HEADERS,
            1,
            &head_block("103"),
        ));
        server.extend(frame(
            FRAME_HEADERS,
            FLAG_END_HEADERS,
            1,
            &head_block("200"),
        ));
        server.extend(frame(FRAME_DATA, 0, 1, b"hel"));
        server.extend(frame(FRAME_DATA, FLAG_END_STREAM, 1, b"lo"));
        let (status, headers, mut body) = do_request(server).unwrap();
        assert_eq!(status, 200);
        assert_eq!(headers, vec![("content-length".into(), "5".into())]);
        let mut data = Vec::new();
        body.read_to_end(&mut data).unwrap();
        assert_eq!(data, b"hello");
        // Client sent SETTINGS, WINDOW_UPDATE, HEADERS, SETTINGS-ACK,
        // PING-ACK (echoing payload).
        let frames = client_frames(&body.stream.written);
        let types: Vec<u8> = frames.iter().map(|f| f.ty).collect();
        assert_eq!(
            types,
            vec![
                FRAME_SETTINGS,
                FRAME_WINDOW_UPDATE,
                FRAME_HEADERS,
                FRAME_SETTINGS,
                FRAME_PING
            ]
        );
        assert_eq!(frames[3].flags & FLAG_ACK, FLAG_ACK);
        assert_eq!(frames[4].flags & FLAG_ACK, FLAG_ACK);
        assert_eq!(frames[4].payload, b"12345678");
        // Reading past end stays at EOF.
        assert_eq!(body.read(&mut [0u8; 4]).unwrap(), 0);
    }

    #[test]
    fn request_continuation_and_padded_priority_headers() {
        // Header block split across HEADERS + CONTINUATION.
        let block = head_block("206");
        let (a, b) = block.split_at(3);
        let mut server = frame(FRAME_HEADERS, 0, 1, a);
        server.extend(frame(FRAME_CONTINUATION, FLAG_END_HEADERS, 1, b));
        server.extend(frame(FRAME_DATA, FLAG_END_STREAM, 1, b"x"));
        let (status, _, mut body) = do_request(server).unwrap();
        assert_eq!(status, 206);
        let mut data = Vec::new();
        body.read_to_end(&mut data).unwrap();
        assert_eq!(data, b"x");

        // PADDED + PRIORITY HEADERS with END_STREAM: empty body.
        let mut payload = vec![2u8]; // pad length
        payload.extend_from_slice(&[0, 0, 0, 1, 15]); // priority fields
        payload.extend_from_slice(&head_block("204"));
        payload.extend_from_slice(&[0, 0]); // padding
        let server = frame(
            FRAME_HEADERS,
            FLAG_PADDED | FLAG_PRIORITY | FLAG_END_HEADERS | FLAG_END_STREAM,
            1,
            &payload,
        );
        let (status, _, mut body) = do_request(server).unwrap();
        assert_eq!(status, 204);
        assert_eq!(body.read(&mut [0u8; 4]).unwrap(), 0);
    }

    #[test]
    fn request_error_paths() {
        // Clean EOF before any frame.
        assert!(do_request(Vec::new()).is_err());
        // DATA / GOAWAY / RST_STREAM before response headers.
        for ty in [FRAME_DATA, FRAME_GOAWAY, FRAME_RST_STREAM] {
            let server = frame(ty, 0, 1, &[0, 0, 0, 8]);
            assert!(do_request(server).is_err(), "frame type {ty}");
        }
        // HEADERS without :status, and with unparseable :status.
        let block = encode_headers(&[("x-a".into(), "1".into())]);
        assert!(do_request(frame(FRAME_HEADERS, FLAG_END_HEADERS, 1, &block)).is_err());
        assert!(do_request(frame(
            FRAME_HEADERS,
            FLAG_END_HEADERS,
            1,
            &head_block("abc")
        ))
        .is_err());
        // Non-CONTINUATION inside a header block; EOF inside one.
        let mut server = frame(FRAME_HEADERS, 0, 1, &head_block("200")[..2]);
        server.extend(frame(FRAME_PING, 0, 0, b"12345678"));
        assert!(do_request(server).is_err());
        let server = frame(FRAME_HEADERS, 0, 1, &head_block("200")[..2]);
        assert!(do_request(server).is_err());
        // Unknown frame types before headers are ignored.
        let mut server = frame(0x2f, 0, 0, b"junk");
        server.extend(frame(
            FRAME_HEADERS,
            FLAG_END_HEADERS | FLAG_END_STREAM,
            1,
            &head_block("200"),
        ));
        assert_eq!(do_request(server).unwrap().0, 200);
    }

    #[test]
    fn body_control_frames_and_errors() {
        // PING-ACK / short PING / SETTINGS-ACK get no reply; PUSH_PROMISE
        // is refused with RST_STREAM; WINDOW_UPDATE/unknown ignored;
        // trailers end the stream.
        let mut server = frame(FRAME_HEADERS, FLAG_END_HEADERS, 1, &head_block("200"));
        server.extend(frame(FRAME_SETTINGS, FLAG_ACK, 0, &[]));
        server.extend(frame(FRAME_PING, FLAG_ACK, 0, b"12345678"));
        server.extend(frame(FRAME_PING, 0, 0, b"short"));
        server.extend(frame(FRAME_WINDOW_UPDATE, 0, 1, &100u32.to_be_bytes()));
        server.extend(frame(0x2f, 0, 0, b"junk"));
        server.extend(frame(
            FRAME_PUSH_PROMISE,
            FLAG_END_HEADERS,
            1,
            &2u32.to_be_bytes(),
        ));
        server.extend(frame(FRAME_PUSH_PROMISE, 0, 1, &[0])); // too short: no RST
        server.extend(frame(FRAME_DATA, 0, 1, b"ab"));
        server.extend(frame(FRAME_DATA, 0, 1, b"")); // empty DATA: keep going
        let trailers = encode_headers(&[("x-checksum".into(), "ff".into())]);
        server.extend(frame(
            FRAME_HEADERS,
            FLAG_END_HEADERS | FLAG_END_STREAM,
            1,
            &trailers,
        ));
        let (_, _, mut body) = do_request(server).unwrap();
        let mut data = Vec::new();
        body.read_to_end(&mut data).unwrap();
        assert_eq!(data, b"ab");
        let frames = client_frames(&body.stream.written);
        let rsts: Vec<&Frame> = frames.iter().filter(|f| f.ty == FRAME_RST_STREAM).collect();
        assert_eq!(rsts.len(), 1);
        assert_eq!(rsts[0].stream_id, 2);
        assert_eq!(rsts[0].payload, 7u32.to_be_bytes());
        assert_eq!(frames.iter().filter(|f| f.ty == FRAME_PING).count(), 0);
        assert_eq!(frames.iter().filter(|f| f.ty == FRAME_SETTINGS).count(), 1);

        // Trailers without END_STREAM, then GOAWAY ends the body.
        let mut server = frame(FRAME_HEADERS, FLAG_END_HEADERS, 1, &head_block("200"));
        server.extend(frame(FRAME_DATA, 0, 1, b"z"));
        server.extend(frame(FRAME_HEADERS, FLAG_END_HEADERS, 1, &trailers));
        server.extend(frame(FRAME_GOAWAY, 0, 0, &[0, 0, 0, 1, 0, 0, 0, 0]));
        let (_, _, mut body) = do_request(server).unwrap();
        let mut data = Vec::new();
        body.read_to_end(&mut data).unwrap();
        assert_eq!(data, b"z");

        // RST_STREAM mid-body is an I/O error carrying the code.
        let mut server = frame(FRAME_HEADERS, FLAG_END_HEADERS, 1, &head_block("200"));
        server.extend(frame(FRAME_RST_STREAM, 0, 1, &8u32.to_be_bytes()));
        let (_, _, mut body) = do_request(server).unwrap();
        let err = body.read(&mut [0u8; 4]).unwrap_err();
        assert!(err.to_string().contains("code 8"), "{err}");
        // Short RST payload reports code 0.
        let mut server = frame(FRAME_HEADERS, FLAG_END_HEADERS, 1, &head_block("200"));
        server.extend(frame(FRAME_RST_STREAM, 0, 1, &[1]));
        let (_, _, mut body) = do_request(server).unwrap();
        assert!(body
            .read(&mut [0u8; 4])
            .unwrap_err()
            .to_string()
            .contains("code 0"));

        // Clean EOF mid-body ends reads; truncated frame errors.
        let server = frame(FRAME_HEADERS, FLAG_END_HEADERS, 1, &head_block("200"));
        let (_, _, mut body) = do_request(server).unwrap();
        assert_eq!(body.read(&mut [0u8; 4]).unwrap(), 0);
        let mut server = frame(FRAME_HEADERS, FLAG_END_HEADERS, 1, &head_block("200"));
        server.extend_from_slice(&frame(FRAME_DATA, 0, 1, b"hello")[..11]);
        let (_, _, mut body) = do_request(server).unwrap();
        assert!(body.read(&mut [0u8; 4]).is_err());
    }

    #[test]
    fn body_padded_data_and_flow_control_credit() {
        // Padded DATA strips padding; bad padding errors.
        let mut server = frame(FRAME_HEADERS, FLAG_END_HEADERS, 1, &head_block("200"));
        server.extend(frame(
            FRAME_DATA,
            FLAG_PADDED | FLAG_END_STREAM,
            1,
            &[3, b'a', b'b', 0, 0, 0],
        ));
        let (_, _, mut body) = do_request(server).unwrap();
        let mut data = Vec::new();
        body.read_to_end(&mut data).unwrap();
        assert_eq!(data, b"ab");
        for payload in [vec![], vec![9, b'a']] {
            let mut server = frame(FRAME_HEADERS, FLAG_END_HEADERS, 1, &head_block("200"));
            server.extend(frame(FRAME_DATA, FLAG_PADDED, 1, &payload));
            let (_, _, mut body) = do_request(server).unwrap();
            assert!(body.read(&mut [0u8; 4]).is_err(), "{payload:?}");
        }

        // >=64KiB of DATA credits both windows back.
        let big = vec![7u8; 70_000];
        let mut server = frame(FRAME_HEADERS, FLAG_END_HEADERS, 1, &head_block("200"));
        server.extend(frame(FRAME_DATA, 0, 1, &big));
        server.extend(frame(FRAME_DATA, FLAG_END_STREAM, 1, b""));
        let (_, _, mut body) = do_request(server).unwrap();
        let mut data = Vec::new();
        body.read_to_end(&mut data).unwrap();
        assert_eq!(data, big);
        let frames = client_frames(&body.stream.written);
        let updates: Vec<&Frame> = frames
            .iter()
            .filter(|f| f.ty == FRAME_WINDOW_UPDATE)
            .collect();
        // Initial connection-window raise + stream & connection credit.
        assert_eq!(updates.len(), 3);
        assert_eq!(updates[1].stream_id, 0);
        assert_eq!(updates[2].stream_id, 1);
        assert_eq!(updates[1].payload, 70_000u32.to_be_bytes());
    }

    #[test]
    fn frame_and_fragment_error_paths() {
        // Partial frame header then EOF.
        assert!(read_frame(&mut Cursor::new(vec![0, 0, 5])).is_err());
        // Oversized payload length refused before allocating/reading it.
        let head = vec![0xff, 0xff, 0xff, FRAME_DATA, 0, 0, 0, 0, 1];
        assert!(read_frame(&mut Cursor::new(head.clone())).is_err());
        // Non-EOF I/O error propagates as Io, not protocol.
        struct Fail;
        impl Read for Fail {
            fn read(&mut self, _: &mut [u8]) -> std::io::Result<usize> {
                Err(std::io::Error::new(std::io::ErrorKind::BrokenPipe, "x"))
            }
        }
        assert!(matches!(read_frame(&mut Fail), Err(EngineError::Io(_))));
        // header_block_fragment padding/priority truncation.
        let f = |flags, payload: &[u8]| Frame {
            ty: FRAME_HEADERS,
            flags,
            stream_id: 1,
            payload: payload.to_vec(),
        };
        assert!(header_block_fragment(&f(FLAG_PADDED, &[])).is_err());
        assert!(header_block_fragment(&f(FLAG_PADDED, &[9, 1])).is_err());
        assert!(header_block_fragment(&f(FLAG_PRIORITY, &[1, 2])).is_err());
        assert_eq!(
            header_block_fragment(&f(FLAG_PADDED, &[1, 9, 8, 0])).unwrap(),
            vec![9, 8]
        );
        // data_payload direct edges.
        let d = |flags, payload: &[u8]| Frame {
            ty: FRAME_DATA,
            flags,
            stream_id: 1,
            payload: payload.to_vec(),
        };
        assert!(data_payload(&d(FLAG_PADDED, &[])).is_err());
        assert!(data_payload(&d(FLAG_PADDED, &[5, 1])).is_err());
        assert_eq!(data_payload(&d(0, b"raw")).unwrap(), b"raw");
    }

    #[test]
    fn hpack_error_and_literal_forms() {
        let mut dec = HpackDecoder::new();
        assert!(dec.decode(&[]).unwrap().is_empty());
        assert!(dec.decode(&[0x80]).is_err()); // index 0
                                               // Table-size update beyond the cap.
        let mut block = Vec::new();
        encode_integer(&mut block, 5, 0x20, (1 << 20) + 1);
        assert!(dec.decode(&block).is_err());
        // Integer with endless continuation bytes.
        let mut block = vec![0xff];
        block.extend(std::iter::repeat_n(0x80, 12));
        block.push(0x01);
        assert!(dec.decode(&block).is_err());
        // Literal without indexing / never indexed, indexed name (:method).
        for prefix in [0x02u8, 0x12] {
            let mut dec = HpackDecoder::new();
            let h = dec.decode(&[prefix, 0x03, b'P', b'U', b'T']).unwrap();
            assert_eq!(h, vec![(":method".into(), "PUT".into())]);
        }
        // Literal with incremental indexing, indexed name; then dynamic hit.
        let mut dec = HpackDecoder::new();
        let h = dec.decode(&[0x42, 0x04, b'P', b'O', b'S', b'T']).unwrap();
        assert_eq!(h, vec![(":method".into(), "POST".into())]);
        assert_eq!(dec.decode(&[0xbe]).unwrap(), h);
        // Oversize entry is returned but not stored.
        let mut dec = HpackDecoder::new();
        let mut block = vec![0x40, 0x01, b'k'];
        encode_integer(&mut block, 7, 0, 5000);
        block.extend(std::iter::repeat_n(b'v', 5000));
        assert_eq!(dec.decode(&block).unwrap()[0].1.len(), 5000);
        assert!(dec.decode(&[0xbe]).is_err());
        // Shrinking the table evicts existing entries.
        let mut dec = HpackDecoder::new();
        dec.decode(&[0x40, 0x01, b'a', 0x01, b'1']).unwrap();
        let mut block = Vec::new();
        encode_integer(&mut block, 5, 0x20, 0);
        dec.decode(&block).unwrap();
        assert!(dec.decode(&[0xbe]).is_err());
        // Huffman bad padding / EOS.
        assert!(huffman_decode(&[0x00]).is_err());
        assert!(huffman_decode(&[0xff, 0xff, 0xff, 0xff]).is_err());
        assert_eq!(huffman_decode(&[]).unwrap(), Vec::<u8>::new());
    }
}
