// SPDX-License-Identifier: AGPL-3.0-only
//! A small `MessagePack` reader, enough for the maps `OpenVFS` keeps in its
//! extended attributes: every format of the specification is read, but
//! only nil, booleans, integers, strings, arrays and maps keep their
//! values; floats, binary data and extension types are skipped over.
//!
//! The bytes come from a file system a cloud client serves, so they are
//! untrusted: nesting is limited to [`MAX_DEPTH`], no length is trusted
//! beyond the bytes that are left, and anything malformed, cut short or
//! followed by stray bytes reads as nothing.

/// The deepest nesting of arrays and maps read.
const MAX_DEPTH: usize = 8;

/// One value read.
#[derive(Debug, Clone, PartialEq)]
pub(super) enum Value {
    /// `nil`.
    Nil,
    /// `true` or `false`.
    Bool(bool),
    /// Any integer, signed or not.
    Int(i128),
    /// A string; one that is not UTF-8 reads with replacement characters.
    Str(String),
    /// An array.
    Array(Vec<Value>),
    /// A map, its pairs in the order written.
    Map(Vec<(Value, Value)>),
    /// A float, binary data or an extension type, whose value is not kept.
    Other,
}

impl Value {
    /// The value under the string key `key` of a map; `None` for anything
    /// else, or when the map has no such key.
    pub(super) fn get(&self, key: &str) -> Option<&Value> {
        let Value::Map(pairs) = self else {
            return None;
        };
        pairs
            .iter()
            .find(|(name, _)| matches!(name, Value::Str(name) if name == key))
            .map(|(_, value)| value)
    }
}

/// The one value `bytes` hold, or `None` when they are malformed, cut
/// short, nested too deeply, or followed by more bytes.
pub(super) fn decode(bytes: &[u8]) -> Option<Value> {
    let mut reader = Reader { bytes, at: 0 };
    let value = reader.value(0)?;
    (reader.at == bytes.len()).then_some(value)
}

/// Reads values from `bytes`, from `at` on.
struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl Reader<'_> {
    /// The next `count` bytes.
    fn take(&mut self, count: usize) -> Option<&[u8]> {
        let end = self.at.checked_add(count)?;
        let taken = self.bytes.get(self.at..end)?;
        self.at = end;
        Some(taken)
    }

    /// The next byte.
    fn byte(&mut self) -> Option<u8> {
        self.take(1).map(|taken| taken[0])
    }

    /// The next `width` bytes as a big-endian unsigned number.
    fn unsigned(&mut self, width: usize) -> Option<u64> {
        let taken = self.take(width)?;
        Some(
            taken
                .iter()
                .fold(0_u64, |number, byte| (number << 8) | u64::from(*byte)),
        )
    }

    /// The next `width` bytes as a big-endian two's-complement number.
    fn signed(&mut self, width: usize) -> Option<i64> {
        let raw = self.unsigned(width)?;
        let shift = 64 - 8 * u32::try_from(width).ok()?;
        // Moves the sign bit to the top, then back with the sign kept.
        Some(i64::from_ne_bytes((raw << shift).to_ne_bytes()) >> shift)
    }

    /// A length of `width` bytes, which must fit in what is left: every
    /// element takes at least one byte.
    fn length(&mut self, width: usize) -> Option<usize> {
        let length = usize::try_from(self.unsigned(width)?).ok()?;
        (length <= self.bytes.len() - self.at).then_some(length)
    }

    /// A string of `length` bytes.
    fn string(&mut self, length: usize) -> Option<Value> {
        let taken = self.take(length)?;
        Some(Value::Str(String::from_utf8_lossy(taken).into_owned()))
    }

    /// Skips `length` bytes of a value that is not kept.
    fn skip(&mut self, length: usize) -> Option<Value> {
        self.take(length)?;
        Some(Value::Other)
    }

    /// An array of `length` values, at `depth`.
    fn array(&mut self, length: usize, depth: usize) -> Option<Value> {
        let mut values = Vec::with_capacity(length);
        for _ in 0..length {
            values.push(self.value(depth + 1)?);
        }
        Some(Value::Array(values))
    }

    /// A map of `length` pairs, at `depth`.
    fn map(&mut self, length: usize, depth: usize) -> Option<Value> {
        let mut pairs = Vec::with_capacity(length.min(self.bytes.len() / 2));
        for _ in 0..length {
            let key = self.value(depth + 1)?;
            let value = self.value(depth + 1)?;
            pairs.push((key, value));
        }
        Some(Value::Map(pairs))
    }

    /// The next value, nested `depth` deep.
    fn value(&mut self, depth: usize) -> Option<Value> {
        if depth > MAX_DEPTH {
            return None;
        }
        let marker = self.byte()?;
        match marker {
            0x00..=0x7f => Some(Value::Int(i128::from(marker))),
            0x80..=0x8f => self.map(usize::from(marker & 0x0f), depth),
            0x90..=0x9f => self.array(usize::from(marker & 0x0f), depth),
            0xa0..=0xbf => self.string(usize::from(marker & 0x1f)),
            0xc0 => Some(Value::Nil),
            0xc2 => Some(Value::Bool(false)),
            0xc3 => Some(Value::Bool(true)),
            // bin 8, 16 and 32.
            0xc4 => self.length(1).and_then(|length| self.skip(length)),
            0xc5 => self.length(2).and_then(|length| self.skip(length)),
            0xc6 => self.length(4).and_then(|length| self.skip(length)),
            // ext 8, 16 and 32: a length, a type byte, the data.
            0xc7 => self.length(1).and_then(|length| self.skip(length + 1)),
            0xc8 => self.length(2).and_then(|length| self.skip(length + 1)),
            0xc9 => self.length(4).and_then(|length| self.skip(length + 1)),
            // float 32 and 64.
            0xca => self.skip(4),
            0xcb => self.skip(8),
            0xcc => self.unsigned(1).map(|number| Value::Int(i128::from(number))),
            0xcd => self.unsigned(2).map(|number| Value::Int(i128::from(number))),
            0xce => self.unsigned(4).map(|number| Value::Int(i128::from(number))),
            0xcf => self.unsigned(8).map(|number| Value::Int(i128::from(number))),
            0xd0 => self.signed(1).map(|number| Value::Int(i128::from(number))),
            0xd1 => self.signed(2).map(|number| Value::Int(i128::from(number))),
            0xd2 => self.signed(4).map(|number| Value::Int(i128::from(number))),
            0xd3 => self.signed(8).map(|number| Value::Int(i128::from(number))),
            // fixext 1, 2, 4, 8 and 16: a type byte, the data.
            0xd4 => self.skip(2),
            0xd5 => self.skip(3),
            0xd6 => self.skip(5),
            0xd7 => self.skip(9),
            0xd8 => self.skip(17),
            0xd9 => self.length(1).and_then(|length| self.string(length)),
            0xda => self.length(2).and_then(|length| self.string(length)),
            0xdb => self.length(4).and_then(|length| self.string(length)),
            0xdc => self.length(2).and_then(|length| self.array(length, depth)),
            0xdd => self.length(4).and_then(|length| self.array(length, depth)),
            0xde => self.length(2).and_then(|length| self.map(length, depth)),
            0xdf => self.length(4).and_then(|length| self.map(length, depth)),
            0xe0..=0xff => Some(Value::Int(i128::from(i8::from_ne_bytes([marker])))),
            // 0xc1 is never used.
            0xc1 => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every kind of value the specification writes is read, or skipped
    /// over in place, and integers keep their sign.
    ///
    /// parity: DEV-016
    #[test]
    fn values_of_every_format_are_read_or_skipped() {
        assert_eq!(decode(&[0xc0]), Some(Value::Nil));
        assert_eq!(decode(&[0xc3]), Some(Value::Bool(true)));
        assert_eq!(decode(&[0x05]), Some(Value::Int(5)));
        assert_eq!(decode(&[0xff]), Some(Value::Int(-1)));
        assert_eq!(decode(&[0xd0, 0x80]), Some(Value::Int(-128)));
        assert_eq!(decode(&[0xd1, 0xff, 0x00]), Some(Value::Int(-256)));
        assert_eq!(decode(&[0xcd, 0x01, 0x00]), Some(Value::Int(256)));
        assert_eq!(
            decode(&[0xcf, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff]),
            Some(Value::Int(i128::from(u64::MAX)))
        );
        assert_eq!(decode(&[0xa2, b'o', b'k']), Some(Value::Str("ok".to_owned())));
        assert_eq!(decode(&[0xd9, 0x01, b'x']), Some(Value::Str("x".to_owned())));
        assert_eq!(decode(&[0xc4, 0x02, 1, 2]), Some(Value::Other));
        assert_eq!(decode(&[0xcb, 0, 0, 0, 0, 0, 0, 0, 0]), Some(Value::Other));
        assert_eq!(decode(&[0xd4, 0x01, 0x00]), Some(Value::Other));
        assert_eq!(
            decode(&[0x92, 0x01, 0xc2]),
            Some(Value::Array(vec![Value::Int(1), Value::Bool(false)]))
        );
        let map = decode(&[0x81, 0xa1, b'k', 0x07]).expect("a map");
        assert_eq!(map.get("k"), Some(&Value::Int(7)));
        assert_eq!(map.get("other"), None);
        assert_eq!(Value::Int(1).get("k"), None);
    }

    /// Bytes cut short, a length longer than what is left, the unused
    /// marker, stray bytes after the value and nesting too deep read as
    /// nothing.
    ///
    /// parity: DEV-016
    #[test]
    fn malformed_bytes_read_as_nothing() {
        assert_eq!(decode(&[]), None);
        assert_eq!(decode(&[0xc1]), None);
        assert_eq!(decode(&[0xa3, b'a']), None, "a string cut short");
        assert_eq!(decode(&[0xcd, 0x01]), None, "a number cut short");
        assert_eq!(decode(&[0x82, 0xa1, b'k', 0x01]), None, "a map cut short");
        assert_eq!(
            decode(&[0xdf, 0xff, 0xff, 0xff, 0xff]),
            None,
            "a length beyond the bytes"
        );
        assert_eq!(decode(&[0xc0, 0xc0]), None, "stray bytes");
        let deep = [vec![0x91; MAX_DEPTH + 1], vec![0xc0]].concat();
        assert_eq!(decode(&deep), None);
        let shallow = [vec![0x91; MAX_DEPTH], vec![0xc0]].concat();
        assert!(decode(&shallow).is_some());
    }
}
