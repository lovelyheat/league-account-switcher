//! Search, region filter and sort for the account list. Ported from `MainViewModel.ApplyView`.

use std::cmp::Ordering;

use crate::account::{Account, AccountId};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SortOrder {
    #[default]
    LastUsed,
    Rank,
    Level,
    Name,
}

impl SortOrder {
    pub const ALL: [SortOrder; 4] = [SortOrder::LastUsed, SortOrder::Rank, SortOrder::Level, SortOrder::Name];

    pub fn label(self) -> &'static str {
        match self {
            SortOrder::LastUsed => "Last used",
            SortOrder::Rank => "Rank",
            SortOrder::Level => "Level",
            SortOrder::Name => "Name",
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ListQuery {
    pub search: String,
    /// A display code such as `EUW`. `None` shows every region.
    pub region: Option<String>,
    pub sort: SortOrder,
}

/// Indices into `accounts`, in display order.
pub fn apply(accounts: &[Account], query: &ListQuery) -> Vec<usize> {
    let needle = query.search.trim().to_lowercase();
    let mut shown: Vec<usize> = (0..accounts.len())
        .filter(|&i| {
            let a = &accounts[i];
            query.region.as_ref().is_none_or(|r| a.region_code().as_ref() == Some(r))
                && (needle.is_empty() || a.matches(&needle))
        })
        .collect();

    let title = |i: usize| accounts[i].title().to_lowercase();
    shown.sort_by(|&x, &y| {
        let (a, b) = (&accounts[x], &accounts[y]);
        let primary = match query.sort {
            SortOrder::LastUsed => b.last_used().cmp(&a.last_used()),
            SortOrder::Rank => b.ranked_solo.sort_score().cmp(&a.ranked_solo.sort_score()),
            SortOrder::Level => b.summoner_level.unwrap_or(0).cmp(&a.summoner_level.unwrap_or(0)),
            SortOrder::Name => Ordering::Equal,
        };
        primary.then_with(|| title(x).cmp(&title(y)))
    });
    shown
}

pub fn region_options(accounts: &[Account]) -> Vec<String> {
    let mut codes: Vec<String> = accounts.iter().filter_map(Account::region_code).collect();
    codes.sort();
    codes.dedup();
    codes
}

/// Drops a region filter that no account uses any more.
pub fn retain_region(region: Option<String>, accounts: &[Account]) -> Option<String> {
    region.filter(|r| region_options(accounts).contains(r))
}

pub fn count_text(shown: usize, total: usize) -> String {
    let noun = if total == 1 { "account" } else { "accounts" };
    if shown == total { format!("{total} {noun}") } else { format!("{shown} of {total} {noun}") }
}

/// Selection is held by account id, never by list position, so it survives re-sorting and
/// filtering. An account hidden by a filter stays selected and reappears selected.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Selection(Option<AccountId>);

impl Selection {
    pub fn select(&mut self, id: &AccountId) {
        self.0 = Some(id.clone());
    }

    pub fn clear(&mut self) {
        self.0 = None;
    }

    pub fn id(&self) -> Option<&AccountId> {
        self.0.as_ref()
    }

    pub fn is(&self, id: &AccountId) -> bool {
        self.0.as_ref() == Some(id)
    }

    pub fn account<'a>(&self, accounts: &'a [Account]) -> Option<&'a Account> {
        let id = self.0.as_ref()?;
        accounts.iter().find(|a| &a.id == id)
    }

    /// The selected account's row in `shown`, or `None` while a filter hides it.
    pub fn row(&self, accounts: &[Account], shown: &[usize]) -> Option<usize> {
        let id = self.0.as_ref()?;
        shown.iter().position(|&i| &accounts[i].id == id)
    }

    pub fn prune(&mut self, accounts: &[Account]) {
        if self.account(accounts).is_none() {
            self.0 = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::account::account;
    use crate::rank::{Division, RankedSolo, Tier};

    fn ranked(tier: Tier, division: Option<Division>, lp: i32) -> RankedSolo {
        RankedSolo { tier: Some(tier), division, league_points: lp, ..RankedSolo::default() }
    }

    fn fixture() -> Vec<Account> {
        let mut a = account("a", "Velvet Hour", "DUO", "euw1");
        a.summoner_level = Some(185);
        a.ranked_solo = ranked(Tier::Diamond, Some(Division::III), 41);
        a.last_switched_at = Some(300);

        let mut b = account("b", "ash garden", "TOP", "EUNE");
        b.summoner_level = Some(236);
        b.ranked_solo = ranked(Tier::Diamond, Some(Division::I), 79);
        b.created_at = 500;

        let mut c = account("c", "Northwind", "KR1", "kr");
        c.alias = Some("Korea smurf".into());
        c.summoner_level = Some(94);
        c.ranked_solo = ranked(Tier::Master, None, 318);
        c.last_switched_at = Some(100);

        let mut d = account("d", "Copper Fern", "SUP", "");
        d.created_at = 50;
        vec![a, b, c, d]
    }

    fn ids(accounts: &[Account], shown: &[usize]) -> Vec<String> {
        shown.iter().map(|&i| accounts[i].id.0.clone()).collect()
    }

    fn order(accounts: &[Account], sort: SortOrder) -> Vec<String> {
        ids(accounts, &apply(accounts, &ListQuery { sort, ..ListQuery::default() }))
    }

    #[test]
    fn each_sort_matches_the_windows_app() {
        let accounts = fixture();
        assert_eq!(order(&accounts, SortOrder::LastUsed), ["b", "a", "c", "d"]);
        assert_eq!(order(&accounts, SortOrder::Rank), ["c", "b", "a", "d"]);
        assert_eq!(order(&accounts, SortOrder::Level), ["b", "a", "c", "d"]);
        assert_eq!(order(&accounts, SortOrder::Name), ["b", "d", "c", "a"]);
    }

    #[test]
    fn ties_break_on_title_ignoring_case() {
        let accounts =
            vec![account("z", "zed", "", "NA"), account("y", "Ahri", "", "NA"), account("x", "bard", "", "NA")];
        assert_eq!(order(&accounts, SortOrder::Rank), ["y", "x", "z"]);
    }

    #[test]
    fn search_covers_riot_id_alias_region_code_and_region_name() {
        let accounts = fixture();
        let find = |s: &str| {
            ids(
                &accounts,
                &apply(&accounts, &ListQuery { search: s.into(), sort: SortOrder::Name, ..ListQuery::default() }),
            )
        };
        assert_eq!(find("#top"), ["b"]);
        assert_eq!(find("SMURF"), ["c"]);
        assert_eq!(find("euw1"), ["a"]);
        assert_eq!(find("korea"), ["c"]);
        assert_eq!(find("nordic"), ["b"]);
        assert_eq!(find("   "), ["b", "d", "c", "a"]);
        assert!(find("nobody").is_empty());
    }

    #[test]
    fn search_matches_the_raw_and_the_displayed_region_code() {
        let accounts = vec![
            account("lan", "Mesa", "", "la1"),
            account("oce", "Reef", "", "OC1"),
            account("eune", "Fjord", "", "eun1"),
        ];
        let find = |s: &str| ids(&accounts, &apply(&accounts, &ListQuery { search: s.into(), ..ListQuery::default() }));
        assert_eq!(find("la1"), ["lan"]);
        assert_eq!(find("LAN"), ["lan"]);
        assert_eq!(find("oc1"), ["oce"]);
        assert_eq!(find("oce"), ["oce"]);
        assert_eq!(find("eun1"), ["eune"]);
        assert_eq!(find("eune"), ["eune"]);
    }

    #[test]
    fn selection_tells_apart_accounts_that_share_a_name() {
        let accounts = vec![account("euw", "Velvet Hour", "DUO", "EUW"), account("na", "Velvet Hour", "NA1", "NA")];
        let mut selection = Selection::default();
        selection.select(&AccountId("na".into()));

        let all = apply(&accounts, &ListQuery { sort: SortOrder::Name, ..ListQuery::default() });
        assert_eq!(accounts[all[selection.row(&accounts, &all).unwrap()]].riot_id(), "Velvet Hour#NA1");

        let tagged = apply(&accounts, &ListQuery { search: "#duo".into(), ..ListQuery::default() });
        assert_eq!(ids(&accounts, &tagged), ["euw"]);
        assert_eq!(selection.row(&accounts, &tagged), None);
        assert_eq!(selection.account(&accounts).map(Account::riot_id).as_deref(), Some("Velvet Hour#NA1"));
    }

    #[test]
    fn region_filter_uses_normalized_codes_and_skips_unknown() {
        let accounts = fixture();
        assert_eq!(region_options(&accounts), ["EUNE", "EUW", "KR"]);
        let only =
            |r: &str| ids(&accounts, &apply(&accounts, &ListQuery { region: Some(r.into()), ..ListQuery::default() }));
        assert_eq!(only("EUW"), ["a"]);
        assert_eq!(only("KR"), ["c"]);
        assert_eq!(retain_region(Some("BR".into()), &accounts), None);
        assert_eq!(retain_region(Some("KR".into()), &accounts).as_deref(), Some("KR"));
    }

    #[test]
    fn count_text_reports_filtered_totals() {
        assert_eq!(count_text(4, 4), "4 accounts");
        assert_eq!(count_text(1, 1), "1 account");
        assert_eq!(count_text(2, 4), "2 of 4 accounts");
        assert_eq!(count_text(0, 1), "0 of 1 account");
    }

    #[test]
    fn selection_follows_the_account_through_sorting() {
        let accounts = fixture();
        let mut selection = Selection::default();
        selection.select(&AccountId("a".into()));

        let by_rank = apply(&accounts, &ListQuery { sort: SortOrder::Rank, ..ListQuery::default() });
        let by_name = apply(&accounts, &ListQuery { sort: SortOrder::Name, ..ListQuery::default() });
        assert_eq!(selection.row(&accounts, &by_rank), Some(2));
        assert_eq!(selection.row(&accounts, &by_name), Some(3));
        assert_eq!(accounts[by_name[selection.row(&accounts, &by_name).unwrap()]].id.0, "a");
    }

    #[test]
    fn selection_survives_a_filter_that_hides_it() {
        let accounts = fixture();
        let mut selection = Selection::default();
        selection.select(&AccountId("c".into()));

        let euw = apply(&accounts, &ListQuery { region: Some("EUW".into()), ..ListQuery::default() });
        assert_eq!(selection.row(&accounts, &euw), None);
        assert_eq!(selection.account(&accounts).map(Account::title).as_deref(), Some("Korea smurf"));

        let all = apply(&accounts, &ListQuery::default());
        assert_eq!(selection.row(&accounts, &all), Some(2));
    }

    #[test]
    fn selection_is_pruned_when_its_account_is_gone() {
        let mut accounts = fixture();
        let mut selection = Selection::default();
        selection.select(&AccountId("d".into()));
        accounts.retain(|a| a.id.0 != "d");
        selection.prune(&accounts);
        assert_eq!(selection.id(), None);
    }
}
