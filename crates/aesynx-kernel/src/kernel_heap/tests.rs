use core::alloc::Layout;
use core::sync::atomic::Ordering;

mod slab;
use super::test_support;
use super::{KERNEL_HEAP_PAGE_SIZE, KernelHeapAllocator, KernelHeapError};

#[repr(align(4096))]
struct TestHeap([u8; KERNEL_HEAP_PAGE_SIZE * 8]);

impl TestHeap {
    const fn new(byte: u8) -> Self {
        Self([byte; KERNEL_HEAP_PAGE_SIZE * 8])
    }

    // The caller owns the backing array in place for the whole test.
    fn init_allocator(&mut self) -> Result<KernelHeapAllocator, KernelHeapError> {
        let allocator = KernelHeapAllocator::new();
        let len = self.0.len();
        allocator.init_with_bounds(self.0.as_mut_ptr(), len)?;
        Ok(allocator)
    }
}

#[test]
fn allocation_rejects_before_initialization() -> Result<(), KernelHeapError> {
    let allocator = KernelHeapAllocator::new();
    let layout = Layout::from_size_align(8, 8).map_err(|_error| KernelHeapError::InvalidLayout)?;

    assert_eq!(
        allocator.allocate_checked(layout),
        Err(KernelHeapError::NotInitialized)
    );
    assert_eq!(
        allocator.allocated_bytes(),
        Err(KernelHeapError::NotInitialized)
    );
    Ok(())
}

#[test]
fn allocation_rejects_reentrant_heap_lock_without_spinning() -> Result<(), KernelHeapError> {
    let mut heap = TestHeap::new(0);
    let allocator = heap.init_allocator()?;
    let layout = Layout::from_size_align(8, 8).map_err(|_error| KernelHeapError::InvalidLayout)?;

    allocator.force_lock_for_test(true);
    assert_eq!(
        allocator.allocate_checked(layout),
        Err(KernelHeapError::ReentrantLock)
    );
    allocator.force_lock_for_test(false);
    assert_eq!(allocator.allocated_bytes()?, 0);
    Ok(())
}

#[test]
fn slab_allocations_are_reused_after_free() -> Result<(), KernelHeapError> {
    let mut heap = TestHeap::new(0);
    let allocator = heap.init_allocator()?;
    let layout =
        Layout::from_size_align(64, 64).map_err(|_error| KernelHeapError::InvalidLayout)?;

    let first = allocator.allocate_checked(layout)?;
    assert_eq!((first as usize) & 63, 0);
    allocator.deallocate_checked(first, layout)?;
    let second = allocator.allocate_checked(layout)?;

    assert_eq!(first, second);
    allocator.deallocate_checked(second, layout)?;
    assert_eq!(allocator.allocated_bytes()?, 0);
    Ok(())
}

#[test]
fn large_allocations_use_page_runs_and_free_them() -> Result<(), KernelHeapError> {
    let mut heap = TestHeap::new(0);
    let allocator = heap.init_allocator()?;
    let layout = Layout::from_size_align((KERNEL_HEAP_PAGE_SIZE * 2) + 1, KERNEL_HEAP_PAGE_SIZE)
        .map_err(|_error| KernelHeapError::InvalidLayout)?;

    let first = allocator.allocate_checked(layout)?;
    assert_eq!((first as usize) & (KERNEL_HEAP_PAGE_SIZE - 1), 0);
    allocator.deallocate_checked(first, layout)?;
    let second = allocator.allocate_checked(layout)?;

    assert_eq!(first, second);
    allocator.deallocate_checked(second, layout)?;
    assert_eq!(allocator.allocated_bytes()?, 0);
    Ok(())
}

#[test]
fn large_free_rejects_wrong_layout_without_releasing_run() -> Result<(), KernelHeapError> {
    let mut heap = TestHeap::new(0);
    let allocator = heap.init_allocator()?;
    let layout = Layout::from_size_align((KERNEL_HEAP_PAGE_SIZE * 2) + 1, KERNEL_HEAP_PAGE_SIZE)
        .map_err(|_error| KernelHeapError::InvalidLayout)?;
    let wrong = Layout::from_size_align(KERNEL_HEAP_PAGE_SIZE, KERNEL_HEAP_PAGE_SIZE)
        .map_err(|_error| KernelHeapError::InvalidLayout)?;

    let ptr = allocator.allocate_checked(layout)?;
    assert_eq!(
        allocator.deallocate_checked(ptr, wrong),
        Err(KernelHeapError::InvalidFree)
    );
    assert!(allocator.stats()?.invalid_free_detected);
    assert_ne!(allocator.allocated_bytes()?, 0);
    allocator.deallocate_checked(ptr, layout)?;
    assert_eq!(allocator.allocated_bytes()?, 0);
    Ok(())
}

#[test]
fn single_page_run_cannot_be_freed_as_a_small_slab() -> Result<(), KernelHeapError> {
    let mut heap = TestHeap::new(0);
    let allocator = heap.init_allocator()?;
    let page = Layout::from_size_align(1, KERNEL_HEAP_PAGE_SIZE)
        .map_err(|_| KernelHeapError::InvalidLayout)?;
    let ptr = allocator.allocate_checked(page)?;
    assert_eq!(
        allocator.deallocate_checked(ptr, Layout::new::<u8>()),
        Err(KernelHeapError::InvalidFree)
    );
    assert_eq!(allocator.allocated_bytes()?, KERNEL_HEAP_PAGE_SIZE);
    allocator.deallocate_checked(ptr, page)
}

#[test]
fn page_run_checks_length_and_tail_before_changing_state() -> Result<(), KernelHeapError> {
    let mut heap = TestHeap::new(0);
    let allocator = heap.init_allocator()?;
    let layout = Layout::new::<[u8; KERNEL_HEAP_PAGE_SIZE * 3]>();
    let ptr = allocator.allocate_checked(layout)?;
    let tail = &allocator.page_state[2];
    let saved = tail.swap(super::layout::PAGE_FREE, Ordering::Relaxed);
    assert_eq!(
        allocator.deallocate_checked(ptr, layout),
        Err(KernelHeapError::InvalidFree)
    );
    tail.store(saved, Ordering::Relaxed);
    let run = &allocator.run_pages[0];
    let pages = run.swap(usize::MAX, Ordering::Relaxed);
    assert_eq!(
        allocator.deallocate_checked(ptr, layout),
        Err(KernelHeapError::InvalidFree)
    );
    run.store(pages, Ordering::Relaxed);
    assert_eq!(allocator.allocated_bytes()?, layout.size());
    allocator.deallocate_checked(ptr, layout)
}

#[test]
fn invalid_slab_free_is_reported_without_releasing_block() -> Result<(), KernelHeapError> {
    let mut heap = TestHeap::new(0);
    let allocator = heap.init_allocator()?;
    let layout =
        Layout::from_size_align(128, 64).map_err(|_error| KernelHeapError::InvalidLayout)?;
    let wrong = Layout::from_size_align(64, 64).map_err(|_error| KernelHeapError::InvalidLayout)?;

    let ptr = allocator.allocate_checked(layout)?;
    assert_eq!(
        allocator.deallocate_checked(ptr, wrong),
        Err(KernelHeapError::InvalidFree)
    );
    assert!(allocator.stats()?.invalid_free_detected);
    assert_ne!(allocator.allocated_bytes()?, 0);

    allocator.deallocate_checked(ptr, layout)?;
    assert_eq!(allocator.allocated_bytes()?, 0);
    Ok(())
}

#[test]
fn double_free_is_reported_without_reallocating_block() -> Result<(), KernelHeapError> {
    let mut heap = TestHeap::new(0);
    let allocator = heap.init_allocator()?;
    let layout =
        Layout::from_size_align(32, 16).map_err(|_error| KernelHeapError::InvalidLayout)?;

    let ptr = allocator.allocate_checked(layout)?;
    allocator.deallocate_checked(ptr, layout)?;
    assert_eq!(
        allocator.deallocate_checked(ptr, layout),
        Err(KernelHeapError::DoubleFree)
    );
    assert!(allocator.stats()?.double_free_detected);
    Ok(())
}

#[test]
fn heap_accounting_underflow_is_visible_without_saturating() -> Result<(), KernelHeapError> {
    let mut heap = TestHeap::new(0);
    let allocator = heap.init_allocator()?;

    allocator.record_free(16);

    assert_eq!(allocator.allocated_bytes()?, 0);
    assert!(allocator.stats()?.invalid_free_detected);
    Ok(())
}

#[test]
fn heap_accounting_overflow_is_visible_without_panic() -> Result<(), KernelHeapError> {
    let mut heap = TestHeap::new(0);
    let allocator = heap.init_allocator()?;

    allocator
        .allocated_bytes
        .store(usize::MAX - 1, Ordering::Release);
    allocator.record_allocation(16);

    assert_eq!(allocator.allocated_bytes()?, usize::MAX - 1);
    assert!(allocator.stats()?.accounting_overflow_detected);
    assert!(!allocator.stats()?.corrupt_free_list_detected);
    Ok(())
}

#[test]
fn slab_memory_is_zeroed_before_reuse() -> Result<(), KernelHeapError> {
    let mut heap = TestHeap::new(0);
    let allocator = heap.init_allocator()?;
    let layout =
        Layout::from_size_align(64, 64).map_err(|_error| KernelHeapError::InvalidLayout)?;

    let first = allocator.allocate_checked(layout)?;
    test_support::fill_allocation(first, layout.size(), 0xa5)?;
    allocator.deallocate_checked(first, layout)?;
    let second = allocator.allocate_checked(layout)?;
    assert_eq!(first, second);

    assert!(test_support::allocation_is_zero(second, layout.size())?);

    allocator.deallocate_checked(second, layout)?;
    Ok(())
}

#[test]
fn page_run_memory_is_zeroed_before_reuse() -> Result<(), KernelHeapError> {
    let mut heap = TestHeap::new(0);
    let allocator = heap.init_allocator()?;
    let layout = Layout::from_size_align(KERNEL_HEAP_PAGE_SIZE + 17, KERNEL_HEAP_PAGE_SIZE)
        .map_err(|_error| KernelHeapError::InvalidLayout)?;
    let run_bytes = KERNEL_HEAP_PAGE_SIZE * 2;

    let first = allocator.allocate_checked(layout)?;
    test_support::fill_allocation(first, run_bytes, 0xa5)?;
    allocator.deallocate_checked(first, layout)?;
    let second = allocator.allocate_checked(layout)?;
    assert_eq!(first, second);

    assert!(test_support::allocation_is_zero(second, run_bytes)?);

    allocator.deallocate_checked(second, layout)?;
    Ok(())
}

#[test]
fn page_run_memory_is_zeroed_on_first_allocation() -> Result<(), KernelHeapError> {
    let mut heap = TestHeap::new(0xa5);
    let allocator = heap.init_allocator()?;
    let layout = Layout::from_size_align(KERNEL_HEAP_PAGE_SIZE + 17, KERNEL_HEAP_PAGE_SIZE)
        .map_err(|_error| KernelHeapError::InvalidLayout)?;
    let run_bytes = KERNEL_HEAP_PAGE_SIZE * 2;

    let ptr = allocator.allocate_checked(layout)?;
    assert!(test_support::allocation_is_zero(ptr, run_bytes)?);

    allocator.deallocate_checked(ptr, layout)?;
    Ok(())
}

#[test]
fn stats_track_allocations_frees_and_peak() -> Result<(), KernelHeapError> {
    let mut heap = TestHeap::new(0);
    let allocator = heap.init_allocator()?;
    let slab = Layout::from_size_align(128, 32).map_err(|_error| KernelHeapError::InvalidLayout)?;
    let large = Layout::from_size_align(KERNEL_HEAP_PAGE_SIZE + 1, KERNEL_HEAP_PAGE_SIZE)
        .map_err(|_error| KernelHeapError::InvalidLayout)?;

    let slab_ptr = allocator.allocate_checked(slab)?;
    let large_ptr = allocator.allocate_checked(large)?;
    let peak = allocator.stats()?.peak_allocated_bytes;
    allocator.deallocate_checked(large_ptr, large)?;
    allocator.deallocate_checked(slab_ptr, slab)?;
    let stats = allocator.stats()?;

    assert_eq!(stats.allocated_bytes, 0);
    assert!(peak >= KERNEL_HEAP_PAGE_SIZE * 2);
    assert_eq!(stats.slab_allocations, 1);
    assert_eq!(stats.page_allocations, 1);
    assert_eq!(stats.frees, 2);
    assert!(!stats.accounting_overflow_detected);
    assert!(!stats.corrupt_free_list_detected);
    Ok(())
}

#[test]
fn oversized_allocation_fails_without_advancing_stats() -> Result<(), KernelHeapError> {
    let mut heap = TestHeap::new(0);
    let allocator = heap.init_allocator()?;
    let layout = Layout::from_size_align(KERNEL_HEAP_PAGE_SIZE * 16, KERNEL_HEAP_PAGE_SIZE)
        .map_err(|_error| KernelHeapError::InvalidLayout)?;
    let before = allocator.stats()?;

    assert_eq!(
        allocator.allocate_checked(layout),
        Err(KernelHeapError::OutOfMemory)
    );
    let after = allocator.stats()?;
    assert_eq!(before.allocated_bytes, after.allocated_bytes);
    assert_eq!(before.peak_allocated_bytes, after.peak_allocated_bytes);
    Ok(())
}

#[test]
fn allocator_init_is_one_shot() -> Result<(), KernelHeapError> {
    let allocator = KernelHeapAllocator::new();
    let mut heap = TestHeap::new(0);
    let len = heap.0.len();
    let start = heap.0.as_mut_ptr();
    for invalid in [core::ptr::null_mut(), start.wrapping_add(1)] {
        assert_eq!(
            allocator.init_with_bounds(invalid, len),
            Err(KernelHeapError::InvalidLayout)
        );
    }
    allocator.init_with_bounds(start, len)?;
    assert_eq!(
        allocator.init_with_bounds(start, len),
        Err(KernelHeapError::AlreadyInitialized)
    );
    Ok(())
}
