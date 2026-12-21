//! Ranked Solo/Duo standing. Ported from `RankedSoloInfo.cs`.

use crate::date::Day;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Tier {
    Iron,
    Bronze,
    Silver,
    Gold,
    Platinum,
    Emerald,
    Diamond,
    Master,
    Grandmaster,
    Challenger,
}

impl Tier {
    pub const ALL: [Tier; 10] = [
        Tier::Iron,
        Tier::Bronze,
        Tier::Silver,
        Tier::Gold,
        Tier::Platinum,
        Tier::Emerald,
        Tier::Diamond,
        Tier::Master,
        Tier::Grandmaster,
        Tier::Challenger,
    ];

    /// Reads the League client's tier string. Blank, `NONE`, `UNRANKED` and strings this build
    /// does not know all mean unranked.
    pub fn parse(raw: &str) -> Option<Tier> {
        let upper = raw.trim().to_ascii_uppercase();
        Tier::ALL.into_iter().find(|t| t.code() == upper)
    }

    pub fn code(self) -> &'static str {
        match self {
            Tier::Iron => "IRON",
            Tier::Bronze => "BRONZE",
            Tier::Silver => "SILVER",
            Tier::Gold => "GOLD",
            Tier::Platinum => "PLATINUM",
            Tier::Emerald => "EMERALD",
            Tier::Diamond => "DIAMOND",
            Tier::Master => "MASTER",
            Tier::Grandmaster => "GRANDMASTER",
            Tier::Challenger => "CHALLENGER",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Tier::Iron => "Iron",
            Tier::Bronze => "Bronze",
            Tier::Silver => "Silver",
            Tier::Gold => "Gold",
            Tier::Platinum => "Platinum",
            Tier::Emerald => "Emerald",
            Tier::Diamond => "Diamond",
            Tier::Master => "Master",
            Tier::Grandmaster => "Grandmaster",
            Tier::Challenger => "Challenger",
        }
    }

    pub fn is_apex(self) -> bool {
        matches!(self, Tier::Master | Tier::Grandmaster | Tier::Challenger)
    }

    fn weight(self) -> i64 {
        self as i64 + 1
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Division {
    IV,
    III,
    II,
    I,
}

impl Division {
    /// `NA`, blank and unknown strings carry no division.
    pub fn parse(raw: &str) -> Option<Division> {
        match raw.trim().to_ascii_uppercase().as_str() {
            "IV" => Some(Division::IV),
            "III" => Some(Division::III),
            "II" => Some(Division::II),
            "I" => Some(Division::I),
            _ => None,
        }
    }

    pub fn numeral(self) -> &'static str {
        match self {
            Division::IV => "IV",
            Division::III => "III",
            Division::II => "II",
            Division::I => "I",
        }
    }

    fn weight(self) -> i64 {
        self as i64 + 1
    }
}

pub const DIAMOND_DECAY_BANK: i32 = 28;
pub const APEX_DECAY_BANK: i32 = 14;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RankedSolo {
    /// `None` is unranked.
    pub tier: Option<Tier>,
    pub division: Option<Division>,
    pub league_points: i32,
    pub wins: i32,
    pub losses: i32,
    pub estimated_decay: Option<Day>,
    pub provisional: bool,
}

impl RankedSolo {
    pub fn is_ranked(&self) -> bool {
        self.tier.is_some()
    }

    pub fn is_apex(&self) -> bool {
        self.tier.is_some_and(Tier::is_apex)
    }

    /// The most days this account can bank before decay. Zero means it does not decay.
    pub fn max_decay_days(&self) -> i32 {
        match self.tier {
            _ if self.provisional => 0,
            Some(Tier::Diamond) => DIAMOND_DECAY_BANK,
            Some(t) if t.is_apex() => APEX_DECAY_BANK,
            _ => 0,
        }
    }

    /// Days from `today` to the estimate. Negative once the estimate has passed. `None` when the
    /// account does not decay or no estimate is stored.
    pub fn days_to_decay(&self, today: Day) -> Option<i32> {
        if self.max_decay_days() == 0 {
            return None;
        }
        self.estimated_decay.map(|date| today.days_until(date))
    }

    /// Stores a manually entered bank of `days`. Values outside `0..=max_decay_days` clear it.
    pub fn with_decay_days(&self, days: Option<i32>, today: Day) -> RankedSolo {
        let max = self.max_decay_days();
        let estimated_decay = match days {
            Some(d) if max > 0 && (0..=max).contains(&d) => Some(today.add_days(d)),
            _ => None,
        };
        RankedSolo { estimated_decay, ..self.clone() }
    }

    /// Keeps the previous estimate across a sync that returned none, as long as no game was
    /// played and the decay bank size did not change.
    pub fn preserve_decay_from(&self, previous: &RankedSolo) -> RankedSolo {
        let keep = self.estimated_decay.is_none()
            && self.max_decay_days() > 0
            && self.max_decay_days() == previous.max_decay_days()
            && self.wins == previous.wins
            && self.losses == previous.losses;
        if keep { RankedSolo { estimated_decay: previous.estimated_decay, ..self.clone() } } else { self.clone() }
    }

    pub fn total_games(&self) -> i32 {
        self.wins.max(0) + self.losses.max(0)
    }

    pub fn win_rate(&self) -> Option<f64> {
        let total = self.total_games();
        (total > 0).then(|| (f64::from(self.wins) / f64::from(total) * 1000.0).round_ties_even() / 10.0)
    }

    /// "Diamond I", "Master" or "Unranked".
    pub fn tier_and_division(&self) -> String {
        match (self.tier, self.division) {
            (None, _) => "Unranked".into(),
            (Some(t), Some(d)) if !t.is_apex() => format!("{} {}", t.name(), d.numeral()),
            (Some(t), _) => t.name().into(),
        }
    }

    pub fn formatted_rank(&self) -> String {
        if self.is_ranked() {
            format!("{} {} LP", self.tier_and_division(), self.league_points)
        } else {
            "Unranked".into()
        }
    }

    /// "86W 72L (54%)", or empty before any game. The percentage rounds half to even, as .NET does.
    pub fn formatted_record(&self) -> String {
        let total = self.total_games();
        if total == 0 {
            return String::new();
        }
        let pct = (f64::from(self.wins) / f64::from(total) * 100.0).round_ties_even();
        format!("{}W {}L ({pct:.0}%)", self.wins, self.losses)
    }

    pub fn sort_score(&self) -> i64 {
        let Some(tier) = self.tier else { return 0 };
        let division = if tier.is_apex() { 4 } else { self.division.map_or(0, Division::weight) };
        tier.weight() * 100_000 + division * 10_000 + i64::from(self.league_points.clamp(0, 9_999))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rank(tier: Tier, division: Option<Division>, lp: i32) -> RankedSolo {
        RankedSolo { tier: Some(tier), division, league_points: lp, ..RankedSolo::default() }
    }

    #[test]
    fn parses_client_tier_strings() {
        assert_eq!(Tier::parse(" diamond "), Some(Tier::Diamond));
        assert_eq!(Tier::parse("NONE"), None);
        assert_eq!(Tier::parse("UNRANKED"), None);
        assert_eq!(Tier::parse(""), None);
        assert_eq!(Division::parse("NA"), None);
        assert_eq!(Division::parse("ii"), Some(Division::II));
    }

    #[test]
    fn only_diamond_and_apex_tiers_decay() {
        for tier in Tier::ALL {
            let expected = match tier {
                Tier::Diamond => 28,
                Tier::Master | Tier::Grandmaster | Tier::Challenger => 14,
                _ => 0,
            };
            assert_eq!(rank(tier, None, 0).max_decay_days(), expected, "{tier:?}");
        }
        assert_eq!(RankedSolo::default().max_decay_days(), 0);
        let provisional = RankedSolo { provisional: true, ..rank(Tier::Master, None, 0) };
        assert_eq!(provisional.max_decay_days(), 0);
    }

    #[test]
    fn days_to_decay_needs_an_eligible_tier_and_an_estimate() {
        let today = Day::from_ymd(2026, 12, 20);
        let mut diamond = rank(Tier::Diamond, Some(Division::I), 50);
        assert_eq!(diamond.days_to_decay(today), None);
        diamond.estimated_decay = Some(today.add_days(-3));
        assert_eq!(diamond.days_to_decay(today), Some(-3));

        let gold = RankedSolo { estimated_decay: Some(today.add_days(5)), ..rank(Tier::Gold, Some(Division::I), 0) };
        assert_eq!(gold.days_to_decay(today), None);
    }

    #[test]
    fn manual_decay_days_are_bounded_by_the_bank() {
        let today = Day::from_ymd(2026, 12, 20);
        let diamond = rank(Tier::Diamond, Some(Division::II), 0);
        assert_eq!(diamond.with_decay_days(Some(28), today).estimated_decay, Some(today.add_days(28)));
        assert_eq!(diamond.with_decay_days(Some(0), today).estimated_decay, Some(today));
        assert_eq!(diamond.with_decay_days(Some(29), today).estimated_decay, None);
        assert_eq!(diamond.with_decay_days(Some(-1), today).estimated_decay, None);
        let master = rank(Tier::Master, None, 0);
        assert_eq!(master.with_decay_days(Some(15), today).estimated_decay, None);
        assert_eq!(rank(Tier::Gold, None, 0).with_decay_days(Some(3), today).estimated_decay, None);
    }

    #[test]
    fn a_sync_without_an_estimate_keeps_the_old_one_until_a_game_is_played() {
        let date = Day::from_ymd(2027, 1, 2);
        let previous = RankedSolo {
            wins: 10,
            losses: 9,
            estimated_decay: Some(date),
            ..rank(Tier::Diamond, Some(Division::I), 40)
        };
        let synced = RankedSolo { estimated_decay: None, ..previous.clone() };
        assert_eq!(synced.preserve_decay_from(&previous).estimated_decay, Some(date));

        let played = RankedSolo { wins: 11, ..synced.clone() };
        assert_eq!(played.preserve_decay_from(&previous).estimated_decay, None);

        let promoted = RankedSolo { tier: Some(Tier::Master), ..synced };
        assert_eq!(promoted.preserve_decay_from(&previous).estimated_decay, None);
    }

    #[test]
    fn formats_rank_and_record_like_the_windows_app() {
        let d = RankedSolo { wins: 86, losses: 72, ..rank(Tier::Diamond, Some(Division::I), 79) };
        assert_eq!(d.formatted_rank(), "Diamond I 79 LP");
        assert_eq!(d.formatted_record(), "86W 72L (54%)");
        assert_eq!(rank(Tier::Master, Some(Division::I), 318).formatted_rank(), "Master 318 LP");
        assert_eq!(rank(Tier::Gold, None, 12).formatted_rank(), "Gold 12 LP");
        assert_eq!(RankedSolo::default().formatted_rank(), "Unranked");
        assert_eq!(RankedSolo::default().formatted_record(), "");

        // 12.5 rounds to 12 and 87.5 to 88: half to even.
        let one_of_eight = RankedSolo { wins: 1, losses: 7, ..RankedSolo::default() };
        assert_eq!(one_of_eight.formatted_record(), "1W 7L (12%)");
        let seven_of_eight = RankedSolo { wins: 7, losses: 1, ..RankedSolo::default() };
        assert_eq!(seven_of_eight.formatted_record(), "7W 1L (88%)");
        assert_eq!(one_of_eight.win_rate(), Some(12.5));
    }

    #[test]
    fn sort_score_orders_tier_then_division_then_lp() {
        let ladder = [
            RankedSolo::default(),
            rank(Tier::Gold, Some(Division::IV), 99),
            rank(Tier::Gold, Some(Division::I), 0),
            rank(Tier::Diamond, Some(Division::III), 41),
            rank(Tier::Diamond, Some(Division::I), 79),
            rank(Tier::Master, None, 0),
            rank(Tier::Master, None, 318),
            rank(Tier::Challenger, None, 1),
        ];
        for pair in ladder.windows(2) {
            assert!(pair[0].sort_score() < pair[1].sort_score(), "{:?} < {:?}", pair[0], pair[1]);
        }
        assert_eq!(rank(Tier::Master, None, 20_000).sort_score(), rank(Tier::Master, None, 9_999).sort_score());
    }
}
