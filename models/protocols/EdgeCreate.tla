--------------------------- MODULE EdgeCreate ---------------------------
EXTENDS Naturals

\* One fresh unpublished child, one transaction and one surviving journal.
\* Logical roles remain distinct even if the owners are co-located.
CONSTANT Fault
Participants == {"parent", "child", "destination"}
MaxDepth == 2

VARIABLES parents, depth, parentLive, owner, journal, permit, audit,
          prepared, outgoing, incoming, outcome, fence, usable
vars == <<parents, depth, parentLive, owner, journal, permit, audit,
          prepared, outgoing, incoming, outcome, fence, usable>>

Init ==
    /\ parents \in {{"source"}, {"source", "other"}}
    /\ depth \in 0..MaxDepth
    /\ parentLive \in BOOLEAN
    /\ owner = "original" /\ journal = "new" /\ permit = FALSE
    /\ audit = "absent" /\ prepared = {}
    /\ outgoing = {} /\ incoming = {} /\ outcome = "pending"
    /\ fence = "idle" /\ usable = FALSE

Eligible == parentLive /\ depth < MaxDepth /\ parents = {"source"}
Open == outcome = "pending"
Running == owner # "down" /\ Open

\* The durable plan and parent-local audit placeholder precede remote work.
Prepare ==
    /\ Running /\ journal = "new" /\ parentLive /\ depth < MaxDepth
    /\ (parents = {"source"} \/ Fault = "secondParent")
    /\ journal' = "preparing" /\ permit' = TRUE
    /\ audit' = "reserved" /\ prepared' = {"parent"}
    /\ UNCHANGED <<parents, depth, parentLive, owner, outgoing, incoming, outcome, fence, usable>>

Reserve(p) ==
    /\ Running /\ journal = "preparing" /\ p \notin prepared
    /\ prepared' = prepared \cup {p}
    /\ UNCHANGED <<parents, depth, parentLive, owner, journal, permit, audit,
                   outgoing, incoming, outcome, fence, usable>>

\* Only the parent owner can spend the local permit. Outgoing dependencies
\* become discoverable in the same step, even before certificate delivery.
Commit ==
    /\ Running /\ journal = "preparing" /\ parentLive
    /\ (permit \/ Fault = "recoverPermit")
    /\ prepared = Participants /\ audit = "reserved"
    /\ journal' = "committed" /\ permit' = FALSE
    /\ outgoing' = parents
    /\ UNCHANGED <<parents, depth, parentLive, owner, audit, prepared,
                   incoming, outcome, fence, usable>>

Abort ==
    /\ Running /\ journal \in {"new", "preparing"}
    /\ journal' = "aborted" /\ permit' = FALSE /\ outcome' = "aborted"
    /\ UNCHANGED <<fence, usable>>
    /\ audit' = IF audit = "reserved" THEN "aborted" ELSE "absent"
    /\ UNCHANGED <<parents, depth, parentLive, owner, prepared, outgoing, incoming>>

FinalizeAudit ==
    /\ Running /\ journal = "committed" /\ audit = "reserved"
    /\ audit' = "final"
    /\ UNCHANGED <<parents, depth, parentLive, owner, journal, permit, prepared,
                   outgoing, incoming, outcome, fence, usable>>

ApplyCertificate ==
    /\ Running /\ journal = "committed" /\ audit = "final" /\ incoming = {}
    /\ incoming' = outgoing
    /\ UNCHANGED <<fence, usable>>
    /\ UNCHANGED <<parents, depth, parentLive, owner, journal, permit, audit,
                   prepared, outgoing, outcome>>

\* The delivered certificate can be stale. Only the local publication fence
\* serializes a child activation against an incoming freeze, not a remote read.
ChildFenced == fence \in {"installed", "reported"}
Publish ==
    /\ Open /\ incoming = {"source"}
    /\ usable' = (~ChildFenced \/ Fault = "staleCertificate")
    /\ outcome' = IF usable' THEN "published" ELSE "committedButRevoked"
    /\ UNCHANGED <<parents, depth, parentLive, owner, journal, permit, audit,
                   prepared, outgoing, incoming, fence>>

\* The parent blocks new commitments first. Its outgoing edge already covers
\* the child even when certificate delivery or the local publication is late.
RequestFreeze ==
    /\ parentLive /\ owner # "down" /\ journal # "aborted"
    /\ parentLive' = FALSE /\ fence' = "requested"
    /\ UNCHANGED <<parents, depth, owner, journal, permit, audit, prepared,
                   outgoing, incoming, outcome, usable>>

ChildFence ==
    /\ fence = "requested" /\ outgoing = {"source"}
    /\ fence' = "installed" /\ usable' = (usable /\ Fault = "missCascade")
    /\ UNCHANGED <<parents, depth, parentLive, owner, journal, permit, audit,
                   prepared, outgoing, incoming, outcome>>

ReportFreeze ==
    /\ owner # "down"
    /\ (fence = "installed" \/ (fence = "requested" /\ outgoing = {}))
    /\ fence' = "reported"
    /\ UNCHANGED <<parents, depth, parentLive, owner, journal, permit, audit,
                   prepared, outgoing, incoming, outcome, usable>>

Crash ==
    /\ Open /\ owner = "original" /\ journal # "new"
    /\ owner' = "down" /\ permit' = FALSE
    /\ UNCHANGED <<parents, depth, parentLive, journal, audit, prepared,
                   outgoing, incoming, outcome, fence, usable>>

Recover ==
    /\ owner = "down" /\ owner' = "replacement"
    /\ UNCHANGED <<parents, depth, parentLive, journal, permit, audit, prepared,
                   outgoing, incoming, outcome, fence, usable>>

Forward == Prepare \/ (\E p \in Participants : Reserve(p)) \/ Commit
           \/ FinalizeAudit \/ ApplyCertificate \/ Publish
Progress == Forward \/ Abort \/ Recover \/ ChildFence \/ ReportFreeze
Next == Progress \/ RequestFreeze \/ Crash \/ (~Open /\ UNCHANGED vars)
Spec == Init /\ [][Next]_vars /\ WF_vars(Progress)
Healthy == Init /\ Eligible
           /\ [][Forward \/ (~Open /\ UNCHANGED vars)]_vars /\ WF_vars(Forward)

SingleParent == prepared # {} => (parents = {"source"} /\ depth + 1 <= MaxDepth)
Discoverable == journal = "committed" =>
                (outgoing = parents /\ prepared = Participants /\ ~permit)
NoOrphan == /\ (usable => (outcome = "published" /\ ~ChildFenced))
            /\ (outcome = "published" =>
                (journal = "committed" /\ audit = "final"
                 /\ outgoing = {"source"} /\ incoming = outgoing))
NoLatePublish == [][ChildFenced => (outcome' = "published" => outcome = "published")]_vars
Cascade == (fence = "requested") ~> (fence = "reported" /\ ~usable)
NoHandleOnAbort == outcome = "aborted" =>
                   (journal = "aborted" /\ outgoing = {} /\ incoming = {} /\ ~permit)
RevokedBeforePublication == outcome = "committedButRevoked" =>
                            (journal = "committed" /\ ~parentLive /\ audit = "final")
CommitRequiresPermit ==
    [][(journal # "committed" /\ journal' = "committed") =>
       (owner = "original" /\ permit /\ parentLive /\ audit = "reserved")]_vars
Decided == journal \in {"committed", "aborted"}
StableDecision == [][Decided => journal' = journal]_vars
Terminates == <>~Open
Succeeds == <>(outcome = "published" /\ usable)
=============================================================================
