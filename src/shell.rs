use windows_sys::Win32::Graphics::GdiPlus::RectF;
use crate::{gfx::{Painter, rect}, locale::tr, palette::Palette, ui::Action};

// Keep layout and input in the same logical coordinates at every monitor DPI.
pub const ZOOM: f32 = 1.08;
pub const WIDTH: i32 = 344;
pub const HEIGHT: i32 = 380;
pub const HEADER: f32 = 44.;
const TAB_X: f32 = 14.;
const TAB_Y: f32 = 6.;
const TAB_W: f32 = 82.;
const TAB_H: f32 = 32.;
const GEAR_X: f32 = 298.;
const GEAR_SIZE: f32 = 32.;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tab { Output, Mixer, Profiles }

impl Tab {
    pub const ALL: [Self; 3] = [Self::Output, Self::Mixer, Self::Profiles];

    pub fn label(self) -> &'static str {
        match self {
            Self::Output => tr("Вывод"),
            Self::Mixer => tr("Микшер"),
            Self::Profiles => tr("Профили"),
        }
    }

    fn rect(self) -> RectF {
        rect(TAB_X + self as usize as f32 * TAB_W, TAB_Y, TAB_W, TAB_H)
    }
}

fn gear_rect() -> RectF { rect(GEAR_X, TAB_Y, GEAR_SIZE, TAB_H) }

pub fn controls(active: Option<Tab>) -> [(Action, RectF); 4] {
    let mut out = [(Action::Tab(Tab::Output), rect(0., 0., 0., 0.)); 4];
    if active.is_some() {
        for (slot, tab) in Tab::ALL.into_iter().enumerate() {
            out[slot] = (Action::Tab(tab), tab.rect());
        }
    }
    out[3] = (Action::Settings, gear_rect());
    out
}

pub fn draw(g: &Painter, p: &Palette, active: Option<Tab>, hover: Option<Action>, focus: Option<Action>) {
    if active.is_some() {
        let segment = rect(TAB_X, TAB_Y, TAB_W * 3., TAB_H);
        g.rounded(segment, 8., p.elevated, None);
        for tab in Tab::ALL {
            let action = Action::Tab(tab);
            let r = tab.rect();
            if active == Some(tab) {
                g.rounded(rect(r.X + 1., r.Y + 1., r.Width - 2., r.Height - 2.), 7., p.surface, Some(p.hover_edge));
            } else if hover == Some(action) {
                g.rounded(rect(r.X + 1., r.Y + 1., r.Width - 2., r.Height - 2.), 7., p.hover, None);
            }
            if focus == Some(action) {
                g.rounded(rect(r.X + 1., r.Y + 1., r.Width - 2., r.Height - 2.), 7., 0, Some(p.focus));
            }
            g.text(tab.label(), r, 12.5, true, 1, if active == Some(tab) { p.ink } else { p.secondary_ink });
        }
    }
    let gear = gear_rect();
    if hover == Some(Action::Settings) {
        g.rounded(gear, 8., p.hover, None);
    }
    if focus == Some(Action::Settings) {
        g.rounded(gear, 8., 0, Some(p.focus));
    }
    g.gear(gear.X + 7., gear.Y + 6., 0.75, p.ink);
    g.fill(rect(14., HEADER, (WIDTH - 28) as f32, 1.), p.line);
}

pub fn menu_scrollbar(g: &Painter, p: &Palette, menu: RectF, count: usize, start: usize, pinned: bool) {
    if count <= 6 { return; }
    let top = if pinned { 30. } else { 0. };
    let track = menu.Height - 12. - top;
    let thumb = (track * (6 - usize::from(pinned)) as f32 / (count - usize::from(pinned)) as f32).max(12.);
    let offset = (track - thumb) * start.min(count-6) as f32 / (count-6) as f32;
    g.rounded(rect(menu.X+menu.Width-5.,menu.Y+6.+top+offset,3.,thumb),1.5,p.secondary_ink,None);
}
