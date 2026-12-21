//! The grouped Solo/Duo decay reminder. Ported from `AppSettings.DecayReminder`.

use crate::account::Account;
use crate::date::Day;

/// At most one reminder in this many seconds.
pub const REMINDER_GAP_SECS: i64 = 24 * 60 * 60;

pub const REMINDER_TITLE: &str = "Solo/Duo decay reminder";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DecayReminder {
    pub body: String,
    /// How many accounts decay within two days.
    pub at_risk: usize,
}

/// One reminder for every account whose decay starts today, tomorrow or in two days, or `None`
/// when no account is that close or the last reminder went out less than a day before `now_unix`.
/// A `last_unix` after `now_unix` (a clock set back) also waits, as the Windows app does.
pub fn decay_reminder(
    accounts: &[Account],
    today: Day,
    now_unix: i64,
    last_unix: Option<i64>,
) -> Option<DecayReminder> {
    if last_unix.is_some_and(|last| now_unix.saturating_sub(last) < REMINDER_GAP_SECS) {
        return None;
    }
    let mut due: Vec<(i32, String)> = accounts
        .iter()
        .filter_map(|a| {
            let days = a.ranked_solo.days_to_decay(today).filter(|d| (0..=2).contains(d))?;
            Some((days, a.display_name()))
        })
        .collect();
    due.sort_by_key(|(days, _)| *days);
    let ((days, name), rest) = due.split_first()?;
    let when = match days {
        0 => "today",
        1 => "tomorrow",
        _ => "in 2 days",
    };
    let others = if rest.is_empty() { String::new() } else { format!(" (+{} more at risk)", rest.len()) };
    Some(DecayReminder {
        body: format!("{name} may lose LP {when}{others}. Check Solo/Duo in League."),
        at_risk: due.len(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::account::AccountId;
    use crate::rank::{Division, RankedSolo, Tier};

    const NOW: i64 = 1_800_000_000;

    fn today() -> Day {
        Day::from_ymd(2026, 12, 20)
    }

    fn account(name: &str, tier: Tier, decay_in: Option<i32>, provisional: bool) -> Account {
        Account {
            id: AccountId(name.into()),
            game_name: name.into(),
            tag_line: "EUW".into(),
            alias: None,
            region: "EUW".into(),
            summoner_level: Some(100),
            ranked_solo: RankedSolo {
                tier: Some(tier),
                division: (!tier.is_apex()).then_some(Division::II),
                estimated_decay: decay_in.map(|d| today().add_days(d)),
                provisional,
                ..RankedSolo::default()
            },
            has_rank_data: true,
            created_at: 0,
            last_switched_at: None,
            puuid: None,
            profile_icon_id: None,
            last_synced_at: None,
            sign_in_rejected: false,
        }
    }

    #[test]
    fn only_eligible_accounts_zero_to_two_days_out_are_reminded() {
        let quiet = [
            account("Far", Tier::Diamond, Some(3), false),
            account("Passed", Tier::Diamond, Some(-1), false),
            account("Unknown", Tier::Master, None, false),
            account("Gold", Tier::Gold, Some(0), false),
            account("Placements", Tier::Diamond, Some(0), true),
        ];
        assert_eq!(decay_reminder(&quiet, today(), NOW, None), None);

        for (days, when) in [(0, "today"), (1, "tomorrow"), (2, "in 2 days")] {
            let due = account("Due", Tier::Grandmaster, Some(days), false);
            let reminder = decay_reminder(&[due], today(), NOW, None).unwrap();
            assert_eq!(reminder.body, format!("Due#EUW may lose LP {when}. Check Solo/Duo in League."));
            assert_eq!(reminder.at_risk, 1);
        }
    }

    #[test]
    fn several_accounts_make_one_grouped_reminder_led_by_the_soonest() {
        let mut aliased = account("Later", Tier::Diamond, Some(2), false);
        aliased.alias = Some("Climb".into());
        let accounts =
            [aliased, account("Far", Tier::Diamond, Some(9), false), account("Soon", Tier::Master, Some(0), false)];
        let reminder = decay_reminder(&accounts, today(), NOW, None).unwrap();
        assert_eq!(reminder.body, "Soon#EUW may lose LP today (+1 more at risk). Check Solo/Duo in League.");
        assert_eq!(reminder.at_risk, 2);
    }

    #[test]
    fn reminders_wait_a_full_day_after_the_last_one() {
        let accounts = [account("Due", Tier::Diamond, Some(1), false)];
        let gap = REMINDER_GAP_SECS;
        assert!(decay_reminder(&accounts, today(), NOW, Some(NOW - gap + 1)).is_none());
        assert!(decay_reminder(&accounts, today(), NOW, Some(NOW - gap)).is_some());
        assert!(decay_reminder(&accounts, today(), NOW, Some(NOW + 3_600)).is_none(), "clock set back");
        assert!(decay_reminder(&accounts, today(), i64::MIN, Some(i64::MAX)).is_none());
        assert!(decay_reminder(&accounts, today(), i64::MAX, Some(i64::MIN)).is_some());
    }
}
