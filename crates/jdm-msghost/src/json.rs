//! Minimal JSON parser/serializer (RFC 8259 subset JDM needs), written
//! in-house to keep the zero-dependency rule. Strict: depth and input
//! size are bounded by the caller, duplicate keys keep the last value
//! on lookup, numbers are f64 (ids/sizes in our protocol fit exactly
//! below 2^53).

use std::fmt;

#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Null,
    Bool(bool),
    Num(f64),
    Str(String),
    Arr(Vec<Value>),
    Obj(Vec<(String, Value)>),
}

impl Value {
    pub fn get(&self, key: &str) -> Option<&Value> {
        match self {
            Value::Obj(pairs) => pairs.iter().rev().find(|(k, _)| k == key).map(|(_, v)| v),
            _ => None,
        }
    }
    pub fn as_str(&self) -> Option<&str> {
        match self {
            Value::Str(s) => Some(s),
            _ => None,
        }
    }
    pub fn as_bool(&self) -> Option<bool> {
        match self {
            Value::Bool(b) => Some(*b),
            _ => None,
        }
    }
    pub fn as_i64(&self) -> Option<i64> {
        match self {
            Value::Num(n) if n.fract() == 0.0 && *n >= i64::MIN as f64 && *n <= i64::MAX as f64 => {
                Some(*n as i64)
            }
            _ => None,
        }
    }
    pub fn as_arr(&self) -> Option<&[Value]> {
        match self {
            Value::Arr(a) => Some(a),
            _ => None,
        }
    }
    pub fn to_json(&self) -> String {
        let mut out = String::new();
        self.write(&mut out);
        out
    }
    fn write(&self, out: &mut String) {
        match self {
            Value::Null => out.push_str("null"),
            Value::Bool(true) => out.push_str("true"),
            Value::Bool(false) => out.push_str("false"),
            Value::Num(n) => {
                if n.fract() == 0.0 && n.abs() < 1e15 {
                    out.push_str(&format!("{}", *n as i64));
                } else {
                    out.push_str(&format!("{n}"));
                }
            }
            Value::Str(s) => write_string(s, out),
            Value::Arr(items) => {
                out.push('[');
                for (i, item) in items.iter().enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    item.write(out);
                }
                out.push(']');
            }
            Value::Obj(pairs) => {
                out.push('{');
                for (i, (k, v)) in pairs.iter().enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    write_string(k, out);
                    out.push(':');
                    v.write(out);
                }
                out.push('}');
            }
        }
    }
}

fn write_string(s: &str, out: &mut String) {
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{08}' => out.push_str("\\b"),
            '\u{0c}' => out.push_str("\\f"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseError(pub String);
impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "JSON parse error: {}", self.0)
    }
}
impl std::error::Error for ParseError {}

const MAX_DEPTH: usize = 32;

pub fn parse(input: &str) -> Result<Value, ParseError> {
    let bytes = input.as_bytes();
    let mut pos = 0usize;
    let value = parse_value(bytes, &mut pos, 0)?;
    skip_ws(bytes, &mut pos);
    if pos != bytes.len() {
        return Err(ParseError(format!("trailing data at byte {pos}")));
    }
    Ok(value)
}

fn skip_ws(bytes: &[u8], pos: &mut usize) {
    while *pos < bytes.len() && matches!(bytes[*pos], b' ' | b'\t' | b'\n' | b'\r') {
        *pos += 1;
    }
}

fn peek(bytes: &[u8], pos: usize) -> Result<u8, ParseError> {
    bytes
        .get(pos)
        .copied()
        .ok_or_else(|| ParseError("unexpected end of input".into()))
}

fn parse_value(bytes: &[u8], pos: &mut usize, depth: usize) -> Result<Value, ParseError> {
    if depth > MAX_DEPTH {
        return Err(ParseError("nesting too deep".into()));
    }
    skip_ws(bytes, pos);
    match peek(bytes, *pos)? {
        b'{' => {
            *pos += 1;
            let mut pairs = Vec::new();
            skip_ws(bytes, pos);
            if peek(bytes, *pos)? == b'}' {
                *pos += 1;
                return Ok(Value::Obj(pairs));
            }
            loop {
                skip_ws(bytes, pos);
                let key = parse_string(bytes, pos)?;
                skip_ws(bytes, pos);
                if peek(bytes, *pos)? != b':' {
                    return Err(ParseError(format!("expected ':' at byte {}", *pos)));
                }
                *pos += 1;
                let value = parse_value(bytes, pos, depth + 1)?;
                pairs.push((key, value));
                skip_ws(bytes, pos);
                match peek(bytes, *pos)? {
                    b',' => *pos += 1,
                    b'}' => {
                        *pos += 1;
                        return Ok(Value::Obj(pairs));
                    }
                    _ => return Err(ParseError(format!("expected ',' or '}}' at byte {}", *pos))),
                }
            }
        }
        b'[' => {
            *pos += 1;
            let mut items = Vec::new();
            skip_ws(bytes, pos);
            if peek(bytes, *pos)? == b']' {
                *pos += 1;
                return Ok(Value::Arr(items));
            }
            loop {
                items.push(parse_value(bytes, pos, depth + 1)?);
                skip_ws(bytes, pos);
                match peek(bytes, *pos)? {
                    b',' => *pos += 1,
                    b']' => {
                        *pos += 1;
                        return Ok(Value::Arr(items));
                    }
                    _ => return Err(ParseError(format!("expected ',' or ']' at byte {}", *pos))),
                }
            }
        }
        b'"' => Ok(Value::Str(parse_string(bytes, pos)?)),
        b't' => literal(bytes, pos, "true", Value::Bool(true)),
        b'f' => literal(bytes, pos, "false", Value::Bool(false)),
        b'n' => literal(bytes, pos, "null", Value::Null),
        b'-' | b'0'..=b'9' => parse_number(bytes, pos),
        other => Err(ParseError(format!(
            "unexpected character {:?} at byte {}",
            other as char, *pos
        ))),
    }
}

fn literal(bytes: &[u8], pos: &mut usize, word: &str, value: Value) -> Result<Value, ParseError> {
    if bytes[*pos..].starts_with(word.as_bytes()) {
        *pos += word.len();
        Ok(value)
    } else {
        Err(ParseError(format!("invalid literal at byte {}", *pos)))
    }
}

fn parse_number(bytes: &[u8], pos: &mut usize) -> Result<Value, ParseError> {
    let start = *pos;
    if peek(bytes, *pos)? == b'-' {
        *pos += 1;
    }
    while *pos < bytes.len()
        && matches!(bytes[*pos], b'0'..=b'9' | b'.' | b'e' | b'E' | b'+' | b'-')
    {
        *pos += 1;
    }
    let text = std::str::from_utf8(&bytes[start..*pos])
        .map_err(|_| ParseError("invalid number".into()))?;
    text.parse::<f64>()
        .map(Value::Num)
        .map_err(|_| ParseError(format!("invalid number {text:?}")))
}

fn parse_string(bytes: &[u8], pos: &mut usize) -> Result<String, ParseError> {
    if peek(bytes, *pos)? != b'"' {
        return Err(ParseError(format!("expected string at byte {}", *pos)));
    }
    *pos += 1;
    let mut out = String::new();
    loop {
        let byte = peek(bytes, *pos)?;
        *pos += 1;
        match byte {
            b'"' => return Ok(out),
            b'\\' => {
                let esc = peek(bytes, *pos)?;
                *pos += 1;
                match esc {
                    b'"' => out.push('"'),
                    b'\\' => out.push('\\'),
                    b'/' => out.push('/'),
                    b'b' => out.push('\u{08}'),
                    b'f' => out.push('\u{0c}'),
                    b'n' => out.push('\n'),
                    b'r' => out.push('\r'),
                    b't' => out.push('\t'),
                    b'u' => {
                        let hi = parse_hex4(bytes, pos)?;
                        if (0xd800..0xdc00).contains(&hi) {
                            // High surrogate: expect a low surrogate pair.
                            if bytes[*pos..].starts_with(b"\\u") {
                                *pos += 2;
                                let lo = parse_hex4(bytes, pos)?;
                                if (0xdc00..0xe000).contains(&lo) {
                                    let cp = 0x10000 + ((hi - 0xd800) << 10) + (lo - 0xdc00);
                                    out.push(
                                        char::from_u32(cp).ok_or_else(|| {
                                            ParseError("bad surrogate pair".into())
                                        })?,
                                    );
                                    continue;
                                }
                            }
                            return Err(ParseError("unpaired surrogate".into()));
                        }
                        out.push(
                            char::from_u32(hi)
                                .ok_or_else(|| ParseError("bad \\u escape".into()))?,
                        );
                    }
                    _ => return Err(ParseError("bad escape".into())),
                }
            }
            0x00..=0x1f => return Err(ParseError("control character in string".into())),
            _ => {
                // Reassemble one UTF-8 char starting at byte-1.
                let start = *pos - 1;
                let mut end = *pos;
                while end < bytes.len() && (bytes[end] & 0xc0) == 0x80 {
                    end += 1;
                }
                let s = std::str::from_utf8(&bytes[start..end])
                    .map_err(|_| ParseError("invalid UTF-8 in string".into()))?;
                out.push_str(s);
                *pos = end;
            }
        }
    }
}

fn parse_hex4(bytes: &[u8], pos: &mut usize) -> Result<u32, ParseError> {
    if *pos + 4 > bytes.len() {
        return Err(ParseError("short \\u escape".into()));
    }
    let text = std::str::from_utf8(&bytes[*pos..*pos + 4])
        .map_err(|_| ParseError("bad \\u escape".into()))?;
    let value = u32::from_str_radix(text, 16).map_err(|_| ParseError("bad \\u escape".into()))?;
    *pos += 4;
    Ok(value)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_and_accessors() {
        let v = parse(r#"{"a":1,"b":[true,null,"x\ny"],"c":{"d":"ঢাকা 😀"},"e":-2.5e3}"#).unwrap();
        assert_eq!(v.get("a").unwrap().as_i64(), Some(1));
        assert_eq!(v.get("b").unwrap().as_arr().unwrap().len(), 3);
        assert_eq!(
            v.get("c").unwrap().get("d").unwrap().as_str(),
            Some("ঢাকা 😀")
        );
        let again = parse(&v.to_json()).unwrap();
        assert_eq!(v, again);
        assert_eq!(parse(r#""\ud83d\ude00""#).unwrap(), Value::Str("😀".into()));
    }

    #[test]
    fn rejects_garbage() {
        for bad in [
            "",
            "{",
            "[1,]",
            "{'a':1}",
            "tru",
            "01x",
            "\"bad\\q\"",
            "[[]]]",
        ] {
            assert!(parse(bad).is_err(), "{bad:?} must fail");
        }
        let deep = "[".repeat(64) + &"]".repeat(64);
        assert!(parse(&deep).is_err());
    }
}
