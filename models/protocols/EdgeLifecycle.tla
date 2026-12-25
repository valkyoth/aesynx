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
          target, todo, retired, revocation, usable, leafAck, active
vars == <<request, approvals, owner, decision, attached, root, provenance,
          target, todo, retired, revocation, usable, leafAck, active>>

Init ==
    /\ request \in {{"read", "write", "grant"}, {"inspect"}, {"grant"}}
    /\ approvals \in {Participants, {"leaf", "destination"}, {"parent", "destination"}}
    /\ owner = "original" /\ decision = "prepared" /\ attached = TRUE
    /\ root = {} /\ provenance = {}
    /\ target \in Nodes /\ todo = {} /\ retired = {} /\ revocation = "idle"
    /\ usable = Nodes /\ leafAck = FALSE /\ active = FALSE

\* The parent journal serializes promotion against admission of a revoke
\* for this path. Admission closes promotion, not remote execution.
Affected == IF attached THEN Descendants(target) ELSE Descendants(target) \ {"leaf"}
ControlLive == approvals = Participants /\ Allowed(request) # {}
ParentLive == revocation = "idle"

\* Commit, detach and append provenance are a single logical transition.
\* The fresh root is reserved, not usable. Detaching the edge leaves a
\* retirement obligation even though the old leaf is no longer in Affected.
Promote ==
    /\ decision = "prepared" /\ owner = "original" /\ attached
    /\ ControlLive /\ (ParentLive \/ Fault = "ignoreFreeze")
    /\ decision' = "committed" /\ attached' = FALSE
    /\ root' = IF Fault = "widen" THEN request ELSE Allowed(request)
    /\ provenance' = {Origin}
    /\ UNCHANGED <<request, approvals, owner, target, todo, retired,
                   revocation, usable, leafAck, active>>

\* The leaf owner can fence locally while the parent is down. Its evidence
\* must reach the surviving journal before publication or cascade completion.
RetireOldLeaf ==
    /\ ~attached /\ "leaf" \in usable
    /\ usable' = usable \ {"leaf"}
    /\ UNCHANGED <<request, approvals, owner, decision, attached, root,
                   provenance, target, todo, retired, revocation, leafAck, active>>

AckOldLeaf ==
    /\ ~attached /\ owner # "down" /\ ~leafAck /\ "leaf" \notin usable
    /\ leafAck' = TRUE
    /\ UNCHANGED <<request, approvals, owner, decision, attached, root,
                   provenance, target, todo, retired, revocation, usable, active>>

ActivateRoot ==
    /\ ~attached /\ owner # "down" /\ ~active
    /\ (leafAck \/ Fault = "earlyActivation")
    /\ active' = TRUE
    /\ UNCHANGED <<request, approvals, owner, decision, attached, root,
                   provenance, target, todo, retired, revocation, usable, leafAck>>

Abort ==
    /\ decision = "prepared" /\ owner # "down"
    /\ decision' = "aborted"
    /\ UNCHANGED <<request, approvals, owner, attached, root, provenance,
                   target, todo, retired, revocation, usable, leafAck, active>>

\* Either side can withdraw approval between reservation and commit.
Withdraw(p) ==
    /\ decision = "prepared" /\ p \in approvals
    /\ approvals' = approvals \ {p}
    /\ UNCHANGED <<request, owner, decision, attached, root, provenance,
                   target, todo, retired, revocation, usable, leafAck, active>>

ChangeOwner(before, after) ==
    /\ owner = before /\ owner' = after
    /\ UNCHANGED <<request, approvals, decision, attached, root, provenance,
                   target, todo, retired, revocation, usable, leafAck, active>>

\* Only the parent owner can admit the request. Each owner's local fence
\* and the corresponding retirement acknowledgement are later steps.
RequestFreeze ==
    /\ revocation = "idle" /\ owner # "down"
    /\ revocation' = "requested" /\ todo' = Affected
    /\ UNCHANGED <<request, approvals, owner, decision, attached, root,
                   provenance, target, retired, usable, leafAck, active>>

NextNode == IF "source" \in todo THEN "source"
            ELSE IF "parent" \in todo THEN "parent" ELSE "leaf"
FenceNext ==
    /\ revocation = "requested" /\ todo # {}
    /\ revocation' = "fenced"
    /\ usable' = IF Fault = "keepUsable" THEN usable ELSE usable \ {NextNode}
    /\ UNCHANGED <<request, approvals, owner, decision, attached, root,
                   provenance, target, todo, retired, leafAck, active>>

Retire ==
    /\ (revocation = "fenced" \/ (Fault = "noLocalFence" /\ revocation = "requested"))
    /\ todo # {} /\ owner # "down"
    /\ revocation' = "requested"
    /\ retired' = retired \cup {NextNode} /\ todo' = todo \ {NextNode}
    /\ root' = IF Fault = "followOrigin" /\ NextNode = "parent" THEN {} ELSE root
    /\ UNCHANGED <<request, approvals, owner, decision, attached, provenance,
                   target, usable, leafAck, active>>

Finish ==
    /\ revocation = "requested" /\ owner # "down"
    /\ (todo = {} \/ Fault = "skipChild")
    /\ (attached \/ leafAck \/ Fault = "skipOldLeaf"
        \/ (Fault = "assumeAck" /\ "leaf" \notin usable))
    /\ revocation' = "done"
    /\ UNCHANGED <<request, approvals, owner, decision, attached, root,
                   provenance, target, todo, retired, usable, leafAck, active>>

Done == revocation = "done" /\ (decision = "aborted" \/ active) /\ owner # "down"
Forward == Promote \/ Abort \/ RequestFreeze \/ FenceNext \/ Retire \/ Finish
           \/ RetireOldLeaf \/ AckOldLeaf \/ ActivateRoot
           \/ ChangeOwner("down", "replacement")
Next == Forward \/ ChangeOwner("original", "down")
        \/ (\E p \in Participants : Withdraw(p)) \/ (Done /\ UNCHANGED vars)
Spec == Init /\ [][Next]_vars /\ WF_vars(Forward)

\* Delay the old leaf's fence until every remaining cascade node retires.
Reliable == Promote \/ (decision = "committed" /\ RequestFreeze)
            \/ FenceNext \/ Retire \/ Finish
            \/ (retired = {"source", "parent"} /\ RetireOldLeaf)
            \/ AckOldLeaf \/ ActivateRoot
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
RevokedMeansUnusable == revocation = "done" => "leaf" \notin usable
CompletionEvidence == (revocation = "done" /\ ~attached) => leafAck
SoundLeafAck == leafAck => (~attached /\ "leaf" \notin usable)
SafeActivation == active => (decision = "committed" /\ leafAck /\ "leaf" \notin usable)
FenceBeforeRetire == [][((retired' \ retired) \cap usable) = {}]_vars
AccessScope ==
    LET original == IF attached THEN Nodes ELSE Nodes \ {"leaf"}
    IN /\ retired \cap usable = {}
       /\ (original \ Affected) \subseteq usable
       /\ (revocation = "done" => usable = original \ Affected)
IndependentRoot == decision = "committed" => root # {}
Terminates == <>Done
Succeeds == <>(Done /\ active /\ root = Allowed(request) /\ retired = {"source", "parent"})
=============================================================================
