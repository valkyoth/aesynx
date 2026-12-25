use core::fmt;

use aesynx_abi::{CoreId, TaskId};
use aesynx_telemetry::{
    BootPhaseTelemetryEvent, CapFaultKind, CapabilityFaultTelemetryEvent, CoreTelemetry,
    PerCoreEventRing, SchedulerDecisionReason, SchedulerTelemetry, TELEMETRY_SCHEMA_VERSION,
    TelemetryBootPhase, TelemetryError, TelemetryEvent, TelemetryEventId, TelemetryEventPayload,
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct TelemetryEventsSmokeStatus {
    pub schema_version: u16,
    pub events: usize,
    pub boot_events: usize,
    pub capability_events: usize,
    pub scheduler_events: usize,
    pub boot_event_id: u16,
    pub capability_event_id: u16,
    pub scheduler_event_id: u16,
    pub schema_ok: bool,
    pub trace: [TelemetryEvent; 3],
}

/// Boot smoke format only. Never serialize the raw event or its selected task.
pub struct SerialTrace(pub TelemetryEvent);

impl fmt::Display for SerialTrace {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        let header = self.0.header();
        write!(
            out,
            "trace-event schema={} event={} sequence={} core={}",
            header.schema_version(),
            header.event_id().label(),
            header.sequence(),
            header.core().get()
        )?;
        match self.0.payload() {
            TelemetryEventPayload::BootPhase(boot) => {
                write!(out, " phase={}", boot.phase().label())
            }
            TelemetryEventPayload::CapabilityFault(fault) => write!(
                out,
                " kind={} total_cap_faults={}",
                fault.kind().label(),
                fault.total_cap_faults()
            ),
            TelemetryEventPayload::SchedulerDecision(decision) => write!(
                out,
                " selected_task=<redacted> reason={} runnable_before={} runnable_before_saturated={} timer_wait_before={} timer_wait_before_saturated={}",
                decision.reason().label(),
                decision.runnable_before(),
                decision.runnable_before_saturated(),
                decision.timer_wait_before(),
                decision.timer_wait_before_saturated()
            ),
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TelemetryEventsSmokeError {
    Telemetry(TelemetryError),
    UnexpectedSchema,
}

pub fn run() -> Result<TelemetryEventsSmokeStatus, TelemetryEventsSmokeError> {
    let mut ring =
        PerCoreEventRing::<4>::new(CoreId::new(0)).map_err(TelemetryEventsSmokeError::Telemetry)?;
    ring.record(TelemetryEventPayload::BootPhase(
        BootPhaseTelemetryEvent::new(TelemetryBootPhase::Running),
    ))
    .map_err(TelemetryEventsSmokeError::Telemetry)?;

    let core = CoreTelemetry::default();
    let cap_fault = core
        .record_cap_fault(CapFaultKind::MissingPermission)
        .map_err(TelemetryEventsSmokeError::Telemetry)?;
    ring.record(TelemetryEventPayload::CapabilityFault(
        CapabilityFaultTelemetryEvent::from_cap_fault(cap_fault),
    ))
    .map_err(TelemetryEventsSmokeError::Telemetry)?;

    let mut decisions =
        SchedulerTelemetry::<1>::new().map_err(TelemetryEventsSmokeError::Telemetry)?;
    let decision = decisions
        .record_decision(
            CoreId::new(0),
            TaskId::new(7),
            SchedulerDecisionReason::RoundRobinRunnable,
            2,
            0,
        )
        .map_err(TelemetryEventsSmokeError::Telemetry)?;
    ring.record(TelemetryEventPayload::SchedulerDecision(
        aesynx_telemetry::SchedulerDecisionTelemetryEvent::from_scheduler_decision(decision),
    ))
    .map_err(TelemetryEventsSmokeError::Telemetry)?;

    let summary = ring.summary();
    let [Some(boot), Some(capability), Some(scheduler)] = [0, 1, 2].map(|index| ring.get(index))
    else {
        return Err(TelemetryEventsSmokeError::UnexpectedSchema);
    };
    let schema_ok = boot.header().schema_version() == TELEMETRY_SCHEMA_VERSION
        && capability.header().schema_version() == TELEMETRY_SCHEMA_VERSION
        && scheduler.header().schema_version() == TELEMETRY_SCHEMA_VERSION
        && boot.header().sequence() == 0
        && capability.header().sequence() == 1
        && scheduler.header().sequence() == 2
        && summary.events == 3
        && summary.boot_phase_events == 1
        && summary.capability_events == 1
        && summary.scheduler_events == 1
        && boot.header().event_id() == TelemetryEventId::BootPhase
        && capability.header().event_id() == TelemetryEventId::CapabilityFault
        && scheduler.header().event_id() == TelemetryEventId::SchedulerDecision;

    if !schema_ok {
        return Err(TelemetryEventsSmokeError::UnexpectedSchema);
    }

    Ok(TelemetryEventsSmokeStatus {
        schema_version: TELEMETRY_SCHEMA_VERSION,
        events: summary.events,
        boot_events: summary.boot_phase_events,
        capability_events: summary.capability_events,
        scheduler_events: summary.scheduler_events,
        boot_event_id: boot.header().event_id().raw(),
        capability_event_id: capability.header().event_id().raw(),
        scheduler_event_id: scheduler.header().event_id().raw(),
        schema_ok,
        trace: [boot, capability, scheduler],
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn serial_trace_formats_ring_values_and_omits_task_identity() -> Result<(), TelemetryError> {
        let core = CoreId::new(4);
        let mut ring = PerCoreEventRing::<3>::new(core)?;
        let mut decisions = SchedulerTelemetry::<1>::new()?;
        let decision = decisions.record_decision(
            core,
            TaskId::new(432109),
            SchedulerDecisionReason::RoundRobinRunnable,
            17,
            8,
        )?;
        let event = ring.record(TelemetryEventPayload::SchedulerDecision(
            aesynx_telemetry::SchedulerDecisionTelemetryEvent::from_scheduler_decision(decision),
        ))?;
        assert_eq!(
            SerialTrace(event).to_string(),
            "trace-event schema=1 event=scheduler-decision sequence=0 core=4 selected_task=<redacted> reason=round-robin-runnable runnable_before=17 runnable_before_saturated=false timer_wait_before=8 timer_wait_before_saturated=false"
        );

        let boot = ring.record(TelemetryEventPayload::BootPhase(
            BootPhaseTelemetryEvent::new(TelemetryBootPhase::Entry),
        ))?;
        assert_eq!(
            SerialTrace(boot).to_string(),
            "trace-event schema=1 event=boot-phase sequence=1 core=4 phase=entry"
        );

        let stats = CoreTelemetry::default();
        stats.record_cap_fault(CapFaultKind::InvalidId)?;
        let fault = stats.record_cap_fault(CapFaultKind::Revoked)?;
        let event = ring.record(TelemetryEventPayload::CapabilityFault(
            CapabilityFaultTelemetryEvent::from_cap_fault(fault),
        ))?;
        assert_eq!(
            SerialTrace(event).to_string(),
            "trace-event schema=1 event=capability-fault sequence=2 core=4 kind=revoked total_cap_faults=2"
        );
        Ok(())
    }

    #[test]
    fn telemetry_events_smoke_records_versioned_event_schema() {
        let status = match run() {
            Ok(status) => status,
            Err(error) => return assert_eq!(format!("{error:?}"), ""),
        };

        assert_eq!(status.schema_version, 1);
        assert_eq!(status.events, 3);
        assert_eq!(status.boot_events, 1);
        assert_eq!(status.capability_events, 1);
        assert_eq!(status.scheduler_events, 1);
        assert!(status.schema_ok);
    }
}
