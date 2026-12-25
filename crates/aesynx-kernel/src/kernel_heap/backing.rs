use super::layout::AlignedKernelHeap;

pub(super) fn kernel_heap_start() -> *mut u8 {
    // SAFETY: Taking the raw address of the private static heap does not read
    // or write the heap and does not construct a Rust reference. The address is
    // retained as a pointer so all derived allocation pointers keep provenance.
    let heap = unsafe { core::ptr::addr_of_mut!(KERNEL_HEAP.bytes) as *mut u8 };
    core::hint::black_box(heap)
}

#[unsafe(link_section = ".aesynx_kernel_heap")]
#[used]
static mut KERNEL_HEAP: AlignedKernelHeap = AlignedKernelHeap::ZERO;
