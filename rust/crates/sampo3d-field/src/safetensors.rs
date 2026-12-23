// SPDX-License-Identifier: MPL-2.0
//! Reading tensors from a safetensors file (https://github.com/huggingface/safetensors): eight
//! bytes of little-endian header length, a JSON header naming each tensor's dtype, shape and
//! byte range, then the bytes. Read here rather than with a crate: the header is JSON, which
//! serde_json already reads.

use std::collections::BTreeMap;

use serde::Deserialize;

use crate::FieldError;

/// A tensor's element type, as safetensors names it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
pub enum Dtype {
    /// 32-bit float.
    F32,
    /// 16-bit float (IEEE half).
    F16,
    /// bfloat16.
    BF16,
}

impl Dtype {
    fn size(self) -> usize {
        match self {
            Dtype::F32 => 4,
            Dtype::F16 | Dtype::BF16 => 2,
        }
    }
}

#[derive(Debug, Deserialize)]
struct Entry {
    dtype: String,
    shape: Vec<usize>,
    data_offsets: [usize; 2],
}

/// A tensor read as 32-bit floats.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Tensor {
    pub dtype: Dtype,
    pub shape: Vec<usize>,
    pub values: Vec<f32>,
}

/// The tensors of one safetensors file, read on demand.
pub(crate) struct SafeTensors<'a> {
    entries: BTreeMap<String, Entry>,
    data: &'a [u8],
}

fn bad(reason: impl Into<String>) -> FieldError {
    FieldError::Sidecar(reason.into())
}

impl<'a> SafeTensors<'a> {
    pub fn parse(bytes: &'a [u8]) -> Result<SafeTensors<'a>, FieldError> {
        let length = bytes
            .get(..8)
            .map(|b| u64::from_le_bytes(b.try_into().expect("eight bytes")))
            .ok_or_else(|| bad("shorter than a safetensors header"))?;
        let end = usize::try_from(length)
            .ok()
            .and_then(|n| n.checked_add(8))
            .filter(|&end| end <= bytes.len())
            .ok_or_else(|| bad("the header runs past the end of the file"))?;
        let mut header: BTreeMap<String, serde_json::Value> =
            serde_json::from_slice(&bytes[8..end])
                .map_err(|e| bad(format!("the header isn't JSON: {e}")))?;
        header.remove("__metadata__");
        let mut entries = BTreeMap::new();
        for (name, value) in header {
            let entry: Entry = serde_json::from_value(value)
                .map_err(|e| bad(format!("tensor {name}'s entry: {e}")))?;
            entries.insert(name, entry);
        }
        Ok(SafeTensors {
            entries,
            data: &bytes[end..],
        })
    }

    /// The tensor named `name`, as floats.
    pub fn tensor(&self, name: &str) -> Result<Tensor, FieldError> {
        let entry = self
            .entries
            .get(name)
            .ok_or_else(|| bad(format!("no tensor named {name}")))?;
        let dtype = match entry.dtype.as_str() {
            "F32" => Dtype::F32,
            "F16" => Dtype::F16,
            "BF16" => Dtype::BF16,
            other => {
                return Err(bad(format!(
                    "tensor {name} is {other}; F32, F16 or BF16 only"
                )));
            }
        };
        let count = entry
            .shape
            .iter()
            .try_fold(1usize, |n, &d| n.checked_mul(d))
            .ok_or_else(|| bad(format!("tensor {name}'s shape overflows")))?;
        let [start, end] = entry.data_offsets;
        let bytes = self
            .data
            .get(start..end)
            .filter(|b| Some(b.len()) == count.checked_mul(dtype.size()))
            .ok_or_else(|| {
                bad(format!(
                    "tensor {name}'s bytes {start}..{end} don't hold {count} {dtype:?} values in the file"
                ))
            })?;
        let values = match dtype {
            Dtype::F32 => bytes
                .as_chunks::<4>()
                .0
                .iter()
                .map(|&b| f32::from_le_bytes(b))
                .collect(),
            Dtype::F16 => bytes
                .as_chunks::<2>()
                .0
                .iter()
                .map(|&b| f16_to_f32(u16::from_le_bytes(b)))
                .collect(),
            Dtype::BF16 => bytes
                .as_chunks::<2>()
                .0
                .iter()
                .map(|&b| f32::from_bits(u32::from(u16::from_le_bytes(b)) << 16))
                .collect(),
        };
        Ok(Tensor {
            dtype,
            shape: entry.shape.clone(),
            values,
        })
    }
}

/// An IEEE half's value.
pub(crate) fn f16_to_f32(h: u16) -> f32 {
    let sign = u32::from(h >> 15) << 31;
    let exponent = u32::from((h >> 10) & 0x1f);
    let mantissa = u32::from(h & 0x3ff);
    let bits = match (exponent, mantissa) {
        (0, 0) => sign,
        (0, m) => {
            // Subnormal: m · 2^−24.
            let value = m as f32 * f32::from_bits(0x3380_0000);
            return if sign != 0 { -value } else { value };
        }
        (0x1f, m) => sign | 0x7f80_0000 | (m << 13),
        (e, m) => sign | ((e + 112) << 23) | (m << 13),
    };
    f32::from_bits(bits)
}

/// The nearest IEEE half to `value` (round to nearest even), for the GPU's 16-bit weights.
#[cfg_attr(not(feature = "gpu"), allow(dead_code))]
pub(crate) fn f32_to_f16(value: f32) -> u16 {
    let bits = value.to_bits();
    let sign = ((bits >> 16) & 0x8000) as u16;
    let exponent = ((bits >> 23) & 0xff) as i32;
    let mantissa = bits & 0x7f_ffff;
    if exponent == 0xff {
        return sign | 0x7c00 | if mantissa != 0 { 0x200 } else { 0 };
    }
    let e = exponent - 127 + 15;
    if e >= 0x1f {
        return sign | 0x7c00;
    }
    if e <= 0 {
        if e < -10 {
            return sign;
        }
        let m = mantissa | 0x80_0000;
        let shift = (14 - e) as u32;
        let half = m >> shift;
        let rest = m & ((1 << shift) - 1);
        let midpoint = 1 << (shift - 1);
        let round = rest > midpoint || (rest == midpoint && half & 1 == 1);
        return sign | (half + u32::from(round)) as u16;
    }
    let half = ((e as u32) << 10) | (mantissa >> 13);
    let rest = mantissa & 0x1fff;
    let round = rest > 0x1000 || (rest == 0x1000 && half & 1 == 1);
    // A carry out of the mantissa rounds up into the exponent, and to infinity at the top.
    sign | (half + u32::from(round)) as u16
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn halves_round_trip() {
        for h in 0..=u16::MAX {
            let v = f16_to_f32(h);
            if v.is_nan() {
                assert!(f16_to_f32(f32_to_f16(v)).is_nan());
            } else {
                assert_eq!(f32_to_f16(v), h, "{h:#06x} → {v}");
            }
        }
        assert_eq!(f16_to_f32(0x3c00), 1.0);
        assert_eq!(f16_to_f32(0xc000), -2.0);
        assert_eq!(f16_to_f32(0x7bff), 65504.0);
        assert_eq!(f32_to_f16(1e6), 0x7c00);
        assert_eq!(f32_to_f16(1.0 + 1.0 / 4096.0), 0x3c00);
    }

    #[test]
    fn short_or_broken_files_are_refused() {
        assert!(SafeTensors::parse(&[1, 2, 3]).is_err());
        let mut file = 100u64.to_le_bytes().to_vec();
        file.extend_from_slice(b"{}");
        assert!(SafeTensors::parse(&file).is_err());
        // A header length that overflows when the 8 bytes are added.
        let file = u64::MAX.to_le_bytes();
        assert!(SafeTensors::parse(&file).is_err());
    }

    /// A file with one tensor entry `entry` and 16 bytes of data.
    fn file(entry: &str) -> Vec<u8> {
        let header = format!("{{\"t\":{entry}}}");
        let mut file = (header.len() as u64).to_le_bytes().to_vec();
        file.extend_from_slice(header.as_bytes());
        file.extend_from_slice(&[0u8; 16]);
        file
    }

    fn read(entry: &str) -> Result<Tensor, FieldError> {
        SafeTensors::parse(&file(entry))?.tensor("t")
    }

    #[test]
    fn malformed_tensors_are_refused() {
        // In range: four F32s.
        assert_eq!(
            read(r#"{"dtype":"F32","shape":[4],"data_offsets":[0,16]}"#)
                .unwrap()
                .values,
            [0.0; 4]
        );
        // Past the end of the data.
        assert!(matches!(
            read(r#"{"dtype":"F32","shape":[8],"data_offsets":[0,32]}"#),
            Err(FieldError::Sidecar(_))
        ));
        // Reversed.
        assert!(matches!(
            read(r#"{"dtype":"F32","shape":[0],"data_offsets":[16,0]}"#),
            Err(FieldError::Sidecar(_))
        ));
        // The range doesn't match the shape.
        assert!(matches!(
            read(r#"{"dtype":"F32","shape":[3],"data_offsets":[0,16]}"#),
            Err(FieldError::Sidecar(_))
        ));
        // A shape whose product overflows.
        let huge = format!(
            r#"{{"dtype":"F32","shape":[{},{}],"data_offsets":[0,16]}}"#,
            u64::MAX,
            u64::MAX
        );
        assert!(matches!(read(&huge), Err(FieldError::Sidecar(_))));
        // A product that fits, but not once multiplied by the element size.
        let wide = format!(
            r#"{{"dtype":"F32","shape":[{}],"data_offsets":[0,16]}}"#,
            u64::MAX / 2
        );
        assert!(matches!(read(&wide), Err(FieldError::Sidecar(_))));
        // A dtype the reader doesn't take.
        assert!(matches!(
            read(r#"{"dtype":"I64","shape":[2],"data_offsets":[0,16]}"#),
            Err(FieldError::Sidecar(_))
        ));
    }
}
