//! Account rules shared by every League Account Switcher front end. No UI, I/O or network.

#![forbid(unsafe_code)]

pub mod account;
pub mod date;
pub mod decay;
pub mod demo;
pub mod list;
pub mod profile;
pub mod rank;
pub mod region;
pub mod reminder;
pub mod session;
pub mod switch;
pub mod sync;

pub use account::{Account, AccountId};
pub use date::Day;
pub use decay::{DecayBadge, Severity};
pub use list::{ListQuery, Selection, SortOrder};
pub use rank::{Division, RankedSolo, Tier};
pub use reminder::{DecayReminder, decay_reminder};
pub use switch::{Ask, Mode, Outcome, Switcher};
