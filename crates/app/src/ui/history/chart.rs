//! The 30-day chart and the category breakdown.

use chrono::NaiveDate;
use dioxus::prelude::*;
use fetchstorm_core::category::Category;

use super::constants::{
    BAR_GAP, CHART_DAYS, CHART_HEIGHT, CHART_WIDTH, DATE_FORMAT, MIN_BAR_HEIGHT, PERCENT,
    PLOT_BOTTOM, PLOT_TOP, SHORT_DATE_FORMAT,
};
use super::types::{BarShape, DayTotal};
use crate::format::format_bytes;

/// A date as `YYYY-MM-DD`.
pub(super) fn format_day(date: NaiveDate) -> String {
    date.format(DATE_FORMAT).to_string()
}

/// The text for screen readers, which stands in for the picture of the chart.
pub(super) fn chart_summary(days: &[DayTotal]) -> String {
    let total: u64 = days.iter().map(|d| d.bytes).sum();
    let active = days.iter().filter(|d| d.bytes > 0).count();
    let busiest = days
        .iter()
        .filter(|d| d.bytes > 0)
        .max_by_key(|d| (d.bytes, d.date));
    let busiest_text = busiest.map_or_else(
        || "No downloads finished in this time.".to_owned(),
        |d| {
            format!(
                "The busiest day was {} with {}.",
                format_day(d.date),
                format_bytes(d.bytes)
            )
        },
    );
    format!(
        "Data downloaded per day over the last {} days: {} in total, on {} days. {busiest_text}",
        days.len(),
        format_bytes(total),
        active
    )
}

/// The bars of the chart, scaled to the busiest day.
pub(super) fn bar_shapes(days: &[DayTotal]) -> Vec<BarShape> {
    let count = days.len().max(1) as f64;
    let slot = CHART_WIDTH / count;
    let max = days.iter().map(|d| d.bytes).max().unwrap_or(0);
    let plot_height = PLOT_BOTTOM - PLOT_TOP;
    days.iter()
        .enumerate()
        .map(|(index, day)| {
            let share = if max == 0 {
                0.0
            } else {
                day.bytes as f64 / max as f64
            };
            let height = if day.bytes == 0 {
                0.0
            } else {
                (share * plot_height).max(MIN_BAR_HEIGHT)
            };
            BarShape {
                x: index as f64 * slot + BAR_GAP / 2.0,
                y: PLOT_BOTTOM - height,
                width: slot - BAR_GAP,
                height,
            }
        })
        .collect()
}

/// Renders the bar chart of the bytes downloaded per day.
#[component]
pub(super) fn DayChart(days: Vec<DayTotal>) -> Element {
    let shapes = bar_shapes(&days);
    let summary = chart_summary(&days);
    let max = days.iter().map(|d| d.bytes).max().unwrap_or(0);
    let first = days
        .first()
        .map(|d| d.date.format(SHORT_DATE_FORMAT).to_string());
    let last = days
        .last()
        .map(|d| d.date.format(SHORT_DATE_FORMAT).to_string());
    let last_x = CHART_WIDTH;
    let label_y = CHART_HEIGHT - 6.0;
    rsx! {
        figure { class: "chart-panel",
            figcaption { class: "chart-title", "Downloaded per day, last {CHART_DAYS} days" }
            svg {
                class: "chart",
                role: "img",
                "aria-labelledby": "day-chart-title day-chart-desc",
                view_box: "0 0 {CHART_WIDTH} {CHART_HEIGHT}",
                preserve_aspect_ratio: "none",
                title { id: "day-chart-title", "Downloaded per day, last {CHART_DAYS} days" }
                desc { id: "day-chart-desc", "{summary}" }
                line {
                    class: "chart-axis",
                    x1: "0",
                    x2: "{CHART_WIDTH}",
                    y1: "{PLOT_BOTTOM}",
                    y2: "{PLOT_BOTTOM}",
                }
                text { class: "chart-label", x: "0", y: "10", "{format_bytes(max)}" }
                if let Some(first) = first {
                    text { class: "chart-label", x: "0", y: "{label_y}", "{first}" }
                }
                if let Some(last) = last {
                    text {
                        class: "chart-label",
                        x: "{last_x}",
                        y: "{label_y}",
                        text_anchor: "end",
                        "{last}"
                    }
                }
                for (day, shape) in days.iter().zip(shapes.iter()) {
                    rect {
                        key: "{day.date}",
                        class: if day.bytes == 0 { "chart-bar zero" } else { "chart-bar" },
                        x: "{shape.x}",
                        y: "{shape.y}",
                        width: "{shape.width}",
                        height: "{shape.height}",
                        rx: "2",
                        title { "{format_day(day.date)}: {format_bytes(day.bytes)}" }
                    }
                }
            }
            p { class: "sr-only", "{summary}" }
        }
    }
}

/// Renders the share of each category in the downloaded bytes.
#[component]
pub(super) fn CategoryBreakdown(categories: Vec<(Category, u64)>) -> Element {
    let total: u64 = categories.iter().map(|(_, bytes)| *bytes).sum();
    rsx! {
        div { class: "chart-panel",
            h2 { class: "chart-title", "By category" }
            if categories.is_empty() {
                p { class: "history-empty", "No data yet." }
            } else {
                ul { class: "breakdown",
                    for (category, bytes) in categories {
                        li { key: "{category.label()}", class: "breakdown-row",
                            span { class: "breakdown-name", "{category.label()}" }
                            span { class: "breakdown-bar", aria_hidden: "true",
                                span {
                                    class: "breakdown-fill",
                                    style: "width: {share_percent(bytes, total):.1}%",
                                }
                            }
                            span { class: "breakdown-value",
                                "{format_bytes(bytes)} ({share_percent(bytes, total):.0}%)"
                            }
                        }
                    }
                }
            }
        }
    }
}

/// The share of `bytes` in `total`, as a percent.
fn share_percent(bytes: u64, total: u64) -> f64 {
    if total == 0 {
        0.0
    } else {
        bytes as f64 * PERCENT / total as f64
    }
}

#[cfg(test)]
mod tests {
    use super::super::constants::CHART_DAYS;
    use super::super::stats::daily_totals;
    use super::super::test_support::{date, entry};
    use super::*;

    #[test]
    fn bars_scale_to_the_busiest_day_and_empty_days_have_no_height() {
        let days = [
            DayTotal {
                date: date(2026, 12, 1),
                bytes: 0,
            },
            DayTotal {
                date: date(2026, 12, 2),
                bytes: 1,
            },
            DayTotal {
                date: date(2026, 12, 3),
                bytes: 1000,
            },
        ];
        let shapes = bar_shapes(&days);
        assert_eq!(shapes[0].height, 0.0);
        assert_eq!(shapes[1].height, MIN_BAR_HEIGHT);
        assert!((shapes[2].height - (PLOT_BOTTOM - PLOT_TOP)).abs() < 1e-9);
        assert!(shapes
            .iter()
            .all(|s| s.x >= 0.0 && s.x + s.width <= CHART_WIDTH));
    }

    #[test]
    fn the_summary_names_the_total_and_the_busiest_day() {
        let days = [
            DayTotal {
                date: date(2026, 12, 1),
                bytes: 1024,
            },
            DayTotal {
                date: date(2026, 12, 2),
                bytes: 2048,
            },
        ];
        let text = chart_summary(&days);
        assert!(text.contains("3.0 KB"), "{text}");
        assert!(text.contains("2026-12-02"), "{text}");
        let empty = chart_summary(&[DayTotal {
            date: date(2026, 12, 1),
            bytes: 0,
        }]);
        assert!(empty.contains("No downloads"), "{empty}");
    }

    #[test]
    fn the_chart_renders_labels_and_a_tooltip_for_each_bar() {
        let today = date(2026, 12, 15);
        let entries = vec![entry("a.zip", 2048, today)];
        let mut dom = VirtualDom::new_with_props(
            DayChart,
            DayChartProps {
                days: daily_totals(&entries, today),
            },
        );
        dom.rebuild_in_place();
        let html = dioxus_ssr::render(&dom);
        assert!(html.contains("role=\"img\""), "{html}");
        assert!(html.contains("<title"), "{html}");
        assert_eq!(html.matches("<rect").count(), CHART_DAYS);
        assert!(html.contains("2026-12-15: 2.0 KB"), "{html}");
        assert!(html.contains("sr-only"), "{html}");
    }
}
