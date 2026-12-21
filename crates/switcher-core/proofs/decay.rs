// Kani proofs for the Solo/Duo decay rules. Run with ./run.sh.
#![allow(dead_code, unexpected_cfgs)]

#[path = "../src/date.rs"]
mod date;
#[path = "../src/decay.rs"]
mod decay;
#[path = "../src/rank.rs"]
mod rank;

use date::Day;
use decay::{DecayBadge, Severity};
use rank::{Division, RankedSolo, Tier};

fn main() {}

// 0001-01-01 and 9999-12-31, the range of saved decay estimates, in days since 1970-01-01.
const MIN_DAY: i32 = -719_162;
const MAX_DAY: i32 = 2_932_896;

fn any_day() -> Day {
    let d: i32 = kani::any();
    kani::assume((MIN_DAY..=MAX_DAY).contains(&d));
    Day::from_days_since_epoch(d)
}

fn any_tier() -> Option<Tier> {
    match kani::any::<u8>() {
        0 => Some(Tier::Iron),
        1 => Some(Tier::Bronze),
        2 => Some(Tier::Silver),
        3 => Some(Tier::Gold),
        4 => Some(Tier::Platinum),
        5 => Some(Tier::Emerald),
        6 => Some(Tier::Diamond),
        7 => Some(Tier::Master),
        8 => Some(Tier::Grandmaster),
        9 => Some(Tier::Challenger),
        _ => None,
    }
}

fn any_rank() -> RankedSolo {
    let division: u8 = kani::any();
    RankedSolo {
        tier: any_tier(),
        division: [Division::IV, Division::III, Division::II, Division::I].get(division as usize).copied(),
        league_points: kani::any(),
        wins: kani::any(),
        losses: kani::any(),
        estimated_decay: if kani::any() { Some(any_day()) } else { None },
        provisional: kani::any(),
    }
}

// Oracle: Diamond banks 28 days, Master and above 14, everything else (and provisional) none.
// Exhaustive on purpose: a new tier must not compile until its bank is decided here.
fn bank(r: &RankedSolo) -> i32 {
    match r.tier {
        _ if r.provisional => 0,
        Some(Tier::Diamond) => 28,
        Some(Tier::Master | Tier::Grandmaster | Tier::Challenger) => 14,
        Some(Tier::Iron | Tier::Bronze | Tier::Silver | Tier::Gold | Tier::Platinum | Tier::Emerald) | None => 0,
    }
}

fn epoch(d: Option<Day>) -> Option<i64> {
    d.map(|d| i64::from(d.days_since_epoch()))
}

#[kani::proof]
fn manual_decay_days() {
    let r = any_rank();
    let today = any_day();
    let days: Option<i32> = kani::any();
    let max = bank(&r);
    assert_eq!(r.max_decay_days(), max);

    let out = r.with_decay_days(days, today);
    let expected = match days {
        Some(d) if max > 0 && d >= 0 && d <= max => Some(i64::from(today.days_since_epoch()) + i64::from(d)),
        _ => None,
    };
    assert_eq!(epoch(out.estimated_decay), expected);
    assert_eq!(RankedSolo { estimated_decay: r.estimated_decay, ..out.clone() }, r);

    kani::cover!(r.tier.is_none() && days == Some(0), "unranked rejects 0");
    kani::cover!(r.provisional && r.tier == Some(Tier::Diamond) && days == Some(1), "provisional rejects");
    kani::cover!(r.tier == Some(Tier::Diamond) && !r.provisional && days == Some(28), "diamond accepts 28");
    kani::cover!(r.tier == Some(Tier::Diamond) && !r.provisional && days == Some(29), "diamond rejects 29");
    kani::cover!(r.tier == Some(Tier::Challenger) && !r.provisional && days == Some(14), "apex accepts 14");
    kani::cover!(r.tier == Some(Tier::Master) && !r.provisional && days == Some(15), "apex rejects 15");
    kani::cover!(max > 0 && days == Some(0) && today.days_since_epoch() == MAX_DAY, "accepts 0 at max day");
    kani::cover!(max > 0 && days == Some(-1), "rejects -1");
    kani::cover!(max > 0 && days == Some(i32::MIN), "rejects i32::MIN");
    kani::cover!(max > 0 && days == Some(i32::MAX), "rejects i32::MAX");
    kani::cover!(max > 0 && days.is_none() && r.estimated_decay.is_some(), "None clears an estimate");
}

#[kani::proof]
fn decay_badge() {
    let r = any_rank();
    let today = any_day();
    let max = bank(&r);
    let delta = epoch(r.estimated_decay).map(|e| e - i64::from(today.days_since_epoch()));
    assert_eq!(r.days_to_decay(today).map(i64::from), if max > 0 { delta } else { None });

    let badge = DecayBadge::for_rank(&r, today);
    let (expected, severity) = match (r.estimated_decay, delta) {
        _ if max == 0 => (DecayBadge::Hidden, Severity::Neutral),
        (Some(date), Some(d)) if d < 0 => (DecayBadge::Expired { date, days_ago: (-d) as u32 }, Severity::Warning),
        (Some(date), Some(d)) => (
            DecayBadge::Due { date, days: d as u32 },
            match d {
                0 | 1 => Severity::Urgent,
                2 => Severity::Warning,
                _ => Severity::Normal,
            },
        ),
        _ => (DecayBadge::Unknown, Severity::Neutral),
    };
    assert_eq!(badge, expected);
    assert_eq!(badge.severity(), severity);
    assert_eq!(badge.is_visible(), max > 0);

    kani::cover!(r.tier.is_none() && r.estimated_decay.is_some() && badge == DecayBadge::Hidden, "unranked hidden");
    kani::cover!(r.provisional && r.tier == Some(Tier::Challenger) && !badge.is_visible(), "provisional hidden");
    kani::cover!(r.tier == Some(Tier::Emerald) && r.estimated_decay.is_some() && !badge.is_visible(), "emerald hidden");
    kani::cover!(badge == DecayBadge::Unknown, "unknown");
    kani::cover!(delta == Some(-1) && matches!(badge, DecayBadge::Expired { days_ago: 1, .. }), "expired yesterday");
    kani::cover!(delta == Some(i64::from(MIN_DAY - MAX_DAY)) && max > 0, "expired across the whole range");
    kani::cover!(delta == Some(0) && severity == Severity::Urgent, "due today");
    kani::cover!(delta == Some(1) && severity == Severity::Urgent, "due in 1");
    kani::cover!(delta == Some(2) && severity == Severity::Warning, "due in 2");
    kani::cover!(delta == Some(3) && severity == Severity::Normal, "due in 3");
    kani::cover!(delta == Some(i64::from(MAX_DAY - MIN_DAY)) && max > 0, "due across the whole range");
}

#[kani::proof]
fn preserve_decay() {
    let previous = any_rank();
    let r = any_rank();
    let out = r.preserve_decay_from(&previous);

    let unchanged =
        bank(&r) > 0 && bank(&r) == bank(&previous) && r.wins == previous.wins && r.losses == previous.losses;
    let expected = match r.estimated_decay {
        Some(new) => Some(new),
        None if unchanged => previous.estimated_decay,
        None => None,
    };
    assert_eq!(out.estimated_decay, expected);
    assert_eq!(RankedSolo { estimated_decay: r.estimated_decay, ..out.clone() }, r);

    let stale = r.estimated_decay.is_none() && previous.estimated_decay.is_some();
    kani::cover!(stale && unchanged && out.estimated_decay.is_some(), "keeps previous");
    kani::cover!(stale && unchanged && r.tier != previous.tier, "keeps across apex tiers");
    kani::cover!(stale && r.wins != previous.wins && bank(&r) == bank(&previous) && bank(&r) > 0, "wins changed");
    kani::cover!(stale && r.losses != previous.losses && bank(&r) == bank(&previous) && bank(&r) > 0, "losses changed");
    kani::cover!(stale && bank(&r) == 14 && bank(&previous) == 28, "bank changed");
    kani::cover!(stale && r.provisional && r.tier == previous.tier && !previous.provisional, "became provisional");
    kani::cover!(stale && bank(&r) == 0 && bank(&previous) == 0, "both ineligible");
    kani::cover!(
        unchanged
            && r.estimated_decay.is_some()
            && previous.estimated_decay.is_some()
            && out.estimated_decay != previous.estimated_decay,
        "honors new estimate"
    );
}
