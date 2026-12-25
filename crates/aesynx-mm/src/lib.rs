#![no_std]
#![forbid(unsafe_code)]

#[cfg(test)]
extern crate alloc;

use core::fmt;

use aesynx_abi::PhysFrame;

mod frame_allocator;
mod kernel_policy;
mod page_table;

pub use frame_allocator::{
    AllocatedFrames, BitmapFrameAllocator, FRAME_SIZE, FrameAllocatorError, FrameAllocatorStatus,
    FrameRegionKind, FrameState,
};
pub use kernel_policy::{
    KernelMappingPolicy, KernelMappingPolicyReport, KernelVirtualRange, ValidatedKernelImage,
};
pub use page_table::{
    MapOutcome, MapRangeOutcome, PAGE_TABLE_ENTRIES, PAGE_TABLE_LEVELS, PageMapping,
    PageRangeMapping, PageTableAudit, PageTableError, PageTableMapper, PageTableMapping,
    PageTableMappingSummary, PageTableRoot, PageTableStatus, ProtectOutcome, ProtectRangeOutcome,
    TlbFlush, TranslatedRange, UnmapOutcome, UnmapRangeOutcome, X86_64PageTableImage,
};

#[derive(Clone, Copy, Eq, PartialEq)]
pub struct AddressSpace {
    root: PhysFrame,
}

impl fmt::Debug for AddressSpace {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("AddressSpace")
            .field("root", &"<redacted>")
            .finish()
    }
}

impl AddressSpace {
    #[must_use]
    pub const fn new(root: PhysFrame) -> Self {
        Self { root }
    }

    #[must_use]
    pub const fn root(self) -> PhysFrame {
        self.root
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct GenericPageFlags {
    access: PageAccess,
    privilege: PagePrivilege,
    global: bool,
    device_memory: bool,
    cacheable: bool,
}

impl GenericPageFlags {
    #[must_use]
    pub const fn kernel(access: PageAccess) -> Self {
        Self {
            access,
            privilege: PagePrivilege::Kernel,
            global: false,
            device_memory: false,
            cacheable: true,
        }
    }

    #[must_use]
    pub const fn user(access: PageAccess) -> Self {
        Self {
            access,
            privilege: PagePrivilege::User,
            global: false,
            device_memory: false,
            cacheable: true,
        }
    }

    #[must_use]
    pub const fn device(mut self) -> Self {
        self.device_memory = true;
        self.cacheable = false;
        if matches!(self.access, PageAccess::ReadExecute) {
            self.access = PageAccess::ReadOnly;
        }
        self
    }

    pub const fn with_global(mut self) -> Result<Self, MmError> {
        if matches!(self.privilege, PagePrivilege::User) {
            return Err(MmError::GlobalUserMappingNotAllowed);
        }

        self.global = true;
        Ok(self)
    }

    #[must_use]
    pub const fn access(self) -> PageAccess {
        self.access
    }

    #[must_use]
    pub const fn privilege(self) -> PagePrivilege {
        self.privilege
    }

    #[must_use]
    pub const fn is_global(self) -> bool {
        self.global
    }

    #[must_use]
    pub const fn is_device_memory(self) -> bool {
        self.device_memory
    }

    #[must_use]
    pub const fn is_cacheable(self) -> bool {
        self.cacheable
    }
}

impl Default for GenericPageFlags {
    fn default() -> Self {
        Self::kernel(PageAccess::ReadOnly)
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum PageAccess {
    #[default]
    ReadOnly,
    ReadWrite,
    ReadExecute,
}

impl PageAccess {
    #[must_use]
    pub const fn readable(self) -> bool {
        matches!(self, Self::ReadOnly | Self::ReadWrite | Self::ReadExecute)
    }

    #[must_use]
    pub const fn writable(self) -> bool {
        matches!(self, Self::ReadWrite)
    }

    #[must_use]
    pub const fn executable(self) -> bool {
        matches!(self, Self::ReadExecute)
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum PagePrivilege {
    #[default]
    Kernel,
    User,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum MmError {
    GlobalUserMappingNotAllowed,
}

#[cfg(test)]
mod tests {
    use alloc::format;

    use aesynx_abi::PhysFrame;

    use super::{AddressSpace, GenericPageFlags, PageAccess, PagePrivilege};

    #[test]
    fn address_space_debug_redacts_root_frame() {
        let space = AddressSpace::new(PhysFrame::new(42));
        let debug = format!("{space:?}");

        assert!(debug.contains("AddressSpace"));
        assert!(debug.contains("root: \"<redacted>\""));
        assert!(!debug.contains("PhysFrame"));
        assert!(!debug.contains("42"));
    }

    #[test]
    fn page_access_cannot_be_write_and_execute() {
        assert!(PageAccess::ReadOnly.readable());
        assert!(PageAccess::ReadWrite.writable());
        assert!(!PageAccess::ReadWrite.executable());
        assert!(!PageAccess::ReadExecute.writable());
        assert!(PageAccess::ReadExecute.executable());
    }

    #[test]
    fn user_mapping_is_explicit() {
        let flags = GenericPageFlags::user(PageAccess::ReadOnly);

        assert_eq!(flags.privilege(), PagePrivilege::User);
        assert_eq!(flags.access(), PageAccess::ReadOnly);
    }

    #[test]
    fn only_kernel_mappings_can_be_global() {
        assert_eq!(
            GenericPageFlags::user(PageAccess::ReadOnly).with_global(),
            Err(super::MmError::GlobalUserMappingNotAllowed)
        );
        assert_eq!(
            GenericPageFlags::kernel(PageAccess::ReadOnly)
                .with_global()
                .map(GenericPageFlags::is_global),
            Ok(true)
        );
    }

    #[test]
    fn device_mappings_are_cache_disabled_and_non_executable() {
        let flags = GenericPageFlags::kernel(PageAccess::ReadExecute).device();

        assert!(flags.is_device_memory());
        assert!(!flags.is_cacheable());
        assert_eq!(flags.access(), PageAccess::ReadOnly);
    }
}
