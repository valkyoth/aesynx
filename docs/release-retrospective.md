# Release retrospective: v0.1.0 through v0.37.0.1

This is a review of **49 published tags**, not a list of 49 new releases.
The tag column links to the notes; the last column records review decisions,
not changes to old tags. The first follow-up is [v0.37.0.2](releases/v0.37.0.2-rc.md).
The [release plan](RELEASE_PLAN.md#closing-the-published-release-gaps) assigns
the remaining work before v0.37.1. The untagged v0.18.2 and v0.35.4.1
sections were later additions to the plan, not missing archives.

## What was checked

- Verified the signed tags and ancestry in version order. Compared each
  tag's own `docs/RELEASE_PLAN.md`, release notes and source tree against
  the preceding tag and the plan at `f0a5b604d`. Later requirements are
  not evidence that code existed at the time.
- In separate `git archive` trees, ran `cargo test --locked --workspace`
  with each snapshot's pinned Rust (1.96.0 through v0.37.0, 1.101.0 for the
  last tag). **21,071 passed test executions, none ignored.** Repeated
  tests across versions count repeatedly; this is not unique test coverage.
- Ran `cargo xtask build-kernel` for the two pre-boot snapshots, then
  `cargo xtask qemu` from v0.3.0, adding panic from v0.6.0, exception from
  v0.8.0 and timer from v0.11.0. Used `cargo xtask qemu-suite` from
  v0.15.0. **172 QEMU runs passed** with the review host's installed tools.
  A panic or fault variant passes by reaching its own expected marker.
- **Tests / VM** means passed workspace tests / QEMU runs for that
  snapshot. The links go to the corresponding notes. Markers establish only
  the path exercised. In particular four virtual CPUs are not four executing
  Aesynx kernels. This replay is not a new historical release sign-off,
  external review, CI run or physical hardware test.

For example, to inspect the difference between the paging goal and its
implementation without changing the current checkout:

```sh
git verify-tag v0.16.2
git show v0.16.2:docs/RELEASE_PLAN.md
git diff v0.16.1 v0.16.2 -- crates tools linker
```

## Build, boot and time

| Tag and goal | Tests / VM | What the tag actually did | Review decision |
| --- | ---: | --- | --- |
| [v0.1.0](releases/v0.1.0-rc.md) `2fc75d099` Repository Foundation | 24 / 0 | The Rust 1.96 workspace, xtask scaffold, engineering policies and checks were present. The build scaffold already overlapped v0.2. | Kept the workspace. Corrected its stale repository URL on the current branch. |
| [v0.2.0](releases/v0.2.0-rc.md) `beadd6965` Toolchain And Build Skeleton | 40 / 0 | `build-kernel` checked the host crate, target and linker inputs. Image and QEMU commands were placeholders by design. | Repaired the optional nightly target probe; it builds a library, not a bootable custom-OS binary. |
| [v0.3.0](releases/v0.3.0-rc.md) `6b38d24f0` QEMU Image Skeleton | 50 / 1 | The raw BIOS stage-0 image produced the skeleton serial banner. That was not Rust kernel execution. | Superseded by Limine in v0.4. No reason to restore the old loader. |
| [v0.4.0](releases/v0.4.0-rc.md) `67f3df468` First Serial Boot | 56 / 1 | The Limine ISO reached Rust `_start` and emitted the boot marker through COM1. | Kept the real boot path separate from the earlier assembly demo. |
| [v0.5.0](releases/v0.5.0-rc.md) `5eaddaf37` BootInfo Normalization | 64 / 1 | Limine metadata flowed through `EarlyBootScratch` into `BootInfo`. The boot configuration requested KASLR; the flag does not demonstrate a relocated kernel. | Kept firmware pointers as metadata. See v0.16.4 for span checks and v0.37.0.10 for the static image and relocation plan. |
| [v0.6.0](releases/v0.6.0-rc.md) `7547d11b9` Early Diagnostics | 82 / 2 | The deliberate panic reached the diagnostic handler. Phase, register summary and escaped, bounded text appeared on serial. | Kept the filename-only, escaped panic location and build-time path remapping. |
| [v0.7.0](releases/v0.7.0-rc.md) `31af16937` GDT And TSS | 89 / 2 | GDT and TSS setup installed a dedicated 16 KiB double-fault stack; the GDT marker preceded normal boot. | Kept. This is bootstrap CPU state, not per-core descriptors. |
| [v0.8.0](releases/v0.8.0-rc.md) `f2ddbadf1` IDT And Exceptions | 96 / 3 | The IDT handled a returning breakpoint and a terminal page fault; double fault used the IST. | Kept the register-save path. Now only the deliberate faulting instruction with the expected address and error reports success. |
| [v0.9.0](releases/v0.9.0-rc.md) `655b827da` Register And Fault Decoding | 99 / 3 | Page-fault output decoded access flags and already limited CR2 to presence and offset. | Kept the redaction. Register checks added later compare the root internally. |
| [v0.10.0](releases/v0.10.0-rc.md) `9fb7d3ec5` Interrupt Controller Baseline | 104 / 3 | PIC remap/masking, vector bookkeeping and local APIC detection ran. No live APIC MMIO was required. | Kept. Detection is not local APIC startup. |
| [v0.11.0](releases/v0.11.0-rc.md) `a71268b21` Timer Ticks | 110 / 4 | The opt-in PIT smoke reached three IRQ0 ticks and disabled the line. | Moved serial reporting out of IRQ0. Replaced an unbounded wait for an interrupt with a bounded smoke-only wait. |
| [v0.12.0](releases/v0.12.0-rc.md) `aee56594c` Monotonic Time And Sleep Queue | 116 / 4 | `TickRate` and `SleepQueue` drove the delayed log at tick 2 before the last tick. | Fixed false overflow in the fractional nanosecond calculation. A genuinely oversized result still fails. |

## Memory, heap and entropy

| Tag and goal | Tests / VM | What the tag actually did | Review decision |
| --- | ---: | --- | --- |
| [v0.13.0](releases/v0.13.0-rc.md) `650d36505` Physical Memory Map | 120 / 4 | Normalization rejected overlapping regions and reported usable, reserved and full-frame totals by kind. | Added independent coverage and split/merge tests; kept the per-region full-frame rule. |
| [v0.14.0](releases/v0.14.0-rc.md) `f43aee8de` Bitmap Frame Allocator | 129 / 4 | The bitmap allocator exercised single and contiguous allocations in a bounded window. Overlap and failed frees were checked before mutation. | Kept. The test allocator is not a permanent owner of all physical RAM. |
| [v0.15.0](releases/v0.15.0-rc.md) `2a9ae2b76` Page Table Mapper | 398 / 4 | The 4 KiB model handled protection, range rollback, audit, reclaim and flush descriptions. The sorted frame index already had a configurable capacity. | Kept the bounded index. Binary lookup does not make insertion, audit or a complete mapping operation logarithmic. |
| [v0.16.0](releases/v0.16.0-rc.md) `cdc90f460` Kernel Mapping Policy | 429 / 4 | Linker boundaries drove `KernelMappingPolicy` and its checked report. QEMU verified the model while Limine still owned CR3. | Kept the model independent of activation. |
| [v0.16.1](releases/v0.16.1-rc.md) `2ec043699` BootInfo Fuzzing And Mapper Properties | 438 / 4 | A named BootInfo corpus, 128 deterministic inputs and mapper properties ran on the host. | Added a byte-level image-coverage reference and permutation, boundary, split and truncation tests. Not a coverage-guided fuzzer or formal proof. |
| [v0.16.2](releases/v0.16.2-rc.md) `717093026` Kernel-Owned Address Space Activation | 447 / 4 | Normal boot switched to a static four-table arena on a private stack. The frame allocation was a separate rehearsal. The fault variant ran earlier, and survival alone did not compare the active root. | Added a borrowed, validated image, checked copies and explicit root readback. The fault variant now uses that root. Live frame ownership: v0.37.0.4-5. |
| [v0.16.3](releases/v0.16.3-rc.md) `021fb3876` CPU Hardening And Kernel Stack Guards | 467 / 4 | The tag set and checked CPU controls after loading CR3 and guarded the activation stack. | NXE and WP must now read back before and after the switch. Optional controls remain post-switch. The early stack and per-core guards remain separate tasks. |
| [v0.16.4](releases/v0.16.4-rc.md) `8856b9840` Limine Handoff Module Split | 468 / 4 | The private Limine ABI split preserved the request sections and boot markers. Its four tests were inside a bare-metal-only module. | Shared the validation code with host tests and checked complete consumed spans. Five tests now execute without firmware. |
| [v0.17.0](releases/v0.17.0-rc.md) `ddad2b947` Early Heap | 473 / 4 | The 64 KiB bump allocator ran `Box`, `Vec`, `BTreeMap` and an OOM check after activation. | Superseded by the v0.18 reusable heap. Kept the allocation smoke. |
| [v0.18.0](releases/v0.18.0-rc.md) `6d19705b6` Slab/Page Heap | 480 / 4 | The 256 KiB heap used eight slab classes, zeroing and page runs. Live counters skipped an emptiness scan, but double-free detection still traversed the class list. | Corrected the movable host fixture and pointer provenance. Replaced list walks with per-page bitmaps, and checked page-run layout and tails before freeing. |
| [v0.18.1](releases/v0.18.1-rc.md) `203ce9cbe` Early Entropy And Generation Semantics | 490 / 4 | CPUID classification, hardware-test evidence, generation overflow and deterministic fallback were separate. QEMU reported no random tokens. | The DRBG prerequisite remains false. v0.37.0.8-9 own actual seed sampling and the generator. |

## Capabilities, objects and scheduling

| Tag and goal | Tests / VM | What the tag actually did | Review decision |
| --- | ---: | --- | --- |
| [v0.19.0](releases/v0.19.0-rc.md) `a24b82878` Capability Model Crate | 496 / 4 | `CapIdParts` split a 64-bit ID into a slot and a nonzero generation. Host tests exercised attenuation, revocation and redacted formatting. | Kept the checked codec. Removed `Capability::id_for_slot`: its object generation need not be the table slot generation. Reuse now has a regression test. |
| [v0.20.0](releases/v0.20.0-rc.md) `5f68f69e2` Kernel Capability Table | 505 / 4 | The fixed table created, checked, derived and revoked entries. QEMU ran the local capability lifecycle. | The later audited API replaced public unaudited revocation. A single table is not global revocation. |
| [v0.21.0](releases/v0.21.0-rc.md) `48d4c91f7` Memory Capabilities | 512 / 4 | `authorize_memory_map` constrained permissions and ranges before creating the checked mapping descriptor. QEMU showed read, write and escape denial. | Kept. This is authorization and descriptor construction, not a live user mapping. |
| [v0.22.0](releases/v0.22.0-rc.md) `aea0e44c3` Capability Audit Events | 516 / 4 | The audit sink saw derive, grant and revoke. QEMU reported three revoked slots and four capability faults. | Removed the unused unaudited root API. Both boot and test fixtures use audited mints. A trusted sink and input spec are not a production mint ticket. |
| [v0.23.0](releases/v0.23.0-rc.md) `e50d58d68` Object Model Crate | 521 / 4 | `ObjectGraph` held immutable nodes and traversed references and predecessor links on the host. | Kept as a graph model. No claim of on-disk recovery. |
| [v0.24.0](releases/v0.24.0-rc.md) `52d4ecae9` Kernel Object Registry | 532 / 4 | The registry tracked local objects, kinds and owners. Bounded memory subcaps, attenuation across owners and the IDT fallback were present. | Fixed the case where a recreated ID moved to another slot. A registry-wide generation floor now survives deletion order and is tested at exhaustion. Separate registry lifetimes are not covered. |
| [v0.25.0](releases/v0.25.0-rc.md) `7a64bac6d` Service Queue Model | 544 / 4 | The host ring modeled FIFO, wraparound, requests, completions and ordering labels. | Kept. Labels are not atomic publication or proof of a shared-memory queue. |
| [v0.26.0](releases/v0.26.0-rc.md) `679503fa2` Kernel Service Queues | 556 / 4 | `ServiceQueueSet` routed log, timer and object work. A log request completed in QEMU; the other two were pending. Owner checks came later. | Applied the later ownership rule to ring and pair occupancy too. Counts require the kernel-supplied owner ID. Removed state copying, comparison and occupancy from queue diagnostics. |
| [v0.27.0](releases/v0.27.0-rc.md) `f3ace45b4` Kernel Task Model | 565 / 4 | Four tasks exercised runnable, timer and message queues. Wrong cores and zero IDs were rejected and failed admissions returned ownership. | Kept linear checks for the small fixed queues. This is not a preemptible, IRQ-safe live scheduler. |
| [v0.28.0](releases/v0.28.0-rc.md) `1ce0b531a` Cooperative Executor | 570 / 4 | The executor dispatched A/B/A/B with one timer sleep and wake. It moved task records, not architectural contexts. | Fixed duplicate admissions while an ID is running or sleeping. Tests verify rejected-task ownership, error precedence, later yield and FIFO wake. |
| [v0.29.0](releases/v0.29.0-rc.md) `79703aa13` Scheduler Telemetry Baseline | 576 / 4 | Four decision records reported per-task run counts, queue depth and round-robin reason in QEMU. | Kept. The later executor already checks counters before moving a task. |

## Telemetry, policy and concurrency

| Tag and goal | Tests / VM | What the tag actually did | Review decision |
| --- | ---: | --- | --- |
| [v0.30.0](releases/v0.30.0-rc.md) `bb8cab01b` Telemetry Event Schema | 580 / 4 | The versioned ring recorded one boot, capability and scheduler event per smoke. Serial reported event counts and IDs, not yet individual records. | Kept its append-only, full-buffer error semantics. It is not a continuously draining ring. |
| [v0.31.0](releases/v0.31.0-rc.md) `b099692a6` Trace Export Tool | 593 / 4 | `trace-decode` parsed schema 1. The boot path printed fixed examples alongside the independent ring summary. | Now formats the three events read from the smoke ring and limits the opened log during reads. All 14 tagged boot logs from this version on and a fresh boot matched both schema fixtures. |
| [v0.32.0](releases/v0.32.0-rc.md) `960ca1b92` AI Policy Interface | 625 / 4 | Policy traits, manifest metadata validation, resource limits and a deterministic fallback ran without model inference. Invalid fallback configuration was rejected. | Fixed the producer to cap migration cost at the validator's fixed-point scale, including sums above 10,000. Manifest metadata does not authenticate a model. |
| [v0.33.0](releases/v0.33.0-rc.md) `c689d355b` Scheduler Policy Model Prototype | 631 / 4 | The heuristic scored bounded features. An enabled case selected the configured core; the disabled case returned local advice with zero confidence. | Kept advice separate from execution. Fallback core agreement does not prove a matching dispatch sequence. Compare both traces in v0.37.0.3. |
| [v0.33.1](releases/v0.33.1-rc.md) `693440b79` Concurrency Discipline | 641 / 4 | `EarlyLock`, software mask nesting, order tracking and poisoning ran in the single-core smoke. | Kept as models. Hardware interrupt masking and rank enforcement on every live lock are separate work. The heap now avoids list traversal under its own IRQ guard. |

## Core ownership and the fabric

| Tag and goal | Tests / VM | What the tag actually did | Review decision |
| --- | ---: | --- | --- |
| [v0.34.0](releases/v0.34.0-rc.md) `b1a93476e` AMP Core Data Structures | 650 / 4 | The bootstrap smoke used `CoreLocal`, role and capability metadata, telemetry, a registry and a sealed barrier. | Kept as local bookkeeping. Subsequent tags replaced the open state setter and added owner checks. |
| [v0.35.0](releases/v0.35.0-rc.md) `806ee0638` QEMU Multicore Topology Baseline | 670 / 4 | The QEMU configuration exposed four vCPUs. The BSP built four synthetic entries, assigned four roles and passed the barrier. | Kept. The model is not firmware discovery. The later queue owner rule is now applied to occupancy at each layer. |
| [v0.35.1](releases/v0.35.1-rc.md) `346d71f77` AP Startup Evidence Contract | 673 / 4 | A ticket and matching arrival bound the modeled transition to core, hardware ID, coordinator and staging epoch. | Kept the later consuming ticket. It is not proof of instruction execution by an AP. |
| [v0.35.2](releases/v0.35.2-rc.md) `c677c0249` AP Startup Preflight | 679 / 4 | Staged-only resources checked aligned, disjoint stacks, nonzero watchdog ticks and descriptor readiness. The strict CPU selector was added. | Kept dispatch blocked on shared descriptors. The tag used a 16 KiB minimum; 32 KiB and caller-supplied bounds arrived in v0.35.5. |
| [v0.35.3](releases/v0.35.3-rc.md) `1d5f01b3b` AP Startup State Table | 683 / 4 | `CoreStartupJointState` validated hardware, assignment and local state combinations and transitions. QEMU reported the table check. | Kept the table. Subsequent restrictions on online quarantine and staging supersede this version. |
| [v0.35.4](releases/v0.35.4-rc.md) `070dc71e4` Multi-Domain Hardening Blockers | 689 / 4 | Partial. CPUID-gated speculative-control selection, admitted MSRs and boolean reporting landed. The entropy path detected features, not hardware samples. | Kept token output disabled. Sampling, DRBG, KASLR, live IRQ proof and per-core IDT work are not demonstrated by the tag. Removed the unaudited mint route in this review. |
| [v0.35.5](releases/v0.35.5-rc.md) `4516f6085` x86_64 QEMU AP Startup | 693 / 4 | Partial. Consuming preflight and `ApStartupDispatchToken` were present. The VM reported both execution and dispatch blocked. It did not emit the planned AP boot marker. | Preserved the block. The plan now explicitly distinguishes token modeling from the unfulfilled launch, per-core setup, watchdog and arrival goals. |
| [v0.36.0](releases/v0.36.0-rc.md) `0a422abd5` Core-to-Core Ping/Pong | 697 / 4 | Two sequential directions exercised ping 1, pong 2 and two backpressure events. The tag had route checks but lacked several planned negative tests. | Removed cloning of the sequence allocator. Preflighted exhaustion, verified ordering labels both ways and added endpoint, route, empty, reply and counter tests. No AP transport. |
| [v0.37.0](releases/v0.37.0-rc.md) `acfbc8b1f` Capability Grant Over IPC | 702 / 4 | Two tables, one registry, a grant message, denied operations and a revoke notification ran on the BSP. Registry resolution saw revocation. | Revocation now checks the registry record rather than caller-supplied freshness. Smoke checks live resolution before and after the bump. Registry revoke audit: v0.37.0.3. No atomic cross-core grant or strong revocation. |
| [v0.37.0.1](releases/v0.37.0.1-rc.md) `f0a5b604d` Protocol Specification Gate | 703 / 4 | Eight TLA+ modules covered grant, queue, revoke, three edge models and two AP models. All 60 configured TLC cases behaved as specified. | Kept the specifications. Passing 21 positive and 39 expected-violation cases does not establish Rust refinement, hardware ordering or live AP behavior. |
