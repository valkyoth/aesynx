----------------------------- MODULE Grant -----------------------------
\* One transaction, one immutable request and one coordinator-owned journal.
\* The receiver cannot choose the rights published by the coordinator.
CONSTANT PrematureActivation
VARIABLES mode, requested, phase, sender, receiver, rights, revoked, decision, owner

vars == <<mode, requested, phase, sender, receiver, rights, revoked, decision, owner>>
SourceRights == {"read", "grant"}
Delegable == {"read"}
Requests == {{"read"}, {"read", "write"}, {"grant"}}
Pending == phase \in {"reserved", "proposed", "accepted"}
Running == owner # "down"

Init ==
    /\ mode \in {"copy", "move"}
    /\ requested \in Requests
    /\ phase = "new"
    /\ sender = "active"
    /\ receiver = "empty"
    /\ rights = {}
    /\ revoked = FALSE
    /\ decision = "open"
    /\ owner = "original"

Reserve ==
    /\ phase = "new" /\ Running
    /\ phase' = "reserved"
    /\ sender' = IF mode = "move" THEN "frozen" ELSE "active"
    /\ receiver' = "pending"
    /\ UNCHANGED <<mode, requested, rights, revoked, decision, owner>>

Propose ==
    /\ phase = "reserved" /\ Running
    /\ phase' = "proposed"
    /\ UNCHANGED <<mode, requested, sender, receiver, rights, revoked, decision, owner>>

Accept ==
    /\ phase = "proposed" /\ Running
    /\ phase' = "accepted"
    /\ receiver' = IF PrematureActivation THEN "active" ELSE "pending"
    /\ UNCHANGED <<mode, requested, sender, rights, revoked, decision, owner>>

\* Source epoch invalidation can race the coordinator, including during restart.
Revoke ==
    /\ Pending /\ ~revoked
    /\ revoked' = TRUE
    /\ sender' = "invalid"
    /\ UNCHANGED <<mode, requested, phase, receiver, rights, decision, owner>>

\* This durable decision, not a proposal or accept, linearizes the grant.
Decide(result) ==
    /\ Running /\ Pending
    /\ phase' = "decided"
    /\ decision' = result
    /\ UNCHANGED <<mode, requested, sender, receiver, rights, revoked, owner>>

Commit ==
    /\ phase = "accepted" /\ ~revoked
    /\ "grant" \in SourceRights
    /\ requested \subseteq (SourceRights \cap Delegable)
    /\ Decide("commit")

\* Rejection, cancellation and timeout have the same journal effect.
Abort == Decide("abort")

\* Recovery replays a recorded decision, never a participant's claim.
Finish ==
    /\ Running /\ phase = "decided"
    /\ phase' = "done"
    /\ sender' = IF revoked \/ (mode = "move" /\ decision = "commit")
                 THEN "invalid" ELSE "active"
    /\ receiver' = IF decision = "commit" THEN "active" ELSE "empty"
    /\ rights' = IF decision = "commit" THEN requested ELSE {}
    /\ UNCHANGED <<mode, requested, revoked, decision, owner>>

ChangeOwner(before, after) ==
    /\ owner = before /\ phase # "done"
    /\ owner' = after
    /\ UNCHANGED <<mode, requested, phase, sender, receiver, rights, revoked, decision>>

Crash == ChangeOwner("original", "down")
Recover == ChangeOwner("down", "replacement")

\* Duplicate deliveries for this transaction stutter: only the matching
\* predecessor phase can advance. No fairness is assumed for the network.
Forward == Reserve \/ Propose \/ Accept \/ Commit \/ Finish
Next == Forward \/ Revoke \/ Abort \/ Crash \/ Recover \/ (phase = "done" /\ UNCHANGED vars)
Spec == Init /\ [][Next]_vars
             /\ WF_vars(Reserve) /\ WF_vars(Recover) /\ WF_vars(Abort) /\ WF_vars(Finish)

\* Both copy and move must actually complete on a reliable, eligible path.
HealthySpec == Init /\ requested = {"read"}
                    /\ [][Forward \/ (phase = "done" /\ UNCHANGED vars)]_vars
                    /\ WF_vars(Forward)

CommitBeforeUse == receiver = "active" => decision = "commit"
Escrow ==
    /\ (mode = "move" /\ receiver = "active" => sender = "invalid")
    /\ (mode = "move" /\ ~revoked /\ (Pending \/ phase = "decided") => sender = "frozen")
    /\ (Pending => receiver = "pending")
Attenuated ==
    /\ rights \subseteq (SourceRights \cap Delegable)
    /\ (receiver = "active" => rights = requested)
    /\ (receiver # "active" => rights = {})
RevocationWins == revoked => (decision # "commit" /\ sender = "invalid")
FinalState ==
    phase = "done" =>
        \/ /\ decision = "abort" /\ receiver = "empty"
           /\ sender = (IF revoked THEN "invalid" ELSE "active")
        \/ /\ decision = "commit" /\ receiver = "active"
           /\ sender = (IF mode = "move" THEN "invalid" ELSE "active")

StableDecision == [][decision # "open" => decision' = decision]_vars
Terminates == <>(phase = "done")
Succeeds == <>(phase = "done" /\ decision = "commit" /\ receiver = "active")
=============================================================================
