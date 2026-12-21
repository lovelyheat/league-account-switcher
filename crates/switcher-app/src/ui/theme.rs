//! Light and dark colour tokens. Every control reads its colours from one `Theme`.

use rune::{Color, ColorScheme, hex};
use switcher_core::{Severity, Tier};

#[derive(Clone, Copy)]
pub struct Theme {
    pub dark: bool,
    pub bg: Color,
    pub sidebar: Color,
    pub nav_hover: Color,
    pub nav_active: Color,
    pub titlebar: Color,
    pub surface: Color,
    pub surface_selected: Color,
    pub field: Color,
    pub hover: Color,
    pub segment_on: Color,
    pub line: Color,
    pub text: Color,
    pub text_dim: Color,
    pub text_faint: Color,
    pub accent: Color,
    pub accent_soft: Color,
    pub on_accent: Color,
    pub error: Color,
    pub ok: Color,
    pub switch_off: Color,
    pub knob: Color,
    urgent: (Color, Color),
    warning: (Color, Color),
    normal: (Color, Color),
    neutral: (Color, Color),
}

fn c(code: &str) -> Color {
    hex(code).expect("theme entries are valid hex")
}

impl Theme {
    pub fn resolve(scheme: ColorScheme, system_dark: bool) -> Theme {
        let dark = match scheme {
            ColorScheme::System => system_dark,
            ColorScheme::Light => false,
            ColorScheme::Dark => true,
        };
        if dark { Theme::dark() } else { Theme::light() }
    }

    pub fn dark() -> Theme {
        Theme {
            dark: true,
            bg: c("#161718"),
            sidebar: c("#161718"),
            nav_hover: c("#232427"),
            nav_active: c("#2D2F33"),
            titlebar: c("#121314"),
            surface: c("#1E1F21"),
            surface_selected: c("#1D2330"),
            field: c("#242528"),
            hover: c("#2C2E31"),
            segment_on: c("#36383C"),
            line: c("#303236"),
            text: c("#ECEDEF"),
            text_dim: c("#A8ACB2"),
            text_faint: c("#80848B"),
            accent: c("#6FA3EC"),
            accent_soft: c("#6FA3EC").alpha(0.16),
            on_accent: c("#0E1522"),
            error: c("#F0A9A9"),
            ok: c("#93D3A8"),
            switch_off: c("#3A3C40"),
            knob: c("#F4F5F6"),
            urgent: (c("#3B2325"), c("#F0A9A9")),
            warning: (c("#3A3122"), c("#E6C383")),
            normal: (c("#203428"), c("#93D3A8")),
            neutral: (c("#2A2C30"), c("#B5BAC2")),
        }
    }

    pub fn light() -> Theme {
        Theme {
            dark: false,
            bg: c("#F5F6F7"),
            sidebar: c("#F2F3F5"),
            nav_hover: c("#E8EAED"),
            nav_active: c("#DEE1E5"),
            titlebar: c("#EBEDEF"),
            surface: c("#FFFFFF"),
            surface_selected: c("#F0F5FD"),
            field: c("#ECEEF0"),
            hover: c("#E3E6E9"),
            segment_on: c("#FFFFFF"),
            line: c("#DADDE1"),
            text: c("#1B1D20"),
            text_dim: c("#565B62"),
            text_faint: c("#767B83"),
            accent: c("#2F6BC9"),
            accent_soft: c("#2F6BC9").alpha(0.10),
            on_accent: c("#FFFFFF"),
            error: c("#A12E2E"),
            ok: c("#1E6A3B"),
            switch_off: c("#C9CDD2"),
            knob: c("#FFFFFF"),
            urgent: (c("#FBE6E6"), c("#A12E2E")),
            warning: (c("#FAEFD9"), c("#835608")),
            normal: (c("#E2F3E8"), c("#1E6A3B")),
            neutral: (c("#ECEEF1"), c("#4D535B")),
        }
    }

    /// The rank line's ink: plain text, or the tier's colour from the Windows app's `TierPalette`.
    pub fn rank_text(&self, tier: Option<Tier>, colored: bool) -> Color {
        if !colored {
            return self.text;
        }
        let (on_light, on_dark) = match tier {
            Some(Tier::Iron) => ("#655951", "#CCBDB4"),
            Some(Tier::Bronze) => ("#86471E", "#E8AD82"),
            Some(Tier::Silver) => ("#465E71", "#C3D3E1"),
            Some(Tier::Gold) => ("#795100", "#EBC775"),
            Some(Tier::Platinum) => ("#146561", "#86D7CF"),
            Some(Tier::Emerald) => ("#14633E", "#84DCA8"),
            Some(Tier::Diamond) => ("#2D54A0", "#A2C3FF"),
            Some(Tier::Master) => ("#713B99", "#D8B1FA"),
            Some(Tier::Grandmaster) => ("#A52D3C", "#FFA6AF"),
            Some(Tier::Challenger) => ("#116078", "#9BDDEE"),
            None => ("#515D6D", "#B9C2CF"),
        };
        c(if self.dark { on_dark } else { on_light })
    }

    /// Background and text colours of a decay badge.
    pub fn severity(&self, severity: Severity) -> (Color, Color) {
        match severity {
            Severity::Urgent => self.urgent,
            Severity::Warning => self.warning,
            Severity::Normal => self.normal,
            Severity::Neutral => self.neutral,
        }
    }
}
