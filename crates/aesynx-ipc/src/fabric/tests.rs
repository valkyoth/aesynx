use super::{message_with_seq, push_message};
use crate::MessageKind;
use aesynx_abi::CoreId;

use crate::{CorePairPingPong, FabricError, LiveCoreSet, PairwiseSpscQueue, ValidatedCoreId};

struct TwoCoreSet;

impl LiveCoreSet for TwoCoreSet {
    fn contains(&self, core: CoreId) -> bool {
        core == CoreId::new(0) || core == CoreId::new(1)
    }
}

#[test]
fn ping_pong_reports_sequences_and_backpressure() -> Result<(), FabricError> {
    let live = TwoCoreSet;
    let root =
        ValidatedCoreId::new(CoreId::new(0), &live).map_err(|_| FabricError::UnexpectedMessage)?;
    let peer =
        ValidatedCoreId::new(CoreId::new(1), &live).map_err(|_| FabricError::UnexpectedMessage)?;
    let mut fabric = CorePairPingPong::<1>::new(root, peer)?;

    let report = fabric.run_once()?;

    assert_eq!(report.ping_seq, 1);
    assert_eq!(report.pong_seq, 2);
    assert_eq!(report.backpressure_events, 2);
    assert!(report.backpressure_ok);
    assert!(report.release_acquire_ok);

    let next = fabric.run_once()?;
    assert_eq!((next.ping_seq, next.pong_seq), (5, 6));
    assert_eq!(next.backpressure_events, 4);
    assert!(next.backpressure_ok && next.release_acquire_ok);

    Ok(())
}

#[test]
fn pairwise_queue_rejects_loopback_pairs() {
    let live = TwoCoreSet;
    let root =
        ValidatedCoreId::new(CoreId::new(0), &live).map_err(|_| FabricError::UnexpectedMessage);

    assert!(matches!(
        root.and_then(|root| PairwiseSpscQueue::<1>::new(root, root)),
        Err(FabricError::LoopbackPair)
    ));
}

#[test]
fn pong_must_reply_to_this_ping() -> Result<(), FabricError> {
    let (root, peer) = endpoints()?;
    let fabric = CorePairPingPong::<1>::new(root, peer)?;
    let expected = aesynx_abi::MessageId::new(5);
    for reply_to in [None, Some(aesynx_abi::MessageId::new(1))] {
        let pong = message_with_seq(6, peer, root, MessageKind::Pong, reply_to);
        assert_eq!(
            fabric.require_reply_to(pong, expected),
            Err(FabricError::UnexpectedMessage)
        );
    }
    Ok(())
}

#[test]
fn ping_pong_backpressure_drains_generic_capacity() -> Result<(), FabricError> {
    let live = TwoCoreSet;
    let root =
        ValidatedCoreId::new(CoreId::new(0), &live).map_err(|_| FabricError::UnexpectedMessage)?;
    let peer =
        ValidatedCoreId::new(CoreId::new(1), &live).map_err(|_| FabricError::UnexpectedMessage)?;
    let mut fabric = CorePairPingPong::<4>::new(root, peer)?;

    let report = fabric.run_once()?;

    assert!(report.backpressure_ok);
    assert_eq!(report.backpressure_events, 2);
    assert_eq!(fabric.root_to_peer.len(root.get())?, 0);
    assert_eq!(fabric.peer_to_root.len(peer.get())?, 0);

    Ok(())
}

fn endpoints() -> Result<(ValidatedCoreId, ValidatedCoreId), FabricError> {
    let core = |id| {
        ValidatedCoreId::new(CoreId::new(id), &TwoCoreSet)
            .map_err(|_| FabricError::UnexpectedMessage)
    };
    Ok((core(0)?, core(1)?))
}

#[test]
fn occupancy_is_endpoint_only_and_debug_is_content_independent() -> Result<(), FabricError> {
    let (root, peer) = endpoints()?;
    let other = CoreId::new(2);
    let mut queue = PairwiseSpscQueue::<1>::new(root, peer)?;
    let empty_debug = alloc::format!("{queue:?}");
    let grant = message_with_seq(42, root, peer, MessageKind::GrantCap, None);
    for len in [0, 1] {
        if len == 1 {
            queue.push(root.get(), grant)?;
        }
        for endpoint in [root.get(), peer.get()] {
            assert_eq!(queue.len(endpoint)?, len);
            assert_eq!(queue.is_empty(endpoint)?, len == 0);
            assert_eq!(queue.is_full(endpoint)?, len == 1);
        }
        assert_eq!(queue.len(other), Err(FabricError::RouteMismatch));
        assert_eq!(queue.is_empty(other), Err(FabricError::RouteMismatch));
        assert_eq!(queue.is_full(other), Err(FabricError::RouteMismatch));
        assert_eq!(alloc::format!("{queue:?}"), empty_debug);
    }
    assert_eq!(queue.pop(peer.get())?.into_value(), grant);
    assert_eq!(queue.pop(peer.get()), Err(FabricError::Empty));
    Ok(())
}

#[test]
fn rejected_operations_preserve_the_queue_and_sequence() -> Result<(), FabricError> {
    let (root, peer) = endpoints()?;
    let mut queue = PairwiseSpscQueue::<1>::new(root, peer)?;
    let mut seq = 4;
    let ping = message_with_seq(seq, root, peer, MessageKind::Ping, None);
    assert_eq!(queue.pop(peer.get()), Err(FabricError::Empty));
    assert_eq!(queue.pop(root.get()), Err(FabricError::ConsumerMismatch));
    assert_eq!(
        queue.push(peer.get(), ping),
        Err(FabricError::ProducerMismatch)
    );
    for (src, dst) in [(peer, peer), (root, root)] {
        let misrouted = message_with_seq(seq, src, dst, MessageKind::Ping, None);
        assert_eq!(
            queue.push(root.get(), misrouted),
            Err(FabricError::RouteMismatch)
        );
    }
    assert!(queue.is_empty(root.get())?);
    push_message(&mut queue, &mut seq, root, peer, MessageKind::Ping, None)?;
    assert_eq!(seq, 5);
    assert_eq!(
        push_message(&mut queue, &mut seq, root, peer, MessageKind::Ping, None),
        Err(FabricError::Backpressure)
    );
    assert_eq!(seq, 5);
    assert_eq!(queue.pop(root.get()), Err(FabricError::ConsumerMismatch));
    assert_eq!(queue.pop(peer.get())?.into_value(), ping);
    assert!(queue.is_empty(peer.get())?);
    Ok(())
}

#[test]
fn exhausted_sequence_never_publishes_an_entry() -> Result<(), FabricError> {
    let (root, peer) = endpoints()?;
    let mut queue = PairwiseSpscQueue::<1>::new(root, peer)?;
    let mut seq = u64::MAX;
    assert_eq!(
        push_message(&mut queue, &mut seq, root, peer, MessageKind::Ping, None),
        Err(FabricError::SequenceOverflow)
    );
    assert_eq!(seq, u64::MAX);
    assert!(queue.is_empty(root.get())?);
    Ok(())
}

#[test]
fn ping_pong_checks_both_directions_before_starting_a_round() -> Result<(), FabricError> {
    let (root, peer) = endpoints()?;
    for (seq, events) in [(u64::MAX - 5, 0), (1, u64::MAX - 1)] {
        let mut pair = CorePairPingPong::<2>::new(root, peer)?;
        pair.next_seq = seq;
        pair.backpressure_events = events;
        assert_eq!(pair.run_once(), Err(FabricError::SequenceOverflow));
        assert_eq!(pair.next_seq, seq);
        assert_eq!(pair.backpressure_events, events);
        assert!(pair.root_to_peer.is_empty(root.get())? && pair.peer_to_root.is_empty(peer.get())?);
    }

    let mut pair = CorePairPingPong::<2>::new(root, peer)?;
    pair.next_seq = u64::MAX - 6;
    pair.backpressure_events = u64::MAX - 2;
    let report = pair.run_once()?;
    assert_eq!(report.ping_seq, u64::MAX - 6);
    assert_eq!(report.pong_seq, u64::MAX - 5);
    assert_eq!(pair.next_seq, u64::MAX);
    assert_eq!(report.backpressure_events, u64::MAX);
    assert_eq!(pair.run_once(), Err(FabricError::SequenceOverflow));
    assert!(pair.root_to_peer.is_empty(root.get())? && pair.peer_to_root.is_empty(peer.get())?);
    Ok(())
}
