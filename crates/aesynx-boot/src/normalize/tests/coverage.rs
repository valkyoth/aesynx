use aesynx_abi::PhysAddr;

use super::qemu_metadata;
use crate::{
    BootInfo, BootInfoError, FRAME_SIZE, MAX_EARLY_MEMORY_REGIONS, MemoryRegion, MemoryRegionKind,
    MemorySummary,
};

const IMAGE: u64 = 0x20_0000;
const END: u64 = IMAGE + 2 * FRAME_SIZE;
const KERNEL: MemoryRegionKind = MemoryRegionKind::Kernel;
const RESERVED: MemoryRegionKind = MemoryRegionKind::Reserved;
const USABLE: MemoryRegionKind = MemoryRegionKind::Usable;

fn region(start: u64, end: u64, kind: MemoryRegionKind) -> MemoryRegion {
    MemoryRegion::new(PhysAddr::new(start), end - start, kind)
}

fn summary(map: &[MemoryRegion]) -> Result<MemorySummary, BootInfoError> {
    BootInfo::normalize(qemu_metadata(map))?
        .memory_map
        .summary()
        .map_err(BootInfoError::MemoryAccounting)
}

#[test]
fn image_coverage_agrees_with_a_byte_oracle_independent_of_region_order() {
    // Only the two regions around the split can intersect. Count coverage
    // directly, independently of the production interval walk.
    for split in [IMAGE + 2, IMAGE + FRAME_SIZE, END - 2] {
        for right in [split - 1, split, split + 1] {
            for kind in [KERNEL, RESERVED, USABLE, MemoryRegionKind::Bootloader] {
                let mut map = [
                    region(IMAGE, split, KERNEL),
                    region(right, END, kind),
                    region(0, FRAME_SIZE, USABLE),
                ];
                let mut overlap = false;
                let mut covered = true;
                for byte in IMAGE..END {
                    let mut owners = 0;
                    let mut allowed = false;
                    for entry in &map {
                        let start = entry.start().get();
                        if byte >= start && byte - start < entry.len {
                            owners += 1;
                            allowed |= matches!(entry.kind, KERNEL | RESERVED);
                        }
                    }
                    overlap |= owners > 1;
                    covered &= allowed;
                }
                let expected = if overlap {
                    Err(BootInfoError::OverlappingMemoryRegion)
                } else if !covered {
                    Err(BootInfoError::KernelImageMemoryMapMismatch)
                } else {
                    Ok(())
                };
                let original = summary(&map);
                assert_eq!(original.map(|_| ()), expected);
                for _ in 0..3 {
                    map.rotate_left(1);
                    assert_eq!(summary(&map), original);
                    map.swap(0, 1);
                    assert_eq!(summary(&map), original);
                    map.swap(0, 1);
                }
            }
        }
    }
}

#[test]
fn aligned_split_preserves_frames_unaligned_fragments_are_not_combined() -> Result<(), BootInfoError>
{
    let image = region(IMAGE, END, KERNEL);
    let merged = summary(&[image, region(0, 4 * FRAME_SIZE, USABLE)])?;
    for split in [
        1,
        FRAME_SIZE - 1,
        FRAME_SIZE,
        FRAME_SIZE + 1,
        4 * FRAME_SIZE - 1,
    ] {
        let map = [
            image,
            region(0, split, USABLE),
            region(split, 4 * FRAME_SIZE, USABLE),
        ];
        let parts = summary(&map)?;
        let full = (0..4)
            .filter(|frame| {
                let start = frame * FRAME_SIZE;
                map[1..].iter().any(|r| {
                    r.start().get() <= start && start + FRAME_SIZE <= r.start().get() + r.len
                })
            })
            .count() as u64;
        assert_eq!(parts.usable_bytes, merged.usable_bytes);
        assert_eq!(parts.total_bytes, merged.total_bytes);
        assert_eq!(parts.reserved_frames, merged.reserved_frames);
        assert_eq!(parts.usable_frames, full);
        assert_eq!(parts.total_frames, full + merged.reserved_frames);
    }
    Ok(())
}

#[test]
fn maximum_map_accepts_a_fragmented_image_but_not_its_truncation() -> Result<(), BootInfoError> {
    let mut map = [MemoryRegion::EMPTY; MAX_EARLY_MEMORY_REGIONS];
    let bytes = (END - IMAGE) / map.len() as u64;
    for (index, entry) in map.iter_mut().enumerate() {
        let start = IMAGE + index as u64 * bytes;
        *entry = region(start, start + bytes, KERNEL);
    }
    map.reverse();
    let result = summary(&map)?;
    assert_eq!(result.kernel_bytes, END - IMAGE);
    assert_eq!(result.total_frames, 0);
    assert_eq!(
        summary(&map[1..]),
        Err(BootInfoError::KernelImageMemoryMapMismatch)
    );
    Ok(())
}
