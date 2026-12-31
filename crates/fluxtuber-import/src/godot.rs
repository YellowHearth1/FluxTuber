//! Reader for Godot 4's binary `Variant` encoding, the format of `FileAccess.store_var`.
//!
//! Written from the encoding rules (Godot's `core/io/marshalls.cpp`, MIT licence); no Godot code
//! is copied. Every value is little-endian. Each value starts with a 32-bit header: the low byte
//! is the type, bit 16 is a flag (64-bit numbers, or "object as id"), bits 16–19 describe typed
//! containers. Strings are a 32-bit length, UTF-8 bytes and padding to a multiple of four.
//!
//! Input comes from strangers, so the reader never trusts a count: it checks every length
//! against the bytes that are really left and limits nesting depth.

use std::fmt;

/// Deepest nesting accepted. Remix files nest about six levels; 64 is generous and keeps the
/// recursion far away from the stack limit.
pub const MAX_DEPTH: usize = 64;

/// A decoded value. Types FluxTuber never needs are kept only as [`Variant::Other`].
#[derive(Debug, Clone, PartialEq)]
pub enum Variant {
    /// `null`.
    Nil,
    /// `bool`.
    Bool(bool),
    /// `int`.
    Int(i64),
    /// `float`.
    Float(f64),
    /// `String` or `StringName`.
    String(String),
    /// `Vector2` or `Vector2i`.
    Vector2(f64, f64),
    /// `Color` as red, green, blue, alpha.
    Color([f32; 4]),
    /// `Dictionary`, in file order.
    Dictionary(Vec<(Variant, Variant)>),
    /// `Array`.
    Array(Vec<Variant>),
    /// `PackedByteArray`.
    Bytes(Vec<u8>),
    /// Any packed numeric array, widened to `f64`.
    Numbers(Vec<f64>),
    /// `PackedStringArray`.
    Strings(Vec<String>),
    /// A full object: class name and properties.
    Object(String, Vec<(String, Variant)>),
    /// A value of another type, identified by its Godot type number.
    Other(u32),
}

impl Variant {
    /// Looks up a string key in a dictionary.
    pub fn get(&self, key: &str) -> Option<&Variant> {
        match self {
            Variant::Dictionary(pairs) => pairs
                .iter()
                .find(|(k, _)| matches!(k, Variant::String(s) if s == key))
                .map(|(_, v)| v),
            _ => None,
        }
    }

    /// The value as a number, if it is one. A damaged file's "not a number" or infinity counts
    /// as none, so it falls back to the default like a missing value.
    pub fn as_f64(&self) -> Option<f64> {
        match *self {
            Variant::Int(i) => Some(i as f64),
            Variant::Float(f) if f.is_finite() => Some(f),
            _ => None,
        }
    }

    /// The value as a whole number; floats with no fraction count too (Remix stores ids as floats).
    pub fn as_i64(&self) -> Option<i64> {
        match *self {
            Variant::Int(i) => Some(i),
            Variant::Float(f) if f.fract() == 0.0 && f.abs() < 9.0e15 => Some(f as i64),
            _ => None,
        }
    }

    /// The value as a boolean.
    pub fn as_bool(&self) -> Option<bool> {
        match *self {
            Variant::Bool(b) => Some(b),
            _ => None,
        }
    }

    /// The value as text.
    pub fn as_str(&self) -> Option<&str> {
        match self {
            Variant::String(s) => Some(s),
            _ => None,
        }
    }

    /// The value as a pair of numbers.
    pub fn as_vec2(&self) -> Option<(f64, f64)> {
        match *self {
            Variant::Vector2(x, y) if x.is_finite() && y.is_finite() => Some((x, y)),
            _ => None,
        }
    }
}

/// Why decoding stopped.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecodeError {
    /// Byte offset where the problem was found.
    pub offset: usize,
    /// What was wrong.
    pub reason: &'static str,
}

impl fmt::Display for DecodeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} at byte {}", self.reason, self.offset)
    }
}

impl std::error::Error for DecodeError {}

/// Decodes one value and returns it with the number of bytes it used.
pub fn decode(bytes: &[u8]) -> Result<(Variant, usize), DecodeError> {
    let mut reader = Reader { bytes, pos: 0 };
    let value = reader.variant(0)?;
    Ok((value, reader.pos))
}

const FLAG_64: u32 = 1 << 16;

struct Reader<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl Reader<'_> {
    fn fail<T>(&self, reason: &'static str) -> Result<T, DecodeError> {
        Err(DecodeError {
            offset: self.pos,
            reason,
        })
    }

    fn take(&mut self, n: usize) -> Result<&[u8], DecodeError> {
        let end = self.pos.checked_add(n).filter(|&e| e <= self.bytes.len());
        let Some(end) = end else {
            return self.fail("value runs past the end of the file");
        };
        let slice = &self.bytes[self.pos..end];
        self.pos = end;
        Ok(slice)
    }

    fn u32(&mut self) -> Result<u32, DecodeError> {
        let b = self.take(4)?;
        Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }

    fn u64(&mut self) -> Result<u64, DecodeError> {
        let b = self.take(8)?;
        let mut a = [0u8; 8];
        a.copy_from_slice(b);
        Ok(u64::from_le_bytes(a))
    }

    fn f32(&mut self) -> Result<f64, DecodeError> {
        Ok(f64::from(f32::from_bits(self.u32()?)))
    }

    fn real(&mut self, wide: bool) -> Result<f64, DecodeError> {
        if wide {
            Ok(f64::from_bits(self.u64()?))
        } else {
            self.f32()
        }
    }

    /// A count that must fit in the bytes left, given at least `min_size` bytes per item.
    fn count(&mut self, min_size: usize) -> Result<usize, DecodeError> {
        let n = (self.u32()? & 0x7FFF_FFFF) as usize;
        let left = self.bytes.len() - self.pos;
        if n.saturating_mul(min_size.max(1)) > left {
            return self.fail("count is larger than the data left");
        }
        Ok(n)
    }

    fn string(&mut self) -> Result<String, DecodeError> {
        let len = self.count(1)?;
        let raw = self.take(len)?.to_vec();
        self.take((4 - len % 4) % 4)?;
        String::from_utf8(raw).or_else(|_| self.fail("text is not valid UTF-8"))
    }

    fn reals(&mut self, n: usize, wide: bool) -> Result<Vec<f64>, DecodeError> {
        (0..n).map(|_| self.real(wide)).collect()
    }

    /// Skips the type description of a typed container.
    fn container_type(&mut self, kind: u32) -> Result<(), DecodeError> {
        match kind {
            0 => Ok(()),
            1 => self.u32().map(drop),
            _ => self.string().map(drop),
        }
    }

    fn variant(&mut self, depth: usize) -> Result<Variant, DecodeError> {
        if depth > MAX_DEPTH {
            return self.fail("values are nested too deeply");
        }
        let header = self.u32()?;
        let wide = header & FLAG_64 != 0;
        let v = match header & 0xFF {
            0 => Variant::Nil,
            1 => Variant::Bool(self.u32()? != 0),
            2 => Variant::Int(if wide {
                self.u64()? as i64
            } else {
                i64::from(self.u32()? as i32)
            }),
            3 => Variant::Float(self.real(wide)?),
            4 | 21 => Variant::String(self.string()?),
            5 => Variant::Vector2(self.real(wide)?, self.real(wide)?),
            6 => Variant::Vector2(f64::from(self.u32()? as i32), f64::from(self.u32()? as i32)),
            t @ (7 | 12 | 14 | 15) => self.reals(4, wide).map(|_| Variant::Other(t))?,
            t @ (8 | 13) => self.take(16).map(|_| Variant::Other(t))?,
            t @ 9 => self.reals(3, wide).map(|_| Variant::Other(t))?,
            t @ 10 => self.take(12).map(|_| Variant::Other(t))?,
            t @ (11 | 16) => self.reals(6, wide).map(|_| Variant::Other(t))?,
            t @ 17 => self.reals(9, wide).map(|_| Variant::Other(t))?,
            t @ 18 => self.reals(12, wide).map(|_| Variant::Other(t))?,
            t @ 19 => self.reals(16, wide).map(|_| Variant::Other(t))?,
            20 => {
                let c = [self.f32()?, self.f32()?, self.f32()?, self.f32()?];
                Variant::Color(c.map(|x| x as f32))
            }
            22 => self.node_path()?,
            t @ 23 => self.u64().map(|_| Variant::Other(t))?,
            24 => self.object(header, depth)?,
            t @ 25 => Variant::Other(t),
            t @ 26 => {
                self.string()?;
                self.u64()?;
                Variant::Other(t)
            }
            27 => {
                self.container_type((header >> 16) & 0b11)?;
                self.container_type((header >> 18) & 0b11)?;
                let n = self.count(8)?;
                let mut pairs = Vec::with_capacity(n);
                for _ in 0..n {
                    pairs.push((self.variant(depth + 1)?, self.variant(depth + 1)?));
                }
                Variant::Dictionary(pairs)
            }
            28 => {
                self.container_type((header >> 16) & 0b11)?;
                let n = self.count(4)?;
                let mut items = Vec::with_capacity(n);
                for _ in 0..n {
                    items.push(self.variant(depth + 1)?);
                }
                Variant::Array(items)
            }
            29 => {
                let n = self.count(1)?;
                let data = self.take(n)?.to_vec();
                self.take((4 - n % 4) % 4)?;
                Variant::Bytes(data)
            }
            30 | 32 => {
                let n = self.count(4)?;
                let int = header & 0xFF == 30;
                let mut out = Vec::with_capacity(n);
                for _ in 0..n {
                    let bits = self.u32()?;
                    out.push(if int {
                        f64::from(bits as i32)
                    } else {
                        f64::from(f32::from_bits(bits))
                    });
                }
                Variant::Numbers(out)
            }
            31 | 33 => {
                let n = self.count(8)?;
                let int = header & 0xFF == 31;
                let mut out = Vec::with_capacity(n);
                for _ in 0..n {
                    let bits = self.u64()?;
                    out.push(if int {
                        bits as i64 as f64
                    } else {
                        f64::from_bits(bits)
                    });
                }
                Variant::Numbers(out)
            }
            34 => {
                let n = self.count(4)?;
                Variant::Strings((0..n).map(|_| self.string()).collect::<Result<_, _>>()?)
            }
            t @ (35 | 36 | 38) => {
                let per = match t {
                    35 => 2,
                    36 => 3,
                    _ => 4,
                };
                let n = self.count(per * if wide { 8 } else { 4 })?;
                Variant::Numbers(self.reals(n * per, wide)?)
            }
            37 => {
                let n = self.count(16)?;
                Variant::Numbers(self.reals(n * 4, false)?)
            }
            _ => return self.fail("unknown value type"),
        };
        Ok(v)
    }

    fn node_path(&mut self) -> Result<Variant, DecodeError> {
        let first = self.u32()?;
        if first & 0x8000_0000 == 0 {
            return self.fail("old node path format is not supported");
        }
        let names = (first & 0x7FFF_FFFF) as usize;
        let mut subnames = self.u32()? as usize;
        let flags = self.u32()?;
        if flags & 2 != 0 {
            subnames += 1;
        }
        let total = names.saturating_add(subnames);
        if total.saturating_mul(4) > self.bytes.len() - self.pos {
            return self.fail("count is larger than the data left");
        }
        for _ in 0..total {
            self.string()?;
        }
        Ok(Variant::Other(22))
    }

    fn object(&mut self, header: u32, depth: usize) -> Result<Variant, DecodeError> {
        if header & FLAG_64 != 0 {
            // Stored as an instance id only: nothing to read but the id.
            self.u64()?;
            return Ok(Variant::Nil);
        }
        let class = self.string()?;
        if class.is_empty() {
            return Ok(Variant::Nil);
        }
        let n = self.count(8)?;
        let mut props = Vec::with_capacity(n);
        for _ in 0..n {
            let name = self.string()?;
            props.push((name, self.variant(depth + 1)?));
        }
        Ok(Variant::Object(class, props))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn le(words: &[u32]) -> Vec<u8> {
        words.iter().flat_map(|w| w.to_le_bytes()).collect()
    }

    #[test]
    fn numbers_that_are_not_numbers_count_as_missing() {
        assert_eq!(Variant::Float(f64::NAN).as_f64(), None);
        assert_eq!(Variant::Float(f64::INFINITY).as_f64(), None);
        assert_eq!(Variant::Float(1.5).as_f64(), Some(1.5));
        assert_eq!(Variant::Vector2(1.0, f64::NAN).as_vec2(), None);
        assert_eq!(Variant::Vector2(1.0, 2.0).as_vec2(), Some((1.0, 2.0)));
    }

    #[test]
    fn decodes_fixed_bytes() {
        // int 32-bit, int 64-bit, float 32, float 64, bool.
        assert_eq!(
            decode(&le(&[2, (-5i32) as u32])).expect("should decode").0,
            Variant::Int(-5)
        );
        let big = 5_000_000_000i64.to_le_bytes();
        let mut bytes = le(&[2 | FLAG_64]);
        bytes.extend_from_slice(&big);
        assert_eq!(
            decode(&bytes).expect("should decode").0,
            Variant::Int(5_000_000_000)
        );
        assert_eq!(
            decode(&le(&[3, 1.5f32.to_bits()]))
                .expect("should decode")
                .0,
            Variant::Float(1.5)
        );
        let mut bytes = le(&[3 | FLAG_64]);
        bytes.extend_from_slice(&0.1f64.to_le_bytes());
        assert_eq!(
            decode(&bytes).expect("should decode").0,
            Variant::Float(0.1)
        );
        assert_eq!(
            decode(&le(&[1, 1])).expect("should decode").0,
            Variant::Bool(true)
        );
        // "héllo" is six UTF-8 bytes, padded to eight.
        let mut s = le(&[4, 6]);
        s.extend_from_slice("héllo".as_bytes());
        s.extend_from_slice(&[0, 0]);
        assert_eq!(
            decode(&s).expect("should decode"),
            (Variant::String("héllo".into()), 16)
        );
        // { "a": Vector2(1, 2) }
        let mut d = le(&[27, 1, 4, 1]);
        d.extend_from_slice(b"a\0\0\0");
        d.extend_from_slice(&le(&[5, 1.0f32.to_bits(), 2.0f32.to_bits()]));
        let (v, used) = decode(&d).expect("should decode");
        assert_eq!(used, d.len());
        assert_eq!(v.get("a").and_then(Variant::as_vec2), Some((1.0, 2.0)));
        // Typed array of int: kind "builtin" (1) in bits 16-17, then the type number.
        let typed = le(&[28 | (1 << 16), 2, 1, 2, 7]);
        assert_eq!(
            decode(&typed).expect("should decode").0,
            Variant::Array(vec![Variant::Int(7)])
        );
    }

    #[test]
    fn rejects_broken_input_without_panicking() {
        // Count far bigger than the data.
        assert!(decode(&le(&[28, 0x7FFF_FFFF])).is_err());
        assert!(decode(&le(&[29, 1000])).is_err());
        // Unknown type and empty input.
        assert!(decode(&le(&[200])).is_err());
        assert!(decode(&[]).is_err());
        // Bad UTF-8.
        let mut s = le(&[4, 2]);
        s.extend_from_slice(&[0xFF, 0xFE, 0, 0]);
        assert!(decode(&s).is_err());
    }

    #[test]
    fn stops_deep_nesting() {
        // 200 arrays inside each other, each holding one item.
        let mut bytes = Vec::new();
        for _ in 0..200 {
            bytes.extend_from_slice(&le(&[28, 1]));
        }
        bytes.extend_from_slice(&le(&[0]));
        let err = decode(&bytes).expect_err("should fail");
        assert_eq!(err.reason, "values are nested too deeply");
    }
}
