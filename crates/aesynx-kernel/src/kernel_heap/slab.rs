use core::alloc::Layout;
use core::sync::atomic::Ordering;

use super::allocator::KernelHeapAllocator;
use super::free_list::zero_heap_bytes;
use super::layout::{
    KERNEL_HEAP_PAGE_SIZE, PAGE_FREE, PAGE_SLAB_BASE, SLAB_CLASSES, class_for_layout,
};
use super::stats::KernelHeapError;

impl KernelHeapAllocator {
    pub(super) fn allocate_slab_locked(&self, class: usize) -> Result<*mut u8, KernelHeapError> {
        let size = SLAB_CLASSES[class];
        let capacity = KERNEL_HEAP_PAGE_SIZE / size;
        let partial = self.partial_pages[class].load(Ordering::Relaxed);
        let page = if partial == 0 {
            self.find_free_page_locked()?
        } else {
            partial.trailing_zeros() as usize
        };
        if page >= self.total_pages.load(Ordering::Relaxed) {
            return Err(KernelHeapError::CorruptFreeList);
        }
        let state = self.page_state[page].load(Ordering::Relaxed);
        let live = self.page_live_blocks[page].load(Ordering::Relaxed);
        if (partial == 0 && (state != PAGE_FREE || live != 0))
            || (partial != 0 && (state != PAGE_SLAB_BASE + class || live == 0 || live >= capacity))
        {
            return Err(KernelHeapError::CorruptFreeList);
        }
        let slots = &self.slab_slots[page];
        slots.validate(capacity, live)?;
        let slot = slots.first_free(capacity)?;
        let ptr = self.ptr_for_offset(page * KERNEL_HEAP_PAGE_SIZE + slot * size);

        slots.set(slot, true);
        self.update_slab_page(class, page, live + 1, capacity);
        zero_heap_bytes(ptr, size);
        self.record_allocation(size);
        self.slab_allocations.fetch_add(1, Ordering::AcqRel);
        Ok(ptr)
    }

    pub(super) fn deallocate_slab_locked(
        &self,
        offset: usize,
        page: usize,
        state: usize,
        layout: Layout,
    ) -> Result<(), KernelHeapError> {
        let class = state - PAGE_SLAB_BASE;
        let Some(&size) = SLAB_CLASSES.get(class) else {
            return Err(KernelHeapError::CorruptFreeList);
        };
        if class_for_layout(layout.size(), layout.align()) != Some(class)
            || !offset.is_multiple_of(size)
        {
            return Err(KernelHeapError::InvalidFree);
        }

        let capacity = KERNEL_HEAP_PAGE_SIZE / size;
        let live = self.page_live_blocks[page].load(Ordering::Relaxed);
        let partial = self.partial_pages[class].load(Ordering::Relaxed);
        if live == 0 || ((partial & (1 << page) != 0) != (live < capacity)) {
            return Err(KernelHeapError::CorruptFreeList);
        }
        let slots = &self.slab_slots[page];
        slots.validate(capacity, live)?;
        let slot = (offset % KERNEL_HEAP_PAGE_SIZE) / size;
        if !slots.contains(slot) {
            self.double_free_detected.fetch_add(1, Ordering::AcqRel);
            return Err(KernelHeapError::DoubleFree);
        }

        zero_heap_bytes(self.ptr_for_offset(offset), size);
        slots.set(slot, false);
        self.update_slab_page(class, page, live - 1, capacity);
        self.record_free(size);
        Ok(())
    }

    fn update_slab_page(&self, class: usize, page: usize, live: usize, capacity: usize) {
        let partial = &self.partial_pages[class];
        let mask = 1u64 << page;
        let old = partial.load(Ordering::Relaxed);
        let new = if live == 0 || live == capacity {
            old & !mask
        } else {
            old | mask
        };
        partial.store(new, Ordering::Relaxed);
        self.page_live_blocks[page].store(live, Ordering::Relaxed);
        let state = if live == 0 {
            PAGE_FREE
        } else {
            PAGE_SLAB_BASE + class
        };
        self.page_state[page].store(state, Ordering::Relaxed);
    }
}
