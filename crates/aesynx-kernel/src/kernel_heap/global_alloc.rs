use core::alloc::{GlobalAlloc, Layout};

#[cfg(all(target_arch = "x86_64", target_os = "none"))]
use aesynx_arch::ArchCpu;

use super::allocator::KernelHeapAllocator;
use super::stats::KernelHeapError;

// SAFETY: `KernelHeapAllocator` serializes metadata mutation with a private
// IRQ-masking metadata lock, hands out nonoverlapping blocks from a private
// page-aligned static heap, and reconstructs the allocation class from the
// `Layout` supplied by `GlobalAlloc::dealloc`.
unsafe impl GlobalAlloc for KernelHeapAllocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        match global_allocation(self.allocate_checked(layout)) {
            Ok(ptr) => ptr,
            Err(error) => fail_stop_heap_corruption(error),
        }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        if let Err(
            error @ (KernelHeapError::CorruptFreeList
            | KernelHeapError::DoubleFree
            | KernelHeapError::InvalidFree
            | KernelHeapError::ReentrantLock),
        ) = self.deallocate_checked(ptr, layout)
        {
            fail_stop_heap_corruption(error);
        }
    }
}

// GlobalAlloc has only a null return for recoverable allocation failures.
// Keep metadata corruption distinct so callers cannot retry on a damaged heap.
fn global_allocation(result: Result<*mut u8, KernelHeapError>) -> Result<*mut u8, KernelHeapError> {
    match result {
        Ok(ptr) => Ok(ptr),
        Err(KernelHeapError::CorruptFreeList) => Err(KernelHeapError::CorruptFreeList),
        Err(_) => Ok(core::ptr::null_mut()),
    }
}

fn fail_stop_heap_corruption(error: KernelHeapError) -> ! {
    #[cfg(all(target_arch = "x86_64", target_os = "none"))]
    {
        aesynx_arch_x86_64::serial_println!("heap corruption detected error={:?}", error);
        aesynx_arch_x86_64::X86_64::halt_forever()
    }

    #[cfg(not(all(target_arch = "x86_64", target_os = "none")))]
    {
        let _ = error;
        loop {
            core::hint::spin_loop();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn allocation_corruption_is_fatal_not_an_oom() {
        let mut byte = 0u8;
        let ptr = core::ptr::from_mut(&mut byte);
        assert_eq!(global_allocation(Ok(ptr)), Ok(ptr));
        for error in [
            KernelHeapError::OutOfMemory,
            KernelHeapError::NotInitialized,
            KernelHeapError::InvalidLayout,
            KernelHeapError::ReentrantLock,
        ] {
            assert_eq!(global_allocation(Err(error)), Ok(core::ptr::null_mut()));
        }
        assert_eq!(
            global_allocation(Err(KernelHeapError::CorruptFreeList)),
            Err(KernelHeapError::CorruptFreeList)
        );
    }
}
