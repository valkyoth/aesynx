use aesynx_abi::{CoreId, TaskId};

use super::{
    ClockError, MonotonicInstant, SleepError, SleepQueue, SleepRequest, TickCounter, TickRate,
    TimeSpan, Timeout, TimerTick, WakeId,
};

#[test]
fn timer_tick_exposes_kernel_stamped_values() {
    let tick = TimerTick::new(CoreId::new(1), 2, 3);

    assert_eq!(tick.core(), CoreId::new(1));
    assert_eq!(tick.tick(), 2);
    assert_eq!(tick.timestamp(), 3);
}

#[test]
fn tick_counter_records_monotonic_ticks() {
    let counter = TickCounter::new(TickRate::new(100).unwrap_or(TickRate { hz: 1 }));

    let first = counter.record_tick(CoreId::new(0), 10);
    let second = counter.record_tick(CoreId::new(0), 20);

    assert_eq!(first.map(TimerTick::tick), Ok(1));
    assert_eq!(second.map(TimerTick::tick), Ok(2));
    assert_eq!(counter.ticks(), 2);
    assert_eq!(
        counter.monotonic_now().map(MonotonicInstant::nanos),
        Ok(20_000_000)
    );
}

#[test]
fn tick_rate_rejects_zero_and_converts_to_nanoseconds() {
    assert_eq!(TickRate::new(0), Err(ClockError::InvalidRate));
    let rate = TickRate::new(100).unwrap_or(TickRate { hz: 1 });

    assert_eq!(rate.hz(), 100);
    assert_eq!(
        rate.ticks_to_nanos(1).map(MonotonicInstant::nanos),
        Ok(10_000_000)
    );
    assert_eq!(
        rate.ticks_to_nanos(150).map(MonotonicInstant::nanos),
        Ok(1_500_000_000)
    );
}

#[test]
fn tick_conversion_overflows_only_when_the_result_does_not_fit() -> Result<(), ClockError> {
    let fast = TickRate::new(u64::MAX)?;
    assert_eq!(fast.ticks_to_nanos(u64::MAX - 1)?.nanos(), 999_999_999);
    assert_eq!(fast.ticks_to_nanos(u64::MAX)?.nanos(), 1_000_000_000);

    let nanos = TickRate::new(1_000_000_000)?;
    assert_eq!(nanos.ticks_to_nanos(u64::MAX)?.nanos(), u64::MAX);
    let half = TickRate::new(500_000_000)?;
    assert_eq!(half.ticks_to_nanos(u64::MAX / 2)?.nanos(), u64::MAX - 1);
    assert_eq!(
        half.ticks_to_nanos(u64::MAX / 2 + 1),
        Err(ClockError::Overflow)
    );
    Ok(())
}

#[test]
fn fractional_ticks_round_down_without_losing_whole_seconds() -> Result<(), ClockError> {
    for hz in [3, 100, 1_193_182, 20_000_000_000, u64::MAX - 1] {
        let rate = TickRate::new(hz)?;
        assert_eq!(
            rate.ticks_to_nanos(hz - 1)?.nanos(),
            1_000_000_000 - 1_000_000_000u64.div_ceil(hz)
        );
        assert_eq!(
            rate.ticks_to_nanos(hz + 1)?.nanos(),
            1_000_000_000 + 1_000_000_000 / hz
        );
    }
    Ok(())
}

#[test]
fn instant_checked_add_detects_overflow() {
    assert_eq!(
        MonotonicInstant::from_nanos(10)
            .checked_add(TimeSpan::from_nanos(5))
            .map(MonotonicInstant::nanos),
        Ok(15)
    );
    assert_eq!(
        MonotonicInstant::from_nanos(u64::MAX).checked_add(TimeSpan::from_nanos(1)),
        Err(ClockError::Overflow)
    );
}

#[test]
fn sleep_queue_pops_due_requests() {
    let mut queue = SleepQueue::<2>::new();
    let request = SleepRequest::new(
        TaskId::new(7),
        MonotonicInstant::from_nanos(20),
        WakeId::new(3),
    );

    assert!(queue.is_empty());
    assert_eq!(queue.schedule(request), Ok(()));
    assert_eq!(queue.pop_due(MonotonicInstant::from_nanos(19)), None);
    assert_eq!(
        queue.pop_due(MonotonicInstant::from_nanos(20)),
        Some(request)
    );
    assert!(queue.is_empty());
}

#[test]
fn sleep_queue_pops_earliest_due_request() {
    let mut queue = SleepQueue::<2>::new();
    let later = SleepRequest::new(
        TaskId::new(1),
        MonotonicInstant::from_nanos(30),
        WakeId::new(1),
    );
    let earlier = SleepRequest::new(
        TaskId::new(2),
        MonotonicInstant::from_nanos(20),
        WakeId::new(2),
    );

    assert_eq!(queue.schedule(later), Ok(()));
    assert_eq!(queue.schedule(earlier), Ok(()));
    assert_eq!(
        queue.pop_due(MonotonicInstant::from_nanos(30)),
        Some(earlier)
    );
    assert_eq!(queue.pop_due(MonotonicInstant::from_nanos(30)), Some(later));
}

#[test]
fn sleep_queue_reports_full() {
    let mut queue = SleepQueue::<1>::new();
    let request = SleepRequest::new(
        TaskId::new(1),
        MonotonicInstant::from_nanos(1),
        WakeId::new(1),
    );

    assert_eq!(queue.schedule(request), Ok(()));
    assert_eq!(queue.schedule(request), Err(SleepError::QueueFull));
}

#[test]
fn timeout_tracks_expiry() {
    let timeout = Timeout::new(MonotonicInstant::from_nanos(10));

    assert_eq!(timeout.deadline().nanos(), 10);
    assert!(!timeout.expired(MonotonicInstant::from_nanos(9)));
    assert!(timeout.expired(MonotonicInstant::from_nanos(10)));
}
