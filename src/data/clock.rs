//! The one wall-clock read, shared by history, downloads, bookmarks and the
//! updater, and the civil-date arithmetic their files are written in.

use std::time::{SystemTime, UNIX_EPOCH};

/// Current unix time in seconds, or `0` if the clock is before the epoch
pub fn now_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Seconds east of UTC in the system's time zone at unix time `secs`; `0` where
/// no zone is set.
#[cfg(any(target_os = "linux", target_os = "android"))]
pub fn utc_offset(secs: u64) -> i64 {
    let Ok(at) = libc::time_t::try_from(secs) else {
        return 0;
    };
    let mut tm = std::mem::MaybeUninit::<libc::tm>::uninit();
    // SAFETY: both pointers are valid for the call, which fills `tm` when it
    // returns non-null.
    match unsafe { libc::localtime_r(&at, tm.as_mut_ptr()) }.is_null() {
        true => 0,
        // SAFETY: localtime_r filled `tm`.
        false => long_to_i64(unsafe { tm.assume_init() }.tm_gmtoff),
    }
}

/// A C `long` as `i64`: the same type on 64-bit targets, a narrower one on 32-bit.
#[cfg(any(target_os = "linux", target_os = "android"))]
fn long_to_i64(value: impl Into<i64>) -> i64 {
    value.into()
}

/// Seconds east of UTC; this platform's time zone is not read.
#[cfg(not(any(target_os = "linux", target_os = "android")))]
pub fn utc_offset(_secs: u64) -> i64 {
    0
}

/// Seconds in a minute.
pub const SECS_PER_MINUTE: u64 = 60;
const SECS_PER_HOUR: i64 = 60 * SECS_PER_MINUTE as i64;
const SECS_PER_DAY: i64 = 24 * SECS_PER_HOUR;

/// The local wall-clock time at unix time `secs`, as hour and minute.
pub fn local_time(secs: u64) -> (u32, u32) {
    let local = i64::try_from(secs).unwrap_or(i64::MAX) + utc_offset(secs);
    hour_minute(local)
}

/// The hour and minute of the day `secs` into it, counted from any midnight.
fn hour_minute(secs: i64) -> (u32, u32) {
    let of_day = secs.rem_euclid(SECS_PER_DAY);
    let hour = of_day / SECS_PER_HOUR;
    let minute = of_day % SECS_PER_HOUR / SECS_PER_MINUTE as i64;
    (hour as u32, minute as u32)
}

#[cfg(test)]
mod tests {
    use super::{hour_minute, now_unix, utc_offset};

    /// Real zones sit within a day of UTC, on quarter hours.
    #[test]
    fn utc_offset_is_a_zone() {
        const QUARTER_HOUR: i64 = 15 * 60;
        const MAX_OFFSET: i64 = 14 * 60 * 60;
        let offset = utc_offset(now_unix());
        println!("utc offset here: {offset}s");
        assert!(offset.abs() <= MAX_OFFSET);
        assert_eq!(offset % QUARTER_HOUR, 0);
    }

    #[test]
    fn the_time_of_day_wraps_at_midnight() {
        assert_eq!(hour_minute(0), (0, 0));
        assert_eq!(hour_minute(14 * 3600 + 32 * 60 + 59), (14, 32));
        assert_eq!(hour_minute(-60), (23, 59));
        assert_eq!(hour_minute(20_744 * 86_400 + 3_600), (1, 0));
    }
}
