--------------------------- MODULE FabricQueue ---------------------------
EXTENDS Naturals, Sequences

\* One trusted producer and consumer, one link incarnation. Only the slot
\* index wraps. Zero is reserved for an empty slot or absent request.
CONSTANT Fault
Limit == 5
Empty == [seq |-> 0, id |-> 0]

VARIABLES capacity, slots, tail, seenTail, head, seenHead, scrubbed,
          staged, cancelled, reading, published, delivered

vars == <<capacity, slots, tail, seenTail, head, seenHead, scrubbed,
          staged, cancelled, reading, published, delivered>>
Index(n) == n % capacity
NextId == tail + (IF cancelled = 0 THEN 1 ELSE 2)
Done == scrubbed = Limit

Init ==
    /\ capacity \in {1, 2}
    /\ slots = [i \in 0..(capacity - 1) |-> Empty]
    /\ tail = 0 /\ seenTail = 0 /\ head = 0 /\ seenHead = 0 /\ scrubbed = 0
    /\ staged = FALSE /\ cancelled = 0 /\ reading = 0
    /\ published = <<>> /\ delivered = <<>>

\* The producer owns all slot writes. A stale cursor can delay, never grant,
\* reuse. A retry while full is a stuttering step.
Stage ==
    /\ ~staged /\ tail < Limit /\ tail < scrubbed + capacity
    /\ LET generation == IF Fault = "wrapSequence" THEN Index(tail) + 1 ELSE tail + 1
       IN slots' = [slots EXCEPT ![Index(tail)] = [seq |-> generation, id |-> NextId]]
    /\ staged' = TRUE
    /\ UNCHANGED <<capacity, tail, seenTail, head, seenHead, scrubbed,
                   cancelled, reading, published, delivered>>

\* One cancellation can win before publication. Retry with a fresh request
\* ID at the same sequence. There is no post-publication slot withdrawal.
Cancel ==
    /\ staged /\ cancelled = 0
    /\ cancelled' = NextId /\ staged' = FALSE
    /\ slots' = IF Fault = "dirtyCancel" THEN slots
                ELSE [slots EXCEPT ![Index(tail)] = Empty]
    /\ UNCHANGED <<capacity, tail, seenTail, head, seenHead, scrubbed,
                   reading, published, delivered>>

Publish ==
    /\ staged
    /\ tail' = tail + 1 /\ staged' = FALSE
    /\ published' = Append(published, NextId)
    /\ UNCHANGED <<capacity, slots, seenTail, head, seenHead, scrubbed,
                   cancelled, reading, delivered>>

AcquireTail ==
    /\ seenTail < tail /\ seenTail' = tail
    /\ UNCHANGED <<capacity, slots, tail, head, seenHead, scrubbed, staged,
                   cancelled, reading, published, delivered>>

\* A valid-looking generation alone is not permission to read.
Read ==
    /\ reading = 0
    /\ (head < seenTail \/ (Fault = "earlyRead" /\ staged /\ head = tail))
    /\ slots[Index(head)].seq = head + 1
    /\ reading' = slots[Index(head)].id
    /\ UNCHANGED <<capacity, slots, tail, seenTail, head, seenHead, scrubbed,
                   staged, cancelled, published, delivered>>

\* Finish the read and release the acknowledgement only after the copy.
Ack ==
    /\ reading # 0
    /\ delivered' = Append(delivered, reading)
    /\ head' = head + 1 /\ reading' = 0
    /\ UNCHANGED <<capacity, slots, tail, seenTail, seenHead, scrubbed,
                   staged, cancelled, published>>

AcquireHead ==
    /\ seenHead < head /\ seenHead' = head
    /\ UNCHANGED <<capacity, slots, tail, seenTail, head, scrubbed, staged,
                   cancelled, reading, published, delivered>>

Scrub ==
    /\ scrubbed < (IF Fault = "skipAcquire" THEN head ELSE seenHead)
    /\ slots' = [slots EXCEPT ![Index(scrubbed)] = Empty]
    /\ scrubbed' = scrubbed + 1
    /\ UNCHANGED <<capacity, tail, seenTail, head, seenHead, staged,
                   cancelled, reading, published, delivered>>

Producer == Stage \/ Cancel \/ Publish \/ AcquireHead \/ Scrub
Consumer == AcquireTail \/ Read \/ Ack
Next == Producer \/ Consumer \/ (Done /\ UNCHANGED vars)

\* Weak fairness per endpoint includes eventual refresh of remote cursors.
\* Only one cancellation is allowed; neither endpoint can spin forever on it.
Spec == Init /\ [][Next]_vars /\ WF_vars(Producer) /\ WF_vars(Consumer)

PublicationBeforeRead == reading # 0 => head < seenTail
AckBeforeScrub == scrubbed <= seenHead
CancelClearsDraft ==
    (~staged /\ tail < scrubbed + capacity) => slots[Index(tail)] = Empty
Bounds ==
    /\ seenHead <= head /\ head <= seenTail /\ seenTail <= tail
    /\ tail <= Limit /\ tail <= scrubbed + capacity
    /\ (staged => tail < scrubbed + capacity /\ tail < Limit)

\* Compare the storage and delivery histories against the publication log,
\* not against the physical slot index, which repeats across generations.
SlotIntegrity ==
    \A n \in (scrubbed + 1)..tail :
        slots[Index(n - 1)] = [seq |-> n, id |-> published[n]]
Fifo ==
    /\ Len(published) = tail /\ Len(delivered) = head
    /\ delivered = SubSeq(published, 1, head)
    /\ (reading # 0 => reading = published[head + 1])
    /\ \A n \in 1..tail :
        published[n] = (IF cancelled # 0 /\ n >= cancelled THEN n + 1 ELSE n)

Drained == Done /\ head = Limit /\ delivered = published
                /\ \A i \in DOMAIN slots : slots[i] = Empty
Progress == <>Drained
=============================================================================
