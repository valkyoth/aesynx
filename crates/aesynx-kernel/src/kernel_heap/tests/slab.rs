use alloc::vec::Vec;
use core::alloc::Layout;
use core::sync::atomic::Ordering;

use super::super::layout::{KERNEL_HEAP_PAGES, PAGE_FREE, SLAB_CLASSES};
use super::{KERNEL_HEAP_PAGE_SIZE, KernelHeapError, TestHeap, test_support};

#[test]
fn every_class_fills_and_recycles_across_pages_without_duplicates() -> Result<(), KernelHeapError> {
    let mut heap = TestHeap::new(0x55);
    let len = heap.0.len();
    let allocator = heap.init_allocator()?;
    for (class, size) in SLAB_CLASSES.into_iter().enumerate() {
        let layout =
            Layout::from_size_align(size, size).map_err(|_| KernelHeapError::InvalidLayout)?;
        let per_page = KERNEL_HEAP_PAGE_SIZE / size;
        let mut blocks = Vec::new();
        // Fill two pages, exercising every bitmap word and the last usable
        // bit (including classes with fewer than 64 slots).
        for _ in 0..2 * per_page {
            let ptr = allocator.allocate_checked(layout)?;
            assert!(ptr.addr().is_multiple_of(size));
            assert!(!blocks.contains(&ptr));
            blocks.push(ptr);
        }
        let partial = &allocator.partial_pages[class];
        assert_eq!(partial.load(Ordering::Relaxed), 0);
        let first = blocks[per_page - 1];
        let second = blocks[2 * per_page - 1];
        allocator.deallocate_checked(second, layout)?;
        allocator.deallocate_checked(first, layout)?;
        assert_eq!(partial.load(Ordering::Relaxed), 3);
        assert_eq!(
            allocator.deallocate_checked(first, layout),
            Err(KernelHeapError::DoubleFree)
        );
        assert_eq!(allocator.allocated_bytes()?, (2 * per_page - 2) * size);
        assert_eq!(allocator.allocate_checked(layout)?, first);
        assert_eq!(allocator.allocate_checked(layout)?, second);
        for ptr in blocks.into_iter().rev() {
            allocator.deallocate_checked(ptr, layout)?;
        }
        assert_eq!(partial.load(Ordering::Relaxed), 0);
        assert_eq!(allocator.allocated_bytes()?, 0);
        assert_eq!(allocator.page_state[1].load(Ordering::Relaxed), PAGE_FREE);
    }
    let full = Layout::from_size_align(len, KERNEL_HEAP_PAGE_SIZE)
        .map_err(|_| KernelHeapError::InvalidLayout)?;
    let ptr = allocator.allocate_checked(full)?;
    assert_eq!(
        allocator.allocate_checked(Layout::new::<u8>()),
        Err(KernelHeapError::OutOfMemory)
    );
    allocator.deallocate_checked(ptr, full)?;
    assert!(!allocator.stats()?.corrupt_free_list_detected);
    Ok(())
}

#[test]
fn last_page_in_the_partial_bitmap_is_usable() -> Result<(), KernelHeapError> {
    let mut heap = super::super::layout::AlignedKernelHeap::ZERO;
    let allocator = super::KernelHeapAllocator::new();
    let len = heap.bytes.len();
    allocator.init_with_bounds(heap.bytes.as_mut_ptr(), len)?;
    let reserve = Layout::from_size_align(len - KERNEL_HEAP_PAGE_SIZE, KERNEL_HEAP_PAGE_SIZE)
        .map_err(|_| KernelHeapError::InvalidLayout)?;
    let run = allocator.allocate_checked(reserve)?;
    let small = Layout::new::<u8>();
    let ptr = allocator.allocate_checked(small)?;
    assert_eq!(
        allocator.partial_pages[0].load(Ordering::Relaxed),
        1 << (KERNEL_HEAP_PAGES - 1)
    );
    let other = allocator.allocate_checked(small)?;
    assert_ne!(ptr, other);
    allocator.deallocate_checked(other, small)?;
    allocator.deallocate_checked(ptr, small)?;
    allocator.deallocate_checked(run, reserve)?;
    assert_eq!(allocator.allocated_bytes()?, 0);
    Ok(())
}

#[test]
fn wrong_page_and_out_of_range_partial_bits_are_rejected() -> Result<(), KernelHeapError> {
    let mut heap = TestHeap::new(0);
    let allocator = heap.init_allocator()?;
    let layout = Layout::new::<u8>();
    let ptr = allocator.allocate_checked(layout)?;
    for page in [0, 1, 8, 63] {
        allocator.partial_pages[1].store(1 << page, Ordering::Relaxed);
        assert_eq!(
            allocator.allocate_checked(Layout::new::<[u8; 32]>()),
            Err(KernelHeapError::CorruptFreeList)
        );
        assert_eq!(allocator.allocated_bytes()?, 16);
        assert!(allocator.stats()?.corrupt_free_list_detected);
    }
    allocator.partial_pages[1].store(0, Ordering::Relaxed);
    allocator.deallocate_checked(ptr, layout)
}

#[test]
fn inconsistent_counts_and_fullness_fail_before_zeroing_or_freeing() -> Result<(), KernelHeapError>
{
    let mut heap = TestHeap::new(0);
    let allocator = heap.init_allocator()?;
    let layout = Layout::new::<[u8; 64]>();
    let ptr = allocator.allocate_checked(layout)?;
    test_support::fill_allocation(ptr, layout.size(), 0xab)?;
    for live in [0, 2, 64, usize::MAX] {
        allocator.page_live_blocks[0].store(live, Ordering::Relaxed);
        assert_eq!(
            allocator.deallocate_checked(ptr, layout),
            Err(KernelHeapError::CorruptFreeList)
        );
        assert_eq!(
            allocator.allocate_checked(layout),
            Err(KernelHeapError::CorruptFreeList)
        );
    }
    allocator.page_live_blocks[0].store(1, Ordering::Relaxed);
    allocator.partial_pages[2].store(0, Ordering::Relaxed);
    assert_eq!(
        allocator.deallocate_checked(ptr, layout),
        Err(KernelHeapError::CorruptFreeList)
    );
    assert_eq!(allocator.stats()?.frees, 0);
    assert!(allocator.stats()?.corrupt_free_list_detected);
    assert!(!test_support::allocation_is_zero(ptr, layout.size())?);
    allocator.partial_pages[2].store(1, Ordering::Relaxed);
    allocator.deallocate_checked(ptr, layout)?;
    assert_eq!(allocator.allocated_bytes()?, 0);
    Ok(())
}

#[test]
fn recycled_slot_on_partially_live_page_is_zeroed() -> Result<(), KernelHeapError> {
    let mut heap = TestHeap::new(0xa5);
    let allocator = heap.init_allocator()?;
    let layout = Layout::new::<[u8; 32]>();
    let first = allocator.allocate_checked(layout)?;
    let second = allocator.allocate_checked(layout)?;
    assert!(test_support::allocation_is_zero(first, layout.size())?);
    test_support::fill_allocation(first, layout.size(), 0xab)?;
    test_support::fill_allocation(second, layout.size(), 0xaa)?;
    allocator.deallocate_checked(first, layout)?;
    let again = allocator.allocate_checked(layout)?;
    assert_eq!(again, first);
    assert!(test_support::allocation_is_zero(again, layout.size())?);
    assert!(!test_support::allocation_is_zero(second, layout.size())?);
    allocator.deallocate_checked(again, layout)?;
    allocator.deallocate_checked(second, layout)
}
