//! What a sync learns about an account, and how it lands on a saved profile. Ported from
//! `AccountCoordinator.ApplyStats` and `LcuResponseParser.CreateRankedSolo`.

use crate::account::Account;
use crate::date::Day;
use crate::rank::{Division, RankedSolo, Tier};
use crate::region;

/// One account's details as Riot Client, League Client or the Riot API reported them. `None`
/// fields were not reported and leave the profile's value alone.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Snapshot {
    pub puuid: String,
    pub game_name: String,
    pub tag_line: String,
    pub level: Option<u32>,
    pub icon: Option<u32>,
    pub region: Option<String>,
    pub rank: Option<RankedSolo>,
    pub fetched_at: i64,
}

/// A Solo/Duo queue entry as League Client or the Riot API spells it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct QueueEntry<'a> {
    pub tier: &'a str,
    pub division: &'a str,
    pub league_points: i32,
    pub wins: i32,
    pub losses: i32,
    pub provisional: bool,
    pub days_until_decay: Option<i32>,
}

impl QueueEntry<'_> {
    pub fn into_rank(self, today: Day) -> RankedSolo {
        let base =
            RankedSolo { wins: self.wins, losses: self.losses, provisional: self.provisional, ..RankedSolo::default() };
        let Some(tier) = Tier::parse(self.tier) else { return base };
        let ranked = RankedSolo {
            tier: Some(tier),
            division: if tier.is_apex() { None } else { Division::parse(self.division) },
            league_points: self.league_points,
            ..base
        };
        match self.days_until_decay {
            Some(days) => ranked.with_decay_days(Some(days), today),
            None => ranked,
        }
    }
}

/// Copies what `live` reported onto `account`. Returns whether anything shown changed; the sync
/// time always moves.
pub fn apply(account: &mut Account, live: &Snapshot) -> bool {
    let before = (
        account.game_name.clone(),
        account.tag_line.clone(),
        account.summoner_level,
        account.profile_icon_id,
        account.ranked_solo.clone(),
        account.has_rank_data,
        account.region.clone(),
    );
    if !live.game_name.trim().is_empty() {
        account.game_name = live.game_name.trim().into();
    }
    if !live.tag_line.trim().is_empty() {
        account.tag_line = live.tag_line.trim().into();
    }
    if let Some(level) = live.level.filter(|l| *l > 0) {
        account.summoner_level = Some(level);
    }
    if let Some(icon) = live.icon {
        account.profile_icon_id = Some(icon);
    }
    if let Some(rank) = &live.rank {
        account.ranked_solo = rank.preserve_decay_from(&account.ranked_solo);
        account.has_rank_data = true;
    }
    if let Some(code) = live.region.as_deref().and_then(region::known)
        && region::info(&code).is_some()
    {
        account.region = code;
    }
    if account.puuid.is_none() && crate::session::is_guid(&live.puuid) {
        account.puuid = Some(live.puuid.clone());
    }
    account.last_synced_at = Some(live.fetched_at);
    before
        != (
            account.game_name.clone(),
            account.tag_line.clone(),
            account.summoner_level,
            account.profile_icon_id,
            account.ranked_solo.clone(),
            account.has_rank_data,
            account.region.clone(),
        )
}

/// The saved profile `live` belongs to: by PUUID only, since a Riot ID can be renamed.
pub fn owner<'a>(accounts: &'a mut [Account], live: &Snapshot) -> Option<&'a mut Account> {
    accounts.iter_mut().find(|a| a.puuid.as_deref().is_some_and(|p| p.eq_ignore_ascii_case(&live.puuid)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::account::account;

    const P: &str = "5f306839-d26c-5fbd-b1c9-a8a85e9b8101";

    fn today() -> Day {
        Day::from_ymd(2026, 12, 21)
    }

    fn entry<'a>(tier: &'a str, division: &'a str) -> QueueEntry<'a> {
        QueueEntry { tier, division, league_points: 75, wins: 63, losses: 48, ..QueueEntry::default() }
    }

    #[test]
    fn queue_entries_become_ranks() {
        let r = entry("EMERALD", "I").into_rank(today());
        assert_eq!(r.formatted_rank(), "Emerald I 75 LP");
        assert_eq!(r.formatted_record(), "63W 48L (57%)");

        let master = entry("MASTER", "I").into_rank(today());
        assert_eq!(master.division, None, "apex tiers carry no division");

        let unranked = entry("NONE", "NA").into_rank(today());
        assert_eq!((unranked.tier, unranked.league_points, unranked.wins), (None, 0, 63));

        let decaying = QueueEntry { days_until_decay: Some(5), ..entry("DIAMOND", "II") }.into_rank(today());
        assert_eq!(decaying.days_to_decay(today()), Some(5));
        let out_of_range = QueueEntry { days_until_decay: Some(99), ..entry("DIAMOND", "II") }.into_rank(today());
        assert_eq!(out_of_range.estimated_decay, None);
    }

    #[test]
    fn a_snapshot_fills_and_updates_a_profile() {
        let mut a = account("a", "old name", "OLD", "EUW");
        a.puuid = Some(P.into());
        let live = Snapshot {
            puuid: P.to_uppercase(),
            game_name: "faux pas".into(),
            tag_line: "333".into(),
            level: Some(390),
            icon: Some(3150),
            region: Some("EUW1".into()),
            rank: Some(entry("EMERALD", "I").into_rank(today())),
            fetched_at: 1_000,
        };
        let mut list = vec![a];
        let owner = owner(&mut list, &live).expect("matched by PUUID, case aside");
        assert!(apply(owner, &live));
        let a = &list[0];
        assert_eq!(a.riot_id(), "faux pas#333");
        assert_eq!((a.summoner_level, a.profile_icon_id, a.last_synced_at), (Some(390), Some(3150), Some(1_000)));
        assert!(a.has_rank());
        assert_eq!(a.region, "EUW");

        let mut again = a.clone();
        assert!(!apply(&mut again, &Snapshot { fetched_at: 2_000, ..live.clone() }), "nothing new to show");
        assert_eq!(again.last_synced_at, Some(2_000));
    }

    #[test]
    fn missing_fields_keep_what_was_saved() {
        let mut a = account("a", "Name", "TAG", "KR");
        a.summoner_level = Some(30);
        a.profile_icon_id = Some(7);
        let live = Snapshot { puuid: P.into(), region: Some("Unknown".into()), fetched_at: 5, ..Snapshot::default() };
        assert!(!apply(&mut a, &live));
        assert_eq!((a.riot_id().as_str(), a.summoner_level, a.profile_icon_id), ("Name#TAG", Some(30), Some(7)));
        assert_eq!(a.region, "KR");
        assert!(!a.has_rank_data);
        assert_eq!(a.puuid.as_deref(), Some(P), "a profile without a PUUID learns it");
    }

    #[test]
    fn only_a_matching_puuid_owns_a_snapshot() {
        let mut list = vec![account("a", "faux pas", "333", "EUW")];
        let live =
            Snapshot { puuid: P.into(), game_name: "faux pas".into(), tag_line: "333".into(), ..Snapshot::default() };
        assert!(owner(&mut list, &live).is_none(), "a Riot ID alone never matches");
    }
}
