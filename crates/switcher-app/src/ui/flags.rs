//! Twemoji flags for League regions (see `assets/flags/NOTICE.md`). A region isn't a country, so
//! each takes the flag of its main market; EUW and EUNE share the EU flag, and the code beside it
//! tells them apart.

pub const PNGS: [(&str, &[u8]); 16] = [
    ("ae", include_bytes!("../../assets/flags/ae.png")),
    ("ar", include_bytes!("../../assets/flags/ar.png")),
    ("au", include_bytes!("../../assets/flags/au.png")),
    ("br", include_bytes!("../../assets/flags/br.png")),
    ("eu", include_bytes!("../../assets/flags/eu.png")),
    ("jp", include_bytes!("../../assets/flags/jp.png")),
    ("kr", include_bytes!("../../assets/flags/kr.png")),
    ("mx", include_bytes!("../../assets/flags/mx.png")),
    ("ph", include_bytes!("../../assets/flags/ph.png")),
    ("ru", include_bytes!("../../assets/flags/ru.png")),
    ("sg", include_bytes!("../../assets/flags/sg.png")),
    ("th", include_bytes!("../../assets/flags/th.png")),
    ("tr", include_bytes!("../../assets/flags/tr.png")),
    ("tw", include_bytes!("../../assets/flags/tw.png")),
    ("us", include_bytes!("../../assets/flags/us.png")),
    ("vn", include_bytes!("../../assets/flags/vn.png")),
];

/// The flag shown for a region code from `region::known`.
pub fn of(region: &str) -> Option<&'static str> {
    Some(match region {
        "EUW" | "EUNE" => "eu",
        "NA" => "us",
        "KR" => "kr",
        "OCE" => "au",
        "BR" => "br",
        "JP" => "jp",
        "LAN" => "mx",
        "LAS" => "ar",
        "TR" => "tr",
        "RU" => "ru",
        "ME" => "ae",
        "PH" => "ph",
        "SG" => "sg",
        "TH" => "th",
        "TW" => "tw",
        "VN" => "vn",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    #[test]
    fn every_live_region_has_a_flag_that_ships() {
        for r in switcher_core::region::REGIONS.iter() {
            let file = super::of(r.code).unwrap_or_else(|| panic!("{} has no flag", r.code));
            assert!(super::PNGS.iter().any(|(f, png)| *f == file && png.starts_with(b"\x89PNG")), "{file}");
        }
    }
}
