//! Totals and search over the finished downloads.

use chrono::{DateTime, Local, NaiveDate};
use fetchstorm_core::category::Category;
use fetchstorm_core::model::HistoryEntry;

use super::constants::CHART_DAYS;
use super::types::{DayTotal, Stats};

/// The size of a finished download. A row without a known total falls back to the bytes it got.
pub(super) fn entry_size(entry: &HistoryEntry) -> u64 {
    entry
        .download
        .total_bytes
        .unwrap_or(entry.download.downloaded_bytes)
}

/// The local calendar day of a Unix time.
pub(super) fn local_date(unix_seconds: i64) -> Option<NaiveDate> {
    DateTime::from_timestamp(unix_seconds, 0).map(|utc| utc.with_timezone(&Local).date_naive())
}

/// The bytes finished on each day that has entries.
pub(super) fn totals_by_day(entries: &[HistoryEntry]) -> Vec<DayTotal> {
    let mut days: Vec<DayTotal> = Vec::new();
    for entry in entries {
        let Some(date) = local_date(entry.finished_at) else {
            continue;
        };
        let size = entry_size(entry);
        match days.iter_mut().find(|day| day.date == date) {
            Some(day) => day.bytes = day.bytes.saturating_add(size),
            None => days.push(DayTotal { date, bytes: size }),
        }
    }
    days
}

/// The totals over all entries.
pub(super) fn stats(entries: &[HistoryEntry]) -> Stats {
    let busiest = totals_by_day(entries)
        .into_iter()
        // The date is the second key, so a tie goes to the later day.
        .max_by_key(|day| (day.bytes, day.date));
    Stats {
        total_bytes: entries
            .iter()
            .fold(0, |sum, e| sum.saturating_add(entry_size(e))),
        files: entries.len(),
        busiest,
    }
}

/// One total per day for the `CHART_DAYS` days that end on `today`, oldest first.
pub(super) fn daily_totals(entries: &[HistoryEntry], today: NaiveDate) -> Vec<DayTotal> {
    let by_day = totals_by_day(entries);
    (0..CHART_DAYS)
        .rev()
        .filter_map(|back| {
            let back = u64::try_from(back).ok()?;
            let date = today.checked_sub_days(chrono::Days::new(back))?;
            let bytes = by_day
                .iter()
                .find(|day| day.date == date)
                .map_or(0, |day| day.bytes);
            Some(DayTotal { date, bytes })
        })
        .collect()
}

/// Bytes per category, the biggest first. Empty categories are left out.
pub(super) fn category_totals(entries: &[HistoryEntry]) -> Vec<(Category, u64)> {
    let mut totals: Vec<(Category, u64)> = Category::ALL
        .into_iter()
        .map(|category| {
            let bytes = entries
                .iter()
                .filter(|e| category.matches(&e.download))
                .fold(0u64, |sum, e| sum.saturating_add(entry_size(e)));
            (category, bytes)
        })
        .filter(|(_, bytes)| *bytes > 0)
        .collect();
    totals.sort_by_key(|(_, bytes)| std::cmp::Reverse(*bytes));
    totals
}

/// True when the file name or the link holds the typed text, ignoring case.
pub(super) fn entry_matches(entry: &HistoryEntry, query: &str) -> bool {
    let query = query.trim().to_lowercase();
    query.is_empty()
        || entry.download.file_name.to_lowercase().contains(&query)
        || entry.download.url.to_lowercase().contains(&query)
}

#[cfg(test)]
mod tests {
    use super::super::test_support::{date, entry};
    use super::*;

    #[test]
    fn the_stats_add_up_and_find_the_busiest_day() {
        let entries = [
            entry("a.zip", 100, date(2026, 12, 1)),
            entry("b.zip", 300, date(2026, 12, 2)),
            entry("c.zip", 250, date(2026, 12, 2)),
        ];
        let totals = stats(&entries);
        assert_eq!(totals.total_bytes, 650);
        assert_eq!(totals.files, 3);
        assert_eq!(
            totals.busiest,
            Some(DayTotal {
                date: date(2026, 12, 2),
                bytes: 550
            })
        );
        assert_eq!(stats(&[]), Stats::default());
    }

    #[test]
    fn the_chart_has_one_slot_for_each_of_the_last_30_days() {
        let today = date(2026, 12, 15);
        let entries = [
            entry("today.zip", 10, today),
            entry("old.zip", 20, date(2026, 11, 16)),
            // 30 days back is outside the window.
            entry("older.zip", 40, date(2026, 11, 15)),
        ];
        let days = daily_totals(&entries, today);
        assert_eq!(days.len(), CHART_DAYS);
        assert_eq!(days[CHART_DAYS - 1].date, today);
        assert_eq!(days[CHART_DAYS - 1].bytes, 10);
        assert_eq!(days[0].date, date(2026, 11, 16));
        assert_eq!(days[0].bytes, 20);
        assert_eq!(days.iter().map(|d| d.bytes).sum::<u64>(), 30);
    }

    #[test]
    fn categories_are_sorted_by_size_and_skip_empty_ones() {
        let entries = [
            entry("a.mp3", 10, date(2026, 12, 1)),
            entry("b.zip", 90, date(2026, 12, 1)),
            entry("c.zip", 10, date(2026, 12, 1)),
        ];
        assert_eq!(
            category_totals(&entries),
            [(Category::Archives, 100), (Category::Music, 10)]
        );
    }

    #[test]
    fn the_search_matches_the_name_or_the_link() {
        let item = entry("Ubuntu.iso", 1, date(2026, 12, 1));
        assert!(entry_matches(&item, ""));
        assert!(entry_matches(&item, "  ubuntu "));
        assert!(entry_matches(&item, "EXAMPLE.com"));
        assert!(!entry_matches(&item, "fedora"));
    }
}
