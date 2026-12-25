----------------------------- MODULE ApStartup -----------------------------
EXTENDS Naturals
\* One bootstrap processor (hardware ID 1) and one AP slot, at most two
\* attempts in a single boot. Only the future profile permits ID reuse.
CONSTANT Fault
VARIABLES profile, state, attempt, topology, ticket, page, arrival,
          incarnation, retired, isolated, accepted, delayed, oldStamp
vars == <<profile, state, attempt, topology, ticket, page, arrival,
          incarnation, retired, isolated, accepted, delayed, oldStamp>>

Descriptor(n, epoch, hw) ==
    [boot |-> 1, coordinator |-> 1, logical |-> 2, apic |-> hw,
     generation |-> n, snapshot |-> epoch, root |-> 1, trampoline |-> 1,
     params |-> n, guardedStack |-> n, sipi |-> n, doorbell |-> n, timer |-> 1]
Empty == Descriptor(0, 0, 0)
\* A wrong field witnesses a mismatch, not a byte-level decoder.
Variants(d) == {[d EXCEPT ![f] = 0] : f \in DOMAIN d}
Stamp == [boot |-> 1, topology |-> topology, logical |-> 2,
          incarnation |-> incarnation, endpoint |-> incarnation,
          link |-> incarnation, table |-> incarnation]
IdleStamp == [f \in DOMAIN Stamp |-> 0]

Init ==
    /\ profile \in {"permanent", "future"}
    /\ state = "offline" /\ attempt = 0 /\ topology = 1
    /\ ticket = Empty /\ page = "empty" /\ arrival = Empty
    /\ incarnation = 0 /\ retired = 0 /\ isolated = 0
    /\ accepted = IdleStamp /\ delayed = Empty /\ oldStamp = IdleStamp

\* Discovery checks the occupied BSP ID again on hotplug. The topology
\* snapshot belongs to the staged descriptor, not to the reusable APIC ID.
Stage(hw) ==
    /\ state = "offline" /\ attempt < 2
    /\ (hw # 1 \/ Fault = "duplicate")
    /\ attempt' = attempt + 1
    /\ ticket' = Descriptor(attempt + 1, topology, hw)
    /\ state' = "staged" /\ page' = "writable"
    /\ UNCHANGED <<profile, topology, arrival, incarnation, retired, isolated,
                   accepted, delayed, oldStamp>>

Publish ==
    /\ state = "staged"
    /\ page' = "published" /\ state' = "dispatched"
    /\ UNCHANGED <<profile, attempt, topology, ticket, arrival, incarnation,
                   retired, isolated, accepted, delayed, oldStamp>>

\* Only a membership change invalidates this snapshot. Concurrent launch
\* revisions are deliberately separate; see ApParallel.
ChangeTopology ==
    /\ state \in {"staged", "dispatched"} /\ ticket.snapshot = topology
    /\ topology' = topology + 1
    /\ UNCHANGED <<profile, state, attempt, ticket, page, arrival, incarnation,
                   retired, isolated, accepted, delayed, oldStamp>>

Waiting == state \in {"staged", "dispatched"}
ArrivalEvidence == {ticket} \cup Variants(ticket)
                   \cup (IF delayed # Empty THEN {delayed} ELSE {})
Arrive(d) ==
    /\ ((state = "dispatched" /\ page = "published")
        \/ (Fault = "late" /\ state = "quarantined" /\ d = delayed /\ d # Empty))
    /\ (ticket.snapshot = topology \/ Fault = "oldSnapshot")
    /\ (d = ticket \/ (Fault = "oldAttempt" /\ attempt = 2 /\ d = delayed /\ d # Empty)
                   \/ (Fault = "wrongRoot" /\ d.root = 0))
    /\ arrival' = d
    /\ state' = "online" /\ incarnation' = retired + 1
    /\ page' = IF Fault = "writable" THEN "writable" ELSE "sealed"
    /\ UNCHANGED <<profile, attempt, topology, ticket, retired, isolated,
                   accepted, delayed, oldStamp>>

\* A delayed arrival after a timeout cannot satisfy a later attempt. It
\* carries the old generation even if the same hardware ID is rediscovered.
Timeout ==
    /\ Waiting
    /\ state' = "quarantined" /\ page' = "revoked"
    /\ delayed' = IF state = "dispatched" THEN ticket ELSE delayed
    /\ UNCHANGED <<profile, attempt, topology, ticket, arrival, incarnation,
                   retired, isolated, accepted, oldStamp>>

\* Stop routing before the future reset/fence. No role, link or table may
\* be handed to the replacement merely because the old AP stopped replying.
Offline ==
    /\ profile = "future" /\ state = "online" /\ attempt = 1
    /\ state' = "draining" /\ retired' = incarnation /\ incarnation' = 0
    /\ accepted' = IdleStamp /\ oldStamp' = Stamp
    /\ UNCHANGED <<profile, attempt, topology, ticket, page, arrival, isolated, delayed>>

Fence ==
    /\ state \in {"quarantined", "draining"} /\ attempt = 1
    /\ (profile = "future" \/ Fault = "retry")
    /\ isolated' = IF Fault = "noFence" THEN isolated ELSE attempt
    /\ topology' = topology + 1 /\ state' = "offline"
    /\ ticket' = Empty /\ page' = "empty" /\ arrival' = Empty
    /\ UNCHANGED <<profile, attempt, incarnation, retired, accepted, delayed, oldStamp>>

Route(m) ==
    /\ state = "online" /\ accepted = IdleStamp
    /\ (m = Stamp \/ (Fault = "staleRoute" /\ retired # 0 /\ m = oldStamp))
    /\ accepted' = m
    /\ UNCHANGED <<profile, state, attempt, topology, ticket, page, arrival,
                   incarnation, retired, isolated, delayed, oldStamp>>

Normal == Stage(2) \/ Publish \/ Arrive(ticket) \/ Route(Stamp)
Restart == Normal \/ (accepted = Stamp /\ Offline) \/ Fence
Next == Publish \/ ChangeTopology \/ Timeout \/ Offline \/ Fence
        \/ (\E hw \in {1, 2, 3} : Stage(hw))
        \/ (\E d \in ArrivalEvidence : Arrive(d))
        \/ (\E m \in ({Stamp, oldStamp} \cup Variants(Stamp)) : Route(m))
        \/ (state \in {"online", "quarantined"} /\ UNCHANGED vars)

\* A staged attempt must eventually time out if it never leaves Waiting.
\* It does not require the platform to provide a safe reset.
Spec == Init /\ [][Next]_vars /\ WF_vars(Timeout)
Finished == state = "online" /\ accepted = Stamp
Healthy == Init /\ profile = "future"
           /\ [][Restart \/ (Finished /\ attempt = 2 /\ UNCHANGED vars)]_vars
           /\ WF_vars(Restart)
Retry == Stage(2) \/ Publish \/ (attempt = 1 /\ state = "dispatched" /\ Timeout)
         \/ Fence \/ (attempt = 2 /\ (Arrive(ticket) \/ Route(Stamp)))
AfterTimeout == Init /\ profile = "future"
                /\ [][Retry \/ (Finished /\ UNCHANGED vars)]_vars /\ WF_vars(Retry)

UniqueHardware == ticket.apic # 1
BoundArrival == state = "online" => (arrival = ticket /\ ticket.snapshot = topology)
Sealed == state = "online" => page = "sealed"
Permanent == [][(profile = "permanent" /\ state = "quarantined") =>
                state' = "quarantined"]_vars
ReuseFenced == attempt = 2 => isolated = 1
FreshIdentity == IF state = "online" THEN incarnation > retired ELSE incarnation = 0
CurrentRoute == accepted # IdleStamp => (state = "online" /\ accepted = Stamp)
Settles == Waiting ~> ~Waiting
Restarted == <>(Finished /\ attempt = 2 /\ incarnation = 2)
FirstSuccess == <>(Finished /\ attempt = 2 /\ incarnation = 1 /\ delayed.generation = 1)
=============================================================================
