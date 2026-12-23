// SPDX-License-Identifier: MPL-2.0
//! Numbers as their owner holds them, borrowed for one call: 32-bit or 16-bit floats, read in
//! place and widened as they're read, never copied to read them (h3ckman/sampo-3d#94). A model's
//! output on a phone is often 16-bit, and a 256³ grid of it is 34 MB that would be 67 MB widened.

/// An IEEE half's bits, as 16-bit model outputs and safetensors' `F16` store them.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct F16Bits(pub u16);

impl F16Bits {
    /// The half's value; widening is exact.
    pub fn to_f32(self) -> f32 {
        let h = self.0;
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
}

/// How many numbers.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ElementCount(pub usize);

/// A length in bytes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ByteLength(pub u64);

/// The numbers' type in memory.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SampleType {
    /// 32-bit floats.
    F32,
    /// 16-bit floats (IEEE half).
    F16,
}

impl SampleType {
    /// Bytes per number.
    pub fn size(self) -> u64 {
        match self {
            SampleType::F32 => 4,
            SampleType::F16 => 2,
        }
    }
}

/// Numbers borrowed from their owner, in its type.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Samples<'a> {
    /// 32-bit floats.
    F32(&'a [f32]),
    /// 16-bit floats, widened to 32 bits as they're read.
    F16(&'a [F16Bits]),
}

impl<'a> Samples<'a> {
    /// How many numbers.
    pub fn count(&self) -> ElementCount {
        ElementCount(match self {
            Samples::F32(v) => v.len(),
            Samples::F16(v) => v.len(),
        })
    }

    /// Their type.
    pub fn sample_type(&self) -> SampleType {
        match self {
            Samples::F32(_) => SampleType::F32,
            Samples::F16(_) => SampleType::F16,
        }
    }

    /// Their size in bytes.
    pub fn byte_length(&self) -> ByteLength {
        ByteLength(self.count().0 as u64 * self.sample_type().size())
    }

    /// Number `index`, as a 32-bit float. Panics past the end, as a slice does.
    #[inline]
    pub fn get(&self, index: usize) -> f32 {
        match self {
            Samples::F32(v) => v[index],
            Samples::F16(v) => v[index].to_f32(),
        }
    }

    /// Whether every number satisfies `test`, read as a 32-bit float.
    pub fn all(&self, test: impl Fn(f32) -> bool) -> bool {
        match self {
            Samples::F32(v) => v.iter().all(|&x| test(x)),
            Samples::F16(v) => v.iter().all(|&x| test(x.to_f32())),
        }
    }

    /// The numbers as 32-bit floats: borrowed for `F32`, widened into a new vector for `F16`.
    pub fn to_f32(self) -> std::borrow::Cow<'a, [f32]> {
        match self {
            Samples::F32(v) => std::borrow::Cow::Borrowed(v),
            Samples::F16(v) => std::borrow::Cow::Owned(v.iter().map(|h| h.to_f32()).collect()),
        }
    }
}

impl<'a> From<&'a [f32]> for Samples<'a> {
    fn from(values: &'a [f32]) -> Samples<'a> {
        Samples::F32(values)
    }
}

impl<'a> From<&'a Vec<f32>> for Samples<'a> {
    fn from(values: &'a Vec<f32>) -> Samples<'a> {
        Samples::F32(values)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn halves_widen_exactly() {
        assert_eq!(F16Bits(0x3c00).to_f32(), 1.0);
        assert_eq!(F16Bits(0xc000).to_f32(), -2.0);
        assert_eq!(F16Bits(0x7bff).to_f32(), 65504.0);
        assert_eq!(F16Bits(0x0001).to_f32(), 2.0f32.powi(-24));
        assert!(F16Bits(0x7c00).to_f32().is_infinite());
        assert!(F16Bits(0x7e00).to_f32().is_nan());
    }

    #[test]
    fn sizes_reads_and_tests() {
        let halves = [F16Bits(0x3c00), F16Bits(0x7c00)];
        let s = Samples::F16(&halves);
        assert_eq!(s.count(), ElementCount(2));
        assert_eq!(s.byte_length(), ByteLength(4));
        assert_eq!(s.get(0), 1.0);
        assert!(!s.all(f32::is_finite));
        assert!(Samples::F32(&[1.0, -2.0]).all(f32::is_finite));
        assert_eq!(&*s.to_f32(), &[1.0, f32::INFINITY]);
    }
}
