# Executable protocol specifications

Status: first part of the [v0.37.0.1 specification gate](RELEASE_PLAN.md#v03701---protocol-specification-gate).
These are host-side design checks, not claims about live kernel behavior.

Run `scripts/check-protocols.sh` with Java, curl and sha256sum. The script
downloads [TLA+ tools v1.8.0](https://github.com/tlaplus/tlaplus/releases/tag/v1.8.0)
to `target/` on first use and verifies the copy it executes. TLC explores the
finite state graph and checks temporal properties, which individual Rust
example traces cannot do. It is not a Cargo or boot dependency.

## Transactional grants

[Grant.tla](../models/protocols/Grant.tla) models one immutable request,
one sender, one receiver slot and one surviving coordinator journal. Both
copy and move begin with a source that can read and grant. Only read is
delegable in this example. Requests also include an unauthorized write
and an attempt to delegate grant authority.

- [Healthy](../models/protocols/GrantHealthy.cfg): both eligible modes must
  reach a usable receiver on reliable delivery. Weak fairness of forward
  progress excludes an indefinitely idle coordinator.
- [General](../models/protocols/Grant.cfg): acceptance may race timeout,
  rejection, pre-decision revocation or one coordinator crash. A move freezes
  the sender on reservation. The journal decision is final, even if the
  coordinator crashes before publication. Abort empties the receiver and
  restores the sender unless revoked. No network fairness is assumed.
  Termination requires weak fairness for reservation, recovery, timeout or
  abort while pending, and applying a decision. A timeout is an abstract
  action, not a measured deadline.
- [Negative control](../models/protocols/GrantPremature.cfg): deliberately
  activate the receiver on acceptance. Only TLC's invariant failure for
  `CommitBeforeUse` counts as the expected result.

## Rust refinement boundary

The current [table grant](../crates/aesynx-cap/src/table.rs) installs the
receiver immediately. The [IPC smoke](../crates/aesynx-kernel/src/capability_ipc_smoke.rs)
reports that grant; it does not implement these transaction phases.

| Model | Required Rust trace for later conformance |
| --- | --- |
| `Reserve`, `sender`, `receiver` | CapabilityTable source and reserved destination IDs, table incarnations, frozen generation and copy/move mode. |
| `Propose`, `Accept`, `requested` | MessageHeader source, destination, kind, sequence and reply correlation plus a separate transaction ID and immutable rights. |
| `Revoke`, `revoked` | RevocationEpochStore epoch change before the final live authorization check. |
| `Commit`, `Abort`, `decision` | Journal shard, transaction ID, decision epoch, outcome and timeout or cancellation reason. |
| `Crash`, `Recover`, `Finish` | Recovery owner incarnation, surviving decision evidence and both resulting slot states. |

Same-transaction redelivery is abstracted as stuttering. This does not check
wire-level deduplication, competing transactions, post-commit revocation,
loss of all witnesses, or the Rust implementation. Queue, revoke, derived-edge
and AP-fencing models and release-note enforcement remain outstanding.
Rust trace refinement is a separate v0.37.12 gate.
