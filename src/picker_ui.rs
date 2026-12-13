use alloc::{format, vec::Vec};
use windows_sys::Win32::Graphics::GdiPlus::RectF;
use crate::{app_picker::{self, Choice}, gfx::{point, rect, Painter, WHITE}, locale::tr, palette::Palette, profile_ui::{Page, View}, shell, ui::Action};

const COPY: RectF = RectF { X: 14., Y: 292., Width: 316., Height: 26. };
const BACK: RectF = RectF { X: 14., Y: 9., Width: 26., Height: 26. };
const SEARCH: RectF = RectF { X: 14., Y: 52., Width: 286., Height: 30. };
const REFRESH: RectF = RectF { X: 306., Y: 52., Width: 24., Height: 30. };
const SOURCES: RectF = RectF { X: 14., Y: 90., Width: 316., Height: 30. };
const LIST_TOP: f32 = 128.;
const ROW_STEP: f32 = 40.;
const ROW_HEIGHT: f32 = 34.;
const FOOTER: RectF = RectF { X: 14., Y: 336., Width: 150., Height: 32. };
const FOOTER_RIGHT: RectF = RectF { X: 170., Y: 336., Width: 160., Height: 32. };

fn source_rect(slot: usize) -> RectF {
    RectF { X: SOURCES.X + slot as f32 * (SOURCES.Width + 8.) / 2., Y: SOURCES.Y,
        Width: (SOURCES.Width - 8.) / 2., Height: SOURCES.Height }
}

fn capacity(v: &View) -> usize { if v.page == Page::PickApps {4} else {5} }
fn rows(v: &View) -> usize { capacity(v).min(v.choices.len().saturating_sub(v.start)) }

fn choice_checked(v: &View, index: usize) -> bool {
    let key = match &v.choices[index] {
        Choice::Running(app) => Some(app.key.as_str()),
        Choice::Popular(slot) => v.resolved_popular.get(slot).map(|key| key.as_str()),
    };
    key.is_some_and(|key| {
        if v.page == Page::TriggerPicker {
            v.draft.and_then(|draft| draft.automation.trigger.as_ref())
                .is_some_and(|trigger| app_picker::same_application(&trigger.key, key))
        } else {
            v.draft.is_some_and(|draft| draft.apps.iter().any(|app| app_picker::same_application(&app.key, key)))
        }
    })
}

pub fn controls(v: &View) -> Vec<(Action, RectF)> {
    let mut controls = Vec::new();
    controls.push((Action::ProfileBack, BACK));
    controls.push((Action::ProfileQuery, SEARCH));
    if !v.show_popular { controls.push((Action::ProfileRefreshApps, REFRESH)); }
    controls.push((Action::ProfileAppSource(false), source_rect(0)));
    controls.push((Action::ProfileAppSource(true), source_rect(1)));
    for row in 0..rows(v) {
        let r = RectF { X: 14., Y: LIST_TOP + row as f32 * ROW_STEP, Width: 316., Height: ROW_HEIGHT };
        controls.push((Action::ProfileAppPick(v.start + row), r));
    }
    if v.page==Page::PickApps { controls.push((Action::ProfileCopyMixer,COPY)); }
    controls.push((Action::ProfileBrowseExe, FOOTER));
    controls.push((if v.page == Page::TriggerPicker { Action::ProfileTriggerClear } else { Action::ProfileDone }, FOOTER_RIGHT));
    controls
}

pub fn draw(g: &Painter, p: &Palette, v: &View, hover: Option<Action>, focus: Option<Action>) {
    g.use_panel_typography();
    g.rounded(rect(0.5, 0.5, (shell::WIDTH - 1) as f32, (shell::HEIGHT - 1) as f32), 15., p.background, Some(p.line));

    if hover == Some(Action::ProfileBack) { g.rounded(BACK, 7., p.hover, None); }
    if focus == Some(Action::ProfileBack) { g.rounded(BACK, 7., 0, Some(p.focus)); }
    g.stroke(&[point(22., 22.), point(16., 22.)], 1.5, p.ink);
    g.stroke(&[point(16., 22.), point(19., 18.5)], 1.5, p.ink);
    g.stroke(&[point(16., 22.), point(19., 25.5)], 1.5, p.ink);
    g.text(if v.page == Page::TriggerPicker { tr("Приложение для профиля") } else { tr("Выбрать приложения") },
        RectF { X: 48., Y: 9., Width: 280., Height: 26. }, 13., true, 0, p.ink);
    g.fill(RectF { X: 14., Y: 44., Width: 316., Height: 1. }, p.line);

    g.rounded(SEARCH, 7., if hover == Some(Action::ProfileQuery) { p.hover } else { p.elevated }, None);
    if focus == Some(Action::ProfileQuery) { g.rounded(SEARCH, 7., 0, Some(p.focus)); }
    let text = if v.typing && !v.select_text { format!("{}│", v.query) }
        else if v.query.is_empty() { tr("Поиск приложения…").into() }
        else { v.query.into() };
    if v.typing && v.select_text && !v.query.is_empty() {
        g.rounded(RectF { X: SEARCH.X + 5., Y: SEARCH.Y + 4., Width: SEARCH.Width - 10., Height: SEARCH.Height - 8. }, 4.,
            (p.accent & 0x00FFFFFF) | 0x33000000, None);
    }
    g.text(&text, RectF { X: SEARCH.X + 8., Y: SEARCH.Y, Width: SEARCH.Width - 16., Height: SEARCH.Height },
        10.5, false, 0, if !v.typing && v.query.is_empty() { p.secondary_ink } else { p.ink });
    if !v.show_popular {
        g.rounded(REFRESH, 7., if hover == Some(Action::ProfileRefreshApps) { p.hover } else { p.elevated }, None);
        if focus == Some(Action::ProfileRefreshApps) { g.rounded(REFRESH, 7., 0, Some(p.focus)); }
        g.text("↻", REFRESH, 13., true, 1, p.secondary_ink);
    }

    g.rounded(SOURCES, 7., p.elevated, None);
    for (slot, popular) in [(0usize, false), (1usize, true)] {
        let r = source_rect(slot);
        let active = v.show_popular == popular;
        let action = Action::ProfileAppSource(popular);
        if active { g.rounded(RectF { X: r.X + 1., Y: r.Y + 1., Width: r.Width - 2., Height: r.Height - 2. }, 6., p.surface, Some(p.line)); }
        else if hover == Some(action) { g.rounded(RectF { X: r.X + 1., Y: r.Y + 1., Width: r.Width - 2., Height: r.Height - 2. }, 6., p.hover, None); }
        if focus == Some(action) { g.rounded(r, 7., 0, Some(p.focus)); }
        g.text(if popular { tr("Популярные") } else { tr("Запущенные") }, r, 10.5, true, 1,
            if active { p.ink } else { p.secondary_ink });
    }

    if v.choices.is_empty() {
        let message = if !v.query.trim().is_empty() { tr("Ничего не найдено") }
            else { tr("Запустите приложение или укажите его файл .exe.") };
        g.text(message, RectF { X: 14., Y: 170., Width: 316., Height: 34. }, 11.5, false, 1, p.secondary_ink);
    } else {
        for row in 0..rows(v) {
            let index = v.start + row;
            let choice = &v.choices[index];
            let r = RectF { X: 14., Y: LIST_TOP + row as f32 * ROW_STEP, Width: 316., Height: ROW_HEIGHT };
            let action = Action::ProfileAppPick(index);
            if hover == Some(action) { g.rounded(r, 7., p.hover, None); }
            if focus == Some(action) { g.rounded(r, 7., 0, Some(p.focus)); }
            let checked = choice_checked(v, index);
            if checked { g.rounded(r, 7., p.active_fill, None); }
            g.text(choice.name(), RectF { X: r.X + 10., Y: r.Y, Width: r.Width - 50., Height: r.Height }, 11.5, checked, 0, p.ink);
            let box_rect = RectF { X: r.X + r.Width - 27., Y: r.Y + 8., Width: 18., Height: 18. };
            if v.page != Page::TriggerPicker { g.rounded(box_rect, 4., if checked { p.primary } else { p.surface }, Some(if checked { p.primary } else { p.secondary_ink })); }
            if checked { g.text("✓", box_rect, 12., true, 1, if v.page==Page::TriggerPicker {p.accent} else {WHITE}); }
        }
        if v.choices.len() > capacity(v) {
            let height = capacity(v) as f32 * ROW_STEP - 6.;
            let thumb = (height * capacity(v) as f32 / v.choices.len() as f32).max(14.);
            let y = LIST_TOP + (height - thumb) * v.start as f32 / (v.choices.len() - capacity(v)) as f32;
            g.rounded(RectF { X: shell::WIDTH as f32 - 7., Y: y, Width: 3., Height: thumb }, 1.5, p.secondary_ink, None);
        }
    }

    if !v.error.is_empty() {
        g.text(v.error, RectF { X: 14., Y: 322., Width: 316., Height: 12. }, 9., false, 0, p.danger);
    }
    if v.page==Page::PickApps {
        let copy = Action::ProfileCopyMixer;
        g.rounded(COPY,7.,if hover==Some(copy) {p.hover} else {p.surface},(focus==Some(copy)).then_some(p.focus));
        g.text(tr("Скопировать из микшера"),COPY,11.,true,1,p.accent);
    }
    let browse = Action::ProfileBrowseExe;
    g.rounded(FOOTER, 8., if hover == Some(browse) { p.hover } else { p.surface }, Some(p.line));
    if focus == Some(browse) { g.rounded(FOOTER, 8., 0, Some(p.focus)); }
    g.text(tr("Обзор…"), FOOTER, 10.5, true, 1, p.ink);
    let right = if v.page == Page::TriggerPicker { Action::ProfileTriggerClear } else { Action::ProfileDone };
    g.rounded(FOOTER_RIGHT, 8., if hover == Some(right) { p.save_hover } else { p.save }, None);
    if focus == Some(right) { g.rounded(FOOTER_RIGHT, 8., 0, Some(p.focus)); }
    let done = format!("{} · {}",tr("Готово"),v.draft.map_or(0,|d| d.apps.len()));
    g.text(if v.page == Page::TriggerPicker { tr("Только вручную") } else { &done },
        FOOTER_RIGHT, 10.5, true, 1, WHITE);
}
