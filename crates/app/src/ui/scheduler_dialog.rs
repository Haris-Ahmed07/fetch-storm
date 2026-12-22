//! The scheduler dialog: when the queue starts and stops, and what happens at the end.

use dioxus::prelude::*;
use fetchstorm_core::schedule::{FinishAction, Schedule, TimeOfDay};

use super::components::controls::{Card, Segmented, SettingRow, Switch};
use super::components::icon::{self, Icon};
use super::components::overlay::Overlay;

const DAY_LETTERS: [&str; 7] = ["M", "T", "W", "T", "F", "S", "S"];
const DAY_NAMES: [&str; 7] = [
    "Monday",
    "Tuesday",
    "Wednesday",
    "Thursday",
    "Friday",
    "Saturday",
    "Sunday",
];
const DAY_SHORT: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
const FINISH_CHOICES: [(&str, &str); 2] = [("nothing", "Do nothing"), ("quit", "Quit FetchStorm")];
const TIME_ERROR: &str = "Enter both times as HH:MM.";

/// The days a schedule runs on, in words: "daily" or "on Mon, Wed". `None` for no day.
fn days_phrase(days: [bool; 7]) -> Option<String> {
    if days.iter().all(|&on| on) {
        return Some("daily".to_owned());
    }
    let names: Vec<&str> = DAY_SHORT
        .iter()
        .zip(days)
        .filter_map(|(name, on)| on.then_some(*name))
        .collect();
    (!names.is_empty()).then(|| format!("on {}", names.join(", ")))
}

/// One line that says what the schedule does.
fn describe(schedule: &Schedule) -> String {
    if !schedule.start_enabled && !schedule.stop_enabled {
        return "The schedule is off.".to_owned();
    }
    let Some(days) = days_phrase(schedule.days) else {
        return "Pick at least one day.".to_owned();
    };
    match (schedule.start_enabled, schedule.stop_enabled) {
        (true, true) => format!(
            "Starts {days} at {}, stops at {}.",
            schedule.start, schedule.stop
        ),
        (true, false) => format!("Starts {days} at {}.", schedule.start),
        _ => format!("Stops {days} at {}.", schedule.stop),
    }
}

/// Renders the dialog that edits the start and stop schedule.
#[component]
pub fn SchedulerDialog(
    current: Schedule,
    /// Error from the last save attempt.
    error: Option<String>,
    on_save: EventHandler<Schedule>,
    on_close: EventHandler<()>,
) -> Element {
    let mut start_on = use_signal(|| current.start_enabled);
    let mut start_text = use_signal(|| current.start.to_string());
    let mut stop_on = use_signal(|| current.stop_enabled);
    let mut stop_text = use_signal(|| current.stop.to_string());
    let mut days = use_signal(|| current.days);
    let mut on_finish = use_signal(|| current.on_finish);
    let mut input_error = use_signal(|| None::<String>);
    let shown_error = input_error().or(error);
    // None while a time field holds text that is not a time.
    let draft = move || {
        Some(Schedule {
            start_enabled: start_on(),
            start: TimeOfDay::parse(&start_text())?,
            stop_enabled: stop_on(),
            stop: TimeOfDay::parse(&stop_text())?,
            days: days(),
            on_finish: on_finish(),
        })
    };
    let summary = draft().map_or_else(|| TIME_ERROR.to_owned(), |schedule| describe(&schedule));

    rsx! {
        Overlay {
            on_close,
            div {
                class: "dialog scheduler",
                role: "dialog",
                "aria-modal": "true",
                "aria-labelledby": "scheduler-title",
                h2 { id: "scheduler-title", class: "dialog-title", "Scheduler" }
                p { class: "sched-summary", role: "status",
                    Icon { path: icon::CLOCK, size: 16 }
                    span { "{summary}" }
                }
                div { class: "sched-times",
                    TimeCard {
                        id: "start",
                        title: "Start queue",
                        help: "Begin downloading at this time.",
                        enabled: start_on(),
                        time: start_text(),
                        on_toggle: move |on| start_on.set(on),
                        on_time: move |text| start_text.set(text),
                    }
                    TimeCard {
                        id: "stop",
                        title: "Stop queue",
                        help: "Pause all downloads at this time.",
                        enabled: stop_on(),
                        time: stop_text(),
                        on_toggle: move |on| stop_on.set(on),
                        on_time: move |text| stop_text.set(text),
                    }
                }
                Card { title: "Days", help: "The schedule runs only on these days.",
                    div { class: "day-chips",
                        for (index, letter) in DAY_LETTERS.into_iter().enumerate() {
                            button {
                                class: "day-chip",
                                key: "{DAY_NAMES[index]}",
                                r#type: "button",
                                "aria-label": DAY_NAMES[index],
                                "aria-pressed": "{days()[index]}",
                                onclick: move |_| {
                                    let chosen = days()[index];
                                    days.write()[index] = !chosen;
                                },
                                "{letter}"
                            }
                        }
                    }
                }
                Card { title: "When the queue finishes",
                    SettingRow { id: "finish", title: "Then", help: None,
                        Segmented {
                            name: "finish",
                            label: "When the queue finishes",
                            options: FINISH_CHOICES.to_vec(),
                            selected: on_finish().as_str().to_owned(),
                            disabled: false,
                            on_change: move |value: String| {
                                if let Some(chosen) = FinishAction::parse(&value) {
                                    on_finish.set(chosen);
                                }
                            },
                        }
                    }
                }
                if let Some(message) = shown_error {
                    p { class: "dialog-error", role: "alert", "{message}" }
                }
                div { class: "dialog-actions",
                    button {
                        class: "btn",
                        r#type: "button",
                        onclick: move |_| on_close.call(()),
                        "Cancel"
                    }
                    button {
                        class: "btn btn-primary",
                        r#type: "button",
                        onclick: move |_| match draft() {
                            Some(schedule) => {
                                input_error.set(None);
                                on_save.call(schedule);
                            }
                            None => input_error.set(Some(TIME_ERROR.to_owned())),
                        },
                        "Save"
                    }
                }
            }
        }
    }
}

/// One time of day with its own on and off switch.
#[component]
fn TimeCard(
    id: &'static str,
    title: &'static str,
    help: &'static str,
    enabled: bool,
    time: String,
    on_toggle: EventHandler<bool>,
    on_time: EventHandler<String>,
) -> Element {
    rsx! {
        section { class: "card time-card",
            div { class: "time-head",
                div { class: "setting-text",
                    h3 { id: "{id}-label", class: "card-title", "{title}" }
                    p { id: "{id}-help", class: "card-help", "{help}" }
                }
                Switch { id, checked: enabled, disabled: false, on_toggle }
            }
            input {
                class: "input time-input",
                r#type: "time",
                "aria-labelledby": "{id}-label",
                value: "{time}",
                disabled: !enabled,
                oninput: move |event| on_time.call(event.value()),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn schedule(start: bool, stop: bool, days: [bool; 7]) -> Schedule {
        Schedule {
            start_enabled: start,
            start: TimeOfDay::new(2, 0).expect("time"),
            stop_enabled: stop,
            stop: TimeOfDay::new(7, 0).expect("time"),
            days,
            on_finish: FinishAction::DoNothing,
        }
    }

    #[test]
    fn the_summary_names_both_times() {
        let text = describe(&schedule(true, true, [true; 7]));
        assert_eq!(text, "Starts daily at 02:00, stops at 07:00.");
    }

    #[test]
    fn the_summary_names_one_time_when_one_is_off() {
        assert_eq!(
            describe(&schedule(true, false, [true; 7])),
            "Starts daily at 02:00."
        );
        assert_eq!(
            describe(&schedule(false, true, [true; 7])),
            "Stops daily at 07:00."
        );
    }

    #[test]
    fn the_summary_lists_chosen_days() {
        let days = [true, false, true, false, false, false, false];
        assert_eq!(
            describe(&schedule(true, true, days)),
            "Starts on Mon, Wed at 02:00, stops at 07:00."
        );
    }

    #[test]
    fn the_summary_handles_off_and_no_days() {
        assert_eq!(
            describe(&schedule(false, false, [true; 7])),
            "The schedule is off."
        );
        assert_eq!(
            describe(&schedule(true, true, [false; 7])),
            "Pick at least one day."
        );
    }
}
