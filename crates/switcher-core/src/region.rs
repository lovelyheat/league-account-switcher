//! League server regions. Ported from `LeagueRegion.cs` and `Helpers/Regions.cs`.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RegionInfo {
    pub code: &'static str,
    pub platform_id: &'static str,
    pub regional_route: &'static str,
    pub name: &'static str,
}

const fn r(
    code: &'static str,
    platform_id: &'static str,
    regional_route: &'static str,
    name: &'static str,
) -> RegionInfo {
    RegionInfo { code, platform_id, regional_route, name }
}

pub const REGIONS: [RegionInfo; 17] = [
    r("EUW", "euw1", "europe", "EU West"),
    r("EUNE", "eun1", "europe", "EU Nordic & East"),
    r("NA", "na1", "americas", "North America"),
    r("KR", "kr", "asia", "Korea"),
    r("OCE", "oc1", "sea", "Oceania"),
    r("BR", "br1", "americas", "Brazil"),
    r("JP", "jp1", "asia", "Japan"),
    r("LAN", "la1", "americas", "Latin America North"),
    r("LAS", "la2", "americas", "Latin America South"),
    r("TR", "tr1", "europe", "Turkey"),
    r("RU", "ru", "europe", "Russia"),
    r("ME", "me1", "europe", "Middle East"),
    r("PH", "ph2", "sea", "Philippines"),
    r("SG", "sg2", "sea", "Singapore"),
    r("TH", "th2", "sea", "Thailand"),
    r("TW", "tw2", "sea", "Taiwan"),
    r("VN", "vn2", "sea", "Vietnam"),
];

/// Maps platform ids and loose spellings to the display code: `euw1` becomes `EUW`. Blank input
/// becomes `Unknown`; anything unrecognised comes back uppercased.
pub fn normalize(raw: &str) -> String {
    let cleaned = raw.trim().to_uppercase();
    let code = match cleaned.as_str() {
        "" => "Unknown",
        "EUW" | "EUW1" => "EUW",
        "EUNE" | "EUN1" | "EUN" => "EUNE",
        "NA" | "NA1" => "NA",
        "KR" | "KR1" => "KR",
        "OCE" | "OC1" | "OC" => "OCE",
        "BR" | "BR1" => "BR",
        "JP" | "JP1" => "JP",
        "LAN" | "LA1" => "LAN",
        "LAS" | "LA2" => "LAS",
        "TR" | "TR1" => "TR",
        "RU" | "RU1" => "RU",
        "ME" | "ME1" => "ME",
        "PH" | "PH2" => "PH",
        "SG" | "SG2" => "SG",
        "TH" | "TH2" => "TH",
        "TW" | "TW2" => "TW",
        "VN" | "VN2" => "VN",
        "PBE" | "PBE1" => "PBE",
        "UNKNOWN" => "Unknown",
        _ => return cleaned,
    };
    code.to_string()
}

/// The display code, or `None` when the region is blank or `Unknown`.
pub fn known(raw: &str) -> Option<String> {
    let code = normalize(raw);
    (!code.eq_ignore_ascii_case("unknown")).then_some(code)
}

pub fn info(raw: &str) -> Option<&'static RegionInfo> {
    let code = normalize(raw);
    REGIONS.iter().find(|r| r.code.eq_ignore_ascii_case(&code))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_platform_ids_and_loose_codes() {
        assert_eq!(normalize("euw1"), "EUW");
        assert_eq!(normalize(" eun1 "), "EUNE");
        assert_eq!(normalize("la2"), "LAS");
        assert_eq!(normalize("pbe1"), "PBE");
        assert_eq!(normalize(""), "Unknown");
        assert_eq!(normalize("mars"), "MARS");
    }

    #[test]
    fn unknown_regions_are_not_known() {
        assert_eq!(known("unknown"), None);
        assert_eq!(known("  "), None);
        assert_eq!(known("oc1").as_deref(), Some("OCE"));
        assert_eq!(known("PBE").as_deref(), Some("PBE"));
    }

    #[test]
    fn looks_up_display_names() {
        assert_eq!(info("kr").map(|r| r.name), Some("Korea"));
        assert_eq!(info("PBE"), None);
    }
}
