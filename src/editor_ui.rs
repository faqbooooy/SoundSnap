use alloc::{format, string::ToString, vec::Vec};
use windows_sys::Win32::Graphics::GdiPlus::RectF;
use crate::{gfx::{rect, Painter, WHITE}, locale::tr, palette::Palette, profile_ui::{EditorMenu, EditorTab, View}, shell, ui::{Action, draw_output_icon}};

const BACK: RectF = RectF { X: 14., Y: 9., Width: 26., Height: 26. };
const DELETE: RectF = RectF { X: 316., Y: 9., Width: 54., Height: 26. };
const NAME: RectF = RectF { X: 14., Y: 52., Width: shell::CONTENT, Height: 32. };
const TAB_Y: f32 = 92.;
const TAB_W: f32 = shell::CONTENT / 3.;
const TAB_H: f32 = 28.;
const CONTENT: f32 = 130.;
const PREVIEW: RectF = RectF { X: 14., Y: 338., Width: 175., Height: 32. };
const SAVE: RectF = RectF { X: 195., Y: 338., Width: 175., Height: 32. };
pub const TRACK_LEFT: f32 = 23.;
pub const TRACK_WIDTH: f32 = shell::CONTENT - 120.;

fn tab_rect(tab: EditorTab) -> RectF {
    let slot = match tab { EditorTab::Sound => 0., EditorTab::Apps => 1., EditorTab::Trigger => 2. };
    RectF { X: 14. + slot * TAB_W, Y: TAB_Y, Width: TAB_W, Height: TAB_H }
}

fn menu_rect(v: &View) -> Option<(RectF, bool)> {
    let menu = v.editor_menu?;
    let count = if v.editor_menu == Some(EditorMenu::Fallback) {
        (v.outputs.len() + 1).min(6)
    } else {
        v.outputs.len().min(6)
    }.max(1) as f32;
    let height = count * 30. + 8.;
    let y = match menu {
        EditorMenu::Primary => 174.,
        EditorMenu::Fallback => (266. - height - 4.).max(46.),
    };
    Some((RectF { X: 14., Y: y, Width: shell::CONTENT, Height: height }, menu == EditorMenu::Fallback))
}

fn menu_item(menu: RectF, slot: usize) -> RectF {
    RectF { X: menu.X + 4., Y: menu.Y + 4. + slot as f32 * 30., Width: menu.Width - 8., Height: 28. }
}

const CONTINUE: RectF = RectF { X: 14., Y: 150., Width: shell::CONTENT, Height: 36. };
const DISCARD: RectF = RectF { X: 14., Y: 202., Width: 175., Height: 36. };
const COMMIT: RectF = RectF { X: 195., Y: 202., Width: 175., Height: 36. };
pub fn controls(v: &View) -> Vec<(Action, RectF)> {
    if v.confirm_exit {
        return alloc::vec![(Action::KeepEditing,CONTINUE),(Action::DiscardDraft,DISCARD),(Action::ProfileSave,COMMIT)];
    }
    let mut controls = Vec::new();
    controls.push((Action::ProfileBack, BACK));
    if v.confirm_delete {
        controls.push((Action::ProfileCancelDelete, PREVIEW));
        controls.push((Action::ProfileDelete, SAVE));
        return controls;
    }
    if v.editing_existing {
        controls.push((Action::ProfileDelete, DELETE));
    }
    controls.push((Action::ProfileName, NAME));
    for tab in [EditorTab::Sound, EditorTab::Apps, EditorTab::Trigger] {
        controls.push((Action::EditorTab(tab), tab_rect(tab)));
    }
    if let (Some(_menu), Some((menu, fallback))) = (v.editor_menu, menu_rect(v)) {
        let count = if fallback { (v.outputs.len() + 1).min(6) } else { v.outputs.len().min(6) };
        for slot in 0..count {
            let action = if fallback && slot == 0 {
                Action::ProfileMuteFallback
            } else {
                Action::ProfileOutputPick(v.menu_index(slot, fallback))
            };
            controls.push((action, menu_item(menu, slot)));
        }
        controls.push((Action::EditorMenuClose, RectF { X: 0., Y: 44., Width: shell::WIDTH as f32, Height: (shell::HEIGHT - 44) as f32 }));
        return controls;
    }
    match v.editor_tab {
        EditorTab::Sound => {
            controls.push((Action::ProfileOutput, RectF { X: 14., Y: 140., Width: shell::CONTENT, Height: 30. }));
            controls.push((Action::ProfileMaster, RectF { X: 17., Y: 190., Width: 248., Height: 26. }));
            controls.push((Action::ProfileMasterMute, RectF { X: 310., Y: 188., Width: 34., Height: 30. }));
            controls.push((Action::ProfilePrimaryCap, RectF { X: 17., Y: 230., Width: 248., Height: 26. }));
            controls.push((Action::ProfileFallback, RectF { X: 14., Y: 268., Width: shell::CONTENT, Height: 28. }));
            controls.push((Action::ProfileReconnect, RectF { X: 14., Y: 302., Width: shell::CONTENT, Height: 24. }));
        }
        EditorTab::Apps => {
            if let Some(draft) = v.draft {
                for (offset, _) in draft.apps.iter().skip(v.start).take(4).enumerate() {
                    let index = v.start + offset;
                    let y = CONTENT + offset as f32 * 44.;
                    controls.push((Action::AppVolume(index), RectF { X: 17., Y: y + 15., Width: 248., Height: 26. }));
                    controls.push((Action::AppMute(index), RectF { X: 310., Y: y + 8., Width: 24., Height: 24. }));
                    controls.push((Action::AppForget(index), RectF { X: 340., Y: y + 8., Width: 22., Height: 24. }));
                }
            }
            controls.push((Action::ProfileImportApps, RectF { X: 14., Y: 306., Width: shell::CONTENT, Height: 24. }));
        }
        EditorTab::Trigger => {
            controls.push((Action::ProfileShortcut, RectF { X: 14., Y: 140., Width: shell::CONTENT, Height: 30. }));
            controls.push((Action::ProfileTrigger, RectF { X: 14., Y: 188., Width: if v.draft.is_some_and(|d| d.automation.trigger.is_some()) {280.} else {shell::CONTENT}, Height: 30. }));
            if v.draft.is_some_and(|d| d.automation.trigger.is_some()) {
                controls.push((Action::ProfileTriggerClear, RectF { X: 302., Y: 188., Width: 68., Height: 30. }));
            }
            controls.push((Action::ProfileRequireOutput, RectF { X: 14., Y: 230., Width: shell::CONTENT, Height: 24. }));
            controls.push((Action::ProfileAutoReturn, RectF { X: 14., Y: 260., Width: shell::CONTENT, Height: 24. }));
            controls.push((Action::ProfilePriority(-1), RectF { X: 302., Y: 294., Width: 26., Height: 26. }));
            controls.push((Action::ProfilePriority(1), RectF { X: 344., Y: 294., Width: 26., Height: 26. }));
        }
    }
    controls.push((Action::ProfilePreview, PREVIEW));
    controls.push((Action::ProfileSave, SAVE));
    controls
}

fn draw_track(g: &Painter, p: &Palette, y: f32, value: i32, muted: bool, focus: Option<Action>) {
    let fill = TRACK_WIDTH * value.clamp(0, 100) as f32 / 100.;
    let accent = if muted { p.secondary_ink } else { p.accent };
    g.rounded(RectF { X: TRACK_LEFT, Y: y - 2., Width: TRACK_WIDTH, Height: 4. }, 2., p.volume_track, None);
    if fill > 0. { g.rounded(RectF { X: TRACK_LEFT, Y: y - 2., Width: fill, Height: 4. }, fill.min(4.) / 2., accent, None); }
    g.rounded(RectF { X: TRACK_LEFT + fill - 6., Y: y - 6., Width: 12., Height: 12. }, 6., p.thumb, Some(accent));
    if focus == Some(Action::ProfileMaster) || focus == Some(Action::ProfilePrimaryCap) {
        g.rounded(RectF { X: TRACK_LEFT - 5., Y: y - 10., Width: TRACK_WIDTH + 10., Height: 20. }, 6., 0, Some(p.focus));
    }
}

fn label(g: &Painter, p: &Palette, text: &str, y: f32) {
    g.text(text, RectF { X: 14., Y: y, Width: shell::CONTENT, Height: 14. }, 9.5, true, 0, p.secondary_ink);
}

fn button(g: &Painter, p: &Palette, r: RectF, text: &str, primary: bool, hover: bool, focus: bool) {
    let fill = if primary { if hover { p.save_hover } else { p.save } }
        else if hover { p.hover } else { p.surface };
    g.rounded(r, 8., fill, if primary { None } else { Some(p.line) });
    if focus { g.rounded(r, 8., 0, Some(p.focus)); }
    g.text(text, r, 10.5, true, 1, p.ink);
}

fn toggle(g: &Painter, p: &Palette, r: RectF, text: &str, value: bool, hover: bool, focus: bool) {
    if hover { g.rounded(r, 7., p.hover, None); }
    g.rounded(RectF { X: r.X + 1., Y: r.Y + 3., Width: 18., Height: 18. }, 4.,
        if value { p.primary } else { p.surface }, Some(if value { p.primary } else { p.secondary_ink }));
    if value { g.text("✓", RectF { X: r.X + 1., Y: r.Y + 3., Width: 18., Height: 18. }, 11., true, 1, WHITE); }
    g.text(text, RectF { X: r.X + 26., Y: r.Y, Width: r.Width - 28., Height: r.Height }, 10.5, false, 0, p.ink);
    if focus { g.rounded(r, 7., 0, Some(p.focus)); }
}

pub fn height(v: &View) -> i32 {
    if v.confirm_exit { return 254; }
    if !v.confirm_delete && !v.typing && !v.error.is_empty() { shell::HEIGHT + 36 } else { shell::HEIGHT }
}
pub fn draw(g: &Painter, p: &Palette, v: &View, hover: Option<Action>, focus: Option<Action>) {
    g.use_panel_typography();
    g.rounded(rect(0.5, 0.5, (shell::WIDTH - 1) as f32, (height(v) - 1) as f32), 21., p.background, Some(p.line));

    if v.confirm_exit {
        g.text(tr("Сохранить изменения?"),RectF { X: 14., Y: 44., Width: shell::CONTENT, Height: 30. },16.,true,1,p.ink);
        if let Some(d) = v.draft {
            g.text(&d.name, RectF { X: 14., Y: 80., Width: shell::CONTENT, Height: 26. },13.,false,1,p.secondary_ink);
        }
        for (action,area,text) in [(Action::KeepEditing,CONTINUE,tr("Продолжить")),
            (Action::DiscardDraft,DISCARD,tr("Не сохранять")), (Action::ProfileSave,COMMIT,tr("Сохранить"))] {
            button(g,p,area,text,action==Action::ProfileSave,hover==Some(action),focus==Some(action));
        }
        return;
    }
    if hover == Some(Action::ProfileBack) { g.rounded(BACK, 7., p.hover, None); }
    if focus == Some(Action::ProfileBack) { g.rounded(BACK, 7., 0, Some(p.focus)); }
    g.stroke(&[crate::gfx::point(22., 22.), crate::gfx::point(16., 22.)], 1.5, p.ink);
    g.stroke(&[crate::gfx::point(16., 22.), crate::gfx::point(19., 18.5)], 1.5, p.ink);
    g.stroke(&[crate::gfx::point(16., 22.), crate::gfx::point(19., 25.5)], 1.5, p.ink);
    let title = if v.preview_active && !v.confirm_delete { tr("Идёт проверка") } else if v.confirm_delete { tr("Удалить профиль?") } else { tr("Профиль") };
    g.text(title, RectF { X: 48., Y: 9., Width: 210., Height: 26. }, 13., true, 0, p.ink);
    if !v.confirm_delete && v.editing_existing {
        if hover == Some(Action::ProfileDelete) { g.rounded(DELETE, 6., p.hover, None); }
        if focus == Some(Action::ProfileDelete) { g.rounded(DELETE, 6., 0, Some(p.focus)); }
        g.text(tr("Удалить"), DELETE, 10., true, 1, p.danger);
    }
    g.fill(RectF { X: 14., Y: 44., Width: shell::CONTENT, Height: 1. }, p.line);

    if v.confirm_delete {
        if let Some(profile) = v.edit_index.and_then(|index| v.list.get(index)) {
            g.text(&profile.name, RectF { X: 14., Y: 120., Width: shell::CONTENT, Height: 22. }, 13., true, 0, p.ink);
        }
        let message = if v.error.is_empty() { tr("Профиль исчезнет из списка.") } else { v.error };
        g.text(message, RectF { X: 14., Y: 150., Width: shell::CONTENT, Height: 34. }, 11.5, false, 0, p.secondary_ink);
        button(g, p, PREVIEW, tr("Отмена"), false, hover == Some(Action::ProfileCancelDelete), focus == Some(Action::ProfileCancelDelete));
        let hot = hover == Some(Action::ProfileDelete) || focus == Some(Action::ProfileDelete);
        g.rounded(SAVE, 8., p.danger, None);
        if hot { g.rounded(SAVE, 8., 0, Some(p.focus)); }
        g.text(tr("Удалить"), SAVE, 10.5, true, 1, WHITE);
        return;
    }

    let Some(draft) = v.draft else { return; };
    let name_active = v.typing && v.page == crate::profile_ui::Page::Edit;
    g.rounded(NAME, 8., if name_active { p.surface } else { p.elevated },
        Some(if name_active || focus == Some(Action::ProfileName) { p.focus } else { p.line }));
    let name_text = if name_active && !v.select_text { format!("{}│", draft.name) } else { draft.name.clone() };
    if name_active && v.select_text && !draft.name.is_empty() {
        g.rounded(RectF { X: NAME.X + 6., Y: NAME.Y + 5., Width: NAME.Width - 12., Height: NAME.Height - 10. }, 4.,
            (p.accent & 0x00FFFFFF) | 0x33000000, None);
    }
    g.text(&name_text, RectF { X: NAME.X + 10., Y: NAME.Y, Width: NAME.Width - 20., Height: NAME.Height },
        12., false, 0, p.ink);

    g.rounded(RectF { X: 14., Y: TAB_Y, Width: 356., Height: TAB_H }, 10., p.elevated, None);
    for tab in [EditorTab::Sound, EditorTab::Apps, EditorTab::Trigger] {
        let r = tab_rect(tab);
        let active = v.editor_tab == tab;
        let action = Action::EditorTab(tab);
        shell::segment(g, p, r, active, hover == Some(action), focus == Some(action));
        g.text(match tab { EditorTab::Sound => tr("Звук"), EditorTab::Apps => tr("Приложения"), EditorTab::Trigger => tr("Автоматизация") },
            r, 10.5, true, 1, if active { p.ink } else { p.secondary_ink });
    }

    match v.editor_tab {
        EditorTab::Sound => {
            label(g, p, tr("Основное устройство"), 126.);
            g.rounded(RectF { X: 14., Y: 140., Width: shell::CONTENT, Height: 30. }, 7., if hover == Some(Action::ProfileOutput) { p.hover } else { p.elevated }, None);
            if focus == Some(Action::ProfileOutput) { g.rounded(RectF { X: 14., Y: 140., Width: shell::CONTENT, Height: 30. }, 7., 0, Some(p.focus)); }
            draw_output_icon(g, &draft.output.name, 22., 147., 0.7, p.accent);
            g.text(crate::ui::short_name(&draft.output.name), RectF { X: 48., Y: 140., Width: 290., Height: 30. }, 11., true, 0, p.ink);
            g.text("▾", RectF { X: 344., Y: 140., Width: 18., Height: 30. }, 10., true, 1, p.secondary_ink);

            label(g, p, tr("Громкость профиля"), 176.);
            draw_track(g, p, 202., draft.volume.level, draft.volume.muted,
                focus.filter(|action| *action == Action::ProfileMaster));
            g.text(&format!("{}%", draft.volume.level), RectF { X: 266., Y: 192., Width: 38., Height: 20. }, 10.5, true, 2, p.ink);
            let muted = draft.volume.muted;
            g.rounded(RectF { X: 310., Y: 188., Width: 34., Height: 30. }, 7.,
                if hover == Some(Action::ProfileMasterMute) { p.hover } else if muted { p.active_fill } else { p.elevated }, None);
            if focus == Some(Action::ProfileMasterMute) { g.rounded(RectF { X: 310., Y: 188., Width: 34., Height: 30. }, 7., 0, Some(p.focus)); }
            g.speaker(317., 195., 0.65, if muted { p.accent } else { p.ink }, muted, false);

            label(g, p, tr("Максимальная громкость"), 220.);
            draw_track(g, p, 246., draft.primary_cap.into(), false,
                focus.filter(|action| *action == Action::ProfilePrimaryCap));
            g.text(&format!("{}%", draft.primary_cap), RectF { X: 266., Y: 236., Width: 38., Height: 20. }, 10.5, true, 2, p.ink);

            label(g, p, tr("Если устройство отключится"), 256.);
            let fallback = draft.fallback.as_ref().map_or(tr("Выключить звук"), |output| output.name.as_str());
            g.rounded(RectF { X: 14., Y: 268., Width: shell::CONTENT, Height: 28. }, 7.,
                if hover == Some(Action::ProfileFallback) { p.hover } else { p.elevated }, None);
            if focus == Some(Action::ProfileFallback) { g.rounded(RectF { X: 14., Y: 268., Width: shell::CONTENT, Height: 28. }, 7., 0, Some(p.focus)); }
            if let Some(output) = &draft.fallback { draw_output_icon(g, &output.name, 20., 274., 0.6, p.accent); }
            g.text(crate::ui::short_name(fallback), RectF { X: if draft.fallback.is_some() { 42. } else { 22. }, Y: 268., Width: 294., Height: 28. },
                10.5, draft.fallback.is_some(), 0, p.ink);
            g.text("▾", RectF { X: 344., Y: 268., Width: 18., Height: 28. }, 10., true, 1, p.secondary_ink);
            toggle(g, p, RectF { X: 14., Y: 302., Width: shell::CONTENT, Height: 24. }, tr("Вернуться к основному устройству"),
                draft.reconnect, hover == Some(Action::ProfileReconnect), focus == Some(Action::ProfileReconnect));
        }
        EditorTab::Apps => {
            if draft.apps.is_empty() {
                g.text(tr("Добавьте приложения в профиль."), RectF { X: 14., Y: 150., Width: shell::CONTENT, Height: 34. }, 11.5, false, 1, p.secondary_ink);
            } else {
                if draft.apps.len() > 4 {
                    let height = 4. * 44.;
                    let thumb = (height * 4. / draft.apps.len() as f32).max(14.);
                    let y = CONTENT + (height - thumb) * v.start as f32 / (draft.apps.len() - 4) as f32;
                    g.rounded(RectF { X: shell::WIDTH as f32 - 7., Y: y, Width: 3., Height: thumb }, 1.5, p.secondary_ink, None);
                }
                for (offset, app) in draft.apps.iter().skip(v.start).take(4).enumerate() {
                    let index = v.start + offset;
                    let y = CONTENT + offset as f32 * 44.;
                    if matches!(focus, Some(Action::AppVolume(i) | Action::AppMute(i) | Action::AppForget(i)) if i == index) {
                        g.rounded(RectF { X: 10., Y: y - 2., Width: 364., Height: 42. }, 8., 0, Some(p.focus));
                    }
                    g.text(app.display_name(), RectF { X: 14., Y: y, Width: 290., Height: 18. }, 11.5, true, 0, p.ink);
                    let muted = app.volume.muted;
                    g.rounded(RectF { X: 310., Y: y + 8., Width: 24., Height: 24. }, 6.,
                        if hover == Some(Action::AppMute(index)) { p.hover } else if muted { p.active_fill } else { 0 }, None);
                    g.speaker(314., y + 12., 0.6, if muted { p.accent } else { p.secondary_ink }, muted, false);
                    g.text("×", RectF { X: 340., Y: y + 8., Width: 22., Height: 24. }, 13., true, 1,
                        if hover == Some(Action::AppForget(index)) { p.danger } else { p.secondary_ink });
                    draw_track(g, p, y + 30., app.volume.level, muted, None);
                    g.text(&format!("{}%", app.volume.level), RectF { X: 266., Y: y + 20., Width: 38., Height: 18. }, 10., true, 2,
                        if muted { p.secondary_ink } else { p.ink });
                }
            }
            button(g, p, RectF { X: 14., Y: 306., Width: shell::CONTENT, Height: 24. }, tr("Добавить приложения"), false,
                hover == Some(Action::ProfileImportApps), focus == Some(Action::ProfileImportApps));
        }
        EditorTab::Trigger => {
            label(g, p, tr("Горячая клавиша"), 126.);
            let shortcut = draft.shortcut.map_or_else(|| tr("Не назначена").into(), |shortcut| shortcut.labels().join(" + "));
            g.rounded(RectF { X: 14., Y: 140., Width: shell::CONTENT, Height: 30. }, 7.,
                if hover == Some(Action::ProfileShortcut) { p.hover } else { p.elevated }, None);
            if focus == Some(Action::ProfileShortcut) { g.rounded(RectF { X: 14., Y: 140., Width: shell::CONTENT, Height: 30. }, 7., 0, Some(p.focus)); }
            g.text(&shortcut, RectF { X: 24., Y: 140., Width: 336., Height: 30. }, 11., false, 0,
                if v.capturing { p.accent } else { p.ink });

            label(g, p, tr("Когда запущено"), 174.);
            let trigger = draft.automation.trigger.as_ref().map_or(tr("Только вручную"), |trigger| trigger.name.as_str());
            g.rounded(RectF { X: 14., Y: 188., Width: if v.draft.is_some_and(|d| d.automation.trigger.is_some()) {280.} else {shell::CONTENT}, Height: 30. }, 7.,
                if hover == Some(Action::ProfileTrigger) { p.hover } else { p.elevated }, None);
            if focus == Some(Action::ProfileTrigger) { g.rounded(RectF { X: 14., Y: 188., Width: if v.draft.is_some_and(|d| d.automation.trigger.is_some()) {280.} else {shell::CONTENT}, Height: 30. }, 7., 0, Some(p.focus)); }
            let arrow_x = if draft.automation.trigger.is_some() { 270. } else { 345. };
            g.text("▾", RectF { X: arrow_x, Y: 188., Width: 18., Height: 30. }, 10., true, 1, p.secondary_ink);
            g.text(trigger, RectF { X: 24., Y: 188., Width: arrow_x - 28., Height: 30. }, 11., draft.automation.trigger.is_some(), 0, p.ink);
            if draft.automation.trigger.is_some() { button(g, p, RectF { X: 302., Y: 188., Width: 68., Height: 30. }, tr("Сброс"), false,
                hover == Some(Action::ProfileTriggerClear), focus == Some(Action::ProfileTriggerClear)); }

            toggle(g, p, RectF { X: 14., Y: 230., Width: shell::CONTENT, Height: 24. }, tr("Только если основное подключено"),
                draft.automation.require_output, hover == Some(Action::ProfileRequireOutput), focus == Some(Action::ProfileRequireOutput));
            toggle(g, p, RectF { X: 14., Y: 260., Width: shell::CONTENT, Height: 24. }, tr("Вернуть звук после закрытия"),
                draft.automation.restore, hover == Some(Action::ProfileAutoReturn), focus == Some(Action::ProfileAutoReturn));

            label(g, p, tr("Приоритет · большее число важнее"), 298.);
            g.text(&draft.automation.priority.to_string(), RectF { X: 266., Y: 294., Width: 30., Height: 26. }, 11., true, 1, p.ink);
            button(g, p, RectF { X: 302., Y: 294., Width: 26., Height: 26. }, "−", false,
                hover == Some(Action::ProfilePriority(-1)), focus == Some(Action::ProfilePriority(-1)));
            button(g, p, RectF { X: 344., Y: 294., Width: 26., Height: 26. }, "+", false,
                hover == Some(Action::ProfilePriority(1)), focus == Some(Action::ProfilePriority(1)));
        }
    }

    if !v.typing && !v.error.is_empty() {
        g.wrapped_text(v.error, RectF { X: 14., Y: 375., Width: shell::CONTENT, Height: 34. }, 11., p.ink);
    }
    button(g, p, PREVIEW, if v.preview_active {tr("Вернуть звук как было")} else {v.preview_label()}, false, hover == Some(Action::ProfilePreview), focus == Some(Action::ProfilePreview));
    button(g, p, SAVE, tr("Сохранить"), true, hover == Some(Action::ProfileSave), focus == Some(Action::ProfileSave));

    if let (Some(_menu), Some((menu, fallback))) = (v.editor_menu, menu_rect(v)) {
        g.fill(RectF { X: 14., Y: 44., Width: (shell::WIDTH - 28) as f32, Height: (shell::HEIGHT - 58) as f32 }, 0x33000000);
        g.rounded(menu, 10., p.surface, Some(p.line));
        shell::menu_scrollbar(g,p,menu,v.outputs.len()+usize::from(fallback),v.menu_start,fallback);
        let count = if fallback { (v.outputs.len() + 1).min(6) } else { v.outputs.len().min(6) };
        for slot in 0..count {
            let action = if fallback && slot == 0 {
                Action::ProfileMuteFallback
            } else {
                Action::ProfileOutputPick(v.menu_index(slot, fallback))
            };
            let r = menu_item(menu, slot);
            if hover == Some(action) { g.rounded(r, 7., p.hover, None); }
            if fallback && slot == 0 {
                let selected = draft.fallback.is_none();
                g.text(tr("Выключить звук"), RectF { X: r.X + 10., Y: r.Y, Width: r.Width - 36., Height: r.Height },
                    11., selected, 0, if selected { p.accent } else { p.ink });
                if selected { g.text("✓", RectF { X: r.X + r.Width - 24., Y: r.Y, Width: 18., Height: r.Height }, 11.5, true, 1, p.accent); }
            } else {
                let index = v.menu_index(slot, fallback);
                let output = &v.outputs[index];
                let selected = if fallback {
                    draft.fallback.as_ref().is_some_and(|fallback| fallback.id.eq_ignore_ascii_case(&output.id))
                } else {
                    draft.output.id.eq_ignore_ascii_case(&output.id)
                };
                draw_output_icon(g, &output.name, r.X + 8., r.Y + 7., 0.6, if selected { p.accent } else { p.ink });
                g.text(&output.name, RectF { X: r.X + 30., Y: r.Y, Width: r.Width - 58., Height: r.Height },
                    11., false, 0, if selected { p.accent } else { p.ink });
                if selected { g.text("✓", RectF { X: r.X + r.Width - 24., Y: r.Y, Width: 18., Height: r.Height }, 11.5, true, 1, p.accent); }
            }
        }
    }
}
