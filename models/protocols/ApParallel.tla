----------------------------- MODULE ApParallel -----------------------------
EXTENDS Naturals
\* Two launches across at most one membership change. The registry revision
\* advances on each mutation; it is not the membership epoch.
CONSTANT Fault
Cores == {2, 3}
VARIABLES membership, revision, staged, online, rejected, observed
vars == <<membership, revision, staged, online, rejected, observed>>
Ticket(core, launch, snapshot) ==
    [logical |-> core, generation |-> launch, snapshot |-> snapshot]

Init ==
    /\ membership = 1 /\ revision = 0
    /\ staged = [c \in Cores |-> Ticket(c, 0, 0)]
    /\ online = {} /\ rejected = {}
    /\ observed = [c \in Cores |-> 0]

Stage(c) ==
    /\ staged[c].generation = 0
    /\ staged' = [staged EXCEPT ![c] = Ticket(c, revision + 1, membership)]
    /\ revision' = revision + 1
    /\ UNCHANGED <<membership, online, rejected, observed>>

\* An unrelated discovery invalidates outstanding tickets, not past decisions.
BothStaged == \A c \in Cores : staged[c].generation # 0
Done == online \cup rejected = Cores
ChangeMembership ==
    /\ membership = 1 /\ ~Done
    /\ membership' = membership + 1 /\ revision' = revision + 1
    /\ UNCHANGED <<staged, online, rejected, observed>>

Current(c) == staged[c].snapshot = membership
Accept(c) == (Current(c) \/ Fault = "ignoreMembership")
             /\ (Fault # "globalGeneration" \/ staged[c].generation = revision)
Arrive(c) ==
    /\ staged[c].generation # 0 /\ c \notin (online \cup rejected)
    /\ observed' = [observed EXCEPT ![c] = membership]
    /\ online' = IF Accept(c) THEN online \cup {c} ELSE online
    /\ rejected' = IF Accept(c) THEN rejected ELSE rejected \cup {c}
    /\ revision' = revision + 1
    /\ UNCHANGED <<membership, staged>>

Progress == \E c \in Cores : Stage(c) \/ Arrive(c)
Next == Progress \/ ChangeMembership \/ (Done /\ UNCHANGED vars)
\* Both matching ticket holders eventually arrive; order is unconstrained.
Spec == Init /\ [][Next]_vars /\ WF_vars(Progress)
UniqueAttempts == BothStaged => staged[2].generation # staged[3].generation
Independent == \A c \in rejected : staged[c].snapshot # observed[c]
NoStaleLaunch == \A c \in online : staged[c].snapshot = observed[c]
Settled == <>Done

\* Require both schedules to finish, even if a future guard blocks a step.
EarlyStep == Stage(2) \/ Arrive(2) \/ (2 \in online /\ (Stage(3) \/ Arrive(3)))
Early == Init /\ [][EarlyStep \/ UNCHANGED vars]_vars /\ WF_vars(EarlyStep)
BothAccepted == <>(online = Cores)

SplitStep == Stage(2) \/ Stage(3) \/ (BothStaged /\ Arrive(2))
             \/ (2 \in online /\ ChangeMembership) \/ (membership = 2 /\ Arrive(3))
Split == Init /\ [][SplitStep \/ UNCHANGED vars]_vars /\ WF_vars(SplitStep)
OnlyFirst == <>(online = {2} /\ rejected = {3})
=============================================================================
