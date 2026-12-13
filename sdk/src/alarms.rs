//! Alarms (ABI v2, Z2a): notifications the host shows at a set local time, even
//! when the app is not running. Clicking one opens the app.
//!
//! The time is local wall-clock time; the host turns it into a moment (summer time
//! included) and keeps the alarms in `system/alarms.json`. An app has at most 500
//! alarms: beyond that the host drops the latest ones. A due alarm is shown once and
//! forgotten; one missed while FluxOS was closed is shown at the next start if it is
//! less than a day old.

use crate::time::Date;

/// Why an alarm was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    /// Empty or too long id (over 200 bytes), empty title, or a time that does not exist.
    Invalid,
}

/// "YYYY-MM-DDTHH:MM", the time format of the ABI.
pub fn when(date: Date, minute_of_day: u32) -> String {
    format!("{}T{:02}:{:02}", date.iso(), minute_of_day / 60 % 24, minute_of_day % 60)
}

/// Sets (or replaces) the alarm `id` of this app for `date` at `minute_of_day` local time.
pub fn set(id: &str, date: Date, minute_of_day: u32, title: &str, body: &str) -> Result<(), Error> {
    if id.is_empty() || id.len() > 200 || title.is_empty() || minute_of_day >= 1440 {
        return Err(Error::Invalid);
    }
    match crate::sys::alarm_set(id, &when(date, minute_of_day), title, body) {
        0 => Ok(()),
        _ => Err(Error::Invalid),
    }
}

/// Removes one alarm of this app.
pub fn clear(id: &str) {
    if !id.is_empty() {
        crate::sys::alarm_clear(id);
    }
}

/// Removes all alarms of this app.
pub fn clear_all() {
    crate::sys::alarm_clear("");
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sys;

    #[test]
    fn alarms_go_to_the_host() {
        clear_all();
        let d = Date::new(2026, 12, 24);
        assert_eq!(when(d, 9 * 60 + 5), "2026-12-24T09:05");
        set("a", d, 600, "Szenteste", "18:00").unwrap();
        set("b", d, 660, "Ajándék", "").unwrap();
        set("a", d, 610, "Szenteste", "18:00").unwrap();
        assert_eq!(set("", d, 600, "x", ""), Err(Error::Invalid));
        assert_eq!(set("c", d, 600, "", ""), Err(Error::Invalid));
        assert_eq!(set("c", d, 1440, "x", ""), Err(Error::Invalid));
        let a = sys::test_alarms();
        assert_eq!(a.len(), 2);
        assert_eq!(a[0], ("a".to_string(), "2026-12-24T10:10".to_string(), "Szenteste".to_string(), "18:00".to_string()));
        clear("a");
        assert_eq!(sys::test_alarms().len(), 1);
        clear_all();
        assert!(sys::test_alarms().is_empty());
    }
}
