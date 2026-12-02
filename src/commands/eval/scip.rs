//! Minimal protobuf wire-format decoder for the subset of SCIP we need.
//!
//! Index: 2 = documents. Document: 1 = relative_path, 2 = occurrences,
//! 4 = language. Occurrence: 1 = range, 2 = symbol, 3 = symbol_roles,
//! 7 = enclosing_range.

use anyhow::{Result, bail};

pub const ROLE_DEFINITION: i32 = 0x1;
pub const ROLE_IMPORT: i32 = 0x2;

#[derive(Debug, Default, Clone)]
pub struct Occurrence {
    pub range: Vec<i32>,
    pub symbol: String,
    pub roles: i32,
    pub enclosing: Vec<i32>,
}

impl Occurrence {
    pub fn is_definition(&self) -> bool {
        self.roles & ROLE_DEFINITION != 0
    }
    /// (start_line, start_char) 0-based.
    pub fn start(&self) -> (i32, i32) {
        (self.range.first().copied().unwrap_or(0), self.range.get(1).copied().unwrap_or(0))
    }
}

#[derive(Debug, Default, Clone)]
pub struct Document {
    pub path: String,
    pub language: String,
    pub occurrences: Vec<Occurrence>,
}

enum Value<'a> {
    Varint(u64),
    Bytes(&'a [u8]),
    Skip,
}

struct Reader<'a> {
    buf: &'a [u8],
    pos: usize,
}

impl<'a> Reader<'a> {
    fn new(buf: &'a [u8]) -> Self {
        Reader { buf, pos: 0 }
    }

    fn varint(&mut self) -> Result<u64> {
        let mut v = 0u64;
        for shift in (0..70).step_by(7) {
            let Some(&b) = self.buf.get(self.pos) else { bail!("truncated varint") };
            self.pos += 1;
            v |= ((b & 0x7f) as u64) << shift.min(63);
            if b & 0x80 == 0 {
                return Ok(v);
            }
        }
        bail!("varint too long")
    }

    fn take(&mut self, n: usize) -> Result<&'a [u8]> {
        let end = self.pos.checked_add(n).filter(|&e| e <= self.buf.len());
        let Some(end) = end else { bail!("truncated field") };
        let s = &self.buf[self.pos..end];
        self.pos = end;
        Ok(s)
    }

    /// Next (field number, value); None at end of buffer.
    fn next(&mut self) -> Result<Option<(u32, Value<'a>)>> {
        if self.pos >= self.buf.len() {
            return Ok(None);
        }
        let tag = self.varint()?;
        let field = (tag >> 3) as u32;
        let value = match tag & 7 {
            0 => Value::Varint(self.varint()?),
            1 => {
                self.take(8)?;
                Value::Skip
            }
            2 => {
                let n = self.varint()? as usize;
                Value::Bytes(self.take(n)?)
            }
            5 => {
                self.take(4)?;
                Value::Skip
            }
            w => bail!("unsupported wire type {w}"),
        };
        Ok(Some((field, value)))
    }
}

fn utf8(b: &[u8]) -> String {
    String::from_utf8_lossy(b).into_owned()
}

/// Append a repeated int32 field value (packed or single varint).
fn push_ints(out: &mut Vec<i32>, v: Value) -> Result<()> {
    match v {
        Value::Varint(x) => out.push(x as i32),
        Value::Bytes(b) => {
            let mut r = Reader::new(b);
            while r.pos < b.len() {
                out.push(r.varint()? as i32);
            }
        }
        Value::Skip => {}
    }
    Ok(())
}

fn parse_occurrence(buf: &[u8]) -> Result<Occurrence> {
    let mut o = Occurrence::default();
    let mut r = Reader::new(buf);
    while let Some((f, v)) = r.next()? {
        match (f, v) {
            (1, v) => push_ints(&mut o.range, v)?,
            (2, Value::Bytes(b)) => o.symbol = utf8(b),
            (3, Value::Varint(x)) => o.roles = x as i32,
            (7, v) => push_ints(&mut o.enclosing, v)?,
            _ => {}
        }
    }
    Ok(o)
}

fn parse_document(buf: &[u8]) -> Result<Document> {
    let mut d = Document::default();
    let mut r = Reader::new(buf);
    while let Some((f, v)) = r.next()? {
        match (f, v) {
            (1, Value::Bytes(b)) => d.path = utf8(b),
            (2, Value::Bytes(b)) => d.occurrences.push(parse_occurrence(b)?),
            (4, Value::Bytes(b)) => d.language = utf8(b),
            _ => {}
        }
    }
    Ok(d)
}

/// Decode a serialized SCIP `Index` into its documents.
pub fn parse_index(buf: &[u8]) -> Result<Vec<Document>> {
    let mut docs = Vec::new();
    let mut r = Reader::new(buf);
    while let Some((f, v)) = r.next()? {
        if let (2, Value::Bytes(b)) = (f, v) {
            docs.push(parse_document(b)?);
        }
    }
    Ok(docs)
}

/// Tiny protobuf encoder used by tests (here so scip_truth tests can share it).
#[cfg(test)]
pub mod enc {
    pub fn varint(out: &mut Vec<u8>, mut v: u64) {
        loop {
            let b = (v & 0x7f) as u8;
            v >>= 7;
            if v == 0 {
                out.push(b);
                return;
            }
            out.push(b | 0x80);
        }
    }
    pub fn bytes(out: &mut Vec<u8>, field: u32, data: &[u8]) {
        varint(out, ((field as u64) << 3) | 2);
        varint(out, data.len() as u64);
        out.extend_from_slice(data);
    }
    pub fn int(out: &mut Vec<u8>, field: u32, v: i32) {
        varint(out, (field as u64) << 3);
        varint(out, v as i64 as u64);
    }
    pub fn packed(out: &mut Vec<u8>, field: u32, vals: &[i32]) {
        let mut b = Vec::new();
        for v in vals {
            varint(&mut b, *v as i64 as u64);
        }
        bytes(out, field, &b);
    }
    pub fn occ(range: &[i32], symbol: &str, roles: i32, enclosing: &[i32]) -> Vec<u8> {
        let mut o = Vec::new();
        packed(&mut o, 1, range);
        bytes(&mut o, 2, symbol.as_bytes());
        if roles != 0 {
            int(&mut o, 3, roles);
        }
        if !enclosing.is_empty() {
            packed(&mut o, 7, enclosing);
        }
        o
    }
    pub fn doc(path: &str, occs: &[Vec<u8>]) -> Vec<u8> {
        let mut d = Vec::new();
        bytes(&mut d, 1, path.as_bytes());
        for o in occs {
            bytes(&mut d, 2, o);
        }
        bytes(&mut d, 4, b"go");
        d
    }
    pub fn index(docs: &[Vec<u8>]) -> Vec<u8> {
        let mut i = Vec::new();
        // unknown fixed32/fixed64 fields must be skipped
        varint(&mut i, (9 << 3) | 5);
        i.extend_from_slice(&[1, 2, 3, 4]);
        varint(&mut i, (10 << 3) | 1);
        i.extend_from_slice(&[0; 8]);
        for d in docs {
            bytes(&mut i, 2, d);
        }
        i
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_documents_and_occurrences() {
        let o1 = enc::occ(&[3, 5, 10], "scip-go gomod x v1 pkg/Foo().", 1, &[3, 0, 6, 1]);
        let o2 = enc::occ(&[8, 2, 8, 9], "local 4", 0, &[]);
        let buf = enc::index(&[enc::doc("a.go", &[o1, o2])]);
        let docs = parse_index(&buf).unwrap();
        assert_eq!(docs.len(), 1);
        assert_eq!(docs[0].path, "a.go");
        assert_eq!(docs[0].language, "go");
        let o = &docs[0].occurrences;
        assert_eq!(o[0].range, vec![3, 5, 10]);
        assert!(o[0].is_definition());
        assert_eq!(o[0].enclosing, vec![3, 0, 6, 1]);
        assert_eq!(o[1].symbol, "local 4");
        assert_eq!(o[1].start(), (8, 2));
    }

    #[test]
    fn truncated_input_errors() {
        assert!(parse_index(&[0x12, 0x05, 0x01]).is_err());
    }
}
