//! Changing or clearing a saved account's nickname, in place on its card.

use rune::{El, LiveRegion, TextEdit, Tx, col, row, text, text_input};
use switcher_core::{Account, AccountId, profile};

use crate::State;
use crate::ui::controls::{self, Tone, button};
use crate::ui::theme::Theme;
use crate::ui::typeface::{BODY, CAPTION, LABEL};

pub struct Rename {
    pub id: AccountId,
    pub alias: TextEdit,
    pub error: Option<String>,
}

impl State {
    pub fn open_rename(&mut self, id: &AccountId, tx: &mut Tx) {
        self.edit_nickname(id);
        tx.focus(format!("rename/{}/field", id.0), false);
    }

    /// Opens the field with the current nickname selected, so typing replaces it.
    pub fn edit_nickname(&mut self, id: &AccountId) {
        let Some(a) = self.account(id) else { return };
        let mut alias = TextEdit::new(a.alias.as_deref().unwrap_or("").trim());
        (alias.anchor, alias.focus) = (0, alias.text.len());
        self.removing = None;
        self.renaming = Some(Rename { id: id.clone(), alias, error: None });
    }

    pub fn dismiss_hidden_edits(&mut self) {
        if self.renaming.is_none() && self.removing.is_none() {
            return;
        }
        let shown = crate::list::apply(&self.accounts, &self.query());
        let visible = |id: &AccountId| shown.iter().any(|&i| self.accounts[i].id == *id);
        self.renaming = self.renaming.take().filter(|r| visible(&r.id));
        self.removing = self.removing.take().filter(visible);
    }

    pub fn cancel_rename(&mut self, tx: &mut Tx) {
        if let Some(r) = self.renaming.take() {
            tx.focus(format!("rename/{}", r.id.0), true);
        }
    }

    pub fn save_rename(&mut self, tx: &mut Tx) {
        let Some(r) = &self.renaming else { return };
        let id = r.id.clone();
        let saved = profile::clean_alias(&r.alias.text).map_err(|e| e.message()).and_then(|alias| {
            let mut next = self.accounts.clone();
            let a = next.iter_mut().find(|a| a.id == id).ok_or("This account was removed.")?;
            if a.alias == alias {
                Ok(())
            } else {
                a.alias = alias;
                self.commit(next)
            }
        });
        match saved {
            Ok(()) if self.renaming.is_none() => tx.focus("search", true),
            Ok(()) => self.cancel_rename(tx),
            Err(e) => {
                if let Some(r) = &mut self.renaming {
                    r.error = Some(e);
                    tx.focus(format!("rename/{}/field", id.0), true);
                }
            }
        }
    }
}

pub fn strip(r: &Rename, a: &Account, t: &Theme) -> El {
    let key = format!("rename/{}", a.id.0);
    let field = controls::field(text_input(&r.alias, BODY), t)
        .key(format!("{key}/field"))
        .label(format!("Nickname for {}", a.riot_id()))
        .placeholder("Shown instead of the Riot ID", t.text_dim)
        .grow(1.0)
        .flex_basis(180.0)
        .min_w(0.0)
        .on_edit_opt(|s: &mut State| s.renaming.as_mut().map(|r| &mut r.alias))
        .on_input_change(|s: &mut State, _| {
            if let Some(r) = &mut s.renaming {
                r.error = None;
            }
        })
        .on_submit(|s: &mut State, tx| s.save_rename(tx));
    let cancel = button(format!("{key}/cancel"), "Cancel", Tone::Secondary, true, t).on_press(State::cancel_rename);
    let save = button(format!("{key}/save"), "Save", Tone::Primary, true, t).on_press(State::save_rename);
    let under = match &r.error {
        Some(e) => text(e.clone())
            .key(format!("{key}/error"))
            .role("alert")
            .font(CAPTION)
            .color(t.error)
            .live_region(LiveRegion::Assertive),
        None => text("Leave it empty to show the Riot ID.").font(CAPTION).color(t.text_dim),
    };
    col()
        .key(format!("{key}/form"))
        .role("group")
        .label(format!("Nickname for {}", a.riot_id()))
        .w_full()
        .gap(8.0)
        .child(text("Nickname").font(LABEL).color(t.text).a11y_hidden())
        .child(
            row()
                .w_full()
                .gap(8.0)
                .flex_wrap()
                .items_center()
                .child(field)
                .child(row().gap(8.0).child(cancel).child(save)),
        )
        .child(under.wrap())
}
