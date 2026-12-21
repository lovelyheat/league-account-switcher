//! The local calendar day, in the Windows time zone.

use std::time::SystemTime;

use jiff::Timestamp;
use jiff::tz::TimeZone;
use switcher_core::Day;

/// The day `at` falls on in `zone`, and when the next day starts there.
pub fn local_day(at: SystemTime, zone: &TimeZone) -> (Day, Option<SystemTime>) {
    let now = Timestamp::try_from(at).unwrap_or(Timestamp::UNIX_EPOCH).to_zoned_datetime(zone.clone());
    let date = now.date();
    let next = now.tomorrow().and_then(|t| t.start_of_day()).and_then(|t| t.timestamp().try_into()).ok();
    (Day::from_ymd(date.year().into(), date.month() as u32, date.day() as u32), next)
}

#[cfg(test)]
mod tests {
    use super::*;
    use jiff::tz;

    fn instant(s: &str) -> SystemTime {
        s.parse::<Timestamp>().unwrap().try_into().unwrap()
    }

    #[test]
    fn the_day_turns_at_local_midnight() {
        let auckland = TimeZone::fixed(tz::offset(13));
        let (day, next) = local_day(instant("2026-12-20T10:59:59Z"), &auckland);
        assert_eq!(day, Day::from_ymd(2026, 12, 20));
        assert_eq!(next, Some(instant("2026-12-20T11:00:00Z")));
        assert_eq!(local_day(instant("2026-12-20T11:00:00Z"), &auckland).0, Day::from_ymd(2026, 12, 21));
        assert_eq!(local_day(instant("2026-12-20T11:00:00Z"), &TimeZone::UTC).0, Day::from_ymd(2026, 12, 20));
    }

    #[test]
    fn a_skipped_midnight_waits_for_the_first_local_hour() {
        let sao_paulo = TimeZone::get("America/Sao_Paulo").unwrap();
        let (day, next) = local_day(instant("2018-11-03T15:00:00Z"), &sao_paulo);
        assert_eq!(day, Day::from_ymd(2018, 11, 3));
        assert_eq!(next, Some(instant("2018-11-04T03:00:00Z")));
        assert_eq!(local_day(instant("2018-11-04T03:00:00Z"), &sao_paulo).0, Day::from_ymd(2018, 11, 4));
    }
}
