//! Calendar days without a time zone, matching how the C# app stores `DateOnly` decay estimates.

use std::fmt;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Day(i32);

const MONTHS: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];
const WEEKDAYS: [&str; 7] = ["Thursday", "Friday", "Saturday", "Sunday", "Monday", "Tuesday", "Wednesday"];

impl Day {
    pub const fn from_days_since_epoch(days: i32) -> Day {
        Day(days)
    }

    /// Howard Hinnant's `days_from_civil`.
    pub fn from_ymd(year: i32, month: u32, day: u32) -> Day {
        let y = if month <= 2 { year - 1 } else { year };
        let era = y.div_euclid(400);
        let yoe = y - era * 400;
        let m = month as i32;
        let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + day as i32 - 1;
        let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
        Day(era * 146_097 + doe - 719_468)
    }

    pub fn ymd(self) -> (i32, u32, u32) {
        let z = self.0 + 719_468;
        let era = z.div_euclid(146_097);
        let doe = z - era * 146_097;
        let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let day = (doy - (153 * mp + 2) / 5 + 1) as u32;
        let month = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
        let year = yoe + era * 400 + i32::from(month <= 2);
        (year, month, day)
    }

    pub fn days_since_epoch(self) -> i32 {
        self.0
    }

    pub fn add_days(self, days: i32) -> Day {
        Day(self.0 + days)
    }

    pub fn days_until(self, later: Day) -> i32 {
        later.0 - self.0
    }
}

/// Long form, as .NET's invariant `{date:D}`: "Saturday, 26 December 2026".
impl fmt::Display for Day {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (y, m, d) = self.ymd();
        let weekday = WEEKDAYS[self.0.rem_euclid(7) as usize];
        write!(f, "{weekday}, {d} {} {y}", MONTHS[m as usize - 1])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn civil_round_trip() {
        for (y, m, d) in [(1970, 1, 1), (2000, 2, 29), (2026, 12, 20), (2027, 3, 1), (1969, 12, 31)] {
            assert_eq!(Day::from_ymd(y, m, d).ymd(), (y, m, d));
        }
        assert_eq!(Day::from_ymd(1970, 1, 1).days_since_epoch(), 0);
        assert_eq!(Day::from_ymd(2027, 1, 1).days_since_epoch() - Day::from_ymd(2026, 12, 20).days_since_epoch(), 12);
    }

    #[test]
    fn long_format_names_the_weekday() {
        assert_eq!(Day::from_ymd(2026, 12, 20).to_string(), "Sunday, 20 December 2026");
        assert_eq!(Day::from_ymd(1970, 1, 1).to_string(), "Thursday, 1 January 1970");
    }
}
