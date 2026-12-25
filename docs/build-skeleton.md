# Aesynx Build Skeleton

Status: v0.37.0.1 protocol specification candidate

The [protocol checks](protocol-models.md) run on the host with
`scripts/check-protocols.sh`. QEMU verifies the existing kernel smoke paths;
it does not run TLC or start secondary cores.

The repository contains the first x86_64 kernel build shape:

- `targets/x86_64-unknown-aesynx.json`
- `linker/kernel-x86_64.ld`
- `.cargo/config.toml`
- `cargo xtask build-kernel`
- `cargo xtask build-kernel --custom-target-probe`
- `x86_64-unknown-none` stable boot target
- `cargo xtask image`
- `cargo xtask qemu`

## Stable Rust Rule

Aesynx targets Rust stable `1.101.0`. Custom JSON targets usually require a
`build-std` path for `core`, and that is not enabled as the default project
path. `cargo xtask build-kernel` checks the host crate, verifies metadata
markers in the target, linker script and Cargo config, then builds the
freestanding ELF using the built-in `x86_64-unknown-none` target. It does
not parse the experimental JSON with rustc.

Confirmed with Cargo `1.101.0`: `cargo build -Z build-std=core --target
targets/x86_64-unknown-aesynx.json -p aesynx-kernel` is still rejected on the
stable channel. The project should not rely on that path unless a future
milestone explicitly documents a nightly exception or a stable alternative.

Nightly-only build paths must be documented as exceptions before they are used.
The optional probe uses `cargo +nightly` with
[`-Zjson-target-spec`](https://doc.rust-lang.org/nightly/cargo/reference/unstable.html#json-target-spec)
and `-Zbuild-std=core`. Install the nightly `rust-src` component first.
The [target format](https://doc.rust-lang.org/nightly/rustc/targets/custom.html)
is compiler-specific. This probe is not part of the stable release gate.

## Current Commands

```bash
cargo xtask build-kernel
```

Validates the kernel crate and build skeleton, then builds the release-profile
freestanding `x86_64-unknown-none` kernel ELF used by the QEMU image.

```bash
cargo xtask build-kernel --custom-target-probe
```

Compiles the `no_std` kernel library and its dependencies for the custom
JSON target. This does not link a bootable binary: the current kernel entry
point is built only for `target_os = "none"`.

```bash
cargo xtask image
cargo xtask qemu
cargo xtask qemu-suite
cargo xtask qemu --panic-smoke
cargo xtask qemu --exception-smoke
cargo xtask qemu --timer-smoke
```

`cargo xtask image` creates `build/qemu/aesynx-v0.37.0.1.iso` with Limine and the
release Rust kernel ELF. The image manifest records the Rust, Limine, xorriso,
QEMU version banners, and `qemu_smp_cpus=4`. `cargo xtask qemu` starts QEMU
with `-smp 4`, captures serial output, and expects `[TEST] gdt=ok`,
`[TEST] idt=ok`,
`[TEST] irq=ok`, `[TEST] exception=ok`, `memory total_bytes=`,
`memory usable_bytes=`, `memory reserved_bytes=`, `[TEST] memory-map=ok`,
`frame-allocator total_frames=`, `[TEST] frame-allocator=ok`,
`page-table total_tables=`, `root_ok=true`, `checked_root_ok=true`,
`checked_status_ok=true`, `kernel_candidate_ok=true`,
`user_candidate_ok=true`,
`translate_offset_ok=true`, `checked_translate_ok=true`,
`mapping_lookup_ok=true`, `presence_ok=true`, `protect_ok=true`,
`protect_range_ok=true`, `range_lookup_ok=true`, `range_translate_ok=true`,
`mapped_range_ok=true`, `unmapped_range_ok=true`, `audit_ok=true`,
`kernel_range_ok=true`, `user_range_ok=true`, `write_protected_range_ok=true`,
`non_executable_range_ok=true`, `executable_range_ok=true`,
`normal_memory_range_ok=true`, `local_range_ok=true`,
`kernel_space_range_ok=true`, `user_space_range_ok=true`,
`no_user_space_ok=true`, `no_executable_ok=true`, `no_writable_ok=true`,
`no_device_ok=true`, `no_global_ok=true`, `no_alias_ok=true`,
`kernel_user_guard_ok=true`, `kernel_only_ok=true`, `visit_ok=true`,
`flags_ok=true`, `reclaim_ok=true`, `range_ok=true`, `flush_page=true`,
`[TEST] page-table=ok`, `paging-policy-model mapped_pages=`,
`section_layout_ok=true`, `text_rx_ok=true`, `rodata_read_only_ok=true`,
`data_rw_nx_ok=true`, `heap_reserved_ok=true`, `guard_page_ok=true`,
`null_page_ok=true`, `kernel_stack_pages=`, `kernel_stack_guard_ok=true`,
`[TEST] kernel-stack-guard=ok`, `[TEST] paging-policy-model=ok`,
`[TEST] bootinfo=ok`, `[TEST] boot=ok`, `cpu-hardening nx=`,
`[TEST] cpu-hardening=ok`, `entropy-policy rdrand=`,
`hardware_self_test=false`, `drbg_self_test=false`, `hardware_present=`,
`fallback_used=`, `generation_counter_ok=true`, `random_tokens_available=`,
`[TEST] entropy-policy=ok`, `heap bytes=`, `slab_classes=`,
`slab_reuse_ok=true`, `page_run_ok=true`, `stress_ok=true`,
`double_free_detected=true`, `invalid_free_detected=true`,
`accounting_overflow_detected=false`, `corrupt_free_list_detected=false`,
`[TEST] heap=ok`,
`cap-table capacity=`, `[TEST] cap=ok`, `memory-cap map_allowed=`,
`[TEST] memory-cap=ok`, `cap-audit events=`, `[TEST] cap-audit=ok`,
`service-queue log_submitted=`, `[TEST] service-queue=ok`,
`cooperative-sched task_a=`, `[TEST] cooperative-sched=ok`,
`scheduler-telemetry decisions=`, `[TEST] scheduler-telemetry=ok`,
`telemetry-events schema=1 events=`,
`trace-event schema=1 event=boot-phase`,
`trace-event schema=1 event=capability-fault`,
`trace-event schema=1 event=scheduler-decision`,
`selected_task=<redacted>`, `[TEST] telemetry-events=ok`,
`ai-policy schema=1`, `manifest_metadata_gate_ok=true`,
`heuristic_enabled=true`, `heuristic_score=<redacted>`,
`heuristic_core=<redacted>`, `heuristic_disabled_fallback_ok=true`,
`[TEST] ai-policy=ok`, `concurrency irq_guard_ok=true`,
`nested_irq_guard_ok=true`, `early_lock_ok=true`, `irq_lock_ok=true`,
`lock_order_ok=true`, `[TEST] concurrency=ok`,
`amp-core bootstrap_role_ok=true`, `capabilities_ok=true`,
`registry_ok=true`, `telemetry_ok=true`, `barrier_ok=true`,
`[TEST] amp-core=ok`,
`multicore-topology qemu_smp_cores_ok=true`,
`hardware_online_ok=true`, `role_assignment_ok=true`,
`state_table_ok=true`,
`bootstrap_ok=true`, `scheduler_ok=true`, `driver_service_ok=true`,
`idle_ok=true`, `startup_evidence_ok=true`, `ap_preflight_ok=true`,
`ap_execution_blocked_ok=true`, `ap_dispatch_token_blocked_ok=true`,
`multicore_barrier_ok=true`,
`[TEST] multicore-topology=ok`, and
`ipc-pingpong ping_seq=`, `ipc_backpressure_ok=true`,
`ipc_release_acquire_ok=true`, `ipc_pairwise_route_ok=true`,
`[TEST] ipc-pingpong=ok`, and
`[TEST] kernel-cr3=ok`.

Decode the captured boot trace:

```bash
cargo xtask trace-decode build/qemu/aesynx-v0.37.0.1.serial.log
```

`cargo xtask qemu --panic-smoke` creates a separate
`build/qemu/aesynx-v0.37.0.1-panic.iso`, enables the kernel `panic-smoke` feature,
and expects `[TEST] idt=ok`, `[TEST] irq=ok`, `[TEST] exception=ok`, and
`[TEST] panic=ok`.

`cargo xtask qemu --exception-smoke` creates a separate
`build/qemu/aesynx-v0.37.0.1-exception.iso`, enables the kernel
`exception-smoke` feature, and expects `[TEST] pagefault=ok`,
`[TEST] irq=ok`, `[TEST] exception=ok`, `cr2_present=`, `cr2_offset=0x`,
`cr3_offset=0x`, `rflags=0x`, `interrupts_enabled=`, and decoded page-fault
error fields.

`cargo xtask qemu --timer-smoke` creates a separate
`build/qemu/aesynx-v0.37.0.1-timer.iso`, enables the kernel `timer-smoke` feature,
programs PIT IRQ0 as the chosen QEMU timer source, enables interrupts only for
that controlled smoke path, converts ticks into monotonic instants, wakes one
bounded sleep request, and expects `timer tick 1`, `timer tick 2`,
`timer delayed-log`, `[TEST] sleep=ok`, `timer tick 3`, and `[TEST] timer=ok`.

`cargo xtask qemu-suite` runs the boot, panic, exception, and timer smoke paths
in sequence and is the GitHub CI QEMU gate for the current release candidate.

`cargo xtask fuzz-smoke` runs the bounded v0.16.1 host fuzz/property gate. It
executes the BootInfo normalization fuzz seeds and deterministic byte-mutation
sweep, then runs mapper property tests for map/unmap round trips,
failed-operation atomicity, duplicate physical-frame rejection, bounded range
walks, and audit drift detection. This is a host gate; it does not boot QEMU or
claim live CR3 enforcement.

The tracked `.cargo/config.toml` uses a repo-local Rust compiler wrapper that
computes the workspace root dynamically and passes
`--remap-path-prefix <workspace>=.` for direct workspace builds. Xtask kernel
builds also pass the same remap through encoded Rust flags as portable
defense-in-depth for the release image path. Kernel rustflags also disable
SSE/AVX code generation until Aesynx owns explicit FPU/SIMD context
management. The panic handler still emits only an escaped filename basename.

The v0.24 image proves that Limine can load the Rust kernel ELF, reach `_start`,
install basic x86_64 GDT/TSS/IDT state, remap and mask legacy PIC IRQs, detect
local APIC availability for the deferred MMIO path, handle a returning breakpoint
exception, catch and decode an opt-in page fault, run a controlled PIT-backed
timer IRQ0 smoke test, convert ticks into monotonic time, wake a bounded sleep
request for a delayed log event, provide handoff metadata that normalizes into
Aesynx `BootInfo`, and emit checked physical memory accounting with total,
usable, reserved, and frame counts. It seeds a bounded early bitmap allocator
from a usable memory-map window and verifies one-frame allocation/free,
contiguous allocation/free, debug state, and double-free detection. It also
exercises a bounded x86_64-shaped page-table mapper model with typed root-table
identity, checked status, map, fail-closed single-address translation, checked
byte-range translation, permission lookup, contiguous range lookup, permission
change, contiguous range map/protect/unmap,
unmapped range checks, read-only mapping visit, virtual range permission
verification, kernel-space and user-space virtual range policy, high-half
kernel user-access guard policy, low-half user kernel-privilege guard policy,
non-empty kernel/user address-space candidate preflights, no-alias policy,
fail-closed malformed leaf decoding, unmap, consistency audit,
empty-table reclamation, and explicit TLB flush targets. Normal boot then
validates the linker-derived kernel mapping policy for text RX, rodata
read-only/NX, data RW/NX, a reserved high-half heap window, an unmapped guard
page, and an unmapped null page. A validated image also covers the guarded
activation stack and physical placement. The kernel checks the copied entries
in the static arena, switches to the private stack, verifies NXE and WP,
loads and reads back the Aesynx-owned CR3 root, and rechecks both controls.
The exception variant takes its deliberate null-read fault here, before
heap initialization. Normal boot continues and classifies early
entropy support, verifies generation-counter overflow handling, rejects
CPUID-only hardware capability evidence for random-token policy, rejects raw
hardware entropy without a DRBG self-test, rejects deterministic fallback for
random-token policy, and emits redacted entropy booleans with
`hardware_self_test=false` and `drbg_self_test=false` before
`[TEST] entropy-policy=ok`. Future entropy paths must not log raw entropy or
token material. It then
initializes the bounded reusable kernel heap and smokes `Box`, `Vec`,
`BTreeMap`, slab reuse, page-run allocation, stress allocation/free,
invalid-free telemetry, double-free detection, and oversized allocation
rejection. The v0.20 candidate then smoke-tests a fixed-capacity kernel
capability table with root insertion, checked permissions, audited derivation,
audited grant, audited table revoke, cross-owner authority reduction,
revoke-authority enforcement, stale `CapId` rejection after revoke, cap-fault
telemetry, and aggregate redacted table/audit telemetry before `[TEST] cap=ok`
and `[TEST] cap-audit=ok`. The v0.21 candidate then gates mapper-facing checked mapping
descriptor construction through memory capabilities: a derived `MAP|READ`
subrange cap authorizes one read-only mapping descriptor, while missing READ,
missing WRITE, and escaped ranges are rejected before mapping construction and
before `[TEST] memory-cap=ok`. Host tests also cover zeroing before heap reuse.
It does not
claim process isolation, production page-table
ownership for dynamic workloads, live recovery from hardware faults, APIC MMIO
activation, global physical-memory ownership, page-fault recovery, a calibrated
production clock service, scheduler preemption, a CSPRNG, or bootloader memory
reclamation.

The v0.33.1 candidate added explicit concurrency discipline before multicore
work begins. The v0.34.0 candidate added the first AMP core data structures:
`aesynx-core` models core roles, heterogeneous capability metadata, `CoreLocal`,
owner-scoped core registries, local telemetry, and sealed boot barriers. QEMU
proves the bootstrap core is represented by that model with
`bootstrap_role_ok`, `capabilities_ok`, `registry_ok`, `telemetry_ok`, and
`barrier_ok` before `[TEST] amp-core=ok`. The v0.35.5 candidate runs QEMU with
`-smp 4`, records `qemu_smp_cpus=4`, and models a four-core topology with
separate hardware-online and Aesynx role-assignment state. Hardware-online
transitions now require owner-issued startup tickets and matching AP arrival
evidence, checks AP preflight stack/watchdog resources, keeps
shared-bootstrap-only descriptors as an explicit execution blocker, requires a
sealed owner-scoped dispatch token before any future APIC INIT/SIPI writer can
consume startup resources, and audits the joint hardware/assignment/local-state
table before QEMU reports
`state_table_ok=true`, `startup_evidence_ok=true`, `ap_preflight_ok=true`, and
`ap_execution_blocked_ok=true` plus `ap_dispatch_token_blocked_ok=true` before
`[TEST] multicore-topology=ok`. The v0.36.0 candidate adds the first pairwise
core-to-core fabric smoke: core 0 sends a kernel-stamped Ping to core 1, core 1
replies with a correlated Pong, sequence numbers commit only after successful
enqueue, release/acquire evidence is recorded, and both SPSC link directions
report fail-closed backpressure before `[TEST] ipc-pingpong=ok`. The IPC
smoke grants a READ capability into a receiver table, sends the
receiver-allocated `CapId` through a stamped `GrantCap` IPC message, proves
receiver WRITE and sender missing-GRANT attempts fail closed, sends a
`RevokeCap` notification, and invalidates the receiver by bumping the object
registry revocation epoch before `[TEST] cap-ipc=ok`. This does not enable AP
execution; the existing SMP hardware tripwires remain until descriptor tables,
activation storage, heap backing, queues, and shared kernel state have explicit
per-core, role-owned, or synchronized ownership.

## Target Shape

The first target is x86_64 QEMU with:

- Little-endian 64-bit pointers.
- Red zone disabled.
- Static relocation model.
- Kernel code model.
- Abort panics.
- `rust-lld` as linker.
- Limine page-permission-compatible ELF load segments.

The target file is version-controlled so future linker, bootloader, and QEMU
changes are reviewable.
