use core::alloc::Layout;
use core::sync::atomic::{AtomicBool, AtomicPtr, AtomicU64, AtomicUsize, Ordering};

#[cfg(feature = "smp")]
compile_error!(
    "KERNEL_HEAP uses single-core static backing storage; move heap storage to \
     explicit interior mutability or per-core ownership before enabling smp"
);

use super::backing::kernel_heap_start;
use super::free_list::{SlabSlots, zero_heap_bytes};
use super::layout::{
    KERNEL_HEAP_BYTES, KERNEL_HEAP_PAGE_SIZE, KERNEL_HEAP_PAGES, PAGE_FREE, PAGE_LARGE_HEAD,
    PAGE_LARGE_TAIL, PAGE_SLAB_BASE, SLAB_CLASS_COUNT, class_for_layout, page_count_for_len,
    pages_for_size,
};
use super::stats::{KernelHeapError, KernelHeapStats};

const HEAP_UNINITIALIZED: usize = 0;
const HEAP_INITIALIZING: usize = 1;
const HEAP_INITIALIZED: usize = 2;

pub struct KernelHeapAllocator {
    pub(super) start: AtomicPtr<u8>,
    pub(super) total_pages: AtomicUsize,
    pub(super) state: AtomicUsize,
    pub(super) locked: AtomicBool,
    pub(super) partial_pages: [AtomicU64; SLAB_CLASS_COUNT],
    pub(super) page_state: [AtomicUsize; KERNEL_HEAP_PAGES],
    pub(super) run_pages: [AtomicUsize; KERNEL_HEAP_PAGES],
    pub(super) page_live_blocks: [AtomicUsize; KERNEL_HEAP_PAGES],
    pub(super) slab_slots: [SlabSlots; KERNEL_HEAP_PAGES],
    pub(super) allocated_bytes: AtomicUsize,
    pub(super) peak_allocated_bytes: AtomicUsize,
    pub(super) slab_allocations: AtomicUsize,
    pub(super) page_allocations: AtomicUsize,
    pub(super) frees: AtomicUsize,
    pub(super) double_free_detected: AtomicUsize,
    pub(super) invalid_free_detected: AtomicUsize,
    pub(super) accounting_overflow_detected: AtomicUsize,
    pub(super) corrupt_free_list_detected: AtomicUsize,
}

impl KernelHeapAllocator {
    pub const fn new() -> Self {
        Self {
            start: AtomicPtr::new(core::ptr::null_mut()),
            total_pages: AtomicUsize::new(0),
            state: AtomicUsize::new(HEAP_UNINITIALIZED),
            locked: AtomicBool::new(false),
            partial_pages: [const { AtomicU64::new(0) }; SLAB_CLASS_COUNT],
            page_state: [const { AtomicUsize::new(PAGE_FREE) }; KERNEL_HEAP_PAGES],
            run_pages: [const { AtomicUsize::new(0) }; KERNEL_HEAP_PAGES],
            page_live_blocks: [const { AtomicUsize::new(0) }; KERNEL_HEAP_PAGES],
            slab_slots: [const { SlabSlots::new() }; KERNEL_HEAP_PAGES],
            allocated_bytes: AtomicUsize::new(0),
            peak_allocated_bytes: AtomicUsize::new(0),
            slab_allocations: AtomicUsize::new(0),
            page_allocations: AtomicUsize::new(0),
            frees: AtomicUsize::new(0),
            double_free_detected: AtomicUsize::new(0),
            invalid_free_detected: AtomicUsize::new(0),
            accounting_overflow_detected: AtomicUsize::new(0),
            corrupt_free_list_detected: AtomicUsize::new(0),
        }
    }

    pub fn init(&self) -> Result<(), KernelHeapError> {
        self.init_with_bounds(kernel_heap_start(), KERNEL_HEAP_BYTES)
    }

    pub(super) fn init_with_bounds(
        &self,
        start: *mut u8,
        len: usize,
    ) -> Result<(), KernelHeapError> {
        if self
            .state
            .compare_exchange(
                HEAP_UNINITIALIZED,
                HEAP_INITIALIZING,
                Ordering::AcqRel,
                Ordering::Acquire,
            )
            .is_err()
        {
            return Err(KernelHeapError::AlreadyInitialized);
        }

        if start.is_null() || !start.addr().is_multiple_of(KERNEL_HEAP_PAGE_SIZE) {
            self.state.store(HEAP_UNINITIALIZED, Ordering::Release);
            return Err(KernelHeapError::InvalidLayout);
        }
        let total_pages = page_count_for_len(len);
        if total_pages == 0 || total_pages > KERNEL_HEAP_PAGES {
            self.state.store(HEAP_UNINITIALIZED, Ordering::Release);
            return Err(KernelHeapError::InvalidLayout);
        }
        if start
            .addr()
            .checked_add(total_pages * KERNEL_HEAP_PAGE_SIZE)
            .is_none()
        {
            self.state.store(HEAP_UNINITIALIZED, Ordering::Release);
            return Err(KernelHeapError::InvalidLayout);
        }

        self.start.store(start, Ordering::Release);
        self.total_pages.store(total_pages, Ordering::Release);
        self.reset_metadata();
        self.state.store(HEAP_INITIALIZED, Ordering::Release);
        Ok(())
    }

    #[cfg(test)]
    pub fn allocated_bytes(&self) -> Result<usize, KernelHeapError> {
        if self.state.load(Ordering::Acquire) != HEAP_INITIALIZED {
            return Err(KernelHeapError::NotInitialized);
        }
        Ok(self.allocated_bytes.load(Ordering::Acquire))
    }

    pub fn stats(&self) -> Result<KernelHeapStats, KernelHeapError> {
        if self.state.load(Ordering::Acquire) != HEAP_INITIALIZED {
            return Err(KernelHeapError::NotInitialized);
        }
        Ok(KernelHeapStats {
            heap_bytes: self.total_pages.load(Ordering::Acquire) * KERNEL_HEAP_PAGE_SIZE,
            allocated_bytes: self.allocated_bytes.load(Ordering::Acquire),
            peak_allocated_bytes: self.peak_allocated_bytes.load(Ordering::Acquire),
            slab_allocations: self.slab_allocations.load(Ordering::Acquire),
            page_allocations: self.page_allocations.load(Ordering::Acquire),
            frees: self.frees.load(Ordering::Acquire),
            double_free_detected: self.double_free_detected.load(Ordering::Acquire) != 0,
            invalid_free_detected: self.invalid_free_detected.load(Ordering::Acquire) != 0,
            accounting_overflow_detected: self.accounting_overflow_detected.load(Ordering::Acquire)
                != 0,
            corrupt_free_list_detected: self.corrupt_free_list_detected.load(Ordering::Acquire)
                != 0,
        })
    }

    pub fn allocate_checked(&self, layout: Layout) -> Result<*mut u8, KernelHeapError> {
        if self.state.load(Ordering::Acquire) != HEAP_INITIALIZED {
            return Err(KernelHeapError::NotInitialized);
        }
        if layout.align() > KERNEL_HEAP_PAGE_SIZE {
            return Err(KernelHeapError::InvalidLayout);
        }

        let _guard = self.lock()?;
        if let Some(class) = class_for_layout(layout.size(), layout.align()) {
            let result = self.allocate_slab_locked(class);
            if matches!(result, Err(KernelHeapError::CorruptFreeList)) {
                self.corrupt_free_list_detected
                    .fetch_add(1, Ordering::AcqRel);
            }
            result
        } else {
            self.allocate_pages_locked(layout)
        }
    }

    pub fn deallocate_checked(&self, ptr: *mut u8, layout: Layout) -> Result<(), KernelHeapError> {
        let result = self.deallocate_checked_inner(ptr, layout);
        match result {
            Err(KernelHeapError::InvalidFree) => {
                self.invalid_free_detected.fetch_add(1, Ordering::AcqRel);
            }
            Err(KernelHeapError::CorruptFreeList) => {
                self.corrupt_free_list_detected
                    .fetch_add(1, Ordering::AcqRel);
            }
            _ => {}
        }
        result
    }

    #[cfg(test)]
    pub(crate) fn force_lock_for_test(&self, locked: bool) {
        self.locked.store(locked, Ordering::Release);
    }

    fn deallocate_checked_inner(
        &self,
        ptr: *mut u8,
        layout: Layout,
    ) -> Result<(), KernelHeapError> {
        if self.state.load(Ordering::Acquire) != HEAP_INITIALIZED {
            return Err(KernelHeapError::NotInitialized);
        }
        if ptr.is_null() {
            return Err(KernelHeapError::InvalidFree);
        }

        let _guard = self.lock()?;
        let offset = self.offset_for_ptr(ptr.addr())?;
        let page = offset / KERNEL_HEAP_PAGE_SIZE;
        let state = self.page_state[page].load(Ordering::Acquire);
        if state == PAGE_FREE {
            self.double_free_detected.fetch_add(1, Ordering::AcqRel);
            return Err(KernelHeapError::DoubleFree);
        }
        if state >= PAGE_SLAB_BASE {
            self.deallocate_slab_locked(offset, page, state, layout)
        } else {
            self.deallocate_pages_locked(offset, page, state, layout)
        }
    }

    fn allocate_pages_locked(&self, layout: Layout) -> Result<*mut u8, KernelHeapError> {
        let pages = pages_for_size(layout.size()).ok_or(KernelHeapError::InvalidLayout)?;
        let start_page = self.find_free_run_locked(pages)?;
        self.page_state[start_page].store(PAGE_LARGE_HEAD, Ordering::Release);
        self.run_pages[start_page].store(pages, Ordering::Release);
        let mut page = start_page + 1;
        while page < start_page + pages {
            self.page_state[page].store(PAGE_LARGE_TAIL, Ordering::Release);
            page += 1;
        }
        let ptr = self.ptr_for_offset(start_page * KERNEL_HEAP_PAGE_SIZE);
        zero_heap_bytes(ptr, pages * KERNEL_HEAP_PAGE_SIZE);
        self.record_allocation(pages * KERNEL_HEAP_PAGE_SIZE);
        self.page_allocations.fetch_add(1, Ordering::AcqRel);
        Ok(ptr)
    }

    fn deallocate_pages_locked(
        &self,
        offset: usize,
        page: usize,
        state: usize,
        layout: Layout,
    ) -> Result<(), KernelHeapError> {
        if state != PAGE_LARGE_HEAD || !offset.is_multiple_of(KERNEL_HEAP_PAGE_SIZE) {
            return Err(KernelHeapError::InvalidFree);
        }
        let pages = self.run_pages[page].load(Ordering::Acquire);
        let total = self.total_pages.load(Ordering::Acquire);
        if pages == 0 || page >= total || pages > total - page {
            return Err(KernelHeapError::InvalidFree);
        }
        if layout.align() > KERNEL_HEAP_PAGE_SIZE
            || class_for_layout(layout.size(), layout.align()).is_some()
            || pages_for_size(layout.size()) != Some(pages)
            || self.page_state[page + 1..page + pages]
                .iter()
                .any(|entry| entry.load(Ordering::Acquire) != PAGE_LARGE_TAIL)
        {
            return Err(KernelHeapError::InvalidFree);
        }

        zero_heap_bytes(
            self.ptr_for_offset(page * KERNEL_HEAP_PAGE_SIZE),
            pages * KERNEL_HEAP_PAGE_SIZE,
        );
        let mut cursor = page;
        while cursor < page + pages {
            self.page_state[cursor].store(PAGE_FREE, Ordering::Release);
            self.run_pages[cursor].store(0, Ordering::Release);
            self.page_live_blocks[cursor].store(0, Ordering::Release);
            cursor += 1;
        }
        self.record_free(pages * KERNEL_HEAP_PAGE_SIZE);
        Ok(())
    }
}
