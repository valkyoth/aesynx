use aesynx_arch::ArchCpu;

pub(super) fn run(allocator: &'static crate::kernel_heap::KernelHeapAllocator) {
    match crate::entropy_smoke::run() {
        Ok(status) => {
            aesynx_arch_x86_64::serial_println!(
                "entropy-policy rdrand={} rdseed={} hardware_self_test={} drbg_self_test={} hardware_present={} fallback_used={} generation_counter_ok={} random_tokens_available={} source={:?}",
                status.rdrand_supported,
                status.rdseed_supported,
                status.hardware_self_test_passed,
                status.drbg_self_test_passed,
                status.hardware_entropy_present,
                status.fallback_used,
                status.generation_counter_ok,
                status.random_tokens_available,
                status.primary_source
            );
            aesynx_arch_x86_64::serial::write_str("[TEST] entropy-policy=ok\n");
        }
        Err(error) => {
            aesynx_arch_x86_64::serial_println!("entropy-policy error={:?}", error);
            aesynx_arch_x86_64::serial::write_str("[TEST] entropy-policy=fail\n");
            aesynx_arch_x86_64::X86_64::halt_forever()
        }
    }
    match crate::kernel_heap::smoke(allocator) {
        Ok(status) => {
            aesynx_arch_x86_64::serial_println!(
                "heap bytes={} allocated={} peak={} slab_classes={} slab_allocations={} page_allocations={} frees={} double_free_detected={} invalid_free_detected={} accounting_overflow_detected={} corrupt_free_list_detected={} box_ok={} vec_ok={} btree_ok={} slab_reuse_ok={} page_run_ok={} stress_ok={} oom_rejected={}",
                status.heap_bytes,
                status.allocated_bytes,
                status.peak_allocated_bytes,
                status.slab_classes,
                status.slab_allocations,
                status.page_allocations,
                status.frees,
                status.double_free_detected,
                status.invalid_free_detected,
                status.accounting_overflow_detected,
                status.corrupt_free_list_detected,
                status.box_ok,
                status.vec_ok,
                status.btree_ok,
                status.slab_reuse_ok,
                status.page_run_ok,
                status.stress_ok,
                status.oom_rejected
            );
            aesynx_arch_x86_64::serial::write_str("[TEST] heap=ok\n");
        }
        Err(error) => {
            aesynx_arch_x86_64::serial_println!("heap error={:?}", error);
            aesynx_arch_x86_64::serial::write_str("[TEST] heap=fail\n");
            aesynx_arch_x86_64::X86_64::halt_forever()
        }
    }
    match crate::capability_smoke::run() {
        Ok(status) => {
            aesynx_arch_x86_64::serial_println!(
                "cap-table capacity={} occupied_before_revoke={} occupied_after_revoke={} root_read_ok={} child_read_ok={} grant_read_ok={} grant_regrant_denied={} child_write_denied={} stale_root_denied={} stale_child_denied={} audit_events={} revoked_slots={}",
                status.capacity,
                status.occupied_before_revoke,
                status.occupied_after_revoke,
                status.root_read_ok,
                status.child_read_ok,
                status.grant_read_ok,
                status.grant_regrant_denied,
                status.child_write_denied,
                status.stale_root_denied,
                status.stale_child_denied,
                status.audit_events,
                status.revoked_slots
            );
            aesynx_arch_x86_64::serial_println!(
                "memory-cap map_allowed={} mapping_descriptor_ok={} read_denied={} write_denied={} range_escape_denied={}",
                status.memory_map_allowed,
                status.memory_mapping_descriptor_ok,
                status.memory_read_denied,
                status.memory_write_denied,
                status.memory_range_escape_denied
            );
            aesynx_arch_x86_64::serial_println!(
                "cap-audit events={} mint_seen={} derive_seen={} grant_seen={} revoke_seen={} revoke_slots={} cap_faults={}",
                status.audit_events,
                status.mint_audit_seen,
                status.derive_audit_seen,
                status.grant_audit_seen,
                status.revoke_audit_seen,
                status.revoke_audit_slots,
                status.cap_fault_events
            );
            aesynx_arch_x86_64::serial::write_str("[TEST] cap=ok\n");
            aesynx_arch_x86_64::serial::write_str("[TEST] memory-cap=ok\n");
            aesynx_arch_x86_64::serial::write_str("[TEST] cap-audit=ok\n");
        }
        Err(error) => {
            aesynx_arch_x86_64::serial_println!("cap-table error={:?}", error);
            aesynx_arch_x86_64::serial::write_str("[TEST] cap=fail\n");
            aesynx_arch_x86_64::serial::write_str("[TEST] memory-cap=fail\n");
            aesynx_arch_x86_64::serial::write_str("[TEST] cap-audit=fail\n");
            aesynx_arch_x86_64::X86_64::halt_forever()
        }
    }
    match crate::ipc_pingpong_smoke::run() {
        Ok(status) => {
            aesynx_arch_x86_64::serial_println!(
                "ipc-pingpong ping_seq={} pong_seq={} backpressure_events={} ipc_backpressure_ok={} ipc_release_acquire_ok={} ipc_pairwise_route_ok={}",
                status.ping_seq,
                status.pong_seq,
                status.backpressure_events,
                status.backpressure_ok,
                status.release_acquire_ok,
                status.pairwise_route_ok
            );
            aesynx_arch_x86_64::serial::write_str("[TEST] ipc-pingpong=ok\n");
        }
        Err(error) => {
            aesynx_arch_x86_64::serial_println!("ipc-pingpong error={:?}", error);
            aesynx_arch_x86_64::serial::write_str("[TEST] ipc-pingpong=fail\n");
            aesynx_arch_x86_64::X86_64::halt_forever()
        }
    }
    super::capability_ipc_report::run_or_halt();
    match crate::service_queue_smoke::run() {
        Ok(status) => {
            aesynx_arch_x86_64::serial_println!(
                "service-queue log_submitted={} log_observed={} completion_observed={} timer_pending={} object_pending={} release_acquire_ok={} unsupported_denied={} unsupported_pending_denied={}",
                status.log_submitted,
                status.log_observed,
                status.completion_observed,
                status.timer_pending,
                status.object_pending,
                status.release_acquire_ok,
                status.unsupported_denied,
                status.unsupported_pending_denied
            );
            aesynx_arch_x86_64::serial::write_str("[TEST] service-queue=ok\n");
        }
        Err(error) => {
            aesynx_arch_x86_64::serial_println!("service-queue error={:?}", error);
            aesynx_arch_x86_64::serial::write_str("[TEST] service-queue=fail\n");
            aesynx_arch_x86_64::X86_64::halt_forever()
        }
    }
    crate::execution_smoke::run();
}
