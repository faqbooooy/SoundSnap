use alloc::{format, string::{String, ToString}, vec::Vec};
use windows_sys::Win32::Graphics::GdiPlus::RectF;
use crate::{gfx::{rect, Painter, WHITE}, locale::tr, palette::Palette, profile_ui::{MixerItem, MixerMenu, View}, shell, ui::{Action, draw_output_icon}};

const SELECTOR: RectF = RectF { X: 14., Y: 52., Width: 316., Height: 32. };
const SWAP: RectF = RectF { X: 338., Y: 52., Width: 32., Height: 32. };
const SEARCH: RectF = RectF { X: 14., Y: 92., Width: 142., Height: 30. };
const SEGMENT: RectF = RectF { X: 162., Y: 92., Width: 170., Height: 30. };
const REFRESH: RectF = RectF { X: 342., Y: 92., Width: 28., Height: 30. };
const LIST_TOP: f32 = 128.;
const LIST_BOTTOM: f32 = 320.;
const FOOTER: RectF = RectF { X: 14., Y: 330., Width: shell::CONTENT, Height: 32. };
const GAP: f32 = 6.;

#[derive(Clone, Copy)]
struct Slot { index: usize, rect: RectF }

pub fn track(child: bool) -> (f32, f32) {
    let indent = if child { 20. } else { 0. };
    (24. + indent, shell::CONTENT - 58. - indent)
}

fn card_height(item: &MixerItem) -> f32 { if item.is_child { 40. } else { 56. } }

fn badge_rect(item: &MixerItem, mute_x: f32, top: f32) -> Option<RectF> {
    (!item.is_child && item.count > 1).then(|| {
        let x = if item.can_route { mute_x - 136. } else { mute_x - 32. };
        RectF { X: x, Y: top, Width: 28., Height: 22. }
    })
}

fn pill_rect(item: &MixerItem, mute_x: f32, top: f32) -> Option<RectF> {
    (!item.is_child && item.can_route).then(|| RectF { X: mute_x - 104., Y: top, Width: 100., Height: 22. })
}

fn name_right(item: &MixerItem, mute_x: f32) -> f32 {
    let mut right = mute_x - 6.;
    if item.can_route { right -= 106.; }
    if let Some(badge) = badge_rect(item, mute_x, 0.) { right = right.min(badge.X - 6.); }
    right
}

fn slots(v: &View) -> Vec<Slot> {
    let mut slots = Vec::new();
    let mut y = LIST_TOP;
    let mut index = v.start;
    while index < v.mixer_items.len() {
        let item = &v.mixer_items[index];
        let height = card_height(item);
        if y + height > LIST_BOTTOM + 0.5 { break; }
        let x = if item.is_child { 34. } else { 14. };
        let width = if item.is_child { shell::CONTENT - 20. } else { shell::CONTENT };
        slots.push(Slot { index, rect: RectF { X: x, Y: y, Width: width, Height: height } });
        y += height + GAP;
        index += 1;
    }
    slots
}

fn slot_for(v: &View, index: usize) -> Option<RectF> {
    slots(v).into_iter().find(|slot| slot.index == index).map(|slot| slot.rect)
}

fn menu_rect(v: &View) -> Option<(RectF, bool)> {
    match v.mixer_menu? {
        MixerMenu::Outputs => {
            let count = v.mixer_outputs.len().min(6).max(1) as f32;
            Some((RectF { X: 14., Y: 88., Width: shell::CONTENT, Height: count * 30. + 8. }, false))
        }
        MixerMenu::Routing(index) => {
            let card = slot_for(v, index)?;
            let count = (v.mixer_outputs.len() + 1).min(6).max(1) as f32;
            let height = count * 30. + 8.;
            let mut y = card.Y + 30.;
            if y + height > LIST_BOTTOM + 2. { y = (card.Y - height - 4.).max(88.); }
            Some((RectF { X: 14., Y: y, Width: shell::CONTENT, Height: height }, true))
        }
    }
}

fn menu_item_rect(menu: RectF, slot: usize) -> RectF {
    RectF { X: menu.X + 4., Y: menu.Y + 4. + slot as f32 * 30., Width: menu.Width - 8., Height: 28. }
}

fn menu_items(v: &View, routing: bool) -> usize {
    if routing { (v.mixer_outputs.len() + 1).min(6) } else { v.mixer_outputs.len().min(6) }
}

const EMPTY_ACTION: RectF = RectF { X: 102., Y: 196., Width: 180., Height: 32. };
fn filter_rect(slot: usize) -> RectF {
    if slot == 0 { rect(SEGMENT.X, SEGMENT.Y, 90., SEGMENT.Height) }
    else { rect(SEGMENT.X + 90., SEGMENT.Y, SEGMENT.Width - 90., SEGMENT.Height) }
}
fn empty_action(v: &View) -> Option<Action> {
    if !v.mixer_items.is_empty() || v.mixer_loading { return None; }
    if v.mixer_unavailable { return Some(Action::MixerRefresh); }
    (v.mixer_active_only || !v.mixer_query.is_empty()).then_some(Action::ClearFilters)
}
pub fn controls(v: &View) -> Vec<(Action, RectF)> {
    let mut controls: Vec<_> = shell::controls(Some(shell::Tab::Mixer)).into();
    if let (Some(_menu), Some((rect, routing))) = (v.mixer_menu, menu_rect(v)) {
        let count = menu_items(v, routing);
        for slot in 0..count {
            let action = if routing && slot == 0 {
                Action::AppOutputDefault
            } else {
                let index = v.menu_index(slot, routing);
                if routing { Action::AppOutputPick(index) } else { Action::MixerOutputPick(index) }
            };
            controls.push((action, menu_item_rect(rect, slot)));
        }
        controls.push((Action::MixerMenuClose, RectF { X: 0., Y: 44., Width: shell::WIDTH as f32, Height: (shell::HEIGHT - 44) as f32 }));
        return controls;
    }
    controls.push((Action::MixerOutputs, SELECTOR));
    controls.push((Action::MixerSwitchNext, SWAP));
    controls.push((Action::MixerQuery, SEARCH));
    controls.push((Action::MixerActiveOnly, filter_rect(0)));
    controls.push((Action::MixerShowAll, filter_rect(1)));
    if let Some(action) = empty_action(v) { controls.push((action, EMPTY_ACTION)); }
    if empty_action(v) != Some(Action::MixerRefresh) { controls.push((Action::MixerRefresh, REFRESH)); }
    for slot in slots(v) {
        let item = &v.mixer_items[slot.index];
        let action = Action::AppVolume(slot.index);
        let volume = if item.is_child {
            RectF { X: slot.rect.X + 8., Y: slot.rect.Y + 18., Width: slot.rect.Width - 58., Height: 18. }
        } else {
            RectF { X: slot.rect.X + 4., Y: slot.rect.Y + 27., Width: slot.rect.Width - 48., Height: 28. }
        };
        controls.push((action, volume));
        controls.push((Action::AppMute(slot.index), RectF { X: slot.rect.X + slot.rect.Width - 32., Y: slot.rect.Y + 4., Width: 24., Height: 22. }));
        if !item.is_child {
            let mute_x = slot.rect.X + slot.rect.Width - 32.;
            if let Some(badge) = badge_rect(item, mute_x, slot.rect.Y + 4.) {
                controls.push((Action::AppToggleGroup(slot.index), badge));
            }
            if let Some(pill) = pill_rect(item, mute_x, slot.rect.Y + 4.) {
                controls.push((Action::AppOutput(slot.index), pill));
            }
        }
    }
    if v.mixer_saving {
        controls.push((Action::MixerSaveQuery, RectF { X: FOOTER.X, Y: FOOTER.Y, Width: 224., Height: FOOTER.Height }));
        controls.push((Action::MixerSaveConfirm, RectF { X: 244., Y: FOOTER.Y, Width: 86., Height: FOOTER.Height }));
        controls.push((Action::MixerSaveCancel, RectF { X: 334., Y: FOOTER.Y, Width: 36., Height: FOOTER.Height }));
    } else {
        controls.push((Action::MixerSaveProfile, FOOTER));
    }
    controls
}

fn draw_menu(g: &Painter, p: &Palette, v: &View, hover: Option<Action>, focus: Option<Action>) {
    let Some((menu, routing)) = menu_rect(v) else { return; };
    g.fill(RectF { X: 14., Y: 44., Width: (shell::WIDTH - 28) as f32, Height: (shell::HEIGHT - 58) as f32 }, 0x33000000);
    g.rounded(menu, 10., p.surface, Some(p.line));
    shell::menu_scrollbar(g,p,menu,v.mixer_outputs.len()+usize::from(routing),v.menu_start,routing);
    let count = menu_items(v, routing);
    for slot in 0..count {
        let action = if routing && slot == 0 {
            Action::AppOutputDefault
        } else {
            let index = v.menu_index(slot, routing);
            if routing { Action::AppOutputPick(index) } else { Action::MixerOutputPick(index) }
        };
        let r = menu_item_rect(menu, slot);
        if hover == Some(action) { g.rounded(r, 7., p.hover, None); }
        if focus == Some(action) { g.rounded(r, 7., 0, Some(p.focus)); }
        let (name, selected, icon) = if routing && slot == 0 {
            (tr("По умолчанию").to_string(), v.routing_current.is_none(), false)
        } else {
            let index = v.menu_index(slot, routing);
            let device = &v.mixer_outputs[index];
            let selected = if routing {
                v.routing_current.is_some_and(|id| id.eq_ignore_ascii_case(&device.id))
            } else {
                device.selected
            };
            (device.name.clone(), selected, true)
        };
        if icon {
            draw_output_icon(g, &name, r.X + 7., r.Y + 7., 0.6, if selected { p.accent } else { p.ink });
        }
        g.text(&name, RectF { X: r.X + if icon { 28. } else { 10. }, Y: r.Y, Width: r.Width - 46., Height: r.Height },
            11., false, 0, if selected { p.accent } else { p.ink });
        if selected {
            g.text("✓", RectF { X: r.X + r.Width - 24., Y: r.Y, Width: 18., Height: r.Height }, 11.5, true, 1, p.accent);
        }
    }
}

pub fn draw(g: &Painter, p: &Palette, v: &View, hover: Option<Action>, focus: Option<Action>) {
    g.use_panel_typography();
    g.rounded(rect(0.5, 0.5, (shell::WIDTH - 1) as f32, (shell::HEIGHT - 1) as f32), 21., p.background, Some(p.line));
    shell::draw(g, p, Some(shell::Tab::Mixer), hover, focus);

    let selected = v.mixer_output.unwrap_or("—");
    g.rounded(SELECTOR, 8., if hover == Some(Action::MixerOutputs) { p.hover } else { p.surface }, Some(p.line));
    if hover == Some(Action::MixerOutputs) { g.rounded(SELECTOR, 8., p.hover, None); }
    if focus == Some(Action::MixerOutputs) { g.rounded(SELECTOR, 8., 0, Some(p.focus)); }
    draw_output_icon(g, selected, SELECTOR.X + 8., SELECTOR.Y + 7., 0.7, p.accent);
    g.text(crate::ui::short_name(selected), RectF { X: SELECTOR.X + 32., Y: SELECTOR.Y, Width: SELECTOR.Width - 56., Height: SELECTOR.Height },
        12., true, 0, p.ink);
    g.text("▾", RectF { X: SELECTOR.X + SELECTOR.Width - 22., Y: SELECTOR.Y, Width: 16., Height: SELECTOR.Height },
        11., true, 1, p.secondary_ink);
    g.rounded(SWAP, 8., if hover == Some(Action::MixerSwitchNext) { p.hover } else { p.surface }, Some(p.line));
    if focus == Some(Action::MixerSwitchNext) { g.rounded(SWAP, 8., 0, Some(p.focus)); }
    g.text("⇄", SWAP, 14., true, 1, p.accent);

    g.rounded(SEARCH, 7., if hover == Some(Action::MixerQuery) { p.hover } else { p.elevated }, None);
    if focus == Some(Action::MixerQuery) { g.rounded(SEARCH, 7., 0, Some(p.focus)); }
    let text = if v.typing && !v.mixer_saving && !v.select_text {
        format!("{}│", v.mixer_query)
    } else if v.mixer_query.is_empty() {
        tr("Поиск…").into()
    } else {
        v.mixer_query.into()
    };
    if v.typing && !v.mixer_saving && v.select_text && !v.mixer_query.is_empty() {
        g.rounded(RectF { X: SEARCH.X + 5., Y: SEARCH.Y + 4., Width: SEARCH.Width - 10., Height: SEARCH.Height - 8. }, 4.,
            (p.accent & 0x00FFFFFF) | 0x33000000, None);
    }
    g.text(&text, RectF { X: SEARCH.X + 8., Y: SEARCH.Y, Width: SEARCH.Width - 16., Height: SEARCH.Height },
        10.5, false, 0, if !v.typing && v.mixer_query.is_empty() { p.secondary_ink } else { p.ink });

    g.rounded(SEGMENT, 10., p.elevated, None);
    for (slot, active) in [(0usize, v.mixer_active_only), (1usize, !v.mixer_active_only)] {
        let r = filter_rect(slot);
        let action = if slot == 0 { Action::MixerActiveOnly } else { Action::MixerShowAll };
        shell::segment(g, p, r, active, hover == Some(action), focus == Some(action));
        let label = if slot == 0 {
            format!("{} ({})", tr("Активные"), v.mixer_active_count)
        } else {
            format!("{} ({})", tr("Все"), v.mixer_total_count)
        };
        g.text(&label, r, 10.5, true, 1, if active { p.ink } else { p.secondary_ink });
    }
    if empty_action(v) != Some(Action::MixerRefresh) {
        g.rounded(REFRESH, 7., if hover == Some(Action::MixerRefresh) { p.hover } else { p.elevated }, None);
        if focus == Some(Action::MixerRefresh) { g.rounded(REFRESH, 7., 0, Some(p.focus)); }
        g.text("↻", REFRESH, 14., true, 1, p.ink);
    }

    let mut drawn = 0usize;
    for slot in slots(v) {
        drawn += 1;
        let item = &v.mixer_items[slot.index];
        let r = slot.rect;
        let hovered = matches!(hover, Some(Action::AppVolume(index) | Action::AppMute(index) | Action::AppOutput(index) | Action::AppToggleGroup(index)) if index == slot.index);
        g.rounded(r, 14., if hovered { p.hover } else { p.surface }, Some(p.line));
        if matches!(focus, Some(Action::AppVolume(index) | Action::AppMute(index) | Action::AppOutput(index) | Action::AppToggleGroup(index)) if index == slot.index) {
            g.rounded(r, 14., 0, Some(p.focus));
        }
        if item.is_child {
            g.rounded(RectF { X: 22., Y: r.Y + 8., Width: 2., Height: r.Height - 16. }, 1., p.accent, None);
        }
        let top = r.Y + 4.;
        if item.active {
            g.circle(RectF { X: r.X + 9., Y: top + 8., Width: 6., Height: 6. }, p.success);
        }
        let icon_x = r.X + 20.;
        let icon_drawn = item.exe_path.as_deref().is_some_and(|path| g.app_icon(path, icon_x, top + 2., 18.));
        if !icon_drawn {
            g.rounded(RectF { X: icon_x, Y: top + 2., Width: 18., Height: 18. }, 5., p.elevated, Some(p.line));
            g.speaker(icon_x + 2.5, top + 4., 0.54, p.secondary_ink, false, false);
        }
        let name_x = r.X + 44.;
        let mute_x = r.X + r.Width - 32.;
        let right = name_right(item, mute_x);
        let name_w = (right - name_x).max(44.);
        g.text(&item.name, RectF { X: name_x, Y: top, Width: name_w, Height: 20. }, 11.5, true, 0, p.ink);

        if !item.is_child {
            if let Some(badge) = badge_rect(item, mute_x, top) {
                g.rounded(badge, 6., if hover == Some(Action::AppToggleGroup(slot.index)) { p.hover } else { p.elevated }, None);
                if focus == Some(Action::AppToggleGroup(slot.index)) { g.rounded(badge,6.,0,Some(p.focus)); }
                g.text(&format!("×{}{}", item.count, if item.expanded { "▴" } else { "▾" }), badge, 9., true, 1, p.accent);
            }
            if let Some(pill) = pill_rect(item, mute_x, top) {
                let custom = item.routed_name.is_some();
                g.rounded(pill, 6., if hover == Some(Action::AppOutput(slot.index)) { p.hover }
                    else if custom { p.active_fill } else { p.elevated }, None);
                if focus == Some(Action::AppOutput(slot.index)) { g.rounded(pill,6.,0,Some(p.focus)); }
                let label = item.routed_name.as_deref().unwrap_or(tr("По умолчанию"));
                g.text(crate::ui::short_name(label), RectF { X: pill.X + 6., Y: pill.Y, Width: pill.Width - 18., Height: pill.Height },
                    9.5, custom, 0, if custom { p.accent } else { p.secondary_ink });
                g.text("▾", RectF { X: pill.X + pill.Width - 13., Y: pill.Y, Width: 10., Height: pill.Height },
                    9., true, 1, p.secondary_ink);
            }
        }
        let muted = item.volume.muted;
        let mute = RectF { X: mute_x, Y: top, Width: 24., Height: 22. };
        if focus == Some(Action::AppMute(slot.index)) { g.rounded(mute,6.,0,Some(p.focus)); }
        if hover == Some(Action::AppMute(slot.index)) { g.rounded(mute, 6., p.hover, None); }
        else if muted { g.rounded(mute, 6., p.active_fill, None); }
        g.speaker(mute.X + 4., mute.Y + 3., 0.66, if muted { p.accent } else { p.ink }, muted, false);

        let track_y = if item.is_child { r.Y + 27. } else { r.Y + 38. };
        let (track_left, track_width) = track(item.is_child);
        let fill = track_width * item.volume.level as f32 / 100.;
        let accent = if muted { p.secondary_ink } else { p.accent };
        g.rounded(RectF { X: track_left, Y: track_y, Width: track_width, Height: 4. }, 2., p.volume_track, None);
        if fill > 0. { g.rounded(RectF { X: track_left, Y: track_y, Width: fill, Height: 4. }, fill.min(4.) / 2., accent, None); }
        g.rounded(RectF { X: track_left + fill - 6., Y: track_y - 4., Width: 12., Height: 12. }, 6., p.thumb, Some(accent));
        if item.peak > 0 && !muted {
            let meter = track_width * item.peak.min(100) as f32 / 100.;
            let color = if item.peak > 85 { p.warning } else { p.success };
            g.rounded(RectF { X: track_left, Y: track_y + 6., Width: meter, Height: 2. }, 1., color, None);
        }
        g.text(&format!("{}%", item.volume.level),
            RectF { X: r.X + r.Width - 46., Y: track_y - 9., Width: 38., Height: 18. },
            10.5, true, 2, if muted { p.secondary_ink } else { p.ink });
        if focus == Some(Action::AppVolume(slot.index)) {
            g.rounded(RectF { X: track_left - 4., Y: track_y - 9., Width: track_width + 8., Height: 22. }, 5., 0, Some(p.focus));
        }
    }

    if drawn == 0 {
        let text = if v.mixer_loading { tr("Загрузка микшера…") }
            else if v.mixer_unavailable { tr("Не удалось загрузить данные микшера.") }
            else if v.mixer_output.is_none() { tr("Нет устройств вывода") }
            else if v.mixer_active_only && v.mixer_total_count > 0 { tr("Сейчас ни одно приложение не играет.") }
            else if !v.mixer_query.trim().is_empty() { tr("Ничего не найдено") }
            else { tr("Запустите воспроизведение в приложении") };
        if let Some(action) = empty_action(v) {
            g.rounded(EMPTY_ACTION,8.,if hover==Some(action) {p.hover} else {p.surface},Some(if focus==Some(action) {p.focus} else {p.line}));
            g.text(if action==Action::ClearFilters {tr("Сбросить фильтры")} else {tr("Повторить")},EMPTY_ACTION,11.5,true,1,p.accent);
        }
        g.text(text, RectF { X: 14., Y: 150., Width: shell::CONTENT, Height: 40. }, 11.5, false, 1, p.secondary_ink);
    }
    if v.mixer_items.len() > drawn && drawn > 0 {
        let height = LIST_BOTTOM - LIST_TOP;
        let thumb = (height * drawn as f32 / v.mixer_items.len() as f32).max(18.);
        let y = LIST_TOP + (height - thumb) * v.start as f32
            / (v.mixer_items.len() - drawn).max(1) as f32;
        g.rounded(RectF { X: shell::WIDTH as f32 - 7., Y: y, Width: 3., Height: thumb }, 1.5, p.secondary_ink, None);
    }
    let status = if v.mixer_saving {
        tr("Название профиля").into()
    } else if let Some((name, error)) = v.mixer_route_error {
        format!("{name} · {error}")
    } else if v.mixer_write_failed {
        tr("Не удалось изменить громкость.").into()
    } else if v.mixer_incomplete > 0 {
        format!("{}: {}", tr("Недоступно"), v.mixer_incomplete)
    } else {
        String::new()
    };
    if !status.is_empty() {
        g.text(&status, RectF { X: 14., Y: 312., Width: shell::CONTENT, Height: 17. }, 10., false, 0, if v.mixer_saving {p.secondary_ink} else {p.danger});
    }

    if v.mixer_saving {
        g.rounded(RectF { X: FOOTER.X, Y: FOOTER.Y, Width: 224., Height: FOOTER.Height }, 8., p.surface,
            Some(if focus == Some(Action::MixerSaveQuery) { p.focus } else { p.line }));
        let value = if v.mixer_save_name.is_empty() { tr("Название профиля…").into() }
            else if v.typing && !v.select_text { format!("{}│", v.mixer_save_name) }
            else { v.mixer_save_name.into() };
        if v.typing && v.select_text && !v.mixer_save_name.is_empty() {
            g.rounded(RectF { X: FOOTER.X + 5., Y: FOOTER.Y + 4., Width: 214., Height: FOOTER.Height - 8. }, 4.,
                (p.accent & 0x00FFFFFF) | 0x33000000, None);
        }
        g.text(&value, RectF { X: FOOTER.X + 9., Y: FOOTER.Y, Width: 206., Height: FOOTER.Height },
            11., false, 0, if v.mixer_save_name.is_empty() { p.secondary_ink } else { p.ink });
        g.rounded(RectF { X: 244., Y: FOOTER.Y, Width: 86., Height: FOOTER.Height }, 8., p.primary, None);
        if focus == Some(Action::MixerSaveConfirm) { g.rounded(RectF { X: 244., Y: FOOTER.Y, Width: 86., Height: FOOTER.Height }, 8., 0, Some(p.focus)); }
        g.text(tr("Сохранить"), RectF { X: 244., Y: FOOTER.Y, Width: 86., Height: FOOTER.Height }, 10.5, true, 1, WHITE);
        g.rounded(RectF { X: 334., Y: FOOTER.Y, Width: 36., Height: FOOTER.Height }, 8., p.elevated, None);
        if focus == Some(Action::MixerSaveCancel) { g.rounded(RectF { X: 334., Y: FOOTER.Y, Width: 36., Height: FOOTER.Height }, 8., 0, Some(p.focus)); }
        g.text("×", RectF { X: 334., Y: FOOTER.Y, Width: 36., Height: FOOTER.Height }, 14., true, 1, p.secondary_ink);
    } else {
        g.rounded(FOOTER, 8., if hover == Some(Action::MixerSaveProfile) { p.hover } else { p.surface }, Some(p.line));
        if focus == Some(Action::MixerSaveProfile) { g.rounded(FOOTER, 8., 0, Some(p.focus)); }
        g.text(&format!("+ {}", tr("Сохранить как профиль")), FOOTER, 11., true, 1, p.accent);
    }

    draw_menu(g, p, v, hover, focus);
}
