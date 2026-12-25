use aesynx_abi::{PhysAddr, VirtAddr};

use super::{
    KernelMappingPolicy, KernelMappingPolicyReport, KernelVirtualRange, range_end_exclusive,
};
use crate::{
    FRAME_SIZE, PAGE_TABLE_ENTRIES, PageTableError, PageTableMapper, X86_64PageTableImage,
};

/// A read-only borrow of the exact, checked bootstrap mapper. No root argument
/// is accepted at export time: all next-table entries use the validated arena.
///
/// A model mapper alone cannot export hardware entries:
/// ```compile_fail,E0624
/// use aesynx_abi::PhysAddr;
/// use aesynx_mm::PageTableMapper;
/// fn bypass(mapper: &PageTableMapper<4>) {
///     let _ = mapper.export_x86_64_hardware_image(PhysAddr::new(0));
/// }
/// ```
/// ```compile_fail,E0624
/// use aesynx_abi::PhysAddr;
/// use aesynx_mm::{PAGE_TABLE_ENTRIES, PageTableMapper};
/// fn bypass(mapper: &PageTableMapper<4>, dst: &mut [u64; PAGE_TABLE_ENTRIES]) {
///     let _ = mapper.export_x86_64_hardware_table_entries(PhysAddr::new(0), 0, dst);
/// }
/// ```
pub struct ValidatedKernelImage<'a, const TABLES: usize, const MAPPED: usize> {
    mapper: &'a PageTableMapper<TABLES, MAPPED>,
    root: PhysAddr,
    report: KernelMappingPolicyReport,
    used_tables: u64,
}

impl<const TABLES: usize, const MAPPED: usize> PageTableMapper<TABLES, MAPPED> {
    /// Validate the single linear boot image used by the current linker
    /// script, not a general process or a dynamically allocated page table.
    pub fn validate_kernel_image(
        &self,
        policy: KernelMappingPolicy,
        text_phys: PhysAddr,
        stack: KernelVirtualRange,
        arena_start: VirtAddr,
    ) -> Result<ValidatedKernelImage<'_, TABLES, MAPPED>, PageTableError> {
        let audit = self.verify_kernel_address_space_candidate()?;
        let report = self.verify_kernel_mapping_policy(policy)?;
        let data_end = range_end_exclusive(policy.data())?;
        let arena = KernelVirtualRange::new(arena_start, TABLES as u64);
        if !arena_start.get().is_multiple_of(FRAME_SIZE) {
            return Err(PageTableError::UnalignedVirtualAddress);
        }
        if arena_start.get() < policy.data().start().get()
            || range_end_exclusive(arena)? > data_end
            || data_end.checked_add(FRAME_SIZE) != Some(stack.start().get())
            || range_end_exclusive(stack)? != policy.reserved_heap().start().get()
        {
            return Err(PageTableError::UnexpectedVirtualAddressSpace);
        }
        self.ensure_unmapped_contiguous(VirtAddr::new(data_end), 1)?;
        self.verify_data_range(stack)?;
        // Counting proves there are no extra leaves only if the expected
        // ranges are disjoint, including the separately mapped stack.
        if range_end_exclusive(policy.text())? > policy.rodata().start().get()
            || range_end_exclusive(policy.rodata())? > policy.data().start().get()
            || report.mapped_pages().checked_add(stack.pages()) != Some(audit.mapped_pages())
        {
            return Err(PageTableError::UnexpectedVirtualAddressSpace);
        }
        self.visit_mappings(|entry| {
            let offset = entry
                .virt()
                .get()
                .checked_sub(policy.text().start().get())
                .ok_or(PageTableError::UnexpectedVirtualAddressSpace)?;
            if text_phys.get().checked_add(offset) != Some(entry.mapping().phys().get()) {
                return Err(PageTableError::NonContiguousRange);
            }
            Ok(())
        })?;
        Ok(ValidatedKernelImage {
            mapper: self,
            root: self.translate_checked(arena_start)?,
            report,
            used_tables: audit.used_tables(),
        })
    }
}

impl<const TABLES: usize, const MAPPED: usize> ValidatedKernelImage<'_, TABLES, MAPPED> {
    #[must_use]
    pub const fn root_phys(&self) -> PhysAddr {
        self.root
    }

    #[must_use]
    pub const fn report(&self) -> KernelMappingPolicyReport {
        self.report
    }

    #[must_use]
    pub const fn used_tables(&self) -> u64 {
        self.used_tables
    }

    #[must_use]
    pub const fn overlaps_arena(&self, first: aesynx_abi::PhysFrame, count: u64) -> bool {
        if count == 0 {
            return false;
        }
        let root = self.root.get() / FRAME_SIZE;
        if first.get() < root {
            root - first.get() < count
        } else {
            first.get() - root < TABLES as u64
        }
    }

    pub fn export_table(
        &self,
        index: usize,
        output: &mut [u64; PAGE_TABLE_ENTRIES],
    ) -> Result<bool, PageTableError> {
        self.mapper
            .export_x86_64_hardware_table_entries(self.root, index, output)
    }

    pub fn export_image(&self) -> Result<X86_64PageTableImage<TABLES>, PageTableError> {
        self.mapper.export_x86_64_hardware_image(self.root)
    }
}

#[cfg(test)]
mod tests;
