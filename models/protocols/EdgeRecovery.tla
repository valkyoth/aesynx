-------------------------- MODULE EdgeRecovery --------------------------
\* A single unpublished child after coordinator failure. "journal" is the
\* historical decision, not knowledge available to the recovery authority.
CONSTANT Fault
Owners == {"parent", "child", "destination"}
References == {"handle", "capability", "certificate"}
Obligations == {"pin", "mapping", "dma", "tlb"}

VARIABLES journal, resolution, fenced, candidates, pending, tombstone,
          delayed, reclaimed
vars == <<journal, resolution, fenced, candidates, pending, tombstone,
          delayed, reclaimed>>
Quarantined == resolution = "quarantined"
Lost == resolution = "resourceLost"

Init ==
    /\ journal \in {"committed", "aborted", "undecided"}
    /\ resolution = "quarantined" /\ fenced = {} /\ candidates = References
    /\ pending = Obligations /\ tombstone = FALSE
    /\ delayed = "waiting" /\ reclaimed = FALSE

\* A verified decision can resume the normal protocol only before destructive
\* fencing begins. A timeout is not evidence. Resume never publishes a handle.
RecoverEvidence ==
    /\ Quarantined /\ fenced = {} /\ journal # "undecided"
    /\ resolution' = IF journal = "committed" THEN "resume" ELSE "abort"
    /\ UNCHANGED <<journal, fenced, candidates, pending, tombstone, delayed, reclaimed>>

Fence(p) ==
    /\ Quarantined /\ p \notin fenced
    /\ fenced' = fenced \cup {p}
    /\ UNCHANGED <<journal, resolution, candidates, pending, tombstone, delayed, reclaimed>>

Retire(r) ==
    /\ Quarantined /\ fenced = Owners /\ r \in candidates
    /\ candidates' = candidates \ {r}
    /\ UNCHANGED <<journal, resolution, fenced, pending, tombstone, delayed, reclaimed>>

\* Installing the tombstone and recording loss is one durable step. This
\* does not change the historical decision or make physical reuse safe.
SealLoss ==
    /\ Quarantined
    /\ ((fenced = Owners /\ candidates = {}) \/ Fault = "timeoutLoss")
    /\ tombstone' = TRUE /\ resolution' = "resourceLost"
    /\ UNCHANGED <<journal, fenced, candidates, pending, delayed, reclaimed>>

\* Replay a matching old certificate (or abort record) even after sealing.
Replay ==
    /\ Lost /\ delayed = "waiting"
    /\ delayed' = IF (tombstone /\ fenced = Owners) /\ Fault # "acceptReplay"
                  THEN "rejected" ELSE "accepted"
    /\ UNCHANGED <<journal, resolution, fenced, candidates, pending, tombstone, reclaimed>>

Drain(work) ==
    /\ Lost /\ work \in pending
    /\ (work # "tlb" \/ "mapping" \notin pending)
    /\ pending' = pending \ {work}
    /\ UNCHANGED <<journal, resolution, fenced, candidates, tombstone, delayed, reclaimed>>

Reclaim ==
    /\ Lost /\ ~reclaimed /\ (pending = {} \/ Fault = "earlyReuse")
    /\ reclaimed' = TRUE
    /\ UNCHANGED <<journal, resolution, fenced, candidates, pending, tombstone, delayed>>

Cleanup == (\E p \in Owners : Fence(p)) \/ (\E r \in References : Retire(r))
           \/ SealLoss \/ Replay \/ (\E w \in Obligations : Drain(w)) \/ Reclaim
Finished == Lost /\ reclaimed /\ delayed = "rejected"

\* No fairness in the general model: inability to prove a fence or drain
\* can leave the record quarantined or the backing pinned indefinitely.
Spec == Init /\ [][RecoverEvidence \/ Cleanup \/ UNCHANGED vars]_vars
\* With all fencing and drain evidence available, cleanup must complete.
FencedCleanup == Init /\ [][Cleanup \/ (Finished /\ UNCHANGED vars)]_vars
                 /\ WF_vars(Cleanup)

LossRequiresFences == Lost => (fenced = Owners /\ candidates = {} /\ tombstone)
NoReplay == delayed # "accepted"
SafeReuse == reclaimed => (Lost /\ pending = {} /\ tombstone)
EvidenceOnly == /\ (resolution = "resume" => journal = "committed")
                /\ (resolution = "abort" => journal = "aborted")
DecisionUnchanged == [][journal' = journal]_vars
TerminalLoss == [][Lost => resolution' = resolution]_vars
Progress == <>Finished
=============================================================================
