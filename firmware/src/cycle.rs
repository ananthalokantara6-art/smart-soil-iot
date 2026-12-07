use crate::config::{
    DMS_COOLDOWN_MS, DMS_MEASURE_MS, DS18B20_TRIGGER_AT_MS, TDS_SAMPLE_INTERVAL_MS,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    Measuring {
        last_progress_s: u32,
        ds18b20_triggered: bool,
        ds18b20_ready: bool,
    },
    Cooldown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CycleState {
    pub cycle: u32,
    pub total_s: u32,
    pub phase: Phase,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StepActions {
    pub reset_phase_timer: bool,
    pub sample_tds: bool,
    pub reset_tds_timer: bool,
    pub trigger_ds18b20: bool,
    pub read_ds18b20: bool,
    pub progress: Option<(u32, u32, u32)>,
    pub take_snapshot: bool,
    pub start_measurement: bool,
}

impl StepActions {
    pub const fn none() -> Self {
        Self {
            reset_phase_timer: false,
            sample_tds: false,
            reset_tds_timer: false,
            trigger_ds18b20: false,
            read_ds18b20: false,
            progress: None,
            take_snapshot: false,
            start_measurement: false,
        }
    }
}

impl CycleState {
    pub const fn initial() -> Self {
        Self {
            cycle: 1,
            total_s: (DMS_MEASURE_MS / 1_000) as u32,
            phase: Phase::Measuring {
                last_progress_s: 0,
                ds18b20_triggered: false,
                ds18b20_ready: false,
            },
        }
    }

    pub const fn with_ds18b20_ready(self, ready: bool) -> Self {
        match self.phase {
            Phase::Measuring {
                last_progress_s,
                ds18b20_triggered,
                ..
            } => Self {
                phase: Phase::Measuring {
                    last_progress_s,
                    ds18b20_triggered,
                    ds18b20_ready: ready,
                },
                ..self
            },
            Phase::Cooldown => self,
        }
    }

    pub const fn can_read_ds18b20(&self) -> bool {
        match self.phase {
            Phase::Measuring { ds18b20_ready, .. } => ds18b20_ready,
            Phase::Cooldown => false,
        }
    }
}

/// Transisi state murni untuk penjadwalan siklus pengukuran dan cooldown.
pub fn step_cycle(
    state: CycleState,
    phase_elapsed_ms: u64,
    tds_elapsed_ms: u64,
) -> (CycleState, StepActions) {
    match state.phase {
        Phase::Measuring {
            last_progress_s,
            ds18b20_triggered,
            ds18b20_ready,
        } => {
            let sample_tds = tds_elapsed_ms >= TDS_SAMPLE_INTERVAL_MS;

            if phase_elapsed_ms >= DMS_MEASURE_MS {
                let next_state = CycleState {
                    cycle: state.cycle,
                    total_s: state.total_s,
                    phase: Phase::Cooldown,
                };
                let actions = StepActions {
                    reset_phase_timer: true,
                    sample_tds,
                    reset_tds_timer: sample_tds,
                    trigger_ds18b20: false,
                    read_ds18b20: ds18b20_ready,
                    progress: None,
                    take_snapshot: true,
                    start_measurement: false,
                };
                return (next_state, actions);
            }

            let trigger_ds18b20 = !ds18b20_triggered && phase_elapsed_ms >= DS18B20_TRIGGER_AT_MS;
            let elapsed_s = (phase_elapsed_ms / 1_000) as u32;
            let (next_progress_s, progress) =
                if elapsed_s > last_progress_s && elapsed_s < state.total_s {
                    (elapsed_s, Some((state.cycle, elapsed_s, state.total_s)))
                } else {
                    (last_progress_s, None)
                };

            let next_state = CycleState {
                cycle: state.cycle,
                total_s: state.total_s,
                phase: Phase::Measuring {
                    last_progress_s: next_progress_s,
                    ds18b20_triggered: ds18b20_triggered || trigger_ds18b20,
                    ds18b20_ready,
                },
            };
            let actions = StepActions {
                reset_phase_timer: false,
                sample_tds,
                reset_tds_timer: sample_tds,
                trigger_ds18b20,
                read_ds18b20: false,
                progress,
                take_snapshot: false,
                start_measurement: false,
            };
            (next_state, actions)
        }
        Phase::Cooldown => {
            if phase_elapsed_ms >= DMS_COOLDOWN_MS {
                let next_cycle = state.cycle.wrapping_add(1);
                let next_state = CycleState {
                    cycle: next_cycle,
                    total_s: state.total_s,
                    phase: Phase::Measuring {
                        last_progress_s: 0,
                        ds18b20_triggered: false,
                        ds18b20_ready: false,
                    },
                };
                let actions = StepActions {
                    reset_phase_timer: true,
                    sample_tds: false,
                    reset_tds_timer: true,
                    trigger_ds18b20: false,
                    read_ds18b20: false,
                    progress: Some((next_cycle, 0, state.total_s)),
                    take_snapshot: false,
                    start_measurement: true,
                };
                (next_state, actions)
            } else {
                (state, StepActions::none())
            }
        }
    }
}