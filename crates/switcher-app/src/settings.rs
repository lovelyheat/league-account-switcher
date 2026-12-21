//! The settings page, laid out as a sidebar of
//! categories beside one content pane. Narrow windows trade the sidebar for a strip of tabs above
//! the pane. Each control saves its preference the moment it changes; the path fields and the API
//! key save on Save or Return. The close button and Escape return to the account list as it was.

use rune::{
    Color, ColorScheme, El, Icon, LiveRegion, ScrollSpec, Tx, col, el, icon, row, secret_input, text, text_input,
};

use crate::alerts::NotifyStatus;
use crate::data::apikey::KeyStatus;
use crate::data::prefs::{LaunchTarget, Pref};
use crate::riot::paths::Client;
use crate::tray::StartupStatus;
use crate::ui::controls::{self, Tone, button, segment, segmented, switch};
use crate::ui::theme::Theme;
use crate::ui::typeface::{BODY, CAPTION, GROUP, LABEL, NAV, PILL, SECTION, SMALL, TITLE};
use crate::updates;
use crate::{Notice, State};

/// Below this window width the sidebar becomes a strip of tabs.
pub const SIDEBAR_MIN_WINDOW: f32 = 640.0;
const SIDEBAR_W: f32 = 224.0;
pub const SCROLL: &str = "settings-scroll";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Section {
    Appearance,
    Clients,
    Alerts,
    RiotApi,
    About,
}

impl Section {
    pub const ALL: [Section; 5] =
        [Section::Appearance, Section::Clients, Section::Alerts, Section::RiotApi, Section::About];

    pub fn key(self) -> &'static str {
        match self {
            Section::Appearance => "appearance",
            Section::Clients => "clients",
            Section::Alerts => "alerts",
            Section::RiotApi => "riot-api",
            Section::About => "about",
        }
    }

    pub fn nav_key(self) -> String {
        format!("settings-nav/{}", self.key())
    }

    fn title(self) -> &'static str {
        match self {
            Section::Appearance => "Appearance",
            Section::Clients => "Riot Client & League",
            Section::Alerts => "Decay alerts",
            Section::RiotApi => "Riot API",
            Section::About => "About & updates",
        }
    }

    /// The name on a narrow window's tab strip.
    fn short(self) -> &'static str {
        match self {
            Section::Appearance => "Appearance",
            Section::Clients => "Clients",
            Section::Alerts => "Alerts",
            Section::RiotApi => "Riot API",
            Section::About => "About",
        }
    }

    fn group(self) -> &'static str {
        match self {
            Section::Appearance | Section::Clients | Section::Alerts => "App settings",
            Section::RiotApi | Section::About => "Advanced",
        }
    }
}

static CLOSE: Icon = Icon {
    name: "settings-close",
    view: 16.0,
    body: r#"<path d="M4 4L12 12M12 4L4 12" stroke="currentColor" stroke-width="1.4" stroke-linecap="round"/>"#,
};

const SCHEMES: [(ColorScheme, &str); 3] =
    [(ColorScheme::System, "System"), (ColorScheme::Light, "Light"), (ColorScheme::Dark, "Dark")];

pub fn page(s: &State, t: &Theme, window_w: f32) -> El {
    let wide = window_w >= SIDEBAR_MIN_WINDOW;
    let current = s.settings_section;
    let panel = panel(s, t, wide);
    let root = col()
        .key("settings")
        .role("region")
        .label("Settings")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .on_escape(|s: &mut State, tx| s.close_settings(tx, true));
    if wide {
        let sidebar = col()
            .key("settings-sidebar")
            .w(SIDEBAR_W)
            .h_full()
            .shrink_by(0.0)
            .fill(t.sidebar)
            .border_sides([0.0, 1.0, 0.0, 0.0], t.line)
            .px(12.0)
            .pt(22.0)
            .pb(16.0)
            .gap(14.0)
            .child(text("Settings").role("heading").font(SECTION).color(t.text).pl(10.0))
            .child(nav(current, t, true));
        root.child(row().w_full().grow(1.0).min_h(0.0).child(sidebar).child(panel))
    } else {
        let header = row()
            .key("settings-header")
            .w_full()
            .pl(16.0)
            .pr(12.0)
            .pt(10.0)
            .pb(6.0)
            .gap(12.0)
            .items_center()
            .child(text("Settings").role("heading").font(SECTION).color(t.text).grow(1.0).truncate())
            .child(close_button(t, false));
        let strip = col()
            .key("settings-strip")
            .w_full()
            .px(12.0)
            .pb(10.0)
            .border_sides([0.0, 0.0, 1.0, 0.0], t.line)
            .child(nav(current, t, false));
        root.fill(t.sidebar).child(header).child(strip).child(panel)
    }
}

/// The categories: a grouped vertical list in the sidebar, or one wrapping row of tabs.
fn nav(current: Section, t: &Theme, wide: bool) -> El {
    let list = if wide { col().gap(2.0) } else { row().gap(4.0).flex_wrap() };
    let mut list = list.key("settings-nav").role("tablist").label("Settings categories").focus_group();
    let mut group = "";
    for section in Section::ALL {
        if wide && section.group() != group {
            group = section.group();
            let heading = text(group.to_uppercase()).font(GROUP).color(t.text_faint).a11y_hidden();
            list = list
                .child(row().pl(10.0).pt(if section == Section::ALL[0] { 0.0 } else { 14.0 }).pb(6.0).child(heading));
        }
        list = list.child(nav_item(section, section == current, t, wide));
    }
    list
}

fn nav_item(section: Section, on: bool, t: &Theme, wide: bool) -> El {
    let item = row()
        .key(section.nav_key())
        .role("tab")
        .label(section.title())
        .controls("settings-panel")
        .focusable(true)
        .focus_selected(on)
        .a11y_selected(on)
        .items_center()
        .radius(7.0)
        .fill(if on { t.nav_active } else { t.sidebar })
        .hover_fill(if on { t.nav_active } else { t.nav_hover })
        .focus_ring(2.0, 0.0, t.accent)
        .on_press(move |s: &mut State, tx: &mut Tx| s.show_section(section, tx));
    let label = if wide { section.title() } else { section.short() };
    let ink = if on { t.text } else { t.text_dim };
    let item = if wide { item.w_full().h(36.0).px(10.0) } else { item.h(32.0).px(11.0) };
    item.child(text(label).font(if wide { NAV } else { SMALL }).color(ink).truncate().a11y_hidden())
}

/// A round close button, with Discord's "ESC" under it when there's room.
fn close_button(t: &Theme, with_hint: bool) -> El {
    let close = el()
        .key("settings-close")
        .role("button")
        .label("Close settings")
        .shortcut_hint("Escape")
        .focusable(true)
        .size(34.0, 34.0)
        .radius(17.0)
        .center()
        .border(1.5, t.text_faint.alpha(0.7))
        .hover_fill(t.hover)
        .focus_ring(2.0, 1.0, t.accent)
        .child(icon(&CLOSE, 18.0).color(t.text_dim))
        .on_press(|s: &mut State, tx: &mut Tx| s.close_settings(tx, false));
    if !with_hint {
        return close;
    }
    col().gap(5.0).items_center().child(close).child(text("ESC").font(PILL).color(t.text_faint).a11y_hidden())
}

fn panel(s: &State, t: &Theme, wide: bool) -> El {
    let section = s.settings_section;
    let pad = if wide { 36.0 } else { 16.0 };
    let mut body = col().w_full().max_w(660.0).px(pad).pt(if wide { 0.0 } else { 18.0 }).pb(32.0).gap(20.0);
    if !wide {
        body = body.child(text(section.title()).role("heading").font(TITLE).color(t.text).wrap());
    }
    if let Some(error) = &s.save_error {
        body = body.child(banner(error, t));
    }
    body = body.child(match section {
        Section::Appearance => appearance(s, t),
        Section::Clients => league(s, t),
        Section::Alerts => decay_alerts(s, t),
        Section::RiotApi => api_key(s, t),
        Section::About => app_updates(s, t),
    });
    let scroll = col()
        .key(SCROLL)
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .scroll(ScrollSpec { stick_bottom: false })
        .scroll_edge_fade(18.0)
        .child(body);
    let pane = col()
        .key("settings-panel")
        .role("tabpanel")
        .label(section.title())
        .grow(1.0)
        .min_w(0.0)
        .min_h(0.0)
        .fill(t.surface);
    if !wide {
        return pane.w_full().child(scroll);
    }
    let header = row()
        .key("settings-header")
        .w_full()
        .max_w(660.0)
        .px(pad)
        .pt(26.0)
        .pb(18.0)
        .gap(16.0)
        .items_start()
        .child(text(section.title()).role("heading").font(TITLE).color(t.text).grow(1.0).shrink().wrap().pt(4.0))
        .child(close_button(t, true));
    pane.h_full().child(header).child(scroll)
}

fn banner(message: &str, t: &Theme) -> El {
    row()
        .key("save-error")
        .role("alert")
        .w_full()
        .px(14.0)
        .py(10.0)
        .radius(10.0)
        .fill(t.severity(switcher_core::Severity::Urgent).0)
        .child(text(message).font(BODY).color(t.error).wrap().live_region(LiveRegion::Assertive))
}

/// A run of flat rows under an optional small heading, with hairlines between them.
fn group(key: &str, heading: Option<&str>, rows: Vec<El>, t: &Theme) -> El {
    let mut g = col().key(key).role("group").w_full();
    if let Some(heading) = heading {
        g = g.label(heading).child(text(heading.to_uppercase()).font(GROUP).color(t.text_faint).pb(4.0));
    }
    let n = rows.len();
    for (i, r) in rows.into_iter().enumerate() {
        g = g.child(r);
        if i + 1 < n {
            g = g.child(el().w_full().h(1.0).fill(t.line));
        }
    }
    g
}

/// A label, an optional explanation under it, and the control on the right. The control drops
/// below the text when the pane is narrow.
fn setting(label: &str, caption: Option<&str>, control: El, t: &Theme) -> El {
    let mut words =
        col().gap(4.0).grow(1.0).flex_basis(240.0).shrink().child(text(label).font(LABEL).color(t.text).wrap());
    if let Some(caption) = caption {
        words = words.child(text(caption).font(CAPTION).color(t.text_dim).wrap());
    }
    row().w_full().py(16.0).gap(16.0).flex_wrap().items_center().justify_between().child(words).child(control)
}

/// A stacked block: a label, then whatever sits under it.
fn block(label: &str, parts: Vec<El>, t: &Theme) -> El {
    parts.into_iter().fold(col().w_full().py(16.0).gap(8.0).child(text(label).font(LABEL).color(t.text)), El::child)
}

/// A quiet aside: a demo limitation, how something works.
fn note(key: &str, message: &str, t: &Theme) -> El {
    col()
        .key(key)
        .w_full()
        .px(14.0)
        .py(11.0)
        .radius(8.0)
        .fill(t.field.alpha(0.6))
        .child(text(message).font(CAPTION).color(t.text_dim).wrap())
}

fn status(key: &str, message: String, ok: bool, t: &Theme) -> El {
    text(message).key(key).font(CAPTION).color(if ok { t.ok } else { t.error }).wrap().live_region(LiveRegion::Polite)
}

fn page_body(parts: Vec<El>) -> El {
    parts.into_iter().fold(col().w_full().gap(24.0), El::child)
}

fn appearance(s: &State, t: &Theme) -> El {
    let values = &s.prefs.values;
    let tiles = SCHEMES.into_iter().fold(
        row().key("theme").role("radiogroup").label("Theme").w_full().gap(12.0).focus_group(),
        |r, (scheme, label)| r.child(theme_tile(scheme, label, values.theme == scheme, t)),
    );
    let theme =
        col()
            .w_full()
            .pb(20.0)
            .gap(12.0)
            .child(col().gap(4.0).child(text("Theme").font(LABEL).color(t.text)).child(
                text("System follows the Windows light or dark setting.").font(CAPTION).color(t.text_dim).wrap(),
            ))
            .child(tiles);
    let colored = values.colored_rank_text;
    page_body(vec![group(
        "appearance-rows",
        None,
        vec![
            theme,
            setting(
                "Color rank text by tier",
                Some("Tints each account's rank line with its tier's colour."),
                switch("colored-ranks", "Color rank text by tier", colored, t).on_press(move |s: &mut State| {
                    _ = s.set_pref(Pref::ColoredRankText, |p| p.colored_rank_text = !colored)
                }),
                t,
            ),
        ],
        t,
    )])
}

/// One theme choice: a small picture of the window in that theme, and a radio under it.
fn theme_tile(scheme: ColorScheme, label: &str, on: bool, t: &Theme) -> El {
    let picture = match scheme {
        ColorScheme::Light => miniature(&Theme::light(), 1.0),
        ColorScheme::Dark => miniature(&Theme::dark(), 1.0),
        ColorScheme::System => {
            row().w_full().h_full().child(miniature(&Theme::light(), 0.5)).child(miniature(&Theme::dark(), 0.5))
        }
    };
    let frame = el()
        .w_full()
        .h(78.0)
        .radius(10.0)
        .clip_rounded(10.0)
        .border(if on { 2.0 } else { 1.0 }, if on { t.accent } else { t.line })
        .child(picture);
    let dot = el()
        .size(16.0, 16.0)
        .radius(8.0)
        .center()
        .border(if on { 5.0 } else { 1.5 }, if on { t.accent } else { t.text_faint })
        .fill(if on { t.knob } else { Color::TRANSPARENT });
    col()
        .key(format!("theme/{label}"))
        .role("radio")
        .label(label)
        .checked(on)
        .focusable(true)
        .grow(1.0)
        .flex_basis(0.0)
        .min_w(0.0)
        .max_w(176.0)
        .padding(6.0)
        .gap(10.0)
        .radius(13.0)
        .hover_fill(t.nav_hover.alpha(0.6))
        .focus_ring(2.0, 0.0, t.accent)
        .on_press(move |s: &mut State, tx: &mut Tx| s.set_theme(scheme, tx))
        .child(frame)
        .child(
            row()
                .gap(8.0)
                .px(2.0)
                .items_center()
                .child(dot)
                .child(text(label).font(SMALL).color(if on { t.text } else { t.text_dim }).a11y_hidden()),
        )
}

/// The account list in miniature: a title bar and two cards. `share` is the part of the tile it
/// fills, so System shows half of each.
fn miniature(p: &Theme, share: f32) -> El {
    let bar = |w: f32, c: Color| el().w(w).h(5.0).radius(2.5).fill(c);
    let card = |selected: bool| {
        row()
            .w_full()
            .h(20.0)
            .px(6.0)
            .gap(5.0)
            .items_center()
            .radius(4.0)
            .fill(if selected { p.surface_selected } else { p.surface })
            .border(1.0, if selected { p.accent } else { p.line })
            .child(el().size(9.0, 9.0).radius(4.5).fill(p.field))
            .child(col().gap(3.0).child(bar(34.0, p.text_dim)).child(bar(22.0, p.text_faint.alpha(0.6))))
    };
    col()
        .grow(share)
        .flex_basis(0.0)
        .min_w(0.0)
        .h_full()
        .fill(p.bg)
        .clip_x()
        .child(el().w_full().h(11.0).fill(p.titlebar).border_sides([0.0, 0.0, 1.0, 0.0], p.line))
        .child(col().w_full().px(8.0).pt(7.0).gap(5.0).child(card(true)).child(card(false)))
}

fn path_field(s: &State, client: Client, t: &Theme) -> El {
    let (edit, notice, key, label, placeholder, caption) = match client {
        Client::Riot => (
            &s.riot_path,
            &s.riot_notice,
            "riot-path",
            "Riot Client path",
            "Optional path to RiotClientServices.exe",
            "Leave empty to find Riot Client automatically.",
        ),
        Client::League => (
            &s.league_path,
            &s.league_notice,
            "league-path",
            "League Client path",
            "Optional League of Legends install folder",
            "Leave empty to find League automatically.",
        ),
    };
    let input = controls::field(text_input(edit, BODY), t)
        .key(key)
        .label(format!("{label} override"))
        .placeholder(placeholder, t.text_faint)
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
    let save = button(format!("{key}/save"), "Save", Tone::Secondary, true, t)
        .label(format!("Save {label}"))
        .on_press(move |s: &mut State| s.save_path(client));
    let under = match notice {
        Some(Notice::Saved) => status(&format!("{key}/status"), "Saved.".into(), true, t),
        Some(Notice::Error(e)) => status(&format!("{key}/status"), e.clone(), false, t),
        None => text(caption).font(CAPTION).color(t.text_dim).wrap(),
    };
    block(label, vec![row().w_full().gap(8.0).flex_wrap().items_center().child(input).child(save), under], t)
}

fn league(s: &State, t: &Theme) -> El {
    let values = &s.prefs.values;
    let launch = LaunchTarget::ALL.into_iter().fold(segmented("launch", "Launch after switch", t), |r, target| {
        r.child(
            segment(format!("launch/{}", target.label()), target.label(), values.launch_target == target, t)
                .on_press(move |s: &mut State| _ = s.set_pref(Pref::LaunchTarget, |p| p.launch_target = target)),
        )
    });
    let (sync, keep) = (values.auto_sync, values.keep_in_tray);
    let starts = s.startup_status == StartupStatus::On;
    let toggle = switch("start-with-windows", "Start with Windows", starts, t);
    let toggle = if s.startup_status == StartupStatus::Checking {
        toggle
    } else {
        toggle.on_press(move |s: &mut State| s.set_startup(!starts))
    };
    let mut startup = setting("Start with Windows", Some("Opens in the tray, without a window."), toggle, t);
    if let Some(problem) = s.startup_status.problem() {
        startup = col().w_full().child(startup).child(
            text(problem)
                .key("startup-problem")
                .role("alert")
                .font(CAPTION)
                .color(t.error)
                .wrap()
                .pb(14.0)
                .live_region(LiveRegion::Polite),
        );
    }
    page_body(vec![
        group(
            "launch-group",
            Some("Launch"),
            vec![setting(
                "Launch after switch",
                Some("What a switch opens once the saved sign-in is restored."),
                launch,
                t,
            )],
            t,
        ),
        group("paths", Some("Client paths"), vec![path_field(s, Client::Riot, t), path_field(s, Client::League, t)], t),
        group(
            "background",
            Some("Background"),
            vec![
                setting(
                    "Sync the signed-in account",
                    Some("While Riot Client or League Client is open, keeps its level, icon and rank current."),
                    switch("auto-sync", "Sync the signed-in account", sync, t)
                        .on_press(move |s: &mut State| _ = s.set_pref(Pref::AutoSync, |p| p.auto_sync = !sync)),
                    t,
                ),
                setting(
                    "Keep running in the tray when closed",
                    Some("Closing the window hides it. Exit from the tray icon's menu."),
                    switch("keep-in-tray", "Keep running in the tray when closed", keep, t)
                        .on_press(move |s: &mut State| _ = s.set_pref(Pref::KeepInTray, |p| p.keep_in_tray = !keep)),
                    t,
                ),
                startup,
            ],
            t,
        ),
        note(
            "league-demo-note",
            "A switch closes Riot and League, restores the saved sign-in and starts this Riot Client. It asks before closing a running match.",
            t,
        ),
    ])
}

fn decay_alerts(s: &State, t: &Theme) -> El {
    let on = s.prefs.values.decay_alerts;
    let toggle =
        switch("decay-alerts", "Solo/Duo decay alerts", on, t).on_press(move |s: &mut State| s.set_decay_alerts(!on));
    let (setup, ready) = match (&s.notify, on) {
        (NotifyStatus::Failed(e), _) => (e.clone(), false),
        (NotifyStatus::Ready, _) => ("Windows notifications are set up for this app.".to_owned(), true),
        (NotifyStatus::NotSetUp, true) => {
            ("Notifications are set up when a reminder or a test is sent.".to_owned(), true)
        }
        (NotifyStatus::NotSetUp, false) => {
            ("Turning alerts on sets up Windows notifications for this app.".to_owned(), true)
        }
    };
    let setup = text(setup).key("notify-status").font(CAPTION).color(if ready { t.text_dim } else { t.error }).wrap();
    let test = button("test-notification", "Send test notification", Tone::Secondary, true, t)
        .on_press(State::send_test_notification);
    let mut tools = col().w_full().py(16.0).gap(8.0).child(
        row()
            .w_full()
            .gap(16.0)
            .flex_wrap()
            .items_center()
            .justify_between()
            .child(
                col()
                    .gap(4.0)
                    .grow(1.0)
                    .flex_basis(240.0)
                    .shrink()
                    .child(text("Notifications").font(LABEL).color(t.text))
                    .child(setup),
            )
            .child(test),
    );
    tools = match &s.test_notice {
        Some(Notice::Saved) => tools.child(status(
            "test-status",
            "Test notification sent. It doesn't count toward the daily reminder.".into(),
            true,
            t,
        )),
        Some(Notice::Error(e)) => tools.child(status("test-status", e.clone(), false, t)),
        None => tools,
    };
    page_body(vec![
        group(
            "alerts-rows",
            None,
            vec![
                setting(
                    "Solo/Duo decay alerts",
                    Some(
                        "One silent, grouped reminder per 24 hours for Diamond+ accounts with 2 days or less remaining. Works while the app is open or in the tray.",
                    ),
                    toggle,
                    t,
                ),
                tools,
            ],
            t,
        ),
        note(
            "alerts-demo-note",
            "Reminders use the rank last synced for each account. Sign in to an account, or use Refresh all with a Riot API key, to keep its decay date current.",
            t,
        ),
    ])
}

fn api_key(s: &State, t: &Theme) -> El {
    let busy = s.key_status == KeyStatus::Checking;
    let input = controls::field(secret_input(&s.api_key, BODY), t)
        .key("api-key")
        .label("Riot Developer API key")
        .placeholder(
            if s.key_status == KeyStatus::Saved { "Enter a new key to replace it" } else { "RGAPI-…" },
            t.text_faint,
        )
        .grow(1.0)
        .flex_basis(220.0)
        .min_w(0.0)
        .on_secret_edit(|s: &mut State| &mut s.api_key)
        .on_submit(|s: &mut State, _| s.save_key());
    let save = button("api-key/save", "Save key", Tone::Primary, !busy && !s.api_key.is_empty(), t);
    let save = if busy || s.api_key.is_empty() { save } else { save.on_press(State::save_key) };
    let mut actions = row().w_full().gap(8.0).flex_wrap().items_center().child(input).child(save);
    if s.key_status == KeyStatus::Saved {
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
    page_body(vec![
        col()
            .w_full()
            .gap(4.0)
            .child(text("Developer API key (optional)").font(LABEL).color(t.text))
            .child(
                text("Refreshes signed-out accounts with a key encrypted for your Windows user. Auto-sync works without one. It's never written to the settings file.")
                    .font(CAPTION)
                    .color(t.text_dim)
                    .wrap(),
            ),
        col().w_full().gap(8.0).child(actions).child(status),
        note("api-note", "The key is sent only to Riot's own API, and only when you refresh all accounts.", t),
    ])
}

fn app_updates(s: &State, t: &Theme) -> El {
    let checking = s.update_job.is_busy();
    let check = button("check-updates", "Check for updates", Tone::Secondary, !checking, t);
    let check = if checking { check } else { check.on_press(State::check_updates) };
    let build =
        text(updates::build_label(updates::build_commit())).key("build").font(SMALL).color(t.text_dim).selectable(true);
    let links = [
        ("download", "Download ZIP", &s.update.download),
        ("release", "View release on GitHub", &s.update.release_page),
    ];
    let links = links
        .into_iter()
        .filter_map(|(key, label, url)| Some((key, label, url.clone()?)))
        .filter(|(_, _, url)| updates::is_release_link(url));
    let links = links.fold(row().gap(8.0).flex_wrap(), |r, (key, label, url)| {
        r.child(
            button(format!("update/{key}"), label, Tone::Secondary, true, t)
                .role("link")
                .help(url.clone())
                .on_press(move |_: &mut State, tx: &mut Tx| _ = tx.open_url(&url)),
        )
    });
    let version = row()
        .w_full()
        .gap(16.0)
        .flex_wrap()
        .items_center()
        .justify_between()
        .child(
            col()
                .gap(4.0)
                .grow(1.0)
                .flex_basis(200.0)
                .shrink()
                .child(text("League Account Switcher").font(LABEL).color(t.text))
                .child(build),
        )
        .child(check);
    let result = text(s.update.message.clone())
        .key("update-status")
        .font(CAPTION)
        .color(t.text_dim)
        .wrap()
        .live_region(LiveRegion::Polite);
    page_body(vec![
        col().w_full().gap(12.0).child(version).child(result).child(links),
        note(
            "updates-note",
            "Compares this build's commit with the latest GitHub release. Nothing is downloaded or installed automatically.",
            t,
        ),
    ])
}
