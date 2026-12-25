use aesynx_arch::ArchCpu;
use core::sync::atomic::{Ordering, compiler_fence};

#[cfg(feature = "smp")]
compile_error!(
    "ACTIVATION_ARENA and ACTIVATION_STACK are single-core statics; \
     move activation storage to per-core ownership before enabling smp"
);

pub const ACTIVATION_TABLES: usize = aesynx_mm::PAGE_TABLE_LEVELS;
const ACTIVATION_STACK_BYTES: usize = 16 * 1024;
const ACTIVATION_STACK_GUARD_PAGES: u64 = 1;

#[must_use]
pub struct InstalledRoot {
    root_phys: aesynx_abi::PhysAddr,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ActivationStackLayout {
    pub stack_start: aesynx_abi::VirtAddr,
    pub stack_end: aesynx_abi::VirtAddr,
    pub stack_pages: u64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PageTableInstallError {
    ActiveCr3Overlap,
    ActivationStackRange,
    Mapper(aesynx_mm::PageTableError),
    KernelImageRange,
    UnexpectedImage,
}

pub fn activation_stack_layout() -> Result<ActivationStackLayout, PageTableInstallError> {
    let guard_start = linker_symbol_virt(activation_stack_guard_start);
    let guard_end = linker_symbol_virt(activation_stack_guard_end);
    let stack_start = linker_symbol_virt(activation_stack_start);
    let stack_end = linker_symbol_virt(activation_stack_end);
    let guard_bytes = guard_end
        .get()
        .checked_sub(guard_start.get())
        .ok_or(PageTableInstallError::ActivationStackRange)?;
    let stack_bytes = stack_end
        .get()
        .checked_sub(stack_start.get())
        .ok_or(PageTableInstallError::ActivationStackRange)?;

    if !page_aligned(guard_start)
        || !page_aligned(guard_end)
        || !page_aligned(stack_start)
        || !page_aligned(stack_end)
        || guard_end != stack_start
        || guard_bytes != ACTIVATION_STACK_GUARD_PAGES * aesynx_mm::FRAME_SIZE
        || stack_bytes != ACTIVATION_STACK_BYTES as u64
    {
        return Err(PageTableInstallError::ActivationStackRange);
    }

    Ok(ActivationStackLayout {
        stack_start,
        stack_end,
        stack_pages: stack_bytes / aesynx_mm::FRAME_SIZE,
    })
}

pub(super) fn install<const MAPPED_FRAMES: usize>(
    info: &aesynx_boot::BootInfo<'_>,
    image: aesynx_mm::ValidatedKernelImage<'_, ACTIVATION_TABLES, MAPPED_FRAMES>,
) -> Result<InstalledRoot, PageTableInstallError> {
    let root_phys = image.root_phys();
    if info.kernel_image.phys_for_virt(activation_arena_virt()) != Some(root_phys) {
        return Err(PageTableInstallError::KernelImageRange);
    }
    if aesynx_arch_x86_64::registers::EarlyRegisterSnapshot::capture()
        .cr3_in_frames(root_phys, ACTIVATION_TABLES as u64)
    {
        return Err(PageTableInstallError::ActiveCr3Overlap);
    }

    // SAFETY: `ACTIVATION_ARENA` is a private, page-aligned kernel `.bss`
    // object. During the v0.16.2 single-core boot smoke no Rust references to
    // the arena are created; all access is volatile and precedes activation.
    let arena = activation_arena_ptr();
    // SAFETY: `arena` points at `ACTIVATION_TABLES` contiguous 4 KiB page-table
    // frames owned by the kernel image. The helper writes exactly that bounded
    // table area with volatile stores.
    unsafe {
        zero_activation_arena(arena);
    }

    let mut table_index = 0usize;
    let mut tables_copied = 0u64;
    let mut entries = [0u64; aesynx_mm::PAGE_TABLE_ENTRIES];
    while table_index < ACTIVATION_TABLES {
        if image
            .export_table(table_index, &mut entries)
            .map_err(PageTableInstallError::Mapper)?
        {
            // SAFETY: The arena was validated above and `table_index` is
            // bounded by `ACTIVATION_TABLES`. Hardware cannot yet set A/D bits.
            unsafe {
                write_table_volatile(arena, table_index, &entries)?;
            }
            tables_copied += 1;
        } else if table_index == 0 {
            return Err(PageTableInstallError::UnexpectedImage);
        }
        table_index += 1;
    }

    if tables_copied != image.used_tables() {
        return Err(PageTableInstallError::UnexpectedImage);
    }

    compiler_fence(Ordering::Release);
    Ok(InstalledRoot { root_phys })
}

pub fn activate_kernel_address_space_and_halt(
    installed: InstalledRoot,
    allocator: &'static crate::kernel_heap::KernelHeapAllocator,
) -> Result<core::convert::Infallible, PageTableInstallError> {
    let root_phys = installed.root_phys;
    if aesynx_arch_x86_64::registers::EarlyRegisterSnapshot::capture()
        .cr3_in_frames(root_phys, ACTIVATION_TABLES as u64)
    {
        return Err(PageTableInstallError::ActiveCr3Overlap);
    }
    let stack_top =
        activation_stack_top_virt().ok_or(PageTableInstallError::ActivationStackRange)?;
    compiler_fence(Ordering::Release);

    // SAFETY: The private linker-placed stack is mapped separately from BSS
    // above its guard page. `root_phys` identifies the copied
    // static activation arena, which maps the current text and data sections.
    unsafe { switch_to_activation_stack(root_phys.get(), stack_top.get(), allocator) }
}

pub(super) fn activation_arena_virt() -> aesynx_abi::VirtAddr {
    // SAFETY: Taking the raw address of the private static does not create a
    // Rust reference or read/write the arena. The address is used only as a
    // value so BootInfo can derive the corresponding kernel-image physical
    // address.
    let arena = activation_arena_ptr() as u64;
    aesynx_abi::VirtAddr::new(arena)
}

#[inline(never)]
fn activation_arena_ptr() -> *mut u64 {
    // SAFETY: Taking the raw address of the private static does not create a
    // Rust reference or access memory. `black_box` keeps the address in a
    // runtime value so volatile stores use a register base instead of fragile
    // absolute addressing forms for the high-half kernel.
    let arena = unsafe { core::ptr::addr_of_mut!(ACTIVATION_ARENA.tables) as *mut u64 };
    core::hint::black_box(arena)
}

fn activation_stack_top_virt() -> Option<aesynx_abi::VirtAddr> {
    let layout = activation_stack_layout().ok()?;
    layout
        .stack_start
        .get()
        .checked_add(ACTIVATION_STACK_BYTES as u64)
        .map(aesynx_abi::VirtAddr::new)
}

fn linker_symbol_virt(symbol: fn() -> *const u8) -> aesynx_abi::VirtAddr {
    aesynx_abi::VirtAddr::new(core::hint::black_box(symbol() as u64))
}

fn page_aligned(virt: aesynx_abi::VirtAddr) -> bool {
    virt.get() & (aesynx_mm::FRAME_SIZE - 1) == 0
}

fn activation_stack_guard_start() -> *const u8 {
    unsafe extern "C" {
        static __kernel_activation_stack_guard_start: u8;
    }

    // SAFETY: The symbol is provided by the kernel linker script. Taking its
    // raw address does not read memory or create aliases.
    core::ptr::addr_of!(__kernel_activation_stack_guard_start)
}

fn activation_stack_guard_end() -> *const u8 {
    unsafe extern "C" {
        static __kernel_activation_stack_guard_end: u8;
    }

    // SAFETY: The symbol is provided by the kernel linker script. Taking its
    // raw address does not read memory or create aliases.
    core::ptr::addr_of!(__kernel_activation_stack_guard_end)
}

fn activation_stack_start() -> *const u8 {
    unsafe extern "C" {
        static __kernel_activation_stack_start: u8;
    }

    // SAFETY: The symbol is provided by the kernel linker script. Taking its
    // raw address does not read memory or create aliases.
    core::ptr::addr_of!(__kernel_activation_stack_start)
}

fn activation_stack_end() -> *const u8 {
    unsafe extern "C" {
        static __kernel_activation_stack_end: u8;
    }

    // SAFETY: The symbol is provided by the kernel linker script. Taking its
    // raw address does not read memory or create aliases.
    core::ptr::addr_of!(__kernel_activation_stack_end)
}

unsafe fn switch_to_activation_stack(
    root_phys: u64,
    stack_top: u64,
    allocator: &'static crate::kernel_heap::KernelHeapAllocator,
) -> ! {
    // SAFETY: The caller guarantees that `stack_top` is the one-past-end
    // address of the private activation stack and that `root_phys` points to a
    // page table that maps both this function's text and that stack. The stack
    // is aligned to the SysV function-entry convention before jumping to the
    // terminal activation continuation.
    unsafe {
        core::arch::asm!(
            "mov rsp, {stack_top}",
            "and rsp, -16",
            "sub rsp, 8",
            "jmp {entry}",
            stack_top = in(reg) stack_top,
            in("rdi") root_phys,
            in("rsi") allocator,
            entry = sym activate_on_kernel_stack,
            options(noreturn)
        );
    }
}

extern "C" fn activate_on_kernel_stack(
    root_phys: u64,
    allocator: &'static crate::kernel_heap::KernelHeapAllocator,
) -> ! {
    let load_result = {
        // SAFETY: The caller switched to the private activation stack and
        // passes the physical root of the static activation arena populated
        // from the audited mapper immediately before this terminal handoff.
        unsafe { aesynx_arch_x86_64::registers::load_cr3(aesynx_abi::PhysAddr::new(root_phys)) }
    };
    if let Err(error) = load_result {
        aesynx_arch_x86_64::serial_println!("kernel-cr3 load_error={:?}", error);
        aesynx_arch_x86_64::serial::write_str("[TEST] kernel-cr3=fail\n");
        aesynx_arch_x86_64::X86_64::halt_forever()
    }
    compiler_fence(Ordering::SeqCst);
    aesynx_arch_x86_64::serial::write_str("kernel-cr3 readback=true stack=kernel\n");
    match aesynx_arch_x86_64::cpu_hardening::init() {
        Ok(status) => {
            aesynx_arch_x86_64::serial_println!(
                "cpu-hardening nx={} wp={} smep={} smap={} umip={} ibrs={} ibpb_supported={} ibpb_attempted={} stibp={} ssbd={} arch_capabilities={}",
                status.nx_enabled,
                status.wp_enabled,
                status.smep_enabled,
                status.smap_enabled,
                status.umip_enabled,
                status.ibrs_enabled,
                status.ibpb_supported,
                status.ibpb_attempted,
                status.stibp_enabled,
                status.ssbd_enabled,
                status.arch_capabilities_supported
            );
            aesynx_arch_x86_64::serial::write_str("[TEST] cpu-hardening=ok\n");
        }
        Err(error) => {
            aesynx_arch_x86_64::serial_println!("cpu-hardening error={:?}", error);
            aesynx_arch_x86_64::serial::write_str("[TEST] cpu-hardening=fail\n");
            aesynx_arch_x86_64::X86_64::halt_forever()
        }
    }
    if cfg!(feature = "exception-smoke") {
        crate::diagnostics::set_boot_phase(crate::BootPhase::ExceptionSmoke);
        crate::write_diagnostic(crate::LogLevel::Info, "exception smoke starting");
        aesynx_arch_x86_64::exceptions::trigger_page_fault_smoke()
    }

    super::post_activation::run(allocator);
    aesynx_arch_x86_64::serial::write_str("kernel-cr3 active=true stack=kernel\n");
    aesynx_arch_x86_64::serial::write_str("[TEST] kernel-cr3=ok\n");
    aesynx_arch_x86_64::X86_64::halt_forever()
}

unsafe fn zero_activation_arena(arena: *mut u64) {
    let mut index = 0usize;
    while index < ACTIVATION_TABLES * aesynx_mm::PAGE_TABLE_ENTRIES {
        // SAFETY: The caller guarantees that `arena` spans the complete static
        // activation table area and `index` is bounded by that area.
        unsafe {
            arena.add(index).write_volatile(0);
        }
        index += 1;
    }
}

unsafe fn write_table_volatile(
    arena: *mut u64,
    table_index: usize,
    entries: &[u64; aesynx_mm::PAGE_TABLE_ENTRIES],
) -> Result<(), PageTableInstallError> {
    let base = table_index * aesynx_mm::PAGE_TABLE_ENTRIES;
    let mut index = 0usize;
    while index < aesynx_mm::PAGE_TABLE_ENTRIES {
        // SAFETY: The caller guarantees that `table_index` selects a table in
        // the static activation arena and `index` is bounded by one table.
        unsafe {
            let slot = arena.add(base + index);
            slot.write_volatile(entries[index]);
            if slot.read_volatile() != entries[index] {
                return Err(PageTableInstallError::UnexpectedImage);
            }
        }
        index += 1;
    }
    Ok(())
}

#[repr(C, align(4096))]
struct AlignedActivationArena {
    tables: [[u64; aesynx_mm::PAGE_TABLE_ENTRIES]; ACTIVATION_TABLES],
}

impl AlignedActivationArena {
    const ZERO: Self = Self {
        tables: [[0; aesynx_mm::PAGE_TABLE_ENTRIES]; ACTIVATION_TABLES],
    };
}

static mut ACTIVATION_ARENA: AlignedActivationArena = AlignedActivationArena::ZERO;

#[repr(C, align(4096))]
struct AlignedActivationStack {
    bytes: [u8; ACTIVATION_STACK_BYTES],
}

impl AlignedActivationStack {
    const ZERO: Self = Self {
        bytes: [0; ACTIVATION_STACK_BYTES],
    };
}

#[unsafe(link_section = ".aesynx_activation_stack")]
#[used]
static mut ACTIVATION_STACK: AlignedActivationStack = AlignedActivationStack::ZERO;
