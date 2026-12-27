use crate::rank::RankedSolo;
use crate::region;

#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct AccountId(pub String);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Account {
    pub id: AccountId,
    pub game_name: String,
    pub tag_line: String,
    pub alias: Option<String>,
    /// As stored: a display code, a platform id such as `euw1`, or blank.
    pub region: String,
    pub summoner_level: Option<u32>,
    pub ranked_solo: RankedSolo,
    /// Set once a sync has returned rank data, even if it was unranked.
    pub has_rank_data: bool,
    pub created_at: i64,
    pub last_switched_at: Option<i64>,
    /// Riot's id for the account, learned from its saved sign-in. Riot IDs can be renamed; this
    /// can't, so it is what matches a sign-in file to a profile.
    pub puuid: Option<String>,
    pub profile_icon_id: Option<u32>,
    pub last_synced_at: Option<i64>,
    /// Riot Client turned the saved sign-in down after a switch. Cleared when a new one is saved.
    pub sign_in_rejected: bool,
}

impl Account {
    fn alias(&self) -> Option<&str> {
        self.alias.as_deref().map(str::trim).filter(|a| !a.is_empty())
    }

    fn has_name(&self) -> bool {
        !self.game_name.trim().is_empty()
    }

    pub fn riot_id(&self) -> String {
        match (self.game_name.trim(), self.tag_line.trim()) {
            ("", _) => "Unknown Account".into(),
            (name, "") => name.into(),
            (name, tag) => format!("{name}#{tag}"),
        }
    }

    /// The alias, else the Riot ID: how the Windows app names an account in tray menus and alerts.
    pub fn display_name(&self) -> String {
        self.alias().map_or_else(|| self.riot_id(), Into::into)
    }

    pub fn title(&self) -> String {
        match self.alias() {
            Some(alias) => alias.into(),
            None if self.has_name() => self.game_name.trim().into(),
            None => self.riot_id(),
        }
    }

    /// `#TAG` shown after the title when no alias hides the Riot ID.
    pub fn tag(&self) -> Option<String> {
        let tag = self.tag_line.trim();
        (self.alias().is_none() && self.has_name() && !tag.is_empty()).then(|| format!("#{tag}"))
    }

    pub fn subtitle(&self) -> Option<String> {
        (self.alias().is_some() && self.has_name()).then(|| self.riot_id())
    }

    pub fn initial(&self) -> Option<String> {
        if self.alias().is_none() && !self.has_name() {
            return None;
        }
        self.title().chars().next().map(|c| c.to_uppercase().collect())
    }

    pub fn region_code(&self) -> Option<String> {
        region::known(&self.region)
    }

    pub fn level_text(&self) -> String {
        match self.summoner_level {
            Some(level) if level > 0 => format!("Lv. {level}"),
            _ => "Lv. —".into(),
        }
    }

    pub fn has_rank(&self) -> bool {
        self.has_rank_data || self.ranked_solo.is_ranked() || self.ranked_solo.total_games() > 0
    }

    pub fn rank_text(&self) -> String {
        if self.has_rank() { self.ranked_solo.formatted_rank() } else { "No rank data".into() }
    }

    pub fn record_text(&self) -> String {
        if self.has_rank() { self.ranked_solo.formatted_record() } else { String::new() }
    }

    pub fn last_used(&self) -> i64 {
        self.last_switched_at.unwrap_or(self.created_at)
    }

    pub(crate) fn matches(&self, needle_lower: &str) -> bool {
        let contains = |hay: &str| hay.to_lowercase().contains(needle_lower);
        contains(&self.riot_id())
            || self.alias.as_deref().is_some_and(contains)
            || contains(&self.region)
            || self.region_code().is_some_and(|code| contains(&code))
            || region::info(&self.region).is_some_and(|r| contains(r.name))
    }
}

#[cfg(test)]
pub(crate) fn account(id: &str, name: &str, tag: &str, region: &str) -> Account {
    Account {
        id: AccountId(id.into()),
        game_name: name.into(),
        tag_line: tag.into(),
        alias: None,
        region: region.into(),
        summoner_level: None,
        ranked_solo: RankedSolo::default(),
        has_rank_data: false,
        created_at: 0,
        last_switched_at: None,
        puuid: None,
        profile_icon_id: None,
        last_synced_at: None,
        sign_in_rejected: false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rank::{Division, Tier};

    #[test]
    fn titles_prefer_the_alias_and_keep_the_riot_id_visible() {
        let mut a = account("1", "Paper Crane", "ORI", "euw1");
        assert_eq!(a.title(), "Paper Crane");
        assert_eq!(a.tag().as_deref(), Some("#ORI"));
        assert_eq!(a.subtitle(), None);
        assert_eq!(a.initial().as_deref(), Some("P"));

        a.alias = Some("Climb".into());
        assert_eq!(a.title(), "Climb");
        assert_eq!(a.tag(), None);
        assert_eq!(a.subtitle().as_deref(), Some("Paper Crane#ORI"));

        a.alias = Some("   ".into());
        assert_eq!(a.title(), "Paper Crane");
    }

    #[test]
    fn nameless_accounts_fall_back_to_placeholders() {
        let a = account("1", "", "", "");
        assert_eq!(a.title(), "Unknown Account");
        assert_eq!(a.initial(), None);
        assert_eq!(a.region_code(), None);
        assert_eq!(a.level_text(), "Lv. —");
        assert_eq!(a.rank_text(), "No rank data");
        assert_eq!(a.record_text(), "");
    }

    #[test]
    fn synced_unranked_accounts_say_unranked() {
        let mut a = account("1", "Saffron", "OCE", "oc1");
        a.has_rank_data = true;
        assert_eq!(a.rank_text(), "Unranked");
        a.ranked_solo = RankedSolo {
            tier: Some(Tier::Emerald),
            division: Some(Division::I),
            league_points: 86,
            wins: 42,
            losses: 37,
            ..RankedSolo::default()
        };
        assert_eq!(a.rank_text(), "Emerald I 86 LP");
        assert_eq!(a.record_text(), "42W 37L (53%)");
    }
}
