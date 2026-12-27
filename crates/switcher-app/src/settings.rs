//! Settings: a quick menu under the header's gear for everyday switches, and an Advanced page for
//! client locations, the Riot API key and updates. Each control saves its preference the moment it
//! changes; typed paths and the API key save on Save or Return.

use std::path::PathBuf;

use rune::{
    Align, Color, ColorScheme, El, FileDialogOptions, LiveRegion, ScrollSpec, Side, Tx, col, el, icon, row,
    secret_input, text, text_input,
};

use crate::alerts::NotifyStatus;
use crate::data::apikey::KeyStatus;
use crate::data::prefs::{LaunchTarget, Pref};
use crate::riot::paths::{self, Client};
use crate::tray::StartupStatus;
use crate::ui::controls::{self, Tone, button, icon_button, segment, segmented, switch_row};
use crate::ui::glyphs;
use crate::ui::theme::Theme;
use crate::ui::typeface::{BODY, CAPTION, DISPLAY, LABEL, SMALL};
use crate::updates;
use crate::{Notice, Page, State};

pub const GEAR: &str = "open-settings";
pub const SCROLL: &str = "advanced-scroll";
const MENU_W: f32 = 324.0;

const SCHEMES: [(ColorScheme, &str); 3] =
    [(ColorScheme::System, "System"), (ColorScheme::Light, "Light"), (ColorScheme::Dark, "Dark")];

/// The menu under the gear. Escape or a press outside closes it.
pub fn menu(s: &State, t: &Theme) -> El {
    let v = &s.prefs.values;
    let theme = SCHEMES.into_iter().fold(segmented("theme", "Theme", t).w_full(), |r, (scheme, label)| {
        r.child(
            segment(format!("theme/{label}"), label, v.theme == scheme, t)
                .grow(1.0)
                .justify_center()
                .on_press(move |s: &mut State, tx: &mut Tx| s.set_theme(scheme, tx)),
        )
    });
    let launch =
        LaunchTarget::ALL.into_iter().fold(segmented("launch", "Open after a switch", t).w_full(), |r, target| {
            r.child(
                segment(format!("launch/{}", target.label()), target.label(), v.launch_target == target, t)
                    .grow(1.0)
                    .justify_center()
                    .on_press(move |s: &mut State| _ = s.set_pref(Pref::LaunchTarget, |p| p.launch_target = target)),
            )
        });
    let (colored, record, sync, alerts, keep) =
        (v.colored_rank_text, v.show_record, v.auto_sync, v.decay_alerts, v.keep_in_tray);

    let mut body = col().w_full().gap(2.0).padding(8.0);
    if let Some(error) = &s.save_error {
        body = body.child(problem("save-error", error, t));
    }
    body =
        body.child(el().key("theme-row").w_full().pb(6.0).child(theme))
            .child(switch_row("colored-ranks", "Color ranks by tier", colored, true, t).on_press(
                move |s: &mut State| _ = s.set_pref(Pref::ColoredRankText, |p| p.colored_rank_text = !colored),
            ))
            .child(
                switch_row("show-record", "Show wins and losses", record, true, t)
                    .on_press(move |s: &mut State| _ = s.set_pref(Pref::ShowRecord, |p| p.show_record = !record)),
            )
            .child(
                switch_row("auto-sync", "Sync the signed-in account", sync, true, t)
                    .help("Updates its level, icon and rank while Riot Client or League is open.")
                    .on_press(move |s: &mut State| _ = s.set_pref(Pref::AutoSync, |p| p.auto_sync = !sync)),
            )
            .child(
                switch_row("decay-alerts", "Solo/Duo decay reminders", alerts, true, t)
                    .help("One silent reminder a day for Diamond and above with 2 days or less left.")
                    .on_press(move |s: &mut State| s.set_decay_alerts(!alerts)),
            );
    if alerts {
        body = body.child(decay_tools(s, t));
    }

    let starts = s.startup_status == StartupStatus::On;
    let ready = s.startup_status != StartupStatus::Checking;
    let mut startup =
        switch_row("start-with-windows", "Start with Windows", starts, ready, t).help("Opens quietly in the tray.");
    if ready {
        startup = startup.on_press(move |s: &mut State| s.set_startup(!starts));
    }
    body = body.child(rule("rule/startup", t)).child(startup);
    if let Some(e) = s.startup_status.problem() {
        body = body.child(problem("startup-problem", e, t));
    }
    body = body
        .child(
            switch_row("keep-in-tray", "Keep running when closed", keep, true, t)
                .help("Closing the window hides the app in the tray, next to the clock.")
                .on_press(move |s: &mut State| _ = s.set_pref(Pref::KeepInTray, |p| p.keep_in_tray = !keep)),
        )
        .child(
            col()
                .key("launch-row")
                .w_full()
                .pt(6.0)
                .gap(6.0)
                .child(text("Open after a switch").font(CAPTION).color(t.text_dim).pl(10.0).a11y_hidden())
                .child(launch),
        )
        .child(rule("rule/advanced", t))
        .child(
            row()
                .key("open-advanced")
                .role("button")
                .label("Advanced settings")
                .focusable(true)
                .w_full()
                .h(38.0)
                .px(10.0)
                .items_center()
                .radius(8.0)
                .hover_fill(t.hover)
                .focus_ring(2.0, 0.0, t.accent)
                .child(text("Advanced").font(BODY).color(t.text).grow(1.0).a11y_hidden())
                .child(icon(&glyphs::CHEVRON_RIGHT, 16.0).color(t.text_dim).a11y_hidden())
                .on_press(|s: &mut State, tx: &mut Tx| s.open_advanced("settings-close", tx)),
        );

    col()
        .key("settings-menu")
        .role("dialog")
        .label("Settings")
        .w(MENU_W)
        .anchored_fit(GEAR, Side::Bottom, Align::End, 6.0)
        .modal_tx(true, |s: &mut State, tx: &mut Tx| s.close_menu(tx, false))
        .on_escape(|s: &mut State, tx: &mut Tx| s.close_menu(tx, true))
        .radius(12.0)
        .fill(t.surface)
        .border(1.0, t.line)
        .shadow(10.0, 28.0, Color::BLACK.alpha(if t.dark { 0.45 } else { 0.18 }))
        .child(
            col()
                .key("settings-menu-scroll")
                .w_full()
                .shrink()
                .min_h(0.0)
                .scroll(ScrollSpec { stick_bottom: false })
                .scroll_edge_fade(18.0)
                .child(body),
        )
}

/// The test button and what came of it, shown while reminders are on.
fn decay_tools(s: &State, t: &Theme) -> El {
    let mut tools = col().key("decay-tools").w_full().px(10.0).pb(6.0).gap(6.0).child(row().child(
        button("test-notification", "Send a test", Tone::Secondary, true, t).on_press(State::send_test_notification),
    ));
    tools = match (&s.test_notice, &s.notify) {
        (Some(Notice::Saved), _) => tools.child(status("test-status", "Test sent.", true, t)),
        (_, NotifyStatus::Failed(e)) => tools.child(status("notify-status", e, false, t)),
        (Some(Notice::Error(e)), _) => tools.child(status("test-status", e, false, t)),
        _ => tools,
    };
    tools
}

pub fn advanced(s: &State, t: &Theme) -> El {
    let header = row()
        .key("settings-header")
        .w_full()
        .max_w(680.0)
        .pl(12.0)
        .pr(20.0)
        .pt(14.0)
        .pb(10.0)
        .gap(6.0)
        .items_center()
        .child(
            icon_button("settings-close", &glyphs::BACK, "Back to accounts", true, t)
                .on_press(|s: &mut State, tx: &mut Tx| s.close_settings(tx, false)),
        )
        .child(text("Advanced").role("heading").font(DISPLAY).color(t.text));
    let mut body = col().w_full().max_w(680.0).px(20.0).pt(6.0).pb(28.0).gap(24.0);
    if let Some(error) = &s.save_error {
        body = body.child(problem("save-error", error, t));
    }
    body = body
        .child(path_field(s, Client::Riot, t))
        .child(path_field(s, Client::League, t))
        .child(api_key(s, t))
        .child(el().w_full().h(1.0).fill(t.line))
        .child(app_updates(s, t));
    col()
        .key("advanced")
        .role("region")
        .label("Advanced settings")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .items_center()
        .on_escape(|s: &mut State, tx| s.close_settings(tx, true))
        .child(header)
        .child(
            col()
                .key(SCROLL)
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .items_center()
                .scroll(ScrollSpec { stick_bottom: false })
                .scroll_edge_fade(14.0)
                .child(body),
        )
}

fn rule(key: &str, t: &Theme) -> El {
    el().key(key).w_full().py(6.0).child(el().w_full().h(1.0).fill(t.line))
}

fn problem(key: &str, message: &str, t: &Theme) -> El {
    col()
        .key(key)
        .role("alert")
        .w_full()
        .px(12.0)
        .py(9.0)
        .radius(8.0)
        .fill(t.severity(switcher_core::Severity::Urgent).0)
        .child(
            text(message)
                .key(format!("{key}/text"))
                .font(CAPTION)
                .color(t.error)
                .wrap()
                .live_region(LiveRegion::Assertive),
        )
}

fn status(key: &str, message: &str, ok: bool, t: &Theme) -> El {
    text(message).key(key).font(CAPTION).color(if ok { t.ok } else { t.error }).wrap().live_region(LiveRegion::Polite)
}

/// A label with whatever sits under it.
fn block(label: &str, parts: Vec<El>, t: &Theme) -> El {
    parts.into_iter().fold(col().w_full().gap(8.0).child(text(label).font(LABEL).color(t.text)), El::child)
}

/// Shows Save only while what's typed isn't saved, and Use automatic only while something is.
fn path_field(s: &State, client: Client, t: &Theme) -> El {
    let v = &s.prefs.values;
    let (edit, notice, saved, key, label, choose, caption) = match client {
        Client::Riot => (
            &s.riot_path,
            &s.riot_notice,
            &v.riot_client_path,
            "riot-path",
            "Riot Client program",
            "Choose file",
            "Only needed if a switch can't find Riot Client.",
        ),
        Client::League => (
            &s.league_path,
            &s.league_notice,
            &v.league_client_path,
            "league-path",
            "League of Legends folder",
            "Choose folder",
            "Only needed if ranks don't sync while League is open.",
        ),
    };
    let input = controls::field(text_input(edit, BODY), t)
        .key(key)
        .label(label)
        .placeholder("Automatic", t.text_dim)
        .grow(1.0)
        .flex_basis(220.0)
        .min_w(0.0)
        .on_edit(move |s: &mut State| match client {
            Client::Riot => &mut s.riot_path,
            Client::League => &mut s.league_path,
        })
        .on_input_change(move |s: &mut State, _| match client {
            Client::Riot => s.riot_notice = None,
            Client::League => s.league_notice = None,
        })
        .on_submit(move |s: &mut State, _| s.save_path(client));
    let mut actions = row().gap(8.0).flex_wrap();
    if paths::clean(&edit.text) != *saved {
        actions = actions.child(
            button(format!("{key}/save"), "Save", Tone::Primary, true, t)
                .label(format!("Save {label}"))
                .on_press(move |s: &mut State| s.save_path(client)),
        );
    }
    actions = actions.child(
        button(format!("{key}/choose"), choose, Tone::Secondary, true, t)
            .label(format!("{choose} for {label}"))
            .on_press(move |s: &mut State, tx: &mut Tx| s.choose_path(client, tx)),
    );
    if saved.is_some() {
        actions = actions.child(
            button(format!("{key}/clear"), "Use automatic", Tone::Secondary, true, t)
                .label(format!("Find {label} automatically"))
                .on_press(move |s: &mut State, tx: &mut Tx| {
                    s.set_path_text(client, "");
                    s.save_path(client);
                    tx.focus(key, false);
                }),
        );
    }
    let under = match notice {
        Some(Notice::Saved) => status(&format!("{key}/status"), "Saved.", true, t),
        Some(Notice::Error(e)) => status(&format!("{key}/status"), e, false, t),
        None => text(caption).font(CAPTION).color(t.text_dim).wrap(),
    };
    block(label, vec![row().w_full().gap(8.0).flex_wrap().items_center().child(input).child(actions), under], t)
}

fn api_key(s: &State, t: &Theme) -> El {
    let busy = s.key_status == KeyStatus::Checking;
    let saved = s.key_status == KeyStatus::Saved;
    let input = controls::field(secret_input(&s.api_key, BODY), t)
        .key("api-key")
        .label("Riot Developer API key")
        .placeholder(if saved { "Enter a new key to replace it" } else { "RGAPI-…" }, t.text_dim)
        .grow(1.0)
        .flex_basis(220.0)
        .min_w(0.0)
        .on_secret_edit(|s: &mut State| &mut s.api_key)
        .on_submit(|s: &mut State, _| s.save_key());
    let can_save = !busy && !s.api_key.is_empty();
    let save = button("api-key/save", "Save key", Tone::Primary, can_save, t);
    let save = if can_save { save.on_press(State::save_key) } else { save };
    let mut actions = row().gap(8.0).flex_wrap().child(save);
    if saved {
        actions =
            actions.child(button("api-key/remove", "Remove", Tone::Secondary, true, t).on_press(State::remove_key));
    }
    let ok = !matches!(s.key_status, KeyStatus::Failed(_));
    let status = text(s.key_status.text())
        .key("api-key/status")
        .font(CAPTION)
        .color(if ok { t.text_dim } else { t.error })
        .wrap()
        .live_region(LiveRegion::Polite);
    block(
        "Riot API key (optional)",
        vec![
            text("Lets Refresh update accounts you aren't signed in to. The key is encrypted for your Windows user and sent only to Riot.")
                .font(CAPTION)
                .color(t.text_dim)
                .wrap(),
            row().w_full().gap(8.0).flex_wrap().items_center().child(input).child(actions),
            status,
        ],
        t,
    )
}

fn app_updates(s: &State, t: &Theme) -> El {
    let checking = s.update_job.is_busy();
    let check = button("check-updates", "Check for updates", Tone::Secondary, !checking, t);
    let check = if checking { check } else { check.on_press(State::check_updates) };
    let build =
        text(updates::build_label(updates::build_commit())).key("build").font(SMALL).color(t.text_dim).selectable(true);
    let result = text(s.update.message.clone())
        .key("update-status")
        .font(CAPTION)
        .color(t.text_dim)
        .wrap()
        .live_region(LiveRegion::Polite);
    let links = [
        ("download", "Download ZIP", &s.update.download),
        ("release", "View release on GitHub", &s.update.release_page),
    ];
    let links: Vec<El> = links
        .into_iter()
        .filter_map(|(key, label, url)| Some((key, label, url.clone()?)))
        .filter(|(_, _, url)| updates::is_release_link(url))
        .map(|(key, label, url)| {
            button(format!("update/{key}"), label, Tone::Secondary, true, t)
                .role("link")
                .help(url.clone())
                .on_press(move |_: &mut State, tx: &mut Tx| _ = tx.open_url(&url))
        })
        .collect();
    let words = col().gap(4.0).grow(1.0).flex_basis(200.0).shrink().child(build).child(result);
    let mut out = col()
        .w_full()
        .gap(12.0)
        .child(row().w_full().gap(16.0).flex_wrap().items_center().justify_between().child(words).child(check));
    if !links.is_empty() {
        out = out.child(links.into_iter().fold(row().gap(8.0).flex_wrap(), El::child));
    }
    out
}

impl State {
    pub fn open_menu(&mut self, tx: &mut Tx) {
        self.menu_open = true;
        self.test_notice = None;
        let theme = self.prefs.values.theme;
        let label = SCHEMES.iter().find(|(s, _)| *s == theme).map_or("System", |(_, label)| label);
        tx.focus(format!("theme/{label}"), false);
    }

    pub fn close_menu(&mut self, tx: &mut Tx, ring: bool) {
        self.menu_open = false;
        tx.focus(GEAR, ring);
    }

    pub fn open_advanced(&mut self, focus: &str, tx: &mut Tx) {
        self.menu_open = false;
        self.page = Page::Advanced;
        self.advanced_visit += 1;
        tx.focus(focus, false);
    }

    fn set_path_text(&mut self, client: Client, path: &str) {
        let edit = rune::TextEdit::new(path);
        match client {
            Client::Riot => self.riot_path = edit,
            Client::League => self.league_path = edit,
        }
    }

    /// Windows' own picker. What's picked is saved at once, if it's the right file or folder.
    fn choose_path(&mut self, client: Client, tx: &mut Tx) {
        let start = PathBuf::from(r"C:\Riot Games");
        let options = FileDialogOptions {
            directory: start.is_dir().then_some(start),
            add_to_recent: false,
            ..FileDialogOptions::default()
        };
        let visit = self.advanced_visit;
        let land = move |s: &mut State, picked: rune::FileDialogResult, _: &mut Tx| {
            // A switch from the tray can leave the page while the picker is open.
            if s.page != Page::Advanced || s.advanced_visit != visit {
                return;
            }
            match picked {
                Ok(Some(path)) => {
                    s.set_path_text(client, &path.to_string_lossy());
                    s.save_path(client);
                }
                Ok(None) => {}
                Err(e) => s.path_notice(client, Notice::Error(format!("Couldn't open the file picker: {e}"))),
            }
        };
        match client {
            Client::Riot => {
                let mut options = options.filter("RiotClientServices.exe", &["exe"]);
                options.title = "Choose RiotClientServices.exe".into();
                tx.open_file(options, land);
            }
            Client::League => tx.open_folder(
                FileDialogOptions { title: "Choose your League of Legends folder".into(), ..options },
                land,
            ),
        }
    }
}
