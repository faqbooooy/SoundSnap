use alloc::{format, vec::Vec};
use windows_sys::Win32::Graphics::GdiPlus::RectF;
use crate::{gfx::{rect, Painter}, locale::tr, palette::Palette, profile_ui::View, shell, ui::{Action, draw_output_icon}};

const TOOLBAR: RectF = RectF { X: 14., Y: 52., Width: shell::CONTENT, Height: 24. };
const ROW_HEIGHT: f32 = 52.;
const ROW_STEP: f32 = 58.;

pub fn height(v: &View) -> i32 {
    if v.list.is_empty() { 230 } else { 94 + v.list.len().min(5) as i32 * 58 + if v.error.is_empty() { 0 } else { 22 } }
}
fn toolbar_top(_: &View) -> f32 { 52. }
fn new_rect(v: &View) -> RectF {
    if v.list.is_empty() { rect(106.,155.,172.,34.) } else { rect(272.,50.,98.,28.) }
}
fn list_top(_: &View) -> f32 { 84. }
fn rows(_: &View) -> usize { 5 }
fn row_rect(v: &View, row: usize) -> RectF {
    rect(14., list_top(v) + row as f32 * ROW_STEP, shell::CONTENT, ROW_HEIGHT)
}
fn visible(v: &View) -> usize { rows(v).min(v.list.len().saturating_sub(v.start)) }

pub fn controls(v: &View) -> Vec<(Action, RectF)> {
    let mut controls: Vec<_> = shell::controls(Some(shell::Tab::Profiles)).into();
    if v.list.len() < crate::profiles::LIMIT && !v.storage_failed {
        controls.push((Action::ProfileCapture, new_rect(v)));
    }
    for row in 0..visible(v) {
        let index = v.start + row;
        let r = row_rect(v, row);
        let active = v.selected == Some(index);
        controls.push((if active { Action::ProfileDeactivate } else { Action::ProfileApply(index) },
            RectF { X: r.X, Y: r.Y, Width: r.Width - 34., Height: r.Height }));
        controls.push((Action::ProfileEdit(index), RectF { X: r.X + r.Width - 34., Y: r.Y + 10., Width: 32., Height: 32. }));
    }
    controls
}

pub fn draw(g: &Painter, p: &Palette, v: &View, hover: Option<Action>, focus: Option<Action>) {
    g.use_panel_typography();
    g.rounded(rect(0.5, 0.5, (shell::WIDTH - 1) as f32, (height(v) - 1) as f32), 21., p.background, Some(p.line));
    shell::draw(g, p, Some(shell::Tab::Profiles), hover, focus);

    let toolbar_y = toolbar_top(v);
    let new = new_rect(v);
    g.text(tr("Профили звука"), rect(TOOLBAR.X, toolbar_y, 200., TOOLBAR.Height), 12.5, true, 0, p.ink);
    if v.list.len() < crate::profiles::LIMIT && !v.storage_failed {
        let empty = v.list.is_empty();
        g.rounded(new, 8., if empty { p.save } else if hover==Some(Action::ProfileCapture) { p.hover } else { p.elevated },
            (focus==Some(Action::ProfileCapture)).then_some(p.focus));
        g.text(if empty {tr("Создать профиль")} else {tr("+ Новый")},new,11.5,true,1,p.ink);
    }

    if v.list.is_empty() {
        let text = if v.storage_failed && !v.error.is_empty() { v.error }
            else { tr("Сохраните громкость и устройства в профиле.") };
        g.text(text, rect(14., 92., shell::CONTENT, 40.), 11.5, false, 1, p.secondary_ink);
    } else {
        for row in 0..visible(v) {
            let index = v.start + row;
            let profile = &v.list[index];
            let r = row_rect(v, row);
            let active = v.selected == Some(index);
            let action = if active { Action::ProfileDeactivate } else { Action::ProfileApply(index) };
            let hovered = hover == Some(action);
            g.rounded(r, 14., if active { p.active_fill } else if hovered { p.hover } else { p.surface },
                Some(if active { p.hover_edge } else { p.line }));
            if focus == Some(action) { g.rounded(rect(r.X + 1., r.Y + 1., r.Width - 2., r.Height - 2.), 9., 0, Some(p.focus)); }

            let icon = rect(r.X + 6., r.Y + 10., 32., 32.);
            g.rounded(icon, 8., if active { p.surface } else { p.elevated }, None);
            draw_output_icon(g, &profile.output.name, r.X + 13., r.Y + 17., 0.75,
                if active { p.accent } else { p.ink });

            let edit = Action::ProfileEdit(index);
            let edit_rect = rect(r.X + r.Width - 34., r.Y + 10., 32., 32.);
            if hover == Some(edit) { g.rounded(edit_rect, 6., p.hover, None); }
            if focus == Some(edit) { g.rounded(edit_rect, 6., 0, Some(p.focus)); }
            let x = edit_rect.X + 9.;
            let y = edit_rect.Y + 9.;
            let pt = crate::gfx::point;
            g.stroke(&[pt(x,y+14.),pt(x+1.,y+10.),pt(x+11.,y),pt(x+14.,y+3.),pt(x+4.,y+13.),pt(x,y+14.)],1.4,p.ink);
            g.stroke(&[pt(x+9.,y+2.),pt(x+12.,y+5.)],1.4,p.ink);

            let badge_w = if active { 80. } else { 0. };
            let name_w = r.Width - 52. - 34. - badge_w;
            g.text(&profile.name, rect(r.X + 48., r.Y + 6., name_w, 19.), 12.5, true, 0, p.ink);
            if active {
                let badge = rect(r.X + r.Width - 34. - 80., r.Y + 5., 80., 21.);
                g.rounded(badge, 8., p.primary, None);
                g.text(tr("Выключить"), badge, 10.5, true, 1, crate::gfx::WHITE);
            }
            let level = if active && v.profile_modified { tr("изменён").into() } else if profile.volume.muted { tr("Без звука").into() }
                else { format!("{}%", profile.volume.level.min(profile.primary_cap.into())) };
            let auto = profile.automation.trigger.as_ref()
                .map(|trigger| format!(" · {}: {}", tr("авто"), trigger.name))
                .unwrap_or_default();
            g.text(&format!("{} · {}{}", crate::ui::short_name(&profile.output.name), level, auto),
                rect(r.X + 48., r.Y + 26., r.Width - 90., 16.), 10., false, 0, p.secondary_ink);
        }
        if v.list.len() > rows(v) {
            let height = rows(v) as f32 * ROW_STEP - 6.;
            let thumb = (height * rows(v) as f32 / v.list.len() as f32).max(14.);
            let y = list_top(v) + (height - thumb) * v.start as f32
                / (v.list.len() - rows(v)) as f32;
            g.rounded(rect(shell::WIDTH as f32 - 7., y, 3., thumb), 1.5, p.secondary_ink, None);
        }
        if !v.error.is_empty() {
            g.text(v.error, rect(14., height(v) as f32 - 24., shell::CONTENT, 20.), 9., false, 0, p.danger);
        }
    }
}
