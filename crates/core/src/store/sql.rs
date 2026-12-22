//! Small conversions and checks shared by the store files.

use super::types::{Result, StoreError};

/// Returns the current Unix time in seconds.
pub(super) fn unix_now() -> i64 {
    let seconds = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs());
    i64::try_from(seconds).unwrap_or(i64::MAX)
}

/// Converts a byte count to a SQLite integer.
///
/// SQLite integers are signed 64-bit, so counts above `i64::MAX` saturate.
pub(super) fn to_sql_bytes(bytes: u64) -> i64 {
    i64::try_from(bytes).unwrap_or(i64::MAX)
}

/// Converts a SQLite integer to a byte count. A negative value becomes 0.
pub(super) fn from_sql_bytes(value: i64) -> u64 {
    u64::try_from(value).unwrap_or_default()
}

/// Checks that an `UPDATE` or `DELETE` touched a row.
///
/// # Errors
///
/// Returns [`StoreError::NotFound`] when `changed` is 0.
pub(super) fn require_changed(changed: usize, id: i64) -> Result<()> {
    if changed == 0 {
        Err(StoreError::NotFound(id))
    } else {
        Ok(())
    }
}

/// Returns a mapper for `map_err` that turns a missing row into [`StoreError::NotFound`].
pub(super) fn not_found_or_sqlite(id: i64) -> impl FnOnce(rusqlite::Error) -> StoreError {
    move |error| match error {
        rusqlite::Error::QueryReturnedNoRows => StoreError::NotFound(id),
        other => StoreError::Sqlite(other),
    }
}
