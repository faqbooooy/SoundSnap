use alloc::{format, string::String, vec::Vec};
use windows_sys::Win32::Graphics::GdiPlus::RectF;
use crate::{audio::{Device, Volume}, gfx::{Painter, rect}, locale::tr, palette::Palette, shell, ui::{Action, draw_output_icon}};

const ROW_TOP: f32 = 82.;
const ROW_TOP_PROFILE: f32 = 94.;
const ROW_HEIGHT: f32 = 44.;
const ROW_STEP: f32 = 50.;


use crate::ui::{TRACK_LEFT, TRACK_WIDTH};

pub struct Model<'a> {
    pub devices: &'a [Device],
    pub cycle: &'a [bool],
    pub levels: &'a [Option<i32>],
    pub start: usize,
    pub rows: usize,
    pub error: bool,
    pub volume: Option<Volume>,
    pub profile: Option<&'a str>,
    pub profile_modified: bool,
    pub shortcut: String,
    pub next: Option<usize>,
}

impl Model<'_> {
    pub fn height(&self) -> i32 {
        if self.devices.is_empty() { return 186; }
        (self.row_top() + self.visible() as f32 * ROW_STEP + 106.) as i32
    }
    fn shift(&self) -> f32 { (self.height() - shell::HEIGHT) as f32 }
    fn has_profile(&self) -> bool { self.profile.is_some() }
    fn row_top(&self) -> f32 { if self.has_profile() { ROW_TOP_PROFILE } else { ROW_TOP } }
    fn section_top(&self) -> f32 { if self.has_profile() { 70. } else { 58. } }
    fn row_rect(&self, row: usize) -> RectF {
        rect(14., self.row_top() + row as f32 * ROW_STEP, shell::CONTENT, ROW_HEIGHT)
    }
    fn pin_rect(&self, row: usize) -> RectF {
        let r = self.row_rect(row);
        rect(r.X + r.Width - 34., r.Y + 8., 28., 28.)
    }
    fn mute_rect(&self) -> RectF { rect(22., 288. + self.shift(), 32., 32.) }
    fn volume_rect(&self) -> RectF { rect(TRACK_LEFT - 6., 288. + self.shift(), TRACK_WIDTH + 12., 32.) }
    fn next_rect(&self) -> RectF { rect(14., 338. + self.shift(), shell::CONTENT, 32.) }
    fn shortcut_rect(&self) -> RectF { rect(shell::WIDTH as f32 - 124., 342. + self.shift(), 104., 24.) }
    fn deactivate_rect(&self) -> RectF { rect(292., 46., 72., 22.) }
    fn visible(&self) -> usize { self.devices.len().saturating_sub(self.start).min(self.rows) }
}

pub fn controls(model: &Model) -> Vec<(Action, RectF)> {
    let mut controls: Vec<_> = shell::controls(Some(shell::Tab::Output)).into();
    if model.has_profile() {
        controls.push((Action::ProfileDeactivate, model.deactivate_rect()));
    }
    if model.devices.is_empty() { return controls; }
    for row in 0..model.visible() {
        let index = model.start + row;
        controls.push((Action::Pin(index), model.pin_rect(row)));
        controls.push((Action::Device(index), model.row_rect(row)));
    }
    controls.push((Action::Volume, model.volume_rect()));
    controls.push((Action::Mute, model.mute_rect()));
    if model.next.is_some() { controls.push((Action::Next, model.next_rect())); }
    controls
}

pub fn draw(g: &Painter, p: &Palette, model: &Model, hover: Option<Action>, focus: Option<Action>) {
    g.use_panel_typography();
    g.rounded(rect(0.5, 0.5, (shell::WIDTH - 1) as f32, (model.height() - 1) as f32), 21.,
        p.background, Some(p.line));
    shell::draw(g, p, Some(shell::Tab::Output), hover, focus);

    if let Some(profile) = model.profile {
        g.rounded(rect(14., 46., shell::CONTENT, 22.), 7., p.active_fill, None);
        let label = if model.profile_modified {
            format!("{}: {} · {}", tr("Активен профиль"), profile, tr("изменён"))
        } else {
            format!("{}: {}", tr("Активен профиль"), profile)
        };
        g.text(&label, rect(24., 46., 260., 22.), 10.5, false, 0, p.ink);
        let action = Action::ProfileDeactivate;
        if hover == Some(action) {
            g.rounded(model.deactivate_rect(), 6., p.hover, None);
        }
        if focus == Some(action) {
            g.rounded(model.deactivate_rect(), 6., 0, Some(p.focus));
        }
        g.text(tr("Выключить"), model.deactivate_rect(), 10.5, true, 1, p.accent);
    }

    let section = model.section_top();
    g.text(tr("Устройства вывода"), rect(14., section, 240., 18.), 13., true, 0, p.ink);
    let count = model.cycle.iter().filter(|value| **value).count();
    g.text(&format!("{}: {}", tr("В цикле"), count),
        rect(260., section, 110., 18.), 10.5, false, 2, p.secondary_ink);

    if model.devices.is_empty() {
        let text = if model.error { tr("Не удалось загрузить список устройств") } else { tr("Подключите наушники или колонки") };
        g.text(text, rect(14., 104., shell::CONTENT, 40.), 12., false, 1, p.secondary_ink);
        return;
    } else {
        for row in 0..model.visible() {
            let index = model.start + row;
            let device = &model.devices[index];
            let action = Action::Device(index);
            let r = model.row_rect(row);
            let selected = device.selected;
            let fill = if selected { p.active_fill } else if hover == Some(action) { p.hover } else { p.surface };
            let edge = if selected { p.hover_edge } else { p.line };
            g.rounded(r, 14., fill, Some(edge));
            if focus == Some(action) {
                g.rounded(rect(r.X + 1., r.Y + 1., r.Width - 2., r.Height - 2.), 9., 0, Some(p.focus));
            }
            let icon_tile = rect(r.X + 6., r.Y + 6., 32., 32.);
            g.rounded(icon_tile, 8., if selected { p.surface } else { p.elevated }, None);
            draw_output_icon(g, &device.name, r.X + 13., r.Y + 13., 0.75,
                if selected { p.accent } else { p.ink });

            let level = model.levels.get(index).copied().flatten();
            let subline = match (level, selected) {
                (Some(level), true) => format!("{level}% · {}", tr("Активно")),
                (Some(level), false) => format!("{level}%"),
                (None, true) => tr("Активно").into(),
                (None, false) => String::new(),
            };
            let name = crate::ui::short_name(&device.name);
            let duplicate = model.devices.iter().any(|d| d.id != device.id && crate::ui::short_name(&d.name) == name);
            let title_y = if subline.is_empty() { 12. } else { 4. };
            g.text(if duplicate { &device.name } else { name }, rect(r.X + 46., r.Y + title_y, r.Width - 88., 19.), 12.5, true, 0, p.ink);
            if !subline.is_empty() {
                g.text(&subline, rect(r.X + 46., r.Y + 23., r.Width - 88., 15.), 10.5, false, 0,
                    if selected { p.success } else { p.secondary_ink });
            }

            let pin_action = Action::Pin(index);
            let pin = model.pin_rect(row);
            let in_cycle = model.cycle.get(index).copied().unwrap_or(true);
            let box_rect = rect(pin.X+5.,pin.Y+5.,18.,18.);
            if hover == Some(pin_action) { g.rounded(pin,7.,p.hover,None); }
            g.rounded(box_rect,5.,if in_cycle {p.primary} else {p.surface},
                Some(if in_cycle {p.primary} else {p.secondary_ink}));
            if in_cycle {
                let x = box_rect.X;
                let y = box_rect.Y;
                g.stroke(&[crate::gfx::point(x+4.,y+9.),crate::gfx::point(x+8.,y+13.),crate::gfx::point(x+14.,y+5.)],1.7,crate::gfx::WHITE);
            }
            if focus == Some(pin_action) { g.rounded(pin,7.,0,Some(p.focus)); }
        }
        if model.devices.len() > model.rows {
            let height = model.rows as f32 * ROW_STEP - 6.;
            let thumb = (height * model.rows as f32 / model.devices.len() as f32).max(12.);
            let y = model.row_top() + (height - thumb) * model.start as f32
                / (model.devices.len() - model.rows) as f32;
            g.rounded(rect(shell::WIDTH as f32 - 7., y, 3., thumb), 1.5, p.secondary_ink, None);
        }
    }

    g.rounded(rect(14., 280. + model.shift(), shell::CONTENT, 48.), 14., p.surface, Some(p.card_edge));
    let mute_action = Action::Mute;
    let muted = model.volume.is_some_and(|volume| volume.muted);
    let mute = model.mute_rect();
    let mute_fill = if hover == Some(mute_action) { p.hover }
        else if muted { p.active_fill } else { p.elevated };
    g.rounded(mute, 8., mute_fill, Some(if focus == Some(mute_action) { p.focus } else { p.line }));
    g.speaker(mute.X + 8., mute.Y + 8., 0.8, if muted { p.warning } else { p.ink }, muted, false);

    let level = model.volume.map_or(0, |volume| volume.level);
    let accent = if muted { p.secondary_ink } else { p.accent };
    g.rounded(rect(TRACK_LEFT, 302. + model.shift(), TRACK_WIDTH, 4.), 2., p.volume_track, None);
    let fill = TRACK_WIDTH * level as f32 / 100.;
    if fill > 0. {
        g.rounded(rect(TRACK_LEFT, 302. + model.shift(), fill, 4.), fill.min(4.) / 2., accent, None);
    }
    g.rounded(rect(TRACK_LEFT + fill - 7., 297. + model.shift(), 14., 14.), 7., p.thumb, Some(accent));
    if focus == Some(Action::Volume) {
        g.rounded(model.volume_rect(), 7., 0, Some(p.focus));
    }
    g.text(&model.volume.map_or_else(|| "—".into(), |volume| format!("{}%", volume.level)),
        rect(310., 294. + model.shift(), 50., 20.), 12., true, 2, p.ink);


    let next = model.next.and_then(|index| model.devices.get(index));
    let next_text = match next {
        Some(device) => format!("→ {}", crate::ui::short_name(&device.name)),
        None => tr("Выберите два устройства для переключения").into(),
    };
    if next.is_some() { g.rounded(model.next_rect(), 11., p.save, Some(p.border)); }
    if hover == Some(Action::Next) {
        g.rounded(model.next_rect(), 11., p.save_hover, None);
    }
    if focus == Some(Action::Next) {
        g.rounded(model.next_rect(), 11., 0, Some(p.focus));
    }
    g.text(&next_text, if next.is_some() { rect(26., model.next_rect().Y, shell::CONTENT - 130., 32.) } else { rect(14.,340.+model.shift(),shell::CONTENT,26.) }, 11.5, false, 0,
        if next.is_some() { p.accent } else { p.secondary_ink });

    if next.is_none() { return; }
    let shortcut = model.shortcut_rect();
    g.rounded(shortcut, 8., p.surface, Some(p.line));
    g.text(&model.shortcut, shortcut, 10.5, true, 1, p.ink);
}
