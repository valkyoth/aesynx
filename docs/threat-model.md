# Aesynx Threat Model

Status: baseline

This document defines the threats Aesynx is expected to handle as the project
grows. It is not a claim that the implementation handles all of them today.

## Assets

Aesynx protects:

- Kernel memory and control flow.
- Capability objects and revocation state.
- Address spaces, page tables, and object mappings.
- IPC queues and message integrity.
- Driver MMIO, IRQ, and DMA authority.
- Object graph metadata and content.
- WASM component manifests and granted authorities.
- Telemetry streams and AI policy inputs.
- Build, release, and supply-chain metadata.

## Trust Boundaries

Primary trust boundaries:

- Bootloader to kernel handoff.
- Kernel to userspace runtime.
- Kernel to driver services.
- Driver service to hardware device.
- Userspace command to shell runtime.
- WASM component to host capability surface.
- Telemetry collection to AI-assisted policy engine.
- Repository source to release artifact.

### QEMU Trust Assumptions

The v1.0.0 target trusts the host, QEMU, emulated devices, firmware,
boot producer and privileged CPU drivers. Private roots and per-CPU
ownership reduce accidental interference; they do not contain arbitrary
ring-0 execution. A verified index authenticates components relative to
the configured key policy. It cannot authenticate a replaceable kernel
that supplies that policy. Verified boot is a separate post-1.0 track.

The following are planned boundaries, not claims about the current kernel:

| Failure or untrusted input | Required response | First evidence |
| --- | --- | --- |
| Missing CPU or delayed stop reply | Withdraw admission. Keep unknown execution, confirmed stop and drained obligations distinct. Preserve charges until each reuse condition holds. | v0.37.0.16, v0.37.9.5, v0.37.11.2 |
| Incorrect coordination, journal, directory or quota report | Check participant-issued evidence, current incarnation and local rights. Name facts that still require trusted witnesses. Deny dependent work when evidence is missing. | v0.37.7.5 model, v0.48.3.1 services |
| Loader or application requests more than its grant | Independently validate the sealed plan, accepted transfer slots, scoped rights and budgets. Never grant from a signature alone. | v0.46.4.1, v0.47.2 family, v0.51.3 |
| Lost, slow or inconsistent audit collector | Preserve reserved evidence at the owner. Deny expansion without required evidence, permit authority reduction and expose gaps or unconfirmed tails. | v0.37.0.3, v0.48.5 |
| Unexpected initial authority | Compare per-owner reports with the declared initial graph. Do not equate that checkpoint with continuous control of all information flows. | v0.48.7, v0.62.0 |

## Attacker Model

Aesynx assumes attackers may:

- Run untrusted userspace components.
- Submit malicious WASM components or command manifests.
- Attempt to forge, reuse, or over-broaden capabilities.
- Send malformed IPC messages.
- Trigger parser edge cases in manifests and structured pipeline data.
- Abuse driver interfaces, MMIO windows, IRQ routing, or DMA authority.
- Try to poison telemetry used by AI-assisted decisions.
- Modify dependency or build metadata through supply-chain compromise.
- Exploit kernel bugs through QEMU inputs before hardware support exists.

Aesynx does not assume early versions can resist:

- Physical attacks.
- Malicious firmware.
- Compromised host operating systems running QEMU.
- Side-channel attacks not explicitly modeled in a given release.
- Arbitrary hardware DMA without IOMMU enforcement or trusted-degraded mode.

## Security Objectives

The design should enforce:

- No ambient authority by default.
- Capability checks before object, memory, device, and IPC access.
- Generation and revocation checks for authority-bearing handles.
- Explicit authority transfer through audited grant paths.
- Deterministic fallback when AI-assisted policy is unavailable or rejected.
- Structured telemetry redaction before data reaches assistive tools; raw
  telemetry snapshots are not valid AI-policy inputs.
- Small modules that can be reviewed, fuzzed, and model-tested.
- Release tags blocked until checks and pentest evidence are complete.

## Non-Goals Before 1.0

Before the QEMU 1.0 release, Aesynx does not promise:

- POSIX or Unix compatibility.
- General desktop usability.
- Production hardware certification.
- Full formal verification.
- Complete side-channel resistance.
- Broad third-party driver support.
- High-assurance or military suitability. A later assessment in v2.1
  applies only to its named machine, firmware, configuration and workload.

## Required Evidence

Security-sensitive milestones should add:

- Unit or model tests for authority checks.
- Negative tests for malformed inputs.
- Fuzz targets when parsers appear.
- QEMU smoke tests when boot behavior exists.
- Typed validation wrappers for caller-supplied identifiers before they are
  used as indices, queue selectors, core selectors, object selectors, or
  authority-bearing handles.
- A release pentest report before tagging.
