--------------------------- MODULE EdgeCreate ---------------------------
EXTENDS Naturals

\* One fresh unpublished child, one transaction and one surviving journal.
\* Logical roles remain distinct even if the owners are co-located.
CONSTANT Fault
Participants == {"parent", "child", "destination"}
MaxDepth == 2

VARIABLES parents, depth, parentLive, owner, journal, permit, audit,
          prepared, outgoing, incoming, outcome
vars == <<parents, depth, parentLive, owner, journal, permit, audit,
          prepared, outgoing, incoming, outcome>>

Init ==
    /\ parents \in {{"source"}, {"source", "other"}}
    /\ depth \in 0..MaxDepth
    /\ parentLive \in BOOLEAN
    /\ owner = "original" /\ journal = "new" /\ permit = FALSE
    /\ audit = "absent" /\ prepared = {}
    /\ outgoing = {} /\ incoming = {} /\ outcome = "pending"

Eligible == parentLive /\ depth < MaxDepth /\ parents = {"source"}
Open == outcome = "pending"
Running == owner # "down" /\ Open

\* The durable plan and parent-local audit placeholder precede remote work.
Prepare ==
    /\ Running /\ journal = "new" /\ parentLive /\ depth < MaxDepth
    /\ (parents = {"source"} \/ Fault = "secondParent")
    /\ journal' = "preparing" /\ permit' = TRUE
    /\ audit' = "reserved" /\ prepared' = {"parent"}
    /\ UNCHANGED <<parents, depth, parentLive, owner, outgoing, incoming, outcome>>

Reserve(p) ==
    /\ Running /\ journal = "preparing" /\ p \notin prepared
    /\ prepared' = prepared \cup {p}
    /\ UNCHANGED <<parents, depth, parentLive, owner, journal, permit, audit,
                   outgoing, incoming, outcome>>

\* Only the parent owner can spend the local permit. Outgoing dependencies
\* become discoverable in the same step, even before certificate delivery.
Commit ==
    /\ Running /\ journal = "preparing" /\ parentLive
    /\ (permit \/ Fault = "recoverPermit")
    /\ prepared = Participants /\ audit = "reserved"
    /\ journal' = "committed" /\ permit' = FALSE
    /\ outgoing' = parents
    /\ UNCHANGED <<parents, depth, parentLive, owner, audit, prepared,
                   incoming, outcome>>

Abort ==
    /\ Running /\ journal \in {"new", "preparing"}
    /\ journal' = "aborted" /\ permit' = FALSE /\ outcome' = "aborted"
    /\ audit' = IF audit = "reserved" THEN "aborted" ELSE "absent"
    /\ UNCHANGED <<parents, depth, parentLive, owner, prepared, outgoing, incoming>>

FinalizeAudit ==
    /\ Running /\ journal = "committed" /\ audit = "reserved"
    /\ audit' = "final"
    /\ UNCHANGED <<parents, depth, parentLive, owner, journal, permit, prepared,
                   outgoing, incoming, outcome>>

ApplyCertificate ==
    /\ Running /\ journal = "committed" /\ incoming = {}
    /\ incoming' = outgoing
    /\ UNCHANGED <<parents, depth, parentLive, owner, journal, permit, audit,
                   prepared, outgoing, outcome>>

\* The child owner must check current authority, not just the certificate.
Publish ==
    /\ Running /\ journal = "committed" /\ audit = "final"
    /\ incoming = parents /\ outgoing = parents
    /\ outcome' = IF parentLive \/ Fault = "staleCertificate"
                  THEN "published" ELSE "committedButRevoked"
    /\ UNCHANGED <<parents, depth, parentLive, owner, journal, permit, audit,
                   prepared, outgoing, incoming>>

Freeze ==
    /\ Open /\ parentLive
    /\ parentLive' = FALSE
    /\ UNCHANGED <<parents, depth, owner, journal, permit, audit, prepared,
                   outgoing, incoming, outcome>>

Crash ==
    /\ Open /\ owner = "original" /\ journal # "new"
    /\ owner' = "down" /\ permit' = FALSE
    /\ UNCHANGED <<parents, depth, parentLive, journal, audit, prepared,
                   outgoing, incoming, outcome>>

Recover ==
    /\ owner = "down" /\ owner' = "replacement"
    /\ UNCHANGED <<parents, depth, parentLive, journal, permit, audit, prepared,
                   outgoing, incoming, outcome>>

Forward == Prepare \/ (\E p \in Participants : Reserve(p)) \/ Commit
           \/ FinalizeAudit \/ ApplyCertificate \/ Publish
Next == Forward \/ Abort \/ Freeze \/ Crash \/ Recover \/ (~Open /\ UNCHANGED vars)
Spec == Init /\ [][Next]_vars /\ WF_vars(Forward \/ Abort \/ Recover)
Healthy == Init /\ Eligible
           /\ [][Forward \/ (~Open /\ UNCHANGED vars)]_vars /\ WF_vars(Forward)

SingleParent == prepared # {} => (parents = {"source"} /\ depth + 1 <= MaxDepth)
Discoverable == journal = "committed" =>
                (outgoing = parents /\ prepared = Participants /\ ~permit)
NoOrphan == outcome = "published" =>
            (journal = "committed" /\ parentLive /\ audit = "final"
             /\ outgoing = {"source"} /\ incoming = outgoing)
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
Succeeds == <>(outcome = "published")
=============================================================================
