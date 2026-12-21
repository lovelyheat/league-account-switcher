//! Fictional accounts for the prototype. None of these names belong to real players.

use crate::account::{Account, AccountId};
use crate::date::Day;
use crate::rank::{Division, RankedSolo, Tier};

struct Spec {
    name: &'static str,
    tag: &'static str,
    alias: Option<&'static str>,
    region: &'static str,
    level: Option<u32>,
    rank: Option<(Tier, Option<Division>, i32, i32, i32)>,
    decay_in: Option<i32>,
    provisional: bool,
    hours_since_used: i64,
}

const SPECS: &[Spec] = &[
    Spec {
        name: "Lotus Drift",
        tag: "BLOOM",
        alias: None,
        region: "euw1",
        level: Some(412),
        rank: Some((Tier::Master, None, 318, 134, 105)),
        decay_in: Some(12),
        provisional: false,
        hours_since_used: 2,
    },
    Spec {
        name: "Quiet Ember",
        tag: "MID",
        alias: None,
        region: "EUNE",
        level: Some(236),
        rank: Some((Tier::Diamond, Some(Division::I), 79, 86, 72)),
        decay_in: Some(1),
        provisional: false,
        hours_since_used: 26,
    },
    Spec {
        name: "Velvet Hour",
        tag: "DUO",
        alias: None,
        region: "EUW",
        level: Some(185),
        rank: Some((Tier::Diamond, Some(Division::III), 41, 63, 51)),
        decay_in: Some(2),
        provisional: false,
        hours_since_used: 50,
    },
    Spec {
        name: "Paper Crane",
        tag: "ORI",
        alias: Some("Climb account"),
        region: "NA1",
        level: Some(94),
        rank: Some((Tier::Emerald, Some(Division::I), 86, 42, 37)),
        decay_in: None,
        provisional: false,
        hours_since_used: 75,
    },
    Spec {
        name: "Northwind",
        tag: "KR1",
        alias: None,
        region: "kr",
        level: Some(301),
        rank: Some((Tier::Grandmaster, None, 512, 201, 170)),
        decay_in: Some(-3),
        provisional: false,
        hours_since_used: 120,
    },
    Spec {
        name: "Tidewatch",
        tag: "SEA",
        alias: None,
        region: "OC1",
        level: Some(157),
        rank: Some((Tier::Diamond, Some(Division::IV), 12, 30, 28)),
        decay_in: None,
        provisional: false,
        hours_since_used: 160,
    },
    Spec {
        name: "Glasswing",
        tag: "JGL",
        alias: None,
        region: "EUW",
        level: Some(522),
        rank: Some((Tier::Challenger, None, 1104, 310, 248)),
        decay_in: Some(0),
        provisional: false,
        hours_since_used: 200,
    },
    Spec {
        name: "Saffron Tea",
        tag: "OCE",
        alias: None,
        region: "OCE",
        level: Some(63),
        rank: Some((Tier::Gold, Some(Division::II), 54, 18, 21)),
        decay_in: None,
        provisional: false,
        hours_since_used: 300,
    },
    Spec {
        name: "Moth Lantern",
        tag: "NA2",
        alias: Some("Placements"),
        region: "na",
        level: Some(48),
        rank: Some((Tier::Diamond, Some(Division::IV), 0, 3, 1)),
        decay_in: None,
        provisional: true,
        hours_since_used: 420,
    },
    Spec {
        name: "Copper Fern",
        tag: "SUP",
        alias: None,
        region: "",
        level: None,
        rank: None,
        decay_in: None,
        provisional: false,
        hours_since_used: 900,
    },
];

/// Demo accounts whose decay estimates are relative to `today`, so the badges read the same on
/// any day the prototype runs.
pub fn accounts(today: Day, now_unix: i64) -> Vec<Account> {
    SPECS
        .iter()
        .enumerate()
        .map(|(i, s)| {
            let ranked_solo =
                s.rank.map_or_else(RankedSolo::default, |(tier, division, lp, wins, losses)| RankedSolo {
                    tier: Some(tier),
                    division,
                    league_points: lp,
                    wins,
                    losses,
                    estimated_decay: s.decay_in.map(|d| today.add_days(d)),
                    provisional: s.provisional,
                });
            let used = now_unix - s.hours_since_used * 3_600;
            Account {
                id: AccountId(format!("demo-{}", i + 1)),
                game_name: s.name.into(),
                tag_line: s.tag.into(),
                alias: s.alias.map(Into::into),
                region: s.region.into(),
                summoner_level: s.level,
                ranked_solo,
                has_rank_data: s.rank.is_some(),
                created_at: used - 86_400 * 30,
                last_switched_at: (i % 4 != 3).then_some(used),
                puuid: None,
                profile_icon_id: None,
                last_synced_at: s.level.map(|_| now_unix - 300 - i as i64 * 1_800),
                sign_in_rejected: false,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::decay::DecayBadge;

    #[test]
    fn demo_data_covers_every_decay_state() {
        let today = Day::from_ymd(2026, 12, 20);
        let labels: Vec<String> =
            accounts(today, 0).iter().map(|a| DecayBadge::for_rank(&a.ranked_solo, today).label()).collect();
        for want in ["Decay 12d", "Decay 1d", "Decay 2d", "Recheck", "Decay —", "Decay today", ""] {
            assert!(labels.iter().any(|l| l == want), "missing {want:?} in {labels:?}");
        }
    }

    #[test]
    fn demo_ids_are_unique() {
        let accounts = accounts(Day::from_ymd(2026, 12, 20), 0);
        let mut ids: Vec<_> = accounts.iter().map(|a| a.id.clone()).collect();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), accounts.len());
    }
}
