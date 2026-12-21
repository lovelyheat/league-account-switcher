//! The Solo/Duo decay badge on each account card. Ported from `DecayBadge.cs`.

use crate::date::Day;
use crate::rank::RankedSolo;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DecayBadge {
    /// The account's tier does not decay, or its games are provisional.
    Hidden,
    /// The tier decays but no estimate is stored.
    Unknown,
    /// The stored estimate is `days_ago` days in the past.
    Expired { date: Day, days_ago: u32 },
    /// Decay starts in `days` days. Zero means today.
    Due { date: Day, days: u32 },
}

/// How loudly the badge should read. The Windows app colours these neutral, red, amber and green.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Severity {
    Neutral,
    Urgent,
    Warning,
    Normal,
}

impl DecayBadge {
    pub fn for_rank(rank: &RankedSolo, today: Day) -> DecayBadge {
        if rank.max_decay_days() == 0 {
            return DecayBadge::Hidden;
        }
        match (rank.estimated_decay, rank.days_to_decay(today)) {
            (Some(date), Some(days)) if days < 0 => DecayBadge::Expired { date, days_ago: days.unsigned_abs() },
            (Some(date), Some(days)) => DecayBadge::Due { date, days: days as u32 },
            _ => DecayBadge::Unknown,
        }
    }

    pub fn is_visible(self) -> bool {
        self != DecayBadge::Hidden
    }

    pub fn label(self) -> String {
        match self {
            DecayBadge::Hidden => String::new(),
            DecayBadge::Unknown => "Decay —".into(),
            DecayBadge::Expired { .. } => "Recheck".into(),
            DecayBadge::Due { days: 0, .. } => "Decay today".into(),
            DecayBadge::Due { days, .. } => format!("Decay {days}d"),
        }
    }

    pub fn hint(self) -> String {
        match self {
            DecayBadge::Hidden => String::new(),
            DecayBadge::Unknown => "Decay time unknown. Sync with League or enter days in Edit Details.".into(),
            DecayBadge::Expired { date, .. } => {
                format!("The decay estimate ({date}) has passed. Sync with League to verify.")
            }
            DecayBadge::Due { date, days } if days <= 2 => {
                format!("Estimated Solo/Duo decay: {date}. Play Solo/Duo to bank more days.")
            }
            DecayBadge::Due { date, .. } => format!("Estimated Solo/Duo decay: {date}."),
        }
    }

    pub fn severity(self) -> Severity {
        match self {
            DecayBadge::Hidden | DecayBadge::Unknown => Severity::Neutral,
            DecayBadge::Expired { .. } | DecayBadge::Due { days: 2, .. } => Severity::Warning,
            DecayBadge::Due { days: 0 | 1, .. } => Severity::Urgent,
            DecayBadge::Due { .. } => Severity::Normal,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rank::{Division, Tier};

    fn today() -> Day {
        Day::from_ymd(2026, 12, 20)
    }

    fn diamond(offset: Option<i32>) -> RankedSolo {
        RankedSolo {
            tier: Some(Tier::Diamond),
            division: Some(Division::II),
            estimated_decay: offset.map(|d| today().add_days(d)),
            ..RankedSolo::default()
        }
    }

    #[test]
    fn ineligible_tiers_show_no_badge_even_with_an_estimate() {
        let gold = RankedSolo { tier: Some(Tier::Gold), estimated_decay: Some(today()), ..RankedSolo::default() };
        assert_eq!(DecayBadge::for_rank(&gold, today()), DecayBadge::Hidden);
        let provisional = RankedSolo { provisional: true, ..diamond(Some(3)) };
        assert_eq!(DecayBadge::for_rank(&provisional, today()), DecayBadge::Hidden);
        assert_eq!(DecayBadge::for_rank(&RankedSolo::default(), today()), DecayBadge::Hidden);
        assert!(!DecayBadge::Hidden.is_visible());
        assert_eq!(DecayBadge::Hidden.label(), "");
    }

    #[test]
    fn a_missing_estimate_asks_for_a_sync() {
        let badge = DecayBadge::for_rank(&diamond(None), today());
        assert_eq!(badge, DecayBadge::Unknown);
        assert_eq!(badge.label(), "Decay —");
        assert_eq!(badge.severity(), Severity::Neutral);
        assert!(badge.hint().contains("Sync with League"));
    }

    #[test]
    fn a_passed_estimate_asks_for_a_recheck() {
        let badge = DecayBadge::for_rank(&diamond(Some(-4)), today());
        assert_eq!(badge, DecayBadge::Expired { date: today().add_days(-4), days_ago: 4 });
        assert_eq!(badge.label(), "Recheck");
        assert_eq!(badge.severity(), Severity::Warning);
        assert_eq!(
            badge.hint(),
            "The decay estimate (Wednesday, 16 December 2026) has passed. Sync with League to verify."
        );
    }

    #[test]
    fn labels_and_severity_follow_the_days_left() {
        let cases = [
            (0, "Decay today", Severity::Urgent),
            (1, "Decay 1d", Severity::Urgent),
            (2, "Decay 2d", Severity::Warning),
            (3, "Decay 3d", Severity::Normal),
            (28, "Decay 28d", Severity::Normal),
        ];
        for (days, label, severity) in cases {
            let badge = DecayBadge::for_rank(&diamond(Some(days)), today());
            assert_eq!(badge.label(), label);
            assert_eq!(badge.severity(), severity, "{days} days");
            assert_eq!(badge.hint().contains("bank more days"), days <= 2, "{days} days");
        }
    }

    #[test]
    fn apex_tiers_use_the_same_badge() {
        let master = RankedSolo {
            tier: Some(Tier::Master),
            estimated_decay: Some(today().add_days(12)),
            ..RankedSolo::default()
        };
        assert_eq!(DecayBadge::for_rank(&master, today()).label(), "Decay 12d");
    }
}
