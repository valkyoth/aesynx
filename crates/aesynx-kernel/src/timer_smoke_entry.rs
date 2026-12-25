#[cfg(target_os = "none")]
use aesynx_arch::ArchCpu;
#[cfg(target_os = "none")]
use aesynx_arch_x86_64::{X86_64, timer};
#[cfg(target_os = "none")]
use aesynx_kernel::diagnostics::{self, BootPhase};
#[cfg(target_os = "none")]
use aesynx_log::LogLevel;

// A halted CPU cannot count a timeout if the timer never fires. Only the
// three-tick smoke polls; this is an iteration budget, not a clock source.
fn wait_for_tick(mut read: impl FnMut() -> u64, target: u64, max_polls: u64) -> bool {
    for _ in 0..max_polls {
        if read() >= target {
            return true;
        }
        core::hint::spin_loop();
    }
    false
}

#[cfg(target_os = "none")]
pub fn run() -> ! {
    const MAX_POLLS: u64 = 5_000_000;
    const DELAY_TICKS: u64 = 2;

    diagnostics::set_boot_phase(BootPhase::TimerSmoke);
    crate::write_diagnostic(LogLevel::Info, "timer smoke starting");
    let status = match timer::init_smoke_timer() {
        Ok(status) => status,
        Err(error) => {
            aesynx_arch_x86_64::serial_println!("timer setup=fail error={:?}", error);
            X86_64::halt_forever();
        }
    };
    let rate = match aesynx_time::TickRate::new(status.tick_rate_hz) {
        Ok(rate) => rate,
        Err(error) => {
            aesynx_arch_x86_64::serial_println!("timer setup=fail error={:?}", error);
            X86_64::halt_forever();
        }
    };
    let deadline = match rate.ticks_to_nanos(DELAY_TICKS) {
        Ok(deadline) => deadline,
        Err(error) => {
            aesynx_arch_x86_64::serial_println!("timer setup=fail error={:?}", error);
            X86_64::halt_forever();
        }
    };
    let mut sleep_queue = aesynx_time::SleepQueue::<1>::new();
    let sleep = aesynx_time::SleepRequest::new(
        aesynx_abi::TaskId::new(0),
        deadline,
        aesynx_time::WakeId::new(1),
    );
    if let Err(error) = sleep_queue.schedule(sleep) {
        aesynx_arch_x86_64::serial_println!("timer setup=fail error={:?}", error);
        X86_64::halt_forever();
    }
    aesynx_arch_x86_64::serial_println!(
        "timer setup=pit irq={} vector=0x{:x} target_ticks={} hz={}",
        status.irq.get(),
        status.vector,
        status.target_ticks,
        rate.hz()
    );
    if X86_64::enable_interrupts().is_err() {
        aesynx_arch_x86_64::serial::write_str("timer enable=fail\n");
        X86_64::halt_forever();
    }

    // Consume every recorded tick in order, even when several arrive while
    // serial output is in progress. IRQ0 only counts, masks and acknowledges.
    for tick in 1..=status.target_ticks {
        if !wait_for_tick(timer::ticks, tick, MAX_POLLS) {
            let _ = X86_64::disable_interrupts();
            aesynx_arch_x86_64::serial_println!(
                "timer timeout ticks={} target_ticks={} spins={}",
                timer::ticks(),
                status.target_ticks,
                MAX_POLLS
            );
            X86_64::halt_forever();
        }
        aesynx_arch_x86_64::serial_println!("timer tick {}", tick);
        let now = match rate.ticks_to_nanos(tick) {
            Ok(now) => now,
            Err(error) => {
                let _ = X86_64::disable_interrupts();
                aesynx_arch_x86_64::serial_println!("timer monotonic=fail error={:?}", error);
                X86_64::halt_forever();
            }
        };
        if let Some(wake) = sleep_queue.pop_due(now) {
            aesynx_arch_x86_64::serial_println!(
                "timer delayed-log task={} wake_id={} at_ns={} ticks={}",
                wake.task().get(),
                wake.wake_id().get(),
                now.nanos(),
                tick
            );
            aesynx_arch_x86_64::serial::write_str("[TEST] sleep=ok\n");
        }
    }
    if X86_64::disable_interrupts().is_ok() && sleep_queue.is_empty() {
        aesynx_arch_x86_64::serial::write_str("[TEST] timer=ok\n");
    }
    X86_64::halt_forever()
}

#[cfg(test)]
mod tests {
    use super::wait_for_tick;

    #[test]
    fn stopped_counter_exhausts_exact_poll_budget() {
        let mut polls = 0;
        assert!(!wait_for_tick(
            || {
                polls += 1;
                0
            },
            1,
            4
        ));
        assert_eq!(polls, 4);
    }

    #[test]
    fn final_poll_and_already_recorded_ticks_are_accepted() {
        let mut samples = [0, 0, 1].into_iter();
        assert!(wait_for_tick(|| samples.next().unwrap_or_default(), 1, 3));
        assert!(wait_for_tick(|| 3, 2, 1));
        assert!(wait_for_tick(|| 3, 3, 1));
    }
}
