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
          target, todo, retired, revocation
vars == <<request, approvals, owner, decision, attached, root, provenance,
          target, todo, retired, revocation>>

Init ==
    /\ request \in {{"read", "write", "grant"}, {"inspect"}, {"grant"}}
    /\ approvals \in {Participants, {"leaf", "destination"}, {"parent", "destination"}}
    /\ owner = "original" /\ decision = "prepared" /\ attached = TRUE
    /\ root = {} /\ provenance = {}
    /\ target \in Nodes /\ todo = {} /\ retired = {} /\ revocation = "idle"

\* A generation-stable snapshot freezes the affected path immediately,
\* before any individual owner applies its retirement.
Affected == IF attached THEN Descendants(target) ELSE Descendants(target) \ {"leaf"}
Frozen == todo \cup retired
ControlLive == approvals = Participants /\ Allowed(request) # {}
ParentLive == "parent" \notin Frozen /\ "leaf" \notin Frozen

\* Commit, detach and append provenance are a single logical transition.
\* A fresh incarnation is not part of the old source's revocation scope.
Promote ==
    /\ decision = "prepared" /\ owner = "original" /\ attached
    /\ ControlLive /\ (ParentLive \/ Fault = "ignoreFreeze")
    /\ decision' = "committed" /\ attached' = FALSE
    /\ root' = IF Fault = "widen" THEN request ELSE Allowed(request)
    /\ provenance' = {Origin}
    /\ UNCHANGED <<request, approvals, owner, target, todo, retired, revocation>>

Abort ==
    /\ decision = "prepared" /\ owner # "down"
    /\ decision' = "aborted"
    /\ UNCHANGED <<request, approvals, owner, attached, root, provenance,
                   target, todo, retired, revocation>>

\* Either side can withdraw approval between reservation and commit.
Withdraw(p) ==
    /\ decision = "prepared" /\ p \in approvals
    /\ approvals' = approvals \ {p}
    /\ UNCHANGED <<request, owner, decision, attached, root, provenance,
                   target, todo, retired, revocation>>

ChangeOwner(before, after) ==
    /\ owner = before /\ owner' = after
    /\ UNCHANGED <<request, approvals, decision, attached, root, provenance,
                   target, todo, retired, revocation>>

\* Freeze closes local access even to dependencies not yet reached by
\* the bounded traversal. The cursor starts at the selected ancestor.
Freeze ==
    /\ revocation = "idle" /\ owner # "down"
    /\ revocation' = "draining" /\ todo' = Affected
    /\ UNCHANGED <<request, approvals, owner, decision, attached, root,
                   provenance, target, retired>>

NextNode == IF "source" \in todo THEN "source"
            ELSE IF "parent" \in todo THEN "parent" ELSE "leaf"
Retire ==
    /\ revocation = "draining" /\ todo # {} /\ owner # "down"
    /\ retired' = retired \cup {NextNode} /\ todo' = todo \ {NextNode}
    /\ root' = IF Fault = "followOrigin" /\ NextNode = "parent" THEN {} ELSE root
    /\ UNCHANGED <<request, approvals, owner, decision, attached, provenance,
                   target, revocation>>

Finish ==
    /\ revocation = "draining" /\ owner # "down"
    /\ (todo = {} \/ Fault = "skipChild")
    /\ revocation' = "done"
    /\ UNCHANGED <<request, approvals, owner, decision, attached, root,
                   provenance, target, todo, retired>>

Done == revocation = "done" /\ decision # "prepared" /\ owner # "down"
Forward == Promote \/ Abort \/ Freeze \/ Retire \/ Finish
           \/ ChangeOwner("down", "replacement")
Next == Forward \/ ChangeOwner("original", "down")
        \/ (\E p \in Participants : Withdraw(p)) \/ (Done /\ UNCHANGED vars)
Spec == Init /\ [][Next]_vars /\ WF_vars(Forward)

\* Require an actual promotion followed by full source revocation.
Reliable == Promote \/ (decision = "committed" /\ Freeze) \/ Retire \/ Finish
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
IndependentRoot == decision = "committed" => root # {}
Terminates == <>Done
Succeeds == <>(Done /\ root = Allowed(request) /\ retired = {"source", "parent"})
=============================================================================
