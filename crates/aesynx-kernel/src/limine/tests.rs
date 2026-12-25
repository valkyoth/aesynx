use super::{
    claim_bootinfo_normalization_once, limine_response_revision_compatible,
    valid_handoff_array_ptr, valid_handoff_virt,
};

#[test]
fn limine_response_revision_policy_accepts_forward_compatible_revisions() {
    assert!(limine_response_revision_compatible(0, 0));
    assert!(limine_response_revision_compatible(1, 0));
    assert!(!limine_response_revision_compatible(0, 1));
}

#[test]
fn bootinfo_normalization_claim_is_one_shot() {
    let claimed = core::sync::atomic::AtomicBool::new(false);
    assert!(claim_bootinfo_normalization_once(&claimed));
    assert!(!claim_bootinfo_normalization_once(&claimed));
    assert!(!claim_bootinfo_normalization_once(&claimed));
}

#[test]
fn limine_payload_addresses_must_be_high_half_canonical() {
    assert!(valid_handoff_virt(0xffff_8000_0000_0000));
    assert!(valid_handoff_virt(0xffff_8000_0000_1000));
    assert!(!valid_handoff_virt(0));
    assert!(!valid_handoff_virt(0x1000));
    assert!(!valid_handoff_virt(0x0000_8000_0000_0000));
    assert!(!valid_handoff_virt(0xffff_7fff_ffff_ffff));
}

#[test]
fn limine_array_base_must_be_aligned_high_half_canonical_pointer() {
    let aligned = core::ptr::without_provenance::<u64>(0xffff_8000_0000_1000);
    assert!(valid_handoff_array_ptr(aligned, 64));
    for address in [0, 0x1000, 0x0000_8000_0000_0000, 0xffff_8000_0000_1001] {
        assert!(!valid_handoff_array_ptr(
            core::ptr::without_provenance::<u64>(address),
            1
        ));
    }
}

#[test]
fn limine_checks_the_entire_consumed_span_before_reading_any_element() {
    let last = core::ptr::without_provenance::<u64>(usize::MAX - 7);
    assert!(valid_handoff_array_ptr(last, 1));
    assert!(!valid_handoff_array_ptr(last, 2));
    assert!(!valid_handoff_array_ptr(last, 0));
    assert!(!valid_handoff_array_ptr(last, usize::MAX));
    let wide = core::ptr::without_provenance::<[u64; 2]>(last.addr());
    assert!(!valid_handoff_array_ptr(wide, 1));
}
