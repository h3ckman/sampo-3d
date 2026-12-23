// SPDX-License-Identifier: MPL-2.0
//! The host's Metal buffer, borrowed for one decode (h3ckman/sampo-3d#94). The GPU decoder binds
//! it in place through wgpu's raw-buffer import, and the CPU reads its contents in place; nothing
//! copies it. Apple platforms only: everywhere else the decoders take the host's numbers as a
//! slice ([`crate::Samples`]) and upload a copy.

use objc2::Message;
use objc2::rc::Retained;
use objc2::runtime::ProtocolObject;
use objc2_metal::{MTLBuffer, MTLDevice, MTLResource, MTLStorageMode};
use sampo3d_mesh::{ByteLength, ElementCount, F16Bits, SampleType, Samples};

use crate::FieldError;

/// Where the numbers start in a buffer, in bytes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ByteOffset(pub u64);

/// The host's Metal buffer, by reference.
#[derive(Clone, Copy)]
struct HostBuffer<'a>(&'a ProtocolObject<dyn MTLBuffer>);

// SAFETY: Metal's objects may be referenced from any thread. The decoder only reads the
// buffer's properties (its length, device and storage mode) and retains it for wgpu, never
// mutating it, and the borrow keeps it alive for 'a.
unsafe impl Send for HostBuffer<'_> {}
// SAFETY: as for Send.
unsafe impl Sync for HostBuffer<'_> {}

/// Numbers in the host's Metal buffer: `count` of `sample_type` from `offset`.
#[derive(Clone, Copy)]
pub struct MetalSamples<'a> {
    buffer: HostBuffer<'a>,
    offset: ByteOffset,
    samples: Samples<'a>,
}

impl std::fmt::Debug for MetalSamples<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MetalSamples")
            .field("length", &self.buffer.0.length())
            .field("offset", &self.offset)
            .field("samples", &self.samples.count())
            .finish()
    }
}

impl<'a> MetalSamples<'a> {
    /// `count` numbers of `sample_type` at `offset` in `buffer`, which must be CPU-readable
    /// (`MTLStorageModeShared`, as `makeBuffer(length:options: .storageModeShared)` makes it)
    /// and long enough; [`FieldError::HostBuffer`] says what doesn't fit.
    ///
    /// # Safety
    /// Nothing writes into those bytes, on the CPU or the GPU, while `'a` lasts: Sampo3D reads
    /// them in place.
    pub unsafe fn new(
        buffer: &'a ProtocolObject<dyn MTLBuffer>,
        offset: ByteOffset,
        sample_type: SampleType,
        count: ElementCount,
    ) -> Result<MetalSamples<'a>, FieldError> {
        let mode = buffer.storageMode();
        if mode != MTLStorageMode::Shared {
            return Err(FieldError::HostBuffer(format!(
                "the buffer's storage mode is {}, not shared, so the CPU can't read it",
                mode.0
            )));
        }
        if !offset.0.is_multiple_of(sample_type.size()) {
            return Err(FieldError::HostBuffer(format!(
                "offset {} isn't a multiple of a {sample_type:?} number's {} bytes",
                offset.0,
                sample_type.size()
            )));
        }
        let length = buffer.length() as u64;
        let bytes = (count.0 as u64)
            .checked_mul(sample_type.size())
            .and_then(|b| b.checked_add(offset.0));
        if bytes.is_none_or(|end| end > length) {
            return Err(FieldError::HostBuffer(format!(
                "{} {sample_type:?} numbers from byte {} need more than the buffer's {length} bytes",
                count.0, offset.0
            )));
        }
        let start = buffer
            .contents()
            .as_ptr()
            .cast::<u8>()
            .wrapping_add(offset.0 as usize);
        // SAFETY: shared storage puts the buffer's bytes at `contents()`, CPU-addressable, page
        // aligned, for `length` bytes; the range was checked to fit and the offset to align. The
        // borrow of `buffer` keeps them alive for 'a, and the caller promises no writes.
        let samples = unsafe {
            match sample_type {
                SampleType::F32 => {
                    Samples::F32(std::slice::from_raw_parts(start.cast::<f32>(), count.0))
                }
                SampleType::F16 => {
                    Samples::F16(std::slice::from_raw_parts(start.cast::<F16Bits>(), count.0))
                }
            }
        };
        Ok(MetalSamples {
            buffer: HostBuffer(buffer),
            offset,
            samples,
        })
    }

    /// The numbers, read in place through the buffer's contents.
    pub fn samples(&self) -> Samples<'a> {
        self.samples
    }

    /// Where they start in the buffer.
    pub fn offset(&self) -> ByteOffset {
        self.offset
    }

    /// How many bytes the GPU binds: the numbers, rounded up to whole 4 bytes as a storage
    /// binding must be. [`FieldError::HostBuffer`] when the rounding runs past the buffer.
    pub(crate) fn binding_length(&self) -> Result<ByteLength, FieldError> {
        let bytes = self.samples.byte_length().0.next_multiple_of(4);
        let length = self.buffer.0.length() as u64;
        if self.offset.0 + bytes > length {
            return Err(FieldError::HostBuffer(format!(
                "a GPU binding is whole 4 bytes, and {bytes} from byte {} run past the buffer's \
                 {length}",
                self.offset.0
            )));
        }
        Ok(ByteLength(bytes))
    }

    /// The buffer's device's registry ID, to match it against the decoder's.
    pub(crate) fn device_registry_id(&self) -> u64 {
        self.buffer.0.device().registryID()
    }

    /// The buffer's device's name, for errors.
    pub(crate) fn device_name(&self) -> String {
        self.buffer.0.device().name().to_string()
    }

    /// The buffer, retained, for wgpu to hold while it's bound.
    pub(crate) fn retained(&self) -> Retained<ProtocolObject<dyn MTLBuffer>> {
        self.buffer.0.retain()
    }
}
