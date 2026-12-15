use crate::state::{AppStateHandle, FocusPhase};
use std::thread;
use std::time::{Duration, Instant};

fn format_countdown_length(total: Duration) -> String {
    let secs = total.as_secs();
    if secs >= 3600 {
        let hours = secs / 3600;
        let mins = (secs % 3600) / 60;
        if mins == 0 {
            format!("{hours} h")
        } else {
            format!("{hours} h {mins} min")
        }
    } else {
        format!("{} min", (secs / 60).max(1))
    }
}

pub fn spawn_focus_service(state: AppStateHandle) {
    thread::Builder::new()
        .name("focus-timer".into())
        .spawn(move || loop {
            thread::sleep(Duration::from_secs(1));
            if let Ok(mut st) = state.lock() {
                let total = st.countdown.total;
                if st.countdown.take_finished(Instant::now()) {
                    st.push_notification(
                        "Timer",
                        "Time's up",
                        format_countdown_length(total),
                        true,
                        false,
                    );
                }
                if !st.focus.running {
                    continue;
                }
                if st.focus.remaining_secs > 0 {
                    st.focus.remaining_secs -= 1;
                }
                if st.focus.remaining_secs == 0 {
                    st.focus.running = false;
                    match st.focus.phase {
                        FocusPhase::Work => {
                            st.focus.completed_sessions += 1;
                            let next_phase = if st.focus.completed_sessions % 4 == 0 {
                                FocusPhase::LongBreak
                            } else {
                                FocusPhase::ShortBreak
                            };
                            let mins = match next_phase {
                                FocusPhase::LongBreak => st.config.focus_long_break_mins,
                                _ => st.config.focus_short_break_mins,
                            }
                            .max(1);
                            st.focus.phase = next_phase;
                            st.focus.total_secs = mins.max(1) * 60;
                            st.focus.remaining_secs = st.focus.total_secs;
                            st.push_notification(
                                "Focus Timer",
                                "Focus session complete!",
                                format!("Time for a {} ({}m)", next_phase.label(), mins),
                                true,
                                false,
                            );
                        }
                        FocusPhase::ShortBreak | FocusPhase::LongBreak => {
                            let mins = st.config.focus_work_mins;
                            st.focus.phase = FocusPhase::Work;
                            st.focus.total_secs = mins.max(1) * 60;
                            st.focus.remaining_secs = st.focus.total_secs;
                            st.push_notification(
                                "Focus Timer",
                                "Break finished!",
                                format!("Ready for a {}m focus sprint", mins),
                                true,
                                false,
                            );
                        }
                    }
                }
            }
        })
        .ok();
}
