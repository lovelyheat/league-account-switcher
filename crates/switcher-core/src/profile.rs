//! Saved local profiles: a Riot ID, a region, an optional alias and, once learned, a PUUID. A
//! profile holds no password or token; its saved sign-in lives apart, encrypted, in the app.

use crate::account::{Account, AccountId};
use crate::rank::RankedSolo;
use crate::region::{self, REGIONS};

pub const ALIAS_MAX: usize = 32;

/// What the add form holds before it is checked.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Draft {
    pub riot_id: String,
    /// A display code such as `EUW`, or blank when none is picked.
    pub region: String,
    pub alias: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DraftError {
    MissingHash,
    NameLength,
    TagShape,
    NoRegion,
    AliasLength,
    Duplicate { riot_id: String, region: String },
}

impl DraftError {
    pub fn message(&self) -> String {
        match self {
            DraftError::MissingHash => "Enter the Riot ID as name#tag, for example Paper Crane#ORI.".into(),
            DraftError::NameLength => "The name before # must be 3 to 16 characters.".into(),
            DraftError::TagShape => "The tag after # must be 3 to 5 letters or digits.".into(),
            DraftError::NoRegion => "Pick the account's region.".into(),
            DraftError::AliasLength => format!("Keep the nickname to {ALIAS_MAX} characters or fewer."),
            DraftError::Duplicate { riot_id, region } => format!("{riot_id} is already saved ({region})."),
        }
    }

    /// Whether the problem is with the Riot ID field, as opposed to the region or the alias.
    pub fn on_riot_id(&self) -> bool {
        matches!(
            self,
            DraftError::MissingHash | DraftError::NameLength | DraftError::TagShape | DraftError::Duplicate { .. }
        )
    }
}

/// A Riot ID split into its name and tag, trimmed. Riot IDs compare without case.
pub fn parse_riot_id(raw: &str) -> Result<(String, String), DraftError> {
    let (name, tag) = raw.trim().split_once('#').ok_or(DraftError::MissingHash)?;
    let (name, tag) = (name.trim(), tag.trim());
    if !(3..=16).contains(&name.chars().count()) || name.chars().any(char::is_control) {
        return Err(DraftError::NameLength);
    }
    if !(3..=5).contains(&tag.chars().count()) || !tag.chars().all(char::is_alphanumeric) {
        return Err(DraftError::TagShape);
    }
    Ok((name.to_owned(), tag.to_owned()))
}

/// A nickname as it is saved: trimmed, and none when blank.
pub fn clean_alias(raw: &str) -> Result<Option<String>, DraftError> {
    let alias = raw.trim();
    if alias.chars().count() > ALIAS_MAX || alias.chars().any(char::is_control) {
        return Err(DraftError::AliasLength);
    }
    Ok((!alias.is_empty()).then(|| alias.to_owned()))
}

fn same_riot_id(a: &Account, name: &str, tag: &str) -> bool {
    let fold = |s: &str| s.trim().to_lowercase();
    fold(&a.game_name) == fold(name) && fold(&a.tag_line) == fold(tag)
}

/// Checks a draft against the saved profiles. A Riot ID names one account wherever it plays, so
/// the same ID under another region still counts as a duplicate.
pub fn validate(draft: &Draft, saved: &[Account]) -> Result<Validated, DraftError> {
    let (game_name, tag_line) = parse_riot_id(&draft.riot_id)?;
    if let Some(existing) = saved.iter().find(|a| same_riot_id(a, &game_name, &tag_line)) {
        return Err(DraftError::Duplicate {
            riot_id: existing.riot_id(),
            region: existing.region_code().unwrap_or_else(|| "no region".into()),
        });
    }
    let region = REGIONS
        .iter()
        .find(|r| r.code.eq_ignore_ascii_case(draft.region.trim()))
        .map(|r| r.code.to_owned())
        .ok_or(DraftError::NoRegion)?;
    Ok(Validated { game_name, tag_line, region, alias: clean_alias(&draft.alias)? })
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Validated {
    pub game_name: String,
    pub tag_line: String,
    pub region: String,
    pub alias: Option<String>,
}

impl Validated {
    pub fn into_account(self, id: AccountId, created_at: i64) -> Account {
        Account {
            id,
            game_name: self.game_name,
            tag_line: self.tag_line,
            alias: self.alias,
            region: self.region,
            summoner_level: None,
            ranked_solo: RankedSolo::default(),
            has_rank_data: false,
            created_at,
            last_switched_at: None,
            puuid: None,
            profile_icon_id: None,
            last_synced_at: None,
            sign_in_rejected: false,
        }
    }
}

/// The region a draft starts on: the only region in use, else none, so a choice is deliberate.
pub fn default_region(saved: &[Account]) -> String {
    match crate::list::region_options(saved).as_slice() {
        [only] if saved.iter().all(|a| region::known(&a.region).as_ref() == Some(only)) => only.clone(),
        _ => String::new(),
    }
}

/// The saved profile most recently confirmed as signed in, if any.
pub fn last_confirmed(saved: &[Account]) -> Option<&Account> {
    saved.iter().filter(|a| a.last_switched_at.is_some()).max_by_key(|a| a.last_switched_at)
}

/// "just now", "5 min ago", "3 h ago", "yesterday", "4 days ago", from Unix seconds.
pub fn ago(now: i64, then: i64) -> String {
    let secs = (now - then).max(0);
    match secs {
        0..60 => "just now".into(),
        60..3_600 => format!("{} min ago", secs / 60),
        3_600..86_400 => format!("{} h ago", secs / 3_600),
        86_400..172_800 => "yesterday".into(),
        _ => format!("{} days ago", secs / 86_400),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::account::account;

    fn draft(riot_id: &str, region: &str, alias: &str) -> Draft {
        Draft { riot_id: riot_id.into(), region: region.into(), alias: alias.into() }
    }

    #[test]
    fn riot_ids_need_a_name_and_a_tag() {
        assert_eq!(parse_riot_id("  Paper Crane # ORI "), Ok(("Paper Crane".into(), "ORI".into())));
        assert_eq!(parse_riot_id("Paper#Crane#EUW"), Err(DraftError::TagShape), "one # only");
        assert_eq!(parse_riot_id("Paper Crane"), Err(DraftError::MissingHash));
        assert_eq!(parse_riot_id("ab#EUW"), Err(DraftError::NameLength));
        assert_eq!(parse_riot_id("Seventeen chars xx#EUW"), Err(DraftError::NameLength));
        assert_eq!(parse_riot_id("Paper Crane#OR"), Err(DraftError::TagShape));
        assert_eq!(parse_riot_id("Paper Crane#OR-1"), Err(DraftError::TagShape));
        assert_eq!(parse_riot_id("Fjällräven#ÅÄÖ1"), Ok(("Fjällräven".into(), "ÅÄÖ1".into())));
    }

    #[test]
    fn a_valid_draft_becomes_a_profile_without_rank_data() {
        let v = validate(&draft("Paper Crane#ORI", "euw", "  Main  "), &[]).unwrap();
        assert_eq!(v.region, "EUW");
        assert_eq!(v.alias.as_deref(), Some("Main"));
        let a = v.into_account(AccountId("p1".into()), 10);
        assert_eq!(a.riot_id(), "Paper Crane#ORI");
        assert_eq!(a.title(), "Main");
        assert_eq!(a.rank_text(), "No rank data");
        assert_eq!(a.last_switched_at, None);
        assert_eq!(validate(&draft("Paper Crane#ORI", "EUW", " "), &[]).unwrap().alias, None);
    }

    #[test]
    fn region_and_alias_are_checked() {
        assert_eq!(validate(&draft("Paper Crane#ORI", "", ""), &[]), Err(DraftError::NoRegion));
        assert_eq!(validate(&draft("Paper Crane#ORI", "PBE", ""), &[]), Err(DraftError::NoRegion));
        let long = "x".repeat(ALIAS_MAX + 1);
        assert_eq!(validate(&draft("Paper Crane#ORI", "NA", &long), &[]), Err(DraftError::AliasLength));
    }

    #[test]
    fn duplicates_ignore_case_spacing_and_region() {
        let saved = [account("1", "Paper Crane", "ORI", "EUW")];
        let err = validate(&draft(" paper crane#ori ", "NA", ""), &saved).unwrap_err();
        assert_eq!(err.message(), "Paper Crane#ORI is already saved (EUW).");
        assert!(err.on_riot_id());
        assert!(validate(&draft("Paper Crane#OR2", "EUW", ""), &saved).is_ok());
    }

    #[test]
    fn the_default_region_is_the_only_one_in_use() {
        assert_eq!(default_region(&[]), "");
        let euw = [account("1", "A", "", "euw1"), account("2", "B", "", "EUW")];
        assert_eq!(default_region(&euw), "EUW");
        let mixed = [account("1", "A", "", "EUW"), account("2", "B", "", "KR")];
        assert_eq!(default_region(&mixed), "");
    }

    #[test]
    fn last_confirmed_is_the_latest_confirmation() {
        let mut a = account("a", "A", "", "EUW");
        let mut b = account("b", "B", "", "EUW");
        let c = account("c", "C", "", "EUW");
        assert!(last_confirmed(&[a.clone(), c.clone()]).is_none());
        a.last_switched_at = Some(100);
        b.last_switched_at = Some(200);
        assert_eq!(last_confirmed(&[a, b, c]).unwrap().id.0, "b");
    }

    #[test]
    fn ago_reads_naturally() {
        assert_eq!(ago(100, 100), "just now");
        assert_eq!(ago(100, 200), "just now", "a clock that went back reads as now");
        assert_eq!(ago(3_000, 0), "50 min ago");
        assert_eq!(ago(7_300, 0), "2 h ago");
        assert_eq!(ago(90_000, 0), "yesterday");
        assert_eq!(ago(5 * 86_400, 0), "5 days ago");
    }
}
