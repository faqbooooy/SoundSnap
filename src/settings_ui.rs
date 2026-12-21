use alloc::{string::String, vec::Vec};
use windows_sys::Win32::Graphics::GdiPlus::RectF;
use crate::{gfx::{point, rect, Painter}, locale::{tr, Language}, palette::Palette, shell, ui::{Action, SettingsView, MODES}};

const BACK: RectF = RectF { X: 14., Y: 9., Width: 26., Height: 26. };
const CYCLE: RectF = RectF { X: 14., Y: 72., Width: shell::CONTENT, Height: 38. };
const MUTE: RectF = RectF { X: 14., Y: 118., Width: shell::CONTENT, Height: 38. };
const THEME: RectF = RectF { X: 14., Y: 186., Width: shell::CONTENT, Height: 30. };
const LANGUAGE: RectF = RectF { X: 14., Y: 240., Width: shell::CONTENT, Height: 30. };
const STARTUP: RectF = RectF { X: 14., Y: 280., Width: shell::CONTENT, Height: 28. };
const TRAY_HOVER: RectF = RectF { Y: 314., ..STARTUP };

fn segment_rect(segment: RectF, slot: usize) -> RectF {
    RectF { X: segment.X + slot as f32 * segment.Width / 3., Y: segment.Y,
        Width: segment.Width / 3., Height: segment.Height }
}

pub fn controls(form: &SettingsView) -> Vec<(Action, RectF)> {
    let mut controls = Vec::new();
    controls.push((Action::Back, BACK));
    controls.push((Action::Shortcut, CYCLE));
    controls.push((Action::MuteShortcut, MUTE));
    for slot in 0..3 {
        controls.push((Action::Theme(slot as u8), segment_rect(THEME, slot)));
        let language = [Language::System, Language::Russian, Language::English][slot];
        controls.push((Action::Language(language), segment_rect(LANGUAGE, slot)));
    }
    controls.push((Action::Startup, STARTUP));
    controls.push((Action::TrayHover, TRAY_HOVER));
    let _ = form;
    controls
}

fn shortcut_label(form: &SettingsView, cycle: bool) -> String {
    let capturing = if cycle { form.capture } else { form.capture_mute };
    if capturing { return tr("Нажмите сочетание клавиш…").into(); }
    let shortcut = if cycle { form.shortcut } else { form.mute_shortcut };
    shortcut.labels().join(" + ")
}

fn draw_shortcut(g: &Painter, p: &Palette, r: RectF, title: &str, value: &str, capturing: bool, hover: bool, focus: bool) {
    g.rounded(r, 12., if hover { p.hover } else { p.surface },
        Some(if capturing || focus { p.focus } else { p.line }));
    g.text(title, RectF { X: r.X + 12., Y: r.Y + 3., Width: r.Width - 24., Height: 14. }, 9.5, true, 0, p.secondary_ink);
    g.text(value, RectF { X: r.X + 12., Y: r.Y + 17., Width: r.Width - 24., Height: 18. }, 11.5, true, 0,
        if capturing { p.accent } else { p.ink });
}

fn draw_segment(g: &Painter, p: &Palette, segment: RectF, labels: &[&str], selected: usize, hover: Option<Action>, focus: Option<Action>, actions: &[Action]) {
    g.rounded(segment, 10., p.elevated, None);
    for slot in 0..labels.len() {
        let r = segment_rect(segment, slot);
        let active = slot == selected;
        shell::segment(g, p, r, active, hover == Some(actions[slot]), focus == Some(actions[slot]));
        g.text(labels[slot], r, 10.5, true, 1, if active { p.ink } else { p.secondary_ink });
    }
}

pub fn draw(g: &Painter, p: &Palette, form: &SettingsView, hover: Option<Action>, focus: Option<Action>) {
    g.use_panel_typography();
    g.rounded(rect(0.5, 0.5, (shell::WIDTH - 1) as f32, (shell::HEIGHT - 1) as f32), 21., p.background, Some(p.line));

    if hover == Some(Action::Back) { g.rounded(BACK, 7., p.hover, None); }
    if focus == Some(Action::Back) { g.rounded(BACK, 7., 0, Some(p.focus)); }
    g.stroke(&[point(22., 22.), point(16., 22.)], 1.5, p.ink);
    g.stroke(&[point(16., 22.), point(19., 18.5)], 1.5, p.ink);
    g.stroke(&[point(16., 22.), point(19., 25.5)], 1.5, p.ink);
    g.text(tr("Настройки"), RectF { X: 48., Y: 9., Width: 160., Height: 26. }, 13., true, 0, p.ink);
    g.fill(RectF { X: 14., Y: 44., Width: shell::CONTENT, Height: 1. }, p.line);

    g.text(tr("ГОРЯЧИЕ КЛАВИШИ"), RectF { X: 14., Y: 50., Width: shell::CONTENT, Height: 14. }, 9., true, 0, p.secondary_ink);
    draw_shortcut(g, p, CYCLE, tr("Переключение выхода"), &shortcut_label(form, true), form.capture,
        hover == Some(Action::Shortcut), focus == Some(Action::Shortcut));
    draw_shortcut(g, p, MUTE, tr("Вкл./выкл. звук"), &shortcut_label(form, false), form.capture_mute,
        hover == Some(Action::MuteShortcut), focus == Some(Action::MuteShortcut));

    g.text(tr("ТЕМА ОФОРМЛЕНИЯ"), RectF { X: 14., Y: 164., Width: shell::CONTENT, Height: 14. }, 9., true, 0, p.secondary_ink);
    let theme_labels = [tr("Светлая"), tr("Тёмная"), tr("Система")];
    let theme_actions = [Action::Theme(0), Action::Theme(1), Action::Theme(2)];
    let theme_selected = MODES.iter().position(|mode| *mode == form.theme).unwrap_or(2);
    draw_segment(g, p, THEME, &theme_labels, theme_selected, hover, focus, &theme_actions);

    g.text(tr("ЯЗЫК ИНТЕРФЕЙСА"), RectF { X: 14., Y: 218., Width: shell::CONTENT, Height: 14. }, 9., true, 0, p.secondary_ink);
    let language_labels = [tr("Авто"), tr("Русский"), "English"];
    let language_actions = [Action::Language(Language::System), Action::Language(Language::Russian), Action::Language(Language::English)];
    let language_selected = match form.language { Language::System => 0, Language::Russian => 1, Language::English => 2 };
    draw_segment(g, p, LANGUAGE, &language_labels, language_selected, hover, focus, &language_actions);

    for (r, action, enabled, label) in [
        (STARTUP, Action::Startup, form.startup, tr("Запускать вместе с Windows")),
        (TRAY_HOVER, Action::TrayHover, form.tray_hover, tr("Подсказка при наведении в трее")),
    ] {
        let x = r.X + r.Width - 44.;
        g.rounded(r, 10., if hover == Some(action) { p.hover } else { p.surface },
            Some(if focus == Some(action) { p.focus } else { p.card_edge }));
        g.rounded(rect(x, r.Y + 4., 36., 20.), 10., if enabled { p.success } else { p.volume_track }, None);
        g.circle(rect(x + if enabled { 18. } else { 2. }, r.Y + 6., 16., 16.), p.thumb);
        g.text(label, rect(r.X + 12., r.Y, r.Width - 64., r.Height), 11.5, true, 0, p.ink);
    }

    if !form.feedback.is_empty() {
        g.text(tr(form.feedback), RectF { X: 14., Y: 345., Width: shell::CONTENT, Height: 24. }, 11., false, 0, if form.feedback == "Изменения сохранены" { p.success } else { p.secondary_ink });
    }
}
