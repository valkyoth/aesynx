-------------------------- MODULE EdgeLifecycle --------------------------
\* Two published dependencies: source -> parent -> leaf. Promotion retires
\* the leaf incarnation, never edits the incoming edge of a live child.
CONSTANT Fault
Nodes == {"source", "parent", "leaf"}
Participants == {"parent", "leaf", "destination"}
ChildRights == {"read", "write", "inspect"}
PolicyRights == {"read", "inspect", "grant"}
Allowed(request) == request \cap ChildRights \cap PolicyRights
Origin == [source |-> "parent", child |-> "leaf", promoted |-> "fresh",
           policy |-> "code", tx |-> "promote"]
Descendants(n) == CASE n = "source" -> Nodes
                    [] n = "parent" -> {"parent", "leaf"}
                    [] n = "leaf" -> {"leaf"}

VARIABLES request, approvals, owner, decision, attached, root, provenance,
          target, todo, retired, revocation, usable
vars == <<request, approvals, owner, decision, attached, root, provenance,
          target, todo, retired, revocation, usable>>

Init ==
    /\ request \in {{"read", "write", "grant"}, {"inspect"}, {"grant"}}
    /\ approvals \in {Participants, {"leaf", "destination"}, {"parent", "destination"}}
    /\ owner = "original" /\ decision = "prepared" /\ attached = TRUE
    /\ root = {} /\ provenance = {}
    /\ target \in Nodes /\ todo = {} /\ retired = {} /\ revocation = "idle"
    /\ usable = Nodes

\* The parent journal serializes promotion against admission of a revoke
\* for this path. Admission closes promotion, not remote execution.
Affected == IF attached THEN Descendants(target) ELSE Descendants(target) \ {"leaf"}
ControlLive == approvals = Participants /\ Allowed(request) # {}
ParentLive == revocation = "idle"

\* Commit, detach and append provenance are a single logical transition.
\* A fresh incarnation is not part of the old source's revocation scope.
Promote ==
    /\ decision = "prepared" /\ owner = "original" /\ attached
    /\ ControlLive /\ (ParentLive \/ Fault = "ignoreFreeze")
    /\ decision' = "committed" /\ attached' = FALSE
    /\ root' = IF Fault = "widen" THEN request ELSE Allowed(request)
    /\ provenance' = {Origin}
    /\ usable' = usable \ {"leaf"}
    /\ UNCHANGED <<request, approvals, owner, target, todo, retired, revocation>>

Abort ==
    /\ decision = "prepared" /\ owner # "down"
    /\ decision' = "aborted"
    /\ UNCHANGED <<request, approvals, owner, attached, root, provenance,
                   target, todo, retired, revocation, usable>>

\* Either side can withdraw approval between reservation and commit.
Withdraw(p) ==
    /\ decision = "prepared" /\ p \in approvals
    /\ approvals' = approvals \ {p}
    /\ UNCHANGED <<request, owner, decision, attached, root, provenance,
                   target, todo, retired, revocation, usable>>

ChangeOwner(before, after) ==
    /\ owner = before /\ owner' = after
    /\ UNCHANGED <<request, approvals, decision, attached, root, provenance,
                   target, todo, retired, revocation, usable>>

\* Only the parent owner can admit the request. Each owner's local fence
\* and the corresponding retirement acknowledgement are later steps.
RequestFreeze ==
    /\ revocation = "idle" /\ owner # "down"
    /\ revocation' = "requested" /\ todo' = Affected
    /\ UNCHANGED <<request, approvals, owner, decision, attached, root,
                   provenance, target, retired, usable>>

NextNode == IF "source" \in todo THEN "source"
            ELSE IF "parent" \in todo THEN "parent" ELSE "leaf"
FenceNext ==
    /\ revocation = "requested" /\ todo # {}
    /\ revocation' = "fenced"
    /\ usable' = IF Fault = "keepUsable" THEN usable ELSE usable \ {NextNode}
    /\ UNCHANGED <<request, approvals, owner, decision, attached, root,
                   provenance, target, todo, retired>>

Retire ==
    /\ (revocation = "fenced" \/ (Fault = "noLocalFence" /\ revocation = "requested"))
    /\ todo # {} /\ owner # "down"
    /\ revocation' = "requested"
    /\ retired' = retired \cup {NextNode} /\ todo' = todo \ {NextNode}
    /\ root' = IF Fault = "followOrigin" /\ NextNode = "parent" THEN {} ELSE root
    /\ UNCHANGED <<request, approvals, owner, decision, attached, provenance,
                   target, usable>>

Finish ==
    /\ revocation = "requested" /\ owner # "down"
    /\ (todo = {} \/ Fault = "skipChild")
    /\ revocation' = "done"
    /\ UNCHANGED <<request, approvals, owner, decision, attached, root,
                   provenance, target, todo, retired, usable>>

Done == revocation = "done" /\ decision # "prepared" /\ owner # "down"
Forward == Promote \/ Abort \/ RequestFreeze \/ FenceNext \/ Retire \/ Finish
           \/ ChangeOwner("down", "replacement")
Next == Forward \/ ChangeOwner("original", "down")
        \/ (\E p \in Participants : Withdraw(p)) \/ (Done /\ UNCHANGED vars)
Spec == Init /\ [][Next]_vars /\ WF_vars(Forward)

\* Require an actual promotion followed by full source revocation.
Reliable == Promote \/ (decision = "committed" /\ RequestFreeze)
            \/ FenceNext \/ Retire \/ Finish
Healthy == Init /\ ControlLive /\ target = "source"
           /\ [][Reliable \/ (Done /\ UNCHANGED vars)]_vars /\ WF_vars(Reliable)

NoAmplification == root \subseteq Allowed(request)
AtomicDetach ==
    IF decision = "committed"
    THEN ~attached /\ root # {} /\ provenance = {Origin} /\ approvals = Participants
    ELSE attached /\ root = {} /\ provenance = {}
NoEscape == [][(decision # "committed" /\ decision' = "committed") =>
               (ParentLive /\ ControlLive /\ owner = "original")]_vars
ImmutableOrigin == [][provenance \subseteq provenance']_vars
StableDecision == [][decision # "prepared" => decision' = decision]_vars
CompleteCascade == revocation = "done" => (todo = {} /\ retired = Affected)
FenceBeforeRetire == [][((retired' \ retired) \cap usable) = {}]_vars
AccessScope ==
    LET original == IF attached THEN Nodes ELSE Nodes \ {"leaf"}
    IN /\ retired \cap usable = {}
       /\ (original \ Affected) \subseteq usable
       /\ (revocation = "done" => usable = original \ Affected)
IndependentRoot == decision = "committed" => root # {}
Terminates == <>Done
Succeeds == <>(Done /\ root = Allowed(request) /\ retired = {"source", "parent"})
=============================================================================
