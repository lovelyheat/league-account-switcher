//! The accounts page: header, filters, the account cards and the footer.

use super::*;

const RANK_W: f32 = 220.0;

/// The rank column on a wide card, with room for wins and losses beside the decay badge.
fn rank_width(s: &State) -> f32 {
    if s.prefs.values.show_record { 264.0 } else { RANK_W }
}

pub(crate) fn accounts_page(s: &State, t: &Theme, today: Day, now: i64, (width, height): (f32, f32)) -> El {
    let narrow = width < NARROW_W + rank_width(s) - RANK_W;
    let switching = s.switcher.flow().is_some();
    let compact = height < COMPACT_H || (narrow && switching) || s.notice.is_some() || s.load_error.is_some();
    let shown = list::apply(&s.accounts, &s.query());
    let mut rows = col().w_full().gap(10.0);
    if s.add.open {
        rows = rows.child(adding::add_panel(s, t, narrow));
    }
    rows = if s.accounts.is_empty() {
        if s.add.open { rows } else { rows.child(switching::empty_state(s, t)) }
    } else if shown.is_empty() {
        rows.child(no_matches(t))
    } else {
        shown.iter().fold(rows, |list, &i| list.child(account_card(s, t, &s.accounts[i], today, now, narrow)))
    };
    let mut top = vec![header(s, t)];
    if let Some(e) = &s.load_error {
        top.push(load_error(e, t));
    }
    if !s.accounts.is_empty() {
        top.push(toolbar(s, t));
    }
    top.extend(switching::notice(s, t));
    let mut footer = footer(s, t, &shown, now).filter(|_| !s.accounts.is_empty());
    let rows = rows.key("account-rows").role("list").label("Accounts").px(20.0).pb(16.0);
    let scroll = col().key("accounts").w_full().grow(1.0).min_h(0.0).scroll(ScrollSpec { stick_bottom: false });
    // A short window scrolls the header and filters with the list, so the cards keep some room.
    let mut page = col().key("accounts-page").w_full().grow(1.0).min_h(0.0);
    page = if compact {
        let mut scroll = top.into_iter().fold(scroll, El::child).child(rows);
        if switching && let Some(status) = footer.take() {
            scroll = scroll.child(status);
        }
        page.child(scroll)
    } else {
        top.into_iter().fold(page, El::child).child(scroll.child(rows))
    };
    if let Some(panel) = switching::switch_panel(s, t) {
        // Keep the header actions reachable above a long prompt, plus filters and footer when pinned.
        page = page.child(
            col()
                .key("switch-scroll")
                .w_full()
                .max_h(if compact { height - TITLEBAR_H - 54.0 } else { height - 380.0 })
                .scroll(ScrollSpec { stick_bottom: false })
                .scroll_edge_fade(10.0)
                .child(panel),
        );
    }
    if let Some(footer) = footer {
        page = page.child(footer);
    }
    if s.removing.is_some() || s.renaming.is_some() || s.add.open || switching {
        page.on_escape(State::escape_list)
    } else {
        page
    }
}

pub(crate) fn load_error(message: &str, t: &Theme) -> El {
    col()
        .key("load-error")
        .role("alert")
        .mx(20.0)
        .mb(12.0)
        .px(14.0)
        .py(10.0)
        .radius(10.0)
        .fill(t.severity(switcher_core::Severity::Urgent).0)
        .child(text(message.replace('\\', "\\\u{200b}")).label(message).font(BODY).color(t.error).wrap())
}

pub(crate) fn header(s: &State, t: &Theme) -> El {
    let caption = if s.accounts_are_demo {
        "Fictional demo accounts. Nothing here is saved."
    } else {
        "Sign in once, then switch accounts in one click."
    };
    let titles = col().gap(2.0).grow(1.0).shrink().child(text("Accounts").font(DISPLAY).color(t.text));
    // The caption explains an empty list; a full one speaks for itself.
    let titles = if !s.accounts.is_empty() {
        titles
    } else {
        titles.child(text(caption).font(CAPTION).color(t.text_dim).wrap())
    };
    let can_add = !s.profiles.is_blocked() && !s.add.open;
    let add = icon_text_button("add-account", &glyphs::PLUS, "Add account", Tone::Primary, can_add, t);
    let add = if can_add { add.on_press(State::open_add) } else { add };
    let refreshing = s.refresh_job.is_busy();
    let can_refresh = !s.accounts.is_empty() && !s.accounts_are_demo && !refreshing;
    let refresh_label = match (refreshing, s.key_status == KeyStatus::Saved) {
        (true, _) => "Refreshing accounts…",
        (false, true) => "Refresh all accounts",
        (false, false) => "Refresh accounts",
    };
    let refresh = icon_button(
        "refresh-all",
        if refreshing { &glyphs::LOADER } else { &glyphs::REFRESH },
        refresh_label,
        can_refresh,
        t,
    );
    let refresh = if can_refresh {
        refresh.on_press(|s: &mut State, tx: &mut Tx| s.refresh_all(tx.wall_time()))
    } else {
        refresh
    };
    let settings = icon_button(settings::GEAR, &glyphs::SETTINGS, "Settings", true, t)
        .fill(if s.menu_open { t.hover } else { rune::Color::TRANSPARENT })
        .has_popup(rune::HasPopup::Dialog)
        .expanded(s.menu_open)
        .on_press(State::open_menu);
    // An empty list has its own Add account button, and nothing to refresh.
    let listed = !s.accounts.is_empty();
    let mut actions = row().gap(4.0).items_center();
    if listed {
        actions = actions.child(refresh);
    }
    actions = actions.child(settings);
    if listed || s.profiles.is_blocked() {
        actions = actions.child(el().w(4.0)).child(add);
    }
    row().w_full().px(20.0).pt(14.0).pb(10.0).gap(12.0).flex_wrap().items_center().child(titles).child(actions)
}

pub(crate) fn toolbar(s: &State, t: &Theme) -> El {
    let search = controls::field(text_input(&s.search, BODY), t)
        .key("search")
        .label("Search accounts")
        .placeholder("Search Riot ID, nickname or region", t.text_dim)
        .w_full()
        .on_edit(|s: &mut State| &mut s.search)
        .on_input_change(|s: &mut State, _| s.dismiss_hidden_edits());

    let region_chip = |label: String, value: Option<String>| {
        let on = s.region == value;
        chip(
            format!("region/{}", value.as_deref().unwrap_or("all")),
            label,
            on,
            value.as_deref().and_then(|v| s.flag(v)),
            t,
        )
        .on_press(move |s: &mut State| {
            s.region = value.clone();
            s.dismiss_hidden_edits();
        })
    };
    let options = list::region_options(&s.accounts);
    let regions = (options.len() > 1).then(|| {
        options.into_iter().fold(
            row()
                .key("regions")
                .role("radiogroup")
                .label("Region")
                .gap(6.0)
                .flex_wrap()
                .child(region_chip("All regions".into(), None)),
            |r, code| r.child(region_chip(code.clone(), Some(code))),
        )
    });

    let sorts = SortOrder::ALL.into_iter().fold(segmented("sort", "Sort by", t), |r, order| {
        r.child(
            segment(format!("sort/{}", order.label()), order.label(), s.sort == order, t)
                .on_press(move |s: &mut State| s.sort = order),
        )
    });
    let mut filters = row().w_full().gap(10.0).flex_wrap().items_center().justify_between();
    if let Some(regions) = regions {
        filters = filters.child(regions.shrink());
    }
    col().w_full().px(20.0).pb(14.0).gap(10.0).child(search).child(filters.child(sorts))
}

pub(crate) fn account_card(s: &State, t: &Theme, a: &Account, today: Day, now: i64, narrow: bool) -> El {
    let target = s.switcher.target() == Some(&a.id);
    let id = a.id.clone();

    let mut avatar = el().size(44.0, 44.0).radius(22.0).center().fill(t.field).a11y_hidden();
    avatar = match s.profile_icon(a.profile_icon_id) {
        Some(image) => avatar.pixels(image.pixels()),
        None => avatar.child(text(a.initial().unwrap_or_else(|| "?".into())).font(NAME).color(t.text_dim)),
    };

    let mut name = row().gap(1.0).items_center().child(text(a.title()).font(NAME).color(t.text).truncate().shrink());
    if let Some(tag) = a.tag() {
        name = name.child(text(tag).font(BODY).color(t.text_dim));
    }
    let signed_in = s.has_sign_in(&a.id);
    let restorable = s.can_restore(&a.id);
    // One quiet line: the Riot ID under a nickname, the region and the level. Only the Riot ID
    // truncates, so the region always shows.
    let region = a.region_code();
    let facts: Vec<String> = [region.clone(), a.summoner_level.filter(|l| *l > 0).map(|l| format!("Lv. {l}"))]
        .into_iter()
        .flatten()
        .collect();
    let mut lines = col().gap(4.0).grow(1.0).shrink().min_w(0.0).child(name);
    let mut details = row().key("details").min_w(0.0);
    let mut spoken: Vec<String> = Vec::new();
    if let Some(sub) = a.subtitle() {
        let sep = if facts.is_empty() { "" } else { " · " };
        details = details.child(text(format!("{sub}{sep}")).font(SMALL).color(t.text_dim).truncate().shrink());
        spoken.push(sub);
    }
    if let Some(image) = region.as_deref().and_then(|r| s.flag(r)) {
        details = details.child(controls::flag(image).mr(5.0));
    }
    if !facts.is_empty() {
        details = details.child(text(facts.join(" · ")).font(SMALL).color(t.text_dim));
        spoken.extend(facts.iter().cloned());
    }
    if !spoken.is_empty() {
        lines = lines.child(details.label(spoken.join(" · ")));
    }
    if signed_in && a.sign_in_rejected {
        lines = lines.child(
            row()
                .key("sign-in-expired")
                .gap(5.0)
                .items_center()
                .label("Saved sign-in is no longer valid. Sign in again.")
                .child(icon(&glyphs::ALERT, 14.0).color(t.text).a11y_hidden())
                .child(text("Sign in again").font(SMALL).color(t.text).a11y_hidden()),
        );
    }
    let mut identity = row().gap(12.0).items_center().grow(1.0).flex_basis(200.0).shrink().child(avatar).child(lines);
    if let Some(at) = a.last_synced_at {
        identity = identity.help(format!("Synced {}", profile::ago(now, at)));
    }

    let rank = &a.ranked_solo;
    let tier = if a.has_rank() { rank.tier } else { None };
    let decay = DecayBadge::for_rank(rank, today);
    let rank_ink = if a.has_rank() { t.rank_text(tier, s.prefs.values.colored_rank_text) } else { t.text_dim };
    let rank_font = if a.has_rank() { RANK } else { BODY };
    let record = a.record_text();
    let rank_text = if a.has_rank() || a.last_synced_at.is_some() { a.rank_text() } else { "Never synced".into() };
    let said = if record.is_empty() { rank_text.clone() } else { format!("{rank_text}, {record}") };
    let mut rank_line = text(rank_text).key("rank").font(rank_font).color(rank_ink).label(format!("Solo/Duo: {said}"));
    let show_record = s.prefs.values.show_record;
    if !record.is_empty() && !show_record {
        rank_line = rank_line.help(format!("Solo/Duo: {record}"));
    }
    let mut under = row().gap(8.0).flex_wrap().items_center();
    if !record.is_empty() && show_record {
        under = under.child(text(record.clone()).key("record").font(NUMERIC).color(t.text_dim).a11y_hidden());
    }
    if decay.is_visible() {
        under = under.child(decay_badge(decay, t));
    }
    let mut standing = col().gap(4.0).min_w(0.0).shrink().child(rank_line);
    if decay.is_visible() || (!record.is_empty() && show_record) {
        standing = standing.child(under);
    }
    let mut emblem = el().size(40.0, 40.0).a11y_hidden();
    if a.has_rank()
        && let Some(image) = s.emblem(tier)
    {
        emblem = emblem.pixels(image.pixels());
    }
    let ranked = row().gap(10.0).items_center().child(emblem).child(standing);
    // A fixed column lines ranks up across wide cards; it never truncates a rank.
    let ranked = if narrow { ranked.grow(1.0).shrink().min_w(0.0) } else { ranked.w(rank_width(s)) };

    let switch_label = match (target, restorable) {
        (true, _) => "Switching…",
        (false, true) => "Switch",
        (false, false) => "Sign in",
    };
    let switch = button(
        format!("switch/{}", a.id.0),
        switch_label,
        if target { Tone::Primary } else { Tone::Secondary },
        true,
        t,
    )
    .label(match (target, restorable) {
        (true, _) => format!("Switching to {}", a.title()),
        (false, true) => format!("Switch to {}", a.title()),
        (false, false) => format!("Sign in to {} and save it", a.title()),
    })
    .w(if narrow { 92.0 } else { 104.0 })
    .on_press(move |s: &mut State, tx: &mut Tx| s.start_switch(&id, tx));
    let rid = a.id.clone();
    let busy = target && s.switcher.is_working();
    let remove = icon_button(
        format!("remove/{}", a.id.0),
        &glyphs::TRASH,
        &format!("Remove {} from this PC", a.riot_id()),
        !busy,
        t,
    );
    let remove = if busy { remove } else { remove.on_press(move |s: &mut State, tx: &mut Tx| s.ask_remove(&rid, tx)) };

    let nid = a.id.clone();
    let rename = icon_button(
        format!("rename/{}", a.id.0),
        &glyphs::PENCIL,
        &format!("Change the nickname of {}", a.riot_id()),
        !s.add.open,
        t,
    );
    let rename =
        if s.add.open { rename } else { rename.on_press(move |s: &mut State, tx: &mut Tx| s.open_rename(&nid, tx)) };
    let tools = row().child(rename).child(remove);

    let card = row()
        .key(format!("account/{}", a.id.0))
        .role("listitem")
        .label(card_name(a, now))
        .a11y_selected(target)
        .w_full()
        .px(14.0)
        .py(12.0)
        .gap(14.0)
        .flex_wrap()
        .items_center()
        .radius(12.0)
        .fill(if target { t.surface_selected } else { t.surface })
        .border(1.0, if target { t.accent } else { t.line });
    if s.removing.as_ref() == Some(&a.id) {
        card.child(identity).child(switching::remove_strip(a, signed_in, s.has_old_copy(&a.id), t))
    } else if let Some(edit) = s.renaming.as_ref().filter(|r| r.id == a.id) {
        card.child(identity).child(renaming::strip(edit, a, t))
    } else if narrow {
        card.child(identity.w_full().child(tools))
            .child(row().w_full().gap(14.0).items_center().child(ranked).child(switch))
    } else {
        card.child(identity).child(
            // If even the wide layout runs short, the actions wrap under the rank.
            row()
                .gap(14.0)
                .flex_wrap()
                .items_center()
                .shrink()
                .min_w(0.0)
                .child(ranked)
                .child(row().gap(8.0).child(switch).child(tools)),
        )
    }
}

/// What a screen reader hears for a card: who it is, where, and how fresh its details are.
pub(crate) fn card_name(a: &Account, now: i64) -> String {
    let mut parts: Vec<String> = a.subtitle().is_some().then(|| a.title()).into_iter().collect();
    parts.push(a.riot_id());
    parts.extend(a.region_code());
    parts.push(match a.last_synced_at {
        Some(at) => format!("synced {}", profile::ago(now, at)),
        None => "never synced".into(),
    });
    parts.join(", ")
}

pub(crate) fn decay_badge(badge: DecayBadge, t: &Theme) -> El {
    let (bg, fg) = t.severity(badge.severity());
    let (label, hint) = (badge.label(), badge.hint());
    let spoken = format!("{label}. {hint}");
    pill(label, BADGE, bg, fg).key("decay").help(hint).label(spoken)
}

pub(crate) fn no_matches(t: &Theme) -> El {
    col()
        .key("no-matches")
        .w_full()
        .py(40.0)
        .gap(12.0)
        .items_center()
        .child(text("No accounts match these filters.").font(BODY).color(t.text_dim))
        .child(button("clear-filters", "Clear filters", Tone::Secondary, true, t).on_press(State::clear_filters))
}

/// The account last switched to here, and how many a filter hides. Riot Client may have been
/// signed in elsewhere since. None when there is nothing to say.
pub(crate) fn footer(s: &State, t: &Theme, shown: &[usize], now: i64) -> Option<El> {
    let filtered = shown.len() != s.accounts.len();
    let last = profile::last_confirmed(&s.accounts);
    let status = match last {
        Some(a) => {
            format!("Last switched to {} · {}", a.riot_id(), profile::ago(now, a.last_switched_at.unwrap_or(now)))
        }
        None if filtered => String::new(),
        None => return None,
    };
    let row =
        row()
            .key("footer")
            .w_full()
            .px(20.0)
            .py(10.0)
            .gap(12.0)
            .items_center()
            .fill(t.surface)
            .border_sides([1.0, 0.0, 0.0, 0.0], t.line)
            .child(
                text(status).key("last-confirmed").font(SMALL).color(t.text_dim).truncate().shrink().help(
                    "The account this app last switched to. Riot Client may be signed in to another account since.",
                ),
            )
            .child(el().grow(1.0))
            .child(
                text(if filtered { list::count_text(shown.len(), s.accounts.len()) } else { String::new() })
                    .key("count")
                    .font(NUMERIC)
                    .color(t.text_dim),
            );
    Some(row)
}
