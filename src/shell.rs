use windows_sys::Win32::Graphics::GdiPlus::RectF;
use crate::{gfx::{Painter, rect}, locale::tr, palette::Palette, ui::Action};

// Keep layout and input in the same logical coordinates at every monitor DPI.
pub const ZOOM: f32 = 1.08;
pub const WIDTH: i32 = 384;
pub const CONTENT: f32 = WIDTH as f32 - 28.;
pub const HEIGHT: i32 = 380;

const TAB_X: f32 = 14.;
const TAB_Y: f32 = 6.;
const TAB_W: f32 = (CONTENT - 40.) / 3.;
const TAB_H: f32 = 32.;
const GEAR_X: f32 = WIDTH as f32 - 14. - GEAR_SIZE;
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
        g.rounded(segment, 12., p.elevated, Some(p.border));
        for tab in Tab::ALL {
            let action = Action::Tab(tab);
            let r = tab.rect();
            self::segment(g, p, r, active == Some(tab), hover == Some(action), focus == Some(action));
            g.text(tab.label(), r, 12.5, true, 1, if active == Some(tab) { p.ink } else { p.secondary_ink });
        }
    }
    let gear = gear_rect();
    g.rounded(gear, 11., p.surface, Some(p.card_edge));
    if hover == Some(Action::Settings) {
        g.rounded(gear, 11., p.hover, None);
    }
    if focus == Some(Action::Settings) {
        g.rounded(gear, 11., 0, Some(p.focus));
    }
    g.gear(gear.X + 7., gear.Y + 6., 0.75, p.ink);

}

pub fn segment(g: &Painter, p: &Palette, r: RectF, active: bool, hover: bool, focus: bool) {
    let inner = rect(r.X + 2., r.Y + 2., r.Width - 4., r.Height - 4.);
    let fill = if active { p.selected } else if hover { p.hover } else { 0 };
    let edge = if focus { Some(p.focus) } else if active { Some(p.hover_edge) } else { None };
    g.rounded(inner, 9., fill, edge);
}

pub fn menu_scrollbar(g: &Painter, p: &Palette, menu: RectF, count: usize, start: usize, pinned: bool) {
    if count <= 6 { return; }
    let top = if pinned { 30. } else { 0. };
    let track = menu.Height - 12. - top;
    let thumb = (track * (6 - usize::from(pinned)) as f32 / (count - usize::from(pinned)) as f32).max(12.);
    let offset = (track - thumb) * start.min(count-6) as f32 / (count-6) as f32;
    g.rounded(rect(menu.X+menu.Width-5.,menu.Y+6.+top+offset,3.,thumb),1.5,p.secondary_ink,None);
}
