# Executable protocol specifications

Status: part of the [v0.37.0.1 specification gate](RELEASE_PLAN.md#v03701---protocol-specification-gate).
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

### Grant refinement boundary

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
loss of all witnesses, or the Rust implementation. The v0.37.1.2 grant
milestone must close the commit-to-activation window before live use.

## Fabric queue

[FabricQueue.tla](../models/protocols/FabricQueue.tla) models a single
trusted producer and consumer in one link incarnation. The
[positive configuration](../models/protocols/FabricQueue.cfg) explores five
publications at capacities one and two, with zero or one pre-publication
cancellation. Physical indices wrap; logical sequences never wrap. Request
IDs stand in for payloads; a retry uses a fresh ID without consuming a
sequence. Full and empty retries leave the state unchanged.

| Action | Contract and future Rust trace |
| --- | --- |
| `Stage`, `Cancel` | Producer owns the draft. Record the request ID, physical slot and generation. Cancellation clears the draft before retry. It cannot retract a published message. |
| `Publish`, `AcquireTail` | Enqueue takes effect at the producer's release of `tail`. The consumer records its acquired `seenTail` before reading. |
| `Read`, `Ack` | Match the expected generation and copy the payload. Dequeue completes at release of `head` after the copy. |
| `AcquireHead`, `Scrub` | The producer records `seenHead` and clears acknowledged slots in order. Only advancement of `scrubbed` permits physical reuse. |

TLC compares the delivered prefix and every unsanitized published slot
against the publication history. Under weak fairness of both endpoints,
including eventual cursor refresh, all five requests must drain and storage
must end empty. CI requires specific invariant failures for
[reading before publication](../models/protocols/QueueEarlyRead.cfg),
[skipping acknowledgement acquisition](../models/protocols/QueueEarlyScrub.cfg),
[leaving a cancelled draft](../models/protocols/QueueDirtyCancel.cfg) and
[reusing a sequence after wrap](../models/protocols/QueueStaleGeneration.cfg).

The current [ServiceRingQueue](../crates/aesynx-ipc/src/service_queue.rs)
and [host ring](../models/aesynx-ipc-model/src/ring.rs) are sequential.
Their ordering labels do not implement these steps. The model assumes
release/acquire visibility; it does not prove Rust atomic ordering, padding
scrubbing, interrupt exclusion, doorbell delivery, counter retirement or
AP execution. Those require separate v0.37.8 evidence.

## Revocation

[Revoke.tla](../models/protocols/Revoke.tla) follows one object-wide
transaction and two required participants from a fixed topology snapshot.
The model does not construct that set. In v0.37.9 it must also include
owners of pending retirements on detached edges within the revoke scope.
Each may start one operation under an existing owner-recorded lease before
its local fence. The model assumes no new proof issuance during preparation.
Neither an epoch bump nor a timeout counts as a participant acknowledgement.

| Action | Contract and future Rust trace |
| --- | --- |
| `Prepare`, `Freeze` | Bind object incarnation, old and new epochs, transaction ID, coordinator incarnation, participant set and revoke class. Record each local deny fence. |
| `Begin`, `Complete` | Distinguish the authorization point from an irreversible side effect. Record the participant, lease and operation ID. |
| `Discharge` | Record mapping teardown before serialized TLB completion, delegation invalidation, DMA drain, IPC resolution and pending grant cancellation. |
| `Acknowledge`, `Commit` | The journal decision linearizes success only after both participants acknowledge. Prospective requires fences; strong additionally requires all obligations and accepted operations to drain. |
| `Timeout`, `NotifyUncontained` | Record failure. If confirmation is incomplete, return `FailedUncontained` without waiting for isolation or discharging work. |
| `Isolate`, `RecordFence` | Distinguish a local fence or verified hardware stop from receipt of its evidence in the coordinator journal. Neither proves drain. |
| `Report` | Record final success or containment. If the caller is still waiting, return `Revoked` for commit or `FailedContained` for contained failure. Never revise an earlier reply. |
| `Crash`, `Recover` | Before final reporting, recover the decision and any caller reply or resume preparation. Record the new owner incarnation and journal evidence. |

The [healthy run](../models/protocols/RevokeHealthy.cfg) requires success
under weak fairness of forward work, including recovery. In the
[timeout run](../models/protocols/Revoke.cfg), participants need not respond.
Preparation, recovery, timeout while waiting, commit when ready and reporting
must each eventually run if continuously enabled. One coordinator crash is
allowed. Timeout alone is not containment: until fenced, an unreachable
participant may still start work using an old lease. Containment stops new
starts but does not erase accepted work or change failure to success.
Final reporting assumes a platform can enforce isolation if late fences
never arrive and that all confirmations eventually reach the journal.
The [caller progress run](../models/protocols/RevokeResponsive.cfg)
drops both assumptions: with fair coordinator recovery, timeout and reply
processing, the caller eventually gets one stable result. No time bound is
proved. The [outage run](../models/protocols/RevokeOutage.cfg) forces both
participants and hardware isolation to remain unavailable. The caller gets
`FailedUncontained` while quarantine continues. No reply by itself permits
resource reuse: require independent evidence of full drain.
The [missing evidence run](../models/protocols/RevokeMissingEvidence.cfg)
stops both peers but delivers only one confirmation. The caller still gets
`FailedUncontained` and no final containment report. A
[negative control](../models/protocols/RevokeTrustRemote.cfg) checks that
reading remote fence state in place of recorded evidence fails.
The [recovery run](../models/protocols/RevokeRecovery.cfg) requires one
late fence and one platform isolation in either order after notification,
preserving the first reply and all obligations without inferring acknowledgements.

CI checks counterexamples for [a stale proof](../models/protocols/RevokeCachedProof.cfg),
[freeze without drain](../models/protocols/RevokeFreezeOnly.cfg),
[timeout treated as success](../models/protocols/RevokeTimeout.cfg),
[report before containment](../models/protocols/RevokeEarlyReport.cfg) and
[a forgotten decision](../models/protocols/RevokeForget.cfg). A separate
[prospective witness](../models/protocols/RevokeProspective.cfg) requires
an accepted operation to be able to finish after successful return. That
trace must be impossible for strong revocation.

The current [RevocationEpochStore](../crates/aesynx-cap/src/revocation.rs)
and [ObjectRegistry](../crates/aesynx-object/src/registry.rs) implement local
epoch and liveness checks, not this distributed protocol. The model assumes
an intact journal, a fenced predecessor and authentic acknowledgements.
Duplicate decisions stutter. It does not prove wire replay handling, selective
lineage semantics, real TLB or DMA completion, or safe physical reclamation.

## Derived objects

These are three separate finite checks, not a proof of their composition.
They follow a single-parent dependency, not a graph with shared children.

### Creation and publication

[EdgeCreate](../models/protocols/EdgeCreate.tla) considers a fresh child,
one or two proposed parents, live or unavailable parent authority, and
parent depths zero through two (maximum child depth two). Only a live single
parent with room for another level can reserve anything. A parent-local
audit placeholder and journal entry precede child and destination approvals.
The commit consumes the original owner's permit and makes the outgoing
edge discoverable. Finalized evidence can arrive at the child before or after
a separate freeze message. The child checks its own publication fence, not
a supposedly atomic read of a remote parent's state.

The [healthy run](../models/protocols/EdgeHealthy.cfg) requires publication.
The [general run](../models/protocols/EdgeCreate.cfg) includes abort, parent
freeze and one crash. A replacement can abort an undecided attempt or replay
a surviving decision, never recreate the permit. A parent freeze request
blocks new commits. If the child fence wins, even a delayed certificate
produces `committedButRevoked`. If publication wins, the local fence removes
usability without rewriting the historical outcome. The parent cannot
report a completed freeze for a committed edge before that fence is installed.
Both runs assume weak fairness of forward work or available recovery.
Negative checks cover a second parent, a stale certificate and a replacement
owner attempting a new commit.

### Promotion and cascade

[EdgeLifecycle](../models/protocols/EdgeLifecycle.tla) starts with a published
chain of three objects. It races promotion of the leaf with withdrawal of
approvals, one owner failure and revocation starting at any node. The
parent journal orders promotion against admission of a revoke for that
path. Each affected owner must remove its node from the usable set before
retirement is acknowledged. Unrelated nodes retain access. Controls check
both a skipped fence and a [fence that leaves access usable](../models/protocols/EdgeKeepUsable.cfg).
This assumes a common ordering point for conflicting
decisions, not simultaneous execution across all owners.

The parent journal atomically detaches the dependency, records a fresh
**inactive** root with the intersection of requested, child and policy
rights, and appends immutable provenance. This does not disable the old
leaf on its owner. The journal retains a retirement obligation outside the
detached subtree. The leaf owner fences the old incarnation, then the
parent records its acknowledgement. Until then neither root activation
nor completion of a revoke on the old path is allowed. Once acknowledged,
these can proceed in either order. Provenance cannot revoke the fresh root.

The [promotion run](../models/protocols/EdgePromotion.cfg) forces successful
detachment and delays the old leaf fence until both source and parent have
retired. Both it and the
[general run](../models/protocols/EdgeLifecycle.cfg) assume weak fairness
of enabled progress, including replacement after a crash. Negative checks
cover widened rights, promotion during a freeze, treating provenance as
authority and finishing before every affected node retires. Three controls
check [completion with a usable old leaf](../models/protocols/EdgeSkipOldLeaf.cfg),
[completion without acknowledgement](../models/protocols/EdgeAssumeAck.cfg)
and [early activation](../models/protocols/EdgeEarlyActivation.cfg).

### Missing evidence

[EdgeRecovery](../models/protocols/EdgeRecovery.tla) starts in quarantine
before publication. Historical journal truth is distinct from available
evidence. A verified decision can resume processing before destructive
fencing. Otherwise, terminal `ResourceLost` requires all three roles fenced,
candidate references retired and a replay tombstone installed. It does not
rewrite the journal. Physical reclamation additionally requires draining
pins, mappings, TLB obligations and DMA. The tombstone survives reclamation.

The [general run](../models/protocols/EdgeRecovery.cfg) assumes no fairness:
quarantine can persist. The [cleanup run](../models/protocols/EdgeCleanup.cfg)
assumes available fences, drain evidence and weakly fair cleanup, including
delivery of one delayed record. Negative checks cover timeout alone being
treated as loss, delayed replay acceptance and premature backing reuse.

### Derived-object refinement boundary

The current [ObjectRegistry](../crates/aesynx-object/src/registry.rs)
creates and resolves objects locally. These are future trace requirements,
not new Rust APIs:

| Model actions | Required Rust trace for later conformance |
| --- | --- |
| `Prepare`, `Reserve`, `Commit` | Parent journal transaction, owner incarnations, reservation generations, audit placeholder and permit consumption. |
| `ApplyCertificate`, `Publish` | Outgoing and inbound edge generation, parent epoch, child incarnation, pinned policy and publication result. |
| `Promote`, `RequestFreeze`, `FenceNext`, `Retire` | Parent lineage, child-side approval, destination table, old and new incarnations, resulting rights, provenance link and traversal cursor. |
| `RetireOldLeaf`, `AckOldLeaf`, `ActivateRoot`, `Finish` | Old owner fence, journal receipt bound to the promotion and old incarnation, then destination activation and old-path completion as distinct events. |
| `RecoverEvidence`, `SealLoss`, `Reclaim` | Decision witness, participant fences, retired references, tombstone identity and outstanding backing obligations. |

These checks abstract placement, identity and reservation evidence as fixed
roles or approvals. The [authority family](RELEASE_PLAN.md#authority-family-contract)
requirements for canonical manifests,
capacity accounting, placement, contention, audit storage and wire replay
still need separate evidence. No multi-parent publication is supported.

## AP startup and fencing

[ApStartup](../models/protocols/ApStartup.tla) follows one bootstrap CPU and
one application processor (AP) slot in a single boot. It explores two launch
attempts, a duplicate or replacement hardware ID, topology changes, delayed
arrivals and replay of the previous online identity.

- The [general run](../models/protocols/ApStartup.cfg) assumes weak fairness
  of timeout for an attempt that stays pending. It requires no reset or
  restart. In the permanent profile, a timeout is terminal until reboot.
- The [restart run](../models/protocols/ApHealthy.cfg) models a future
  platform that can fence an offline AP before reusing its hardware ID.
  Two successful launches must produce two different incarnations.
- The [timeout run](../models/protocols/ApAfterTimeout.cfg) instead times
  out the first dispatch. The second attempt mints the first live identity.
  Both future runs assume weak fairness of their specified launch paths.

| Transition | Required Rust trace for later conformance |
| --- | --- |
| `Stage`, `Publish` | [CoreTopology](../crates/aesynx-core/src/topology.rs) discovery and ticket generation, bootstrap owner, APIC ID and topology snapshot. Bind [dispatch preflight](../crates/aesynx-core/src/startup_preflight.rs) to the page root, trampoline, parameter page, guarded stack, SIPI generation, doorbell and timer contract. |
| `Arrive`, `Timeout` | [CoreStartupArrival](../crates/aesynx-core/src/startup.rs) evidence, consumption and parameter sealing, or revocation and quarantine. Only a matching successful attempt mints an incarnation. |
| `Offline`, `Fence`, `Route` | Retire the online incarnation, record execution fencing, advance topology and compare boot, logical core, incarnation, endpoint, link and table identity before accepting work. |

Negative controls cover duplicate hardware IDs, late arrival, retry despite
permanent quarantine, reuse without fencing, stale attempts, stale topology,
wrong page root, writable parameters and old routing evidence. A descriptor
field is a symbolic identifier, not a physical address. The model assumes
publication and consumption ordering and an effective platform fence.
It does not execute INIT/SIPI, validate CPU barriers, implement hotplug or
enable live AP queues. Restart remains prohibited pending
v0.37.11 fencing and v0.37.13 live restart evidence.

[ApParallel](../models/protocols/ApParallel.tla) exercises two launches in
either arrival order. Both ticket holders eventually arrive. One run forces
[arrival before the second launch](../models/protocols/ApEarlyArrival.cfg);
another forces [membership change between arrivals](../models/protocols/ApSplitMembership.cfg)
with both tickets already issued. Each decision uses membership at arrival:
the first remains valid and the second ticket is rejected as stale.
Staging and online transitions advance the registry revision, not the
membership snapshot. The model rejects a stale membership snapshot but
does not invalidate a sibling's launch on ordinary progress. Today's Rust
code compares each ticket to its own staged epoch; independent membership
tracking is a future requirement, not an implemented Rust mechanism.

## Release boundary

[cases.txt](../models/protocols/cases.txt) lists the module, configuration
and, for negative controls, the expected property name and optional
`action` category. CI runs these exact cases. A tool failure or a different
counterexample is not a pass.

The release validator requires positive and negative cases and nonempty
sources and configurations as soon as the following candidate notes exist:

| Candidate | Required modules |
| --- | --- |
| v0.37.0.1 | All seven modules below |
| v0.37.1 | Grant, EdgeCreate, EdgeLifecycle, EdgeRecovery |
| v0.37.8 | FabricQueue |
| v0.37.9 | Revoke |
| v0.37.11 | ApStartup |

The v0.37.1 row remains the start of the entire authority family. The Rust
work is split across v0.37.1 through v0.37.1.7; that split does not postpone
any existing model check. Likewise the storage work at v0.37.7.6 uses the
existing FabricQueue specification before live integration at v0.37.8.
Revoke applies from v0.37.9 through the integrated model at v0.37.9.5.
These implementation dependencies do not change the validator table.

This structural check does not replace execution. Rust trace refinement
belongs to v0.37.12. Live fault traces are compared separately in v0.37.12.1.
