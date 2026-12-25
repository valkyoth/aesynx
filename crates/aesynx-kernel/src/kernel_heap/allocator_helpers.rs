use core::sync::atomic::Ordering;

use super::allocator::KernelHeapAllocator;
use super::layout::{KERNEL_HEAP_PAGE_SIZE, KERNEL_HEAP_PAGES, PAGE_FREE};
use super::lock::HeapLockGuard;
use super::stats::KernelHeapError;

impl KernelHeapAllocator {
    pub(super) fn reset_metadata(&self) {
        // Slot maps and partial-page sets start empty in new(). Initialization
        // is one-shot and an unsuccessful attempt cannot publish allocations.
        let mut page = 0usize;
        while page < KERNEL_HEAP_PAGES {
            self.page_state[page].store(PAGE_FREE, Ordering::Release);
            self.run_pages[page].store(0, Ordering::Release);
            self.page_live_blocks[page].store(0, Ordering::Release);
            page += 1;
        }
        self.allocated_bytes.store(0, Ordering::Release);
        self.peak_allocated_bytes.store(0, Ordering::Release);
        self.slab_allocations.store(0, Ordering::Release);
        self.page_allocations.store(0, Ordering::Release);
        self.frees.store(0, Ordering::Release);
        self.double_free_detected.store(0, Ordering::Release);
        self.invalid_free_detected.store(0, Ordering::Release);
        self.accounting_overflow_detected
            .store(0, Ordering::Release);
        self.corrupt_free_list_detected.store(0, Ordering::Release);
    }

    pub(super) fn find_free_page_locked(&self) -> Result<usize, KernelHeapError> {
        let total_pages = self.total_pages.load(Ordering::Acquire);
        let mut page = 0usize;
        while page < total_pages {
            if self.page_state[page].load(Ordering::Acquire) == PAGE_FREE {
                return Ok(page);
            }
            page += 1;
        }
        Err(KernelHeapError::OutOfMemory)
    }

    pub(super) fn find_free_run_locked(&self, pages: usize) -> Result<usize, KernelHeapError> {
        if pages == 0 {
            return Err(KernelHeapError::InvalidLayout);
        }
        let total_pages = self.total_pages.load(Ordering::Acquire);
        if pages > total_pages {
            return Err(KernelHeapError::OutOfMemory);
        }
        let mut start = 0usize;
        while start + pages <= total_pages {
            let mut cursor = 0usize;
            while cursor < pages
                && self.page_state[start + cursor].load(Ordering::Acquire) == PAGE_FREE
            {
                cursor += 1;
            }
            if cursor == pages {
                return Ok(start);
            }
            start += cursor + 1;
        }
        Err(KernelHeapError::OutOfMemory)
    }

    pub(super) fn offset_for_ptr(&self, ptr: usize) -> Result<usize, KernelHeapError> {
        let start = self.start.load(Ordering::Acquire).addr();
        let total_bytes = self.total_pages.load(Ordering::Acquire) * KERNEL_HEAP_PAGE_SIZE;
        let Some(end) = start.checked_add(total_bytes) else {
            return Err(KernelHeapError::InvalidFree);
        };
        if ptr < start || ptr >= end {
            return Err(KernelHeapError::InvalidFree);
        }
        Ok(ptr - start)
    }

    pub(super) fn ptr_for_offset(&self, offset: usize) -> *mut u8 {
        self.start.load(Ordering::Acquire).wrapping_add(offset)
    }

    pub(super) fn record_allocation(&self, bytes: usize) {
        let mut current = self.allocated_bytes.load(Ordering::Acquire);
        let current = loop {
            let Some(next) = current.checked_add(bytes) else {
                self.accounting_overflow_detected
                    .fetch_add(1, Ordering::AcqRel);
                return;
            };
            match self.allocated_bytes.compare_exchange_weak(
                current,
                next,
                Ordering::AcqRel,
                Ordering::Acquire,
            ) {
                Ok(_) => break next,
                Err(actual) => current = actual,
            }
        };
        let mut peak = self.peak_allocated_bytes.load(Ordering::Acquire);
        while current > peak {
            match self.peak_allocated_bytes.compare_exchange(
                peak,
                current,
                Ordering::AcqRel,
                Ordering::Acquire,
            ) {
                Ok(_) => break,
                Err(actual) => peak = actual,
            }
        }
    }

    pub(super) fn record_free(&self, bytes: usize) {
        let mut current = self.allocated_bytes.load(Ordering::Acquire);
        loop {
            let Some(next) = current.checked_sub(bytes) else {
                self.invalid_free_detected.fetch_add(1, Ordering::AcqRel);
                return;
            };
            match self.allocated_bytes.compare_exchange_weak(
                current,
                next,
                Ordering::AcqRel,
                Ordering::Acquire,
            ) {
                Ok(_) => break,
                Err(actual) => current = actual,
            }
        }
        self.frees.fetch_add(1, Ordering::AcqRel);
    }

    pub(super) fn lock(&self) -> Result<HeapLockGuard<'_>, KernelHeapError> {
        HeapLockGuard::lock(&self.locked).map_err(KernelHeapError::from)
    }
}
