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
          timedOut, reported, result
vars == <<kind, owner, phase, fenced, acked, pending, started, effects,
          timedOut, reported, result>>

Running == owner # "down"
Decided == phase \in {"commit", "quarantine"}
Contained == phase = "quarantine" /\ fenced = Peers
Drained(p) == /\ pending \cap Obligations(p) = {}
              /\ p \notin (started \ effects)

Init ==
    /\ kind \in {"prospective", "strong"}
    /\ owner = "original" /\ phase = "live"
    /\ fenced = {} /\ acked = {} /\ pending = AllWork
    /\ started = {} /\ effects = {}
    /\ timedOut = {} /\ reported = FALSE /\ result = "waiting"

Prepare ==
    /\ Running /\ phase = "live"
    /\ phase' = "freezing"
    /\ UNCHANGED <<kind, owner, fenced, acked, pending, started, effects,
                   timedOut, reported, result>>

Begin(p) ==
    /\ p \notin started
    /\ (p \notin fenced \/ Fault = "cachedProof")
    /\ started' = started \cup {p}
    /\ UNCHANGED <<kind, owner, phase, fenced, acked, pending, effects,
                   timedOut, reported, result>>

\* Effects are irreversible. An operation accepted before a prospective
\* decision can still finish after that decision has been returned.
Complete(p) ==
    /\ p \in (started \ effects)
    /\ effects' = effects \cup {p}
    /\ UNCHANGED <<kind, owner, phase, fenced, acked, pending, started,
                   timedOut, reported, result>>

Freeze(p) ==
    /\ phase \in {"freezing", "quarantine"} /\ p \notin fenced
    /\ fenced' = fenced \cup {p}
    /\ UNCHANGED <<kind, owner, phase, acked, pending, started, effects,
                   timedOut, reported, result>>

\* Each discharge represents completed work, not a request to perform it.
\* TLB completion requires teardown first; the other classes can interleave.
Discharge(p, work) ==
    /\ phase = "freezing" /\ kind = "strong" /\ p \in fenced
    /\ work \in (pending \cap Obligations(p))
    /\ (work # "tlb" \/ "mapping" \notin pending)
    /\ pending' = pending \ {work}
    /\ UNCHANGED <<kind, owner, phase, fenced, acked, started, effects,
                   timedOut, reported, result>>

Acknowledge(p) ==
    /\ Running /\ phase = "freezing" /\ p \in (fenced \ acked)
    /\ (kind = "prospective" \/ Drained(p) \/ Fault = "freezeOnly")
    /\ acked' = acked \cup {p}
    /\ UNCHANGED <<kind, owner, phase, fenced, pending, started, effects,
                   timedOut, reported, result>>

\* A single journal decision advances the epoch. Only a successful commit
\* linearizes revocation; repeated decision delivery is a stuttering step.
Commit ==
    /\ Running /\ phase = "freezing" /\ acked = Peers
    /\ phase' = "commit"
    /\ UNCHANGED <<kind, owner, fenced, acked, pending, started, effects,
                   timedOut, reported, result>>

\* Timeout records failure. A peer can still exercise an existing lease
\* until a late local fence or verified hardware isolation closes it.
Timeout(p) ==
    /\ Running /\ phase = "freezing" /\ p \notin acked
    /\ timedOut' = {p}
    /\ phase' = IF Fault = "timeoutSuccess" THEN "commit" ELSE "quarantine"
    /\ UNCHANGED <<kind, owner, fenced, acked, pending, started, effects,
                   reported, result>>

\* The platform has actually stopped this peer (not just requested reset).
\* It cannot acknowledge work on the peer's behalf or erase pending effects.
Isolate(p) ==
    /\ Running /\ phase = "quarantine" /\ p \notin fenced
    /\ fenced' = fenced \cup {p}
    /\ UNCHANGED <<kind, owner, phase, acked, pending, started, effects,
                   timedOut, reported, result>>

\* The caller can stop waiting without releasing any resources. Journal
\* the first reply separately from the eventual containment report.
NotifyUncontained ==
    /\ Running /\ phase = "quarantine" /\ ~Contained /\ result = "waiting"
    /\ result' = "FailedUncontained"
    /\ UNCHANGED <<kind, owner, phase, fenced, acked, pending, started,
                   effects, timedOut, reported>>

Report ==
    /\ Running /\ Decided /\ ~reported
    /\ (phase = "commit" \/ Contained \/ Fault = "earlyReport")
    /\ reported' = TRUE
    /\ result' = IF result # "waiting" THEN result
                 ELSE IF phase = "commit" THEN "Revoked" ELSE "FailedContained"
    /\ UNCHANGED <<kind, owner, phase, fenced, acked, pending, started,
                   effects, timedOut>>

\* One crash at any point before final reporting. The replacement fences its
\* predecessor and recovers the same transaction and surviving journal.
Crash ==
    /\ owner = "original" /\ ~reported
    /\ owner' = "down"
    /\ UNCHANGED <<kind, phase, fenced, acked, pending, started, effects,
                   timedOut, reported, result>>

Recover ==
    /\ owner = "down"
    /\ owner' = "replacement"
    /\ phase' = IF Fault = "forgetDecision" /\ Decided THEN "live" ELSE phase
    /\ UNCHANGED <<kind, fenced, acked, pending, started, effects,
                   timedOut, reported, result>>

Participant == \E p \in Peers :
    \/ Begin(p) \/ Complete(p) \/ Freeze(p) \/ Acknowledge(p)
    \/ \E work \in Obligations(p) : Discharge(p, work)

Forward == Prepare \/ Participant \/ Commit \/ Report \/ Recover
HealthyNext == Forward \/ Crash \/ (reported /\ UNCHANGED vars)
Contain == \E p \in Peers : Isolate(p)
Next == HealthyNext \/ (\E p \in Peers : Timeout(p)) \/ Contain \/ NotifyUncontained

\* All non-stuttering steps are bounded. With reliable participants, weak
\* fairness of forward work suffices. Termination after timeout additionally
\* assumes a platform capable of enforcing isolation if a peer never replies.
Healthy == Init /\ [][HealthyNext]_vars /\ WF_vars(Forward)
Responsive == Init /\ [][Next]_vars /\ WF_vars(Prepare) /\ WF_vars(Recover)
                   /\ WF_vars(Commit) /\ WF_vars(Report) /\ WF_vars(NotifyUncontained)
                   /\ WF_vars(\E p \in Peers : Timeout(p))
Spec == Responsive /\ WF_vars(Contain)

\* Neither peer responds and hardware isolation never becomes available.
OutageStep == Prepare \/ Timeout("cpu") \/ NotifyUncontained
Outage == Init /\ [][OutageStep \/ UNCHANGED vars]_vars /\ WF_vars(OutageStep)
OutageResult == <>(result = "FailedUncontained" /\ ~reported /\ ~Contained
                   /\ acked = {} /\ pending = AllWork)

\* Require both recovery paths after a timeout: a late peer fence and
\* platform isolation of the other participant, in either order.
RecoveryStep == Prepare \/ Timeout("cpu") \/ NotifyUncontained \/ Report
                \/ (result = "FailedUncontained" /\ (Freeze("cpu") \/ Isolate("device")))
Recovery == Init /\ [][RecoveryStep \/ (reported /\ UNCHANGED vars)]_vars
                 /\ WF_vars(RecoveryStep)
Recovered == <>(reported /\ Contained /\ acked = {} /\ pending = AllWork
                /\ result = "FailedUncontained")

CallerReturns == <>(result # "waiting")
StableReply == [][result # "waiting" => result' = result]_vars
SoundReply ==
    CASE result = "waiting" -> ~reported
      [] result = "Revoked" -> reported /\ phase = "commit"
      [] result = "FailedContained" -> reported /\ Contained
      [] result = "FailedUncontained" -> phase = "quarantine" /\ timedOut # {}

AllFenced == phase = "commit" => (fenced = Peers /\ acked = Peers)
NoLateStart == [][phase = "commit" => started' = started]_vars
StrongDrained == (phase = "commit" /\ kind = "strong") =>
                 (pending = {} /\ started = effects)
TimeoutIsFailure == timedOut # {} => phase = "quarantine"
ReportRequiresContainment == (reported /\ timedOut # {}) => Contained
ContainedStops == [][Contained => started' = started]_vars
TimeoutConverges == (phase = "quarantine") ~> Contained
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
