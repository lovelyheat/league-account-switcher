//! The few controls every page shares. Each reads its colours from the `Theme`.

use rune::{Align, Color, El, Icon, Spring, el, icon, row, text};

use crate::ui::theme::Theme;
use crate::ui::typeface::{BODY, BUTTON, PILL, SMALL};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Primary,
    Secondary,
    /// The last step of something that can't be undone.
    Danger,
}

fn frame(key: String, label: &str, tone: Tone, enabled: bool, t: &Theme) -> (El, Color) {
    let (urgent_bg, urgent_fg) = t.severity(switcher_core::Severity::Urgent);
    let (fill, hover, ink, line) = match tone {
        Tone::Primary => (t.accent, t.accent.alpha(0.88), t.on_accent, t.accent),
        Tone::Secondary => (t.field, t.hover, t.text, t.line),
        Tone::Danger => (urgent_bg, urgent_bg.alpha(0.8), urgent_fg, urgent_fg.alpha(0.45)),
    };
    let ink = if enabled { ink } else { t.text_faint };
    let fill = if enabled { fill } else { t.field };
    let el = el()
        .key(key)
        .role("button")
        .label(label)
        .disabled(!enabled)
        .focusable(enabled)
        .h(34.0)
        .center()
        .radius(8.0)
        .fill(fill)
        .hover_fill(if enabled { hover } else { fill })
        .border(1.0, if enabled { line } else { t.line })
        .focus_ring(2.0, 1.0, t.accent);
    (el, ink)
}

pub fn button(key: impl Into<String>, label: &str, tone: Tone, enabled: bool, t: &Theme) -> El {
    let (el, ink) = frame(key.into(), label, tone, enabled, t);
    el.px(14.0).child(text(label).font(BUTTON).color(ink).a11y_hidden())
}

/// A text button led by an icon.
pub fn icon_text_button(
    key: impl Into<String>,
    glyph: &'static Icon,
    label: &str,
    tone: Tone,
    enabled: bool,
    t: &Theme,
) -> El {
    let (el, ink) = frame(key.into(), label, tone, enabled, t);
    el.pl(11.0).pr(14.0).child(
        row()
            .gap(6.0)
            .items_center()
            .child(icon(glyph, 16.0).color(ink).a11y_hidden())
            .child(text(label).font(BUTTON).color(ink).a11y_hidden()),
    )
}

/// A square, borderless icon button. `label` names it for screen readers and its tooltip.
pub fn icon_button(key: impl Into<String>, glyph: &'static Icon, label: &str, enabled: bool, t: &Theme) -> El {
    let ink = if enabled { t.text_dim } else { t.text_faint };
    el().key(key.into())
        .role("button")
        .label(label)
        .help(label)
        .disabled(!enabled)
        .focusable(enabled)
        .size(34.0, 34.0)
        .center()
        .radius(7.0)
        .hover_fill(if enabled { t.hover } else { Color::TRANSPARENT })
        .focus_ring(2.0, 1.0, t.accent)
        .child(icon(glyph, 17.0).color(ink).a11y_hidden())
}

/// A labelled switch. The whole row is the control.
pub fn switch_row(key: &str, label: &str, on: bool, enabled: bool, t: &Theme) -> El {
    let knob = el().size(16.0, 16.0).radius(8.0).fill(t.knob).absolute(if on { 21.0 } else { 3.0 }, 3.0);
    let track = el()
        .size(40.0, 22.0)
        .shrink_by(0.0)
        .radius(11.0)
        .fill(if on { t.accent } else { t.switch_off })
        .motion(Spring::SNAPPY)
        .child(knob);
    row()
        .key(key)
        .role("switch")
        .label(label)
        .checked(on)
        .disabled(!enabled)
        .focusable(enabled)
        .w_full()
        .h(38.0)
        .px(10.0)
        .gap(12.0)
        .items_center()
        .radius(8.0)
        .hover_fill(if enabled { t.hover } else { Color::TRANSPARENT })
        .focus_ring(2.0, 0.0, t.accent)
        .child(text(label).font(BODY).color(t.text).grow(1.0).a11y_hidden())
        .child(track)
}

pub fn segmented(key: &str, label: &str, t: &Theme) -> El {
    row()
        .key(key)
        .role("radiogroup")
        .label(label)
        .gap(2.0)
        .padding(3.0)
        .radius(9.0)
        .fill(t.field)
        .flex_wrap()
        .focus_group()
}

pub fn segment(key: String, label: &str, on: bool, t: &Theme) -> El {
    el().key(key)
        .role("radio")
        .label(label)
        .checked(on)
        .focusable(true)
        .h(28.0)
        .px(11.0)
        .items_center()
        .radius(7.0)
        .fill(if on { t.segment_on } else { t.field })
        .hover_fill(if on { t.segment_on } else { t.hover })
        .border(1.0, if on { t.text_faint } else { Color::TRANSPARENT })
        .focus_selected(on)
        .focus_ring(2.0, 1.0, t.accent)
        .child(text(label).font(SMALL).color(if on { t.text } else { t.text_dim }).a11y_hidden())
}

/// A region's flag at text size. Decoration: the code beside it says the region.
pub fn flag(image: &rune::Image) -> El {
    el().size(16.0, 16.0).pixels(image.pixels()).a11y_hidden()
}

pub fn chip(key: String, label: String, on: bool, flag: Option<&rune::Image>, t: &Theme) -> El {
    let mut chip = row()
        .key(key)
        .role("radio")
        .checked(on)
        .focusable(true)
        .h(28.0)
        .px(11.0)
        .items_center()
        .radius(14.0)
        .fill(if on { t.accent_soft } else { t.field })
        .hover_fill(if on { t.accent_soft } else { t.hover })
        .border(1.0, if on { t.accent } else { t.line })
        .focus_ring(2.0, 1.0, t.accent)
        .gap(6.0);
    if let Some(image) = flag {
        chip = chip.child(self::flag(image));
    }
    chip.child(text(label).font(SMALL).color(if on { t.text } else { t.text_dim }))
}

pub fn pill(label: String, style: rune::tok::TextStyle, bg: Color, fg: Color) -> El {
    row().h(20.0).px(7.0).items_center().radius(6.0).fill(bg).child(text(label).font(style).color(fg))
}

pub fn tag(label: &str, t: &Theme) -> El {
    row()
        .h(20.0)
        .px(8.0)
        .items_center()
        .radius(10.0)
        .border(1.0, t.line)
        .child(text(label).font(PILL).color(t.text_dim))
}

/// A single-line text field's frame: the input itself comes from `text_input` or `secret_input`.
pub fn field(input: El, t: &Theme) -> El {
    input
        .single_line()
        .align_y(Align::Center)
        .color(t.text)
        .h(36.0)
        .px(11.0)
        .radius(8.0)
        .fill(t.field)
        .border(1.0, t.line)
        .focus_ring(2.0, 1.0, t.accent)
}
