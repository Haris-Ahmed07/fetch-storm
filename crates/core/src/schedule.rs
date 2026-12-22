//! The download schedule and the pure rule that decides what is due.

use std::fmt;

const MINUTES_PER_DAY: u16 = 24 * 60;
const DAYS_PER_WEEK: usize = 7;
// The stored day list is seven digits, Monday first.
const DAY_ON: char = '1';
const DAY_OFF: char = '0';

/// A time of day with minute precision, in local time.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct TimeOfDay(u16);

impl TimeOfDay {
    /// Creates a time of day, or returns `None` when `hour` is 24 or more or `minute` is 60 or more.
    #[must_use]
    pub const fn new(hour: u16, minute: u16) -> Option<Self> {
        if hour < 24 && minute < 60 {
            Some(Self(hour * 60 + minute))
        } else {
            None
        }
    }

    /// Creates a time of day from minutes since midnight. Returns `None` when the
    /// value is not inside one day.
    #[must_use]
    pub const fn from_minutes(minutes: u16) -> Option<Self> {
        if minutes < MINUTES_PER_DAY {
            Some(Self(minutes))
        } else {
            None
        }
    }

    /// Returns the minutes since midnight.
    #[must_use]
    pub const fn minutes(self) -> u16 {
        self.0
    }

    /// Parses `HH:MM`, the text a time input gives. Returns `None` for any other form.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        let (hour, minute) = text.trim().split_once(':')?;
        if hour.len() != 2 || minute.len() != 2 {
            return None;
        }
        Self::new(hour.parse().ok()?, minute.parse().ok()?)
    }
}

impl fmt::Display for TimeOfDay {
    /// Writes the time as `HH:MM`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:02}:{:02}", self.0 / 60, self.0 % 60)
    }
}

/// What the app does when the queue has run dry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FinishAction {
    /// Keep the app open.
    DoNothing,
    /// Close the app.
    Quit,
}

impl FinishAction {
    /// Returns the stored text form, which [`FinishAction::parse`] reads back.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            FinishAction::DoNothing => "nothing",
            FinishAction::Quit => "quit",
        }
    }

    /// Parses the stored text form. Returns `None` for an unknown value.
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        [FinishAction::DoNothing, FinishAction::Quit]
            .into_iter()
            .find(|a| a.as_str() == value)
    }
}

/// The moment to judge, in local time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Moment {
    /// 0 is Monday and 6 is Sunday.
    pub weekday: u8,
    /// Time of day.
    pub time: TimeOfDay,
}

/// What the scheduler must do now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScheduleAction {
    /// Start the queue.
    Start,
    /// Stop the queue.
    Stop,
}

/// When the queue starts and stops by itself.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Schedule {
    /// Whether the start time is used.
    pub start_enabled: bool,
    /// Time the queue starts.
    pub start: TimeOfDay,
    /// Whether the stop time is used.
    pub stop_enabled: bool,
    /// Time the queue stops.
    pub stop: TimeOfDay,
    /// Monday first. A window belongs to the day it starts on.
    pub days: [bool; DAYS_PER_WEEK],
    /// What the app does when the queue runs dry.
    pub on_finish: FinishAction,
}

impl Default for Schedule {
    /// Returns a schedule with start, stop and finish actions off, for every day.
    fn default() -> Self {
        Self {
            start_enabled: false,
            start: TimeOfDay(2 * 60),
            stop_enabled: false,
            stop: TimeOfDay(6 * 60),
            days: [true; DAYS_PER_WEEK],
            on_finish: FinishAction::DoNothing,
        }
    }
}

impl Schedule {
    /// Returns `true` when at least one toggle and one day are on.
    #[must_use]
    pub fn is_active(&self) -> bool {
        (self.start_enabled || self.stop_enabled) && self.days.iter().any(|&on| on)
    }

    /// Returns the status bar text, or `None` when nothing is scheduled.
    #[must_use]
    pub fn summary(&self) -> Option<String> {
        if !self.is_active() {
            return None;
        }
        Some(if self.start_enabled {
            format!("on, starts {}", self.start)
        } else {
            format!("on, stops {}", self.stop)
        })
    }

    /// Returns the days as stored text, for example `1111100`.
    #[must_use]
    pub fn days_text(&self) -> String {
        self.days
            .iter()
            .map(|&on| if on { DAY_ON } else { DAY_OFF })
            .collect()
    }

    /// Parses [`Schedule::days_text`] output. Returns `None` when the text is malformed.
    #[must_use]
    pub fn parse_days(text: &str) -> Option<[bool; DAYS_PER_WEEK]> {
        if text.chars().count() != DAYS_PER_WEEK {
            return None;
        }
        let mut days = [false; DAYS_PER_WEEK];
        for (day, ch) in days.iter_mut().zip(text.chars()) {
            *day = match ch {
                DAY_ON => true,
                DAY_OFF => false,
                _ => return None,
            };
        }
        Some(days)
    }

    /// Returns `true` when the weekday is switched on. An invalid weekday counts as off.
    fn day_chosen(&self, weekday: u8) -> bool {
        self.days
            .get(usize::from(weekday))
            .copied()
            .unwrap_or(false)
    }

    /// Returns the action due at this minute, if any.
    ///
    /// The caller must not act twice for the same minute. Stop wins when both
    /// times are equal, so a clash never starts a download.
    #[must_use]
    pub fn due_action(&self, now: Moment) -> Option<ScheduleAction> {
        let stop_due = self.stop_enabled && now.time == self.stop && self.stop_day_chosen(now);
        if stop_due {
            return Some(ScheduleAction::Stop);
        }
        let start_due =
            self.start_enabled && now.time == self.start && self.day_chosen(now.weekday);
        start_due.then_some(ScheduleAction::Start)
    }

    /// An overnight window starts the day before its stop time, and the start day decides.
    fn stop_day_chosen(&self, now: Moment) -> bool {
        let overnight = self.start_enabled && self.stop < self.start;
        let window_day = if overnight {
            (now.weekday + 6) % 7
        } else {
            now.weekday
        };
        self.day_chosen(window_day)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(weekday: u8, hour: u16, minute: u16) -> Moment {
        Moment {
            weekday,
            time: TimeOfDay::new(hour, minute).expect("valid time"),
        }
    }

    fn schedule(start: Option<(u16, u16)>, stop: Option<(u16, u16)>) -> Schedule {
        let time = |(h, m)| TimeOfDay::new(h, m).expect("valid time");
        Schedule {
            start_enabled: start.is_some(),
            start: start.map_or(Schedule::default().start, time),
            stop_enabled: stop.is_some(),
            stop: stop.map_or(Schedule::default().stop, time),
            ..Schedule::default()
        }
    }

    const MON: u8 = 0;
    const TUE: u8 = 1;
    const SUN: u8 = 6;

    #[test]
    fn time_of_day_parses_and_prints_hh_mm() {
        assert_eq!(TimeOfDay::parse("02:05").map(TimeOfDay::minutes), Some(125));
        assert_eq!(
            TimeOfDay::parse(" 23:59 ").map(|t| t.to_string()),
            Some("23:59".to_owned())
        );
        assert_eq!(TimeOfDay::parse("00:00").map(TimeOfDay::minutes), Some(0));
    }

    #[test]
    fn bad_times_are_refused() {
        for text in [
            "", "24:00", "12:60", "7:30", "12-30", "ab:cd", "12:5", "12:30:00",
        ] {
            assert_eq!(TimeOfDay::parse(text), None, "{text}");
        }
        assert_eq!(TimeOfDay::from_minutes(1440), None);
    }

    #[test]
    fn start_fires_on_its_minute_and_chosen_day_only() {
        let s = schedule(Some((2, 0)), None);
        assert_eq!(s.due_action(at(MON, 2, 0)), Some(ScheduleAction::Start));
        assert_eq!(s.due_action(at(MON, 2, 1)), None);
        assert_eq!(s.due_action(at(MON, 1, 59)), None);
    }

    #[test]
    fn stop_fires_on_its_minute() {
        let s = schedule(None, Some((6, 30)));
        assert_eq!(s.due_action(at(TUE, 6, 30)), Some(ScheduleAction::Stop));
        assert_eq!(s.due_action(at(TUE, 6, 31)), None);
    }

    #[test]
    fn both_toggles_off_do_nothing() {
        let s = schedule(None, None);
        assert_eq!(s.due_action(at(MON, 2, 0)), None);
        assert_eq!(s.due_action(at(MON, 6, 0)), None);
        assert!(!s.is_active());
    }

    #[test]
    fn a_disabled_day_does_not_start() {
        let mut s = schedule(Some((2, 0)), None);
        s.days[usize::from(TUE)] = false;
        assert_eq!(s.due_action(at(TUE, 2, 0)), None);
        assert_eq!(s.due_action(at(MON, 2, 0)), Some(ScheduleAction::Start));
    }

    #[test]
    fn no_chosen_day_means_nothing_runs() {
        let mut s = schedule(Some((2, 0)), Some((6, 0)));
        s.days = [false; DAYS_PER_WEEK];
        assert_eq!(s.due_action(at(MON, 2, 0)), None);
        assert_eq!(s.due_action(at(MON, 6, 0)), None);
        assert!(!s.is_active());
    }

    #[test]
    fn midnight_start_and_late_stop() {
        let s = schedule(Some((0, 0)), Some((23, 59)));
        assert_eq!(s.due_action(at(MON, 0, 0)), Some(ScheduleAction::Start));
        assert_eq!(s.due_action(at(MON, 23, 59)), Some(ScheduleAction::Stop));
    }

    #[test]
    fn stop_at_midnight_ends_the_window_of_the_day_before() {
        let s = schedule(Some((22, 0)), Some((0, 0)));
        assert_eq!(s.due_action(at(TUE, 0, 0)), Some(ScheduleAction::Stop));
        assert_eq!(s.due_action(at(MON, 22, 0)), Some(ScheduleAction::Start));
    }

    #[test]
    fn overnight_stop_follows_the_day_the_window_started() {
        let mut s = schedule(Some((22, 0)), Some((6, 0)));
        assert_eq!(s.due_action(at(TUE, 6, 0)), Some(ScheduleAction::Stop));
        // Monday is off, so Tuesday 06:00 ends no window.
        s.days[usize::from(MON)] = false;
        assert_eq!(s.due_action(at(TUE, 6, 0)), None);
        assert_eq!(s.due_action(at(MON, 22, 0)), None);
    }

    #[test]
    fn overnight_window_wraps_from_sunday_to_monday() {
        let mut s = schedule(Some((22, 0)), Some((6, 0)));
        s.days = [false, false, false, false, false, false, true];
        assert_eq!(s.due_action(at(SUN, 22, 0)), Some(ScheduleAction::Start));
        assert_eq!(s.due_action(at(MON, 6, 0)), Some(ScheduleAction::Stop));
    }

    #[test]
    fn same_day_stop_uses_its_own_day() {
        let mut s = schedule(Some((2, 0)), Some((6, 0)));
        s.days[usize::from(MON)] = false;
        assert_eq!(s.due_action(at(MON, 6, 0)), None);
        assert_eq!(s.due_action(at(TUE, 6, 0)), Some(ScheduleAction::Stop));
    }

    #[test]
    fn equal_times_stop_instead_of_start() {
        let s = schedule(Some((3, 0)), Some((3, 0)));
        assert_eq!(s.due_action(at(MON, 3, 0)), Some(ScheduleAction::Stop));
    }

    #[test]
    fn summary_names_the_next_edge() {
        assert_eq!(
            schedule(Some((2, 0)), Some((6, 0))).summary().as_deref(),
            Some("on, starts 02:00")
        );
        assert_eq!(
            schedule(None, Some((6, 0))).summary().as_deref(),
            Some("on, stops 06:00")
        );
        assert_eq!(schedule(None, None).summary(), None);
    }

    #[test]
    fn days_text_round_trips_and_rejects_bad_text() {
        let days = [true, false, true, true, false, false, true];
        let s = Schedule {
            days,
            ..Schedule::default()
        };
        assert_eq!(s.days_text(), "1011001");
        assert_eq!(Schedule::parse_days("1011001"), Some(days));
        for text in ["", "101100", "10110011", "10x1001"] {
            assert_eq!(Schedule::parse_days(text), None, "{text}");
        }
    }
}
