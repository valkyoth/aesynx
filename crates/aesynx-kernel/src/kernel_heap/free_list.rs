use core::sync::atomic::{AtomicU64, Ordering};

use super::layout::{KERNEL_HEAP_PAGE_SIZE, KERNEL_HEAP_PAGES, SLAB_CLASSES};
use super::stats::KernelHeapError;

const BITS: usize = u64::BITS as usize;
const WORDS: usize = (KERNEL_HEAP_PAGE_SIZE / SLAB_CLASSES[0]).div_ceil(BITS);
const _: () = assert!(KERNEL_HEAP_PAGES <= BITS);
const _: () = assert!(SLAB_CLASSES[0] * WORDS * BITS == KERNEL_HEAP_PAGE_SIZE);

// One bit per live slot, never a link stored in memory returned to the caller.
// All bitmap operations run under the same IRQ-masking lock as page_state.
pub(super) struct SlabSlots([AtomicU64; WORDS]);

impl SlabSlots {
    pub(super) const fn new() -> Self {
        Self([const { AtomicU64::new(0) }; WORDS])
    }

    pub(super) fn validate(&self, capacity: usize, live: usize) -> Result<(), KernelHeapError> {
        let mut occupied = 0;
        for (index, word) in self.0.iter().enumerate() {
            let bits = word.load(Ordering::Relaxed);
            let valid = capacity.saturating_sub(index * BITS);
            if valid < BITS && bits >> valid != 0 {
                return Err(KernelHeapError::CorruptFreeList);
            }
            occupied += bits.count_ones() as usize;
        }
        if occupied != live {
            return Err(KernelHeapError::CorruptFreeList);
        }
        Ok(())
    }

    pub(super) fn first_free(&self, capacity: usize) -> Result<usize, KernelHeapError> {
        for (index, word) in self.0.iter().enumerate() {
            let bit = word.load(Ordering::Relaxed).trailing_ones() as usize;
            let slot = index * BITS + bit;
            if bit < BITS && slot < capacity {
                return Ok(slot);
            }
        }
        Err(KernelHeapError::CorruptFreeList)
    }

    pub(super) fn contains(&self, slot: usize) -> bool {
        self.0[slot / BITS].load(Ordering::Relaxed) & (1 << (slot % BITS)) != 0
    }

    pub(super) fn set(&self, slot: usize, live: bool) {
        let word = &self.0[slot / BITS];
        let old = word.load(Ordering::Relaxed);
        let mask = 1 << (slot % BITS);
        word.store(
            if live { old | mask } else { old & !mask },
            Ordering::Relaxed,
        );
    }
}

pub(super) fn zero_heap_bytes(ptr: *mut u8, len: usize) {
    // SAFETY: Callers pass validated heap blocks or page runs while holding the
    // allocator metadata lock, so no other live allocation may access this
    // range during allocator-owned zeroing.
    unsafe {
        core::ptr::write_bytes(ptr, 0, len);
    }
}

#[cfg(test)]
mod tests {
    use super::{KernelHeapError, SlabSlots};

    #[test]
    fn padding_bits_and_inconsistent_occupancy_are_never_valid() {
        let slots = SlabSlots::new();
        slots.set(1, true);
        assert_eq!(slots.validate(2, 1), Ok(()));
        assert_eq!(slots.validate(2, 0), Err(KernelHeapError::CorruptFreeList));
        slots.set(2, true);
        assert_eq!(slots.validate(2, 2), Err(KernelHeapError::CorruptFreeList));
        slots.set(2, false);
        slots.set(255, true);
        assert_eq!(slots.validate(2, 2), Err(KernelHeapError::CorruptFreeList));
        assert_eq!(slots.validate(256, 2), Ok(()));
    }
}
