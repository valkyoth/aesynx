use super::*;
use crate::{GenericPageFlags, PageAccess};

const BASE: u64 = 0xffff_9000_0000_0000;
const PHYS: u64 = 0x0200_0000;
const TEXT_PHYS: PhysAddr = PhysAddr::new(PHYS);
const STACK: KernelVirtualRange = range(7, 2);
const ARENA: VirtAddr = page(2);
type Mapper = PageTableMapper<4>;

const fn page(index: u64) -> VirtAddr {
    VirtAddr::new(BASE + index * FRAME_SIZE)
}

const fn range(index: u64, pages: u64) -> KernelVirtualRange {
    KernelVirtualRange::new(page(index), pages)
}

fn policy() -> KernelMappingPolicy {
    KernelMappingPolicy::new(
        range(0, 1),
        range(1, 1),
        range(2, 4),
        range(9, 2),
        range(11, 1),
        KernelVirtualRange::new(VirtAddr::new(0), 1),
    )
}

fn mapped_image() -> Result<Mapper, PageTableError> {
    let mut mapper = Mapper::new()?;
    for (index, pages, access) in [
        (0, 1, PageAccess::ReadExecute),
        (1, 1, PageAccess::ReadOnly),
        (2, 4, PageAccess::ReadWrite),
        (7, 2, PageAccess::ReadWrite),
    ] {
        mapper.map_contiguous(
            page(index),
            PhysAddr::new(PHYS + index * FRAME_SIZE),
            pages,
            GenericPageFlags::kernel(access),
        )?;
    }
    Ok(mapper)
}

#[test]
fn streamed_image_has_the_verified_root_links_leaves_and_holes() -> Result<(), PageTableError> {
    let mapper = mapped_image()?;
    let validated = mapper.validate_kernel_image(policy(), TEXT_PHYS, STACK, ARENA)?;
    let image = validated.export_image()?;
    assert_eq!(validated.root_phys(), PhysAddr::new(PHYS + 2 * FRAME_SIZE));
    assert_eq!(image.root_phys(), validated.root_phys());
    assert_eq!(validated.used_tables(), 4);
    assert_eq!(
        validated.report().mapped_pages() + STACK.pages(),
        image.mapped_pages()
    );

    let mut table = [0; PAGE_TABLE_ENTRIES];
    for index in 0..4 {
        let mut expected = [0; PAGE_TABLE_ENTRIES];
        image.copy_table_entries(index, &mut expected)?;
        assert!(validated.export_table(index, &mut table)?);
        assert_eq!(expected, table);
        if index < 3 {
            let slot = (BASE >> (39 - 9 * index)) & 511;
            assert_eq!(table[slot as usize], image.table_phys(index + 1)?.get() | 3);
            assert_eq!(table.iter().filter(|e| **e != 0).count(), 1);
        }
    }
    let nx = 1u64 << 63;
    for (index, entry) in table.into_iter().enumerate() {
        let phys = PHYS + index as u64 * FRAME_SIZE;
        let expected = match index {
            0 => phys | 1,
            1 => phys | 1 | nx,
            2..=5 | 7..=8 => phys | 3 | nx,
            _ => 0,
        };
        assert_eq!(entry, expected, "leaf {index}");
    }
    Ok(())
}

#[test]
fn disjoint_allocator_rehearsal_allows_adjacency_but_not_partial_overlap()
-> Result<(), PageTableError> {
    let mapper = mapped_image()?;
    let validated = mapper.validate_kernel_image(policy(), TEXT_PHYS, STACK, ARENA)?;
    let root = validated.root_phys().get() / FRAME_SIZE;
    for frame in root - 6..=root + 6 {
        for count in 0..=6 {
            let overlaps = (frame..frame + count).any(|i| (root..root + 4).contains(&i));
            assert_eq!(
                validated.overlaps_arena(aesynx_abi::PhysFrame::new(frame), count),
                overlaps
            );
        }
    }
    Ok(())
}

#[test]
fn image_requires_the_whole_arena_in_data_and_the_exact_stack() -> Result<(), PageTableError> {
    let mapper = mapped_image()?;
    for arena in [page(1), page(3), page(7), VirtAddr::new(ARENA.get() + 1)] {
        assert!(
            mapper
                .validate_kernel_image(policy(), TEXT_PHYS, STACK, arena)
                .is_err()
        );
    }
    for stack in [
        range(2, 4),
        range(6, 3),
        range(7, 1),
        range(7, 0),
        range(7, u64::MAX),
    ] {
        assert!(
            mapper
                .validate_kernel_image(policy(), TEXT_PHYS, stack, ARENA)
                .is_err()
        );
    }
    assert!(
        mapper
            .validate_kernel_image(policy(), PhysAddr::new(PHYS + FRAME_SIZE), STACK, ARENA)
            .is_err()
    );
    Ok(())
}

#[test]
fn policy_report_alone_cannot_admit_extra_or_substituted_pages() -> Result<(), PageTableError> {
    for index in [6, 12, 4, 8] {
        let mut mapper = mapped_image()?;
        if index == 4 || index == 8 {
            mapper.unmap_page(page(index))?;
        }
        mapper.map_page(
            page(index),
            PhysAddr::new(0x0400_0000),
            GenericPageFlags::kernel(PageAccess::ReadWrite),
        )?;
        mapper.verify_kernel_mapping_policy(policy())?;
        assert!(
            mapper
                .validate_kernel_image(policy(), TEXT_PHYS, STACK, ARENA)
                .is_err()
        );
    }
    let mut mapper = mapped_image()?;
    mapper.protect_page(page(8), GenericPageFlags::kernel(PageAccess::ReadExecute))?;
    mapper.verify_kernel_mapping_policy(policy())?;
    assert!(matches!(
        mapper.validate_kernel_image(policy(), TEXT_PHYS, STACK, ARENA),
        Err(PageTableError::UnexpectedMappingFlags)
    ));
    Ok(())
}
