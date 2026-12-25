use core::sync::atomic::{AtomicBool, Ordering};

const HIGH_HALF_START: u64 = 0xffff_8000_0000_0000;

pub(super) fn claim_bootinfo_normalization_once(claimed: &AtomicBool) -> bool {
    !claimed.swap(true, Ordering::AcqRel)
}

pub(super) const fn limine_response_revision_compatible(
    response_revision: u64,
    request_revision: u64,
) -> bool {
    response_revision >= request_revision
}

pub(super) const fn valid_handoff_virt(address: u64) -> bool {
    // All values from this boundary to u64::MAX are canonical in the
    // four-level x86_64 layout used at handoff.
    address >= HIGH_HALF_START
}

/// Only checks the shape of the consumed span. Limine must still supply
/// readable, live objects for the duration of early normalization.
pub(super) fn valid_handoff_array_ptr<T>(ptr: *const T, count: usize) -> bool {
    let Some(bytes) = size_of::<T>().checked_mul(count) else {
        return false;
    };
    bytes != 0
        && bytes <= isize::MAX as usize
        && ptr.is_aligned()
        && valid_handoff_virt(ptr.addr() as u64)
        && ptr.addr().checked_add(bytes - 1).is_some()
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
