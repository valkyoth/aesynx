----------------------------- MODULE ApParallel -----------------------------
EXTENDS Naturals
\* Two overlapping launches in one membership epoch. The registry revision
\* advances on each mutation; it is not the membership epoch.
CONSTANT Fault
Cores == {2, 3}
VARIABLES membership, revision, staged, online, rejected
vars == <<membership, revision, staged, online, rejected>>
Ticket(core, launch, snapshot) ==
    [logical |-> core, generation |-> launch, snapshot |-> snapshot]

Init ==
    /\ membership = 1 /\ revision = 0
    /\ staged = [c \in Cores |-> Ticket(c, 0, 0)]
    /\ online = {} /\ rejected = {}

Stage(c) ==
    /\ staged[c].generation = 0
    /\ staged' = [staged EXCEPT ![c] = Ticket(c, revision + 1, membership)]
    /\ revision' = revision + 1
    /\ UNCHANGED <<membership, online, rejected>>

\* Model an unrelated discovery after both tickets have been issued.
BothStaged == \A c \in Cores : staged[c].generation # 0
ChangeMembership ==
    /\ BothStaged /\ membership = 1 /\ online = {}
    /\ membership' = membership + 1 /\ revision' = revision + 1
    /\ UNCHANGED <<staged, online, rejected>>

Current(c) == staged[c].snapshot = membership
Accept(c) == (Current(c) \/ Fault = "ignoreMembership")
             /\ (Fault # "globalGeneration" \/ staged[c].generation = revision)
Arrive(c) ==
    /\ BothStaged /\ c \notin (online \cup rejected)
    /\ online' = IF Accept(c) THEN online \cup {c} ELSE online
    /\ rejected' = IF Accept(c) THEN rejected ELSE rejected \cup {c}
    /\ revision' = revision + 1
    /\ UNCHANGED <<membership, staged>>

Done == online \cup rejected = Cores
Progress == \E c \in Cores : Stage(c) \/ Arrive(c)
Next == Progress \/ ChangeMembership \/ (Done /\ UNCHANGED vars)
\* Both matching ticket holders eventually arrive; order is unconstrained.
Spec == Init /\ [][Next]_vars /\ WF_vars(Progress)
UniqueAttempts == BothStaged => staged[2].generation # staged[3].generation
Independent == \A c \in rejected : ~Current(c)
NoStaleLaunch == \A c \in online : Current(c)
Settled == <>Done
=============================================================================
