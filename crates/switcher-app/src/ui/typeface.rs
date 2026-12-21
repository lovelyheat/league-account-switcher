//! Text styles. The UI is set in DM Sans, a soft, open geometric sans with a large x-height, so
//! sizes run a pixel or so smaller than a humanist face would need. Its optical-size axis follows
//! the point size. Weights stay between 400 and 600: hierarchy comes from size and colour first.
//! The font ships with its licence (SIL OFL 1.1) so every machine renders the same.

use rune::tok::TextStyle;

/// The typographic family name of Google Fonts' variable build, one face for every weight.
pub const FAMILY: &str = "DM Sans";
pub const FONT: &[u8] = include_bytes!("../../assets/fonts/DMSans-Variable.ttf");

pub const DISPLAY: TextStyle = TextStyle::new(22.0, 600.0).lh(28.0).tracking(-0.2);
pub const TITLE: TextStyle = TextStyle::new(19.0, 600.0).lh(25.0).tracking(-0.1);
pub const SECTION: TextStyle = TextStyle::new(16.0, 600.0).lh(21.0);
pub const GROUP: TextStyle = TextStyle::new(11.5, 600.0).lh(15.0).tracking(0.5);
pub const APP_NAME: TextStyle = TextStyle::new(13.0, 500.0).lh(17.0);
pub const NAME: TextStyle = TextStyle::new(15.0, 550.0).lh(20.0);
pub const NAV: TextStyle = TextStyle::new(14.5, 500.0).lh(19.0);
pub const BODY: TextStyle = TextStyle::new(14.0, 400.0).lh(20.0);
pub const LABEL: TextStyle = TextStyle::new(15.0, 500.0).lh(20.0);
pub const CAPTION: TextStyle = TextStyle::new(13.5, 400.0).lh(19.0);
pub const SMALL: TextStyle = TextStyle::new(13.0, 500.0).lh(17.0);
pub const NUMERIC: TextStyle = TextStyle::new(13.0, 450.0).lh(17.0);
pub const RANK: TextStyle = TextStyle::new(15.5, 550.0).lh(20.0);
pub const BADGE: TextStyle = TextStyle::new(12.5, 550.0).lh(16.0);
pub const BUTTON: TextStyle = TextStyle::new(14.0, 500.0).lh(18.0);
pub const PILL: TextStyle = TextStyle::new(11.0, 600.0).lh(14.0).tracking(0.6);
