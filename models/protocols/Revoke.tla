----------------------------- MODULE Revoke -----------------------------
\* One object, one old epoch, two lease holders from a fixed topology snapshot.
\* The owner releases no new proofs once Prepare starts. An existing lease
\* may still start one operation locally until its holder installs the fence.
CONSTANT Fault
Peers == {"cpu", "device"}
Obligations(p) == IF p = "cpu" THEN {"mapping", "tlb", "delegation"}
                               ELSE {"dma", "ipc", "grant"}
AllWork == UNION {Obligations(p) : p \in Peers}

VARIABLES kind, owner, phase, fenced, acked, pending, started, effects,
          timedOut, reported
vars == <<kind, owner, phase, fenced, acked, pending, started, effects,
          timedOut, reported>>

Running == owner # "down"
Decided == phase \in {"commit", "quarantine"}
Drained(p) == /\ pending \cap Obligations(p) = {}
              /\ p \notin (started \ effects)

Init ==
    /\ kind \in {"prospective", "strong"}
    /\ owner = "original" /\ phase = "live"
    /\ fenced = {} /\ acked = {} /\ pending = AllWork
    /\ started = {} /\ effects = {}
    /\ timedOut = {} /\ reported = FALSE

Prepare ==
    /\ Running /\ phase = "live"
    /\ phase' = "freezing"
    /\ UNCHANGED <<kind, owner, fenced, acked, pending, started, effects,
                   timedOut, reported>>

Begin(p) ==
    /\ p \notin started
    /\ (p \notin fenced \/ Fault = "cachedProof")
    /\ started' = started \cup {p}
    /\ UNCHANGED <<kind, owner, phase, fenced, acked, pending, effects,
                   timedOut, reported>>

\* Effects are irreversible. An operation accepted before a prospective
\* decision can still finish after that decision has been returned.
Complete(p) ==
    /\ p \in (started \ effects)
    /\ effects' = effects \cup {p}
    /\ UNCHANGED <<kind, owner, phase, fenced, acked, pending, started,
                   timedOut, reported>>

Freeze(p) ==
    /\ phase = "freezing" /\ p \notin fenced
    /\ fenced' = fenced \cup {p}
    /\ UNCHANGED <<kind, owner, phase, acked, pending, started, effects,
                   timedOut, reported>>

\* Each discharge represents completed work, not a request to perform it.
\* TLB completion requires teardown first; the other classes can interleave.
Discharge(p, work) ==
    /\ phase = "freezing" /\ kind = "strong" /\ p \in fenced
    /\ work \in (pending \cap Obligations(p))
    /\ (work # "tlb" \/ "mapping" \notin pending)
    /\ pending' = pending \ {work}
    /\ UNCHANGED <<kind, owner, phase, fenced, acked, started, effects,
                   timedOut, reported>>

Acknowledge(p) ==
    /\ Running /\ phase = "freezing" /\ p \in (fenced \ acked)
    /\ (kind = "prospective" \/ Drained(p) \/ Fault = "freezeOnly")
    /\ acked' = acked \cup {p}
    /\ UNCHANGED <<kind, owner, phase, fenced, pending, started, effects,
                   timedOut, reported>>

\* A single journal decision advances the epoch. Only a successful commit
\* linearizes revocation; repeated decision delivery is a stuttering step.
Commit ==
    /\ Running /\ phase = "freezing" /\ acked = Peers
    /\ phase' = "commit"
    /\ UNCHANGED <<kind, owner, fenced, acked, pending, started, effects,
                   timedOut, reported>>

\* Quarantine aborts this attempt without thawing the object. A timed-out
\* peer may still execute and its resources are NOT safe to recycle.
Timeout(p) ==
    /\ Running /\ phase = "freezing" /\ p \notin acked
    /\ timedOut' = {p}
    /\ phase' = IF Fault = "timeoutSuccess" THEN "commit" ELSE "quarantine"
    /\ UNCHANGED <<kind, owner, fenced, acked, pending, started, effects,
                   reported>>

Report ==
    /\ Running /\ Decided /\ ~reported
    /\ reported' = TRUE
    /\ UNCHANGED <<kind, owner, phase, fenced, acked, pending, started,
                   effects, timedOut>>

\* One crash at any point before return. The replacement fences its
\* predecessor and recovers the same transaction and surviving journal.
Crash ==
    /\ owner = "original" /\ ~reported
    /\ owner' = "down"
    /\ UNCHANGED <<kind, phase, fenced, acked, pending, started, effects,
                   timedOut, reported>>

Recover ==
    /\ owner = "down"
    /\ owner' = "replacement"
    /\ phase' = IF Fault = "forgetDecision" /\ Decided THEN "live" ELSE phase
    /\ UNCHANGED <<kind, fenced, acked, pending, started, effects,
                   timedOut, reported>>

Participant == \E p \in Peers :
    \/ Begin(p) \/ Complete(p) \/ Freeze(p) \/ Acknowledge(p)
    \/ \E work \in Obligations(p) : Discharge(p, work)

Forward == Prepare \/ Participant \/ Commit \/ Report \/ Recover
HealthyNext == Forward \/ Crash \/ (reported /\ UNCHANGED vars)
Next == HealthyNext \/ (\E p \in Peers : Timeout(p))

\* All non-stuttering steps are bounded. With reliable participants, weak
\* fairness of forward work suffices. Otherwise require only owner scheduling,
\* failover and a timeout when a required acknowledgement remains missing.
Healthy == Init /\ [][HealthyNext]_vars /\ WF_vars(Forward)
Spec == Init /\ [][Next]_vars /\ WF_vars(Prepare) /\ WF_vars(Recover)
             /\ WF_vars(Commit) /\ WF_vars(Report)
             /\ WF_vars(\E p \in Peers : Timeout(p))

AllFenced == phase = "commit" => (fenced = Peers /\ acked = Peers)
NoLateStart == [][phase = "commit" => started' = started]_vars
StrongDrained == (phase = "commit" /\ kind = "strong") =>
                 (pending = {} /\ started = effects)
TimeoutIsFailure == timedOut # {} => phase = "quarantine"
OrderedFlush == "mapping" \in pending => "tlb" \in pending
SoundAck == \A p \in acked : p \in fenced /\ (kind = "prospective" \/ Drained(p))
StableDecision == [][Decided => phase' = phase]_vars
EffectsPersist == [][effects \subseteq effects']_vars
Returned(k) == reported /\ phase = "commit" /\ kind = k
StrongReturn == [][Returned("strong") => effects' = effects]_vars
ProspectiveOverclaim == [][Returned("prospective") => effects' = effects]_vars
Succeeds == <>(reported /\ phase = "commit")
Terminates == <>(reported /\ Decided)
=============================================================================
