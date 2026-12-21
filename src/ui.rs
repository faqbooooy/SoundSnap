use crate::{audio::Volume, gfx::{point, rect, Color, Painter}, palette::Palette,
    locale::{tr, Language}, settings::{Mode, Shortcut}};
use alloc::format;
use windows_sys::Win32::Graphics::GdiPlus::RectF;

pub const PANEL_WIDTH: i32 = 326;

pub const TRACK_LEFT: f32 = 68.;
pub const TRACK_WIDTH: f32 = crate::shell::CONTENT - 124.;
pub const TOAST_WIDTH: i32 = 272;
pub const TOAST_HEIGHT: i32 = 52;
pub const MENU_WIDTH: i32 = 192;
pub const MENU_HEIGHT: i32 = 160;
pub const TRAY_HEIGHT: i32 = 34;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[allow(dead_code)]
pub enum Action {
    Tab(crate::shell::Tab), Pin(usize), Next,
    Device(usize), QuickDevice(usize), EditDevices, OtherDevices, Volume, Mute, Close, Settings, Back,
    Shortcut, MuteShortcut, Theme(u8), Language(Language), Startup, TrayHover, Cancel, Save, Open, Exit,
    Profiles, Mixer, ProfileBack, ProfileDone, ProfileCancelSelection, ProfileCapture, ProfileApply(usize), ProfileEdit(usize),
    MixerOutputs, MixerOutputPick(usize), MixerMenuClose,
    MixerSaveQuery, MixerSaveConfirm, MixerSaveCancel,
    EditorTab(crate::profile_ui::EditorTab), EditorMenuClose,
    MixerSwitchNext, MixerMaster, MixerMasterMute, MixerActiveOnly, MixerShowAll, MixerQuery, MixerSaveProfile, MixerRefresh,
    AppToggleGroup(usize), AppOutput(usize), AppOutputDefault, AppOutputPick(usize),
    ProfileName, ProfileSave, KeepEditing, DiscardDraft, ClearFilters, ProfileDelete, ProfileCancelDelete, ProfileDeactivate, ProfileOutput, ProfileFallback, ProfileOutputPick(usize),
    ProfileMuteFallback, ProfileReconnect, ProfileMaster, ProfileMasterMute, ProfileFallbackLevel,
    ProfileApps, ProfileImportApps, ProfileAppPick(usize), ProfileRefreshApps, ProfileShortcut,
    AppVolume(usize), AppMute(usize), AppForget(usize),
    ProfilePreview, ProfilePrimary, ProfileSafety, ProfileLaunch, ProfileTrigger, ProfileTriggerClear,
    ProfileAppSource(bool), ProfileBrowseExe, ProfileRequireOutput, ProfileAutoReturn, ProfilePriority(i8), ProfileQuery,
    ProfileCopyMixer, ProfilePrimaryCap, ProfileFallbackCap, Help(crate::profile_ui::Help),
}

pub fn volume_level(x: f32) -> i32 {
    ((x - TRACK_LEFT) * 100. / TRACK_WIDTH + 0.5).clamp(0., 100.) as i32
}
#[derive(Clone, Copy)]
enum OutputIcon { Speaker, Headphones, Monitor, Dac }

pub(crate) fn draw_output_icon(g: &Painter, name: &str, x: f32, y: f32, s: f32, ink: Color) {
    OutputIcon::from_name(name).draw(g, x, y, s, ink);
}

impl OutputIcon {
    fn from_name(name: &str) -> Self {
        let name = name.to_lowercase();
        if ["наушник", "headset", "headphone", "earbud", "гарнитур"].iter().any(|word| name.contains(word)) {
            Self::Headphones
        } else if ["монитор", "hdmi", "display", "телевизор"].iter().any(|word| name.contains(word)) {
            Self::Monitor
        } else if ["цап", "dac", "usb audio", "линейный выход"].iter().any(|word| name.contains(word)) {
            Self::Dac
        } else { Self::Speaker }
    }

    fn draw(self, g: &Painter, x: f32, y: f32, s: f32, ink: Color) {
        let fill = |u, v, w, h| rect(x+u*s,y+v*s,w*s,h*s);
        let p = |u, v| point(x+u*s,y+v*s);
        match self {
            Self::Speaker => {
                g.rounded(fill(5.,1.,14.,22.),3.*s,0,Some(ink));
                g.circle(fill(10.,5.,4.,4.),ink);
                g.stroke(&[p(9.5,15.),p(10.,13.),p(12.,12.2),p(14.,13.),p(14.5,15.),
                    p(14.,17.),p(12.,17.8),p(10.,17.),p(9.5,15.)],1.35*s,ink);
            }
            Self::Headphones => {
                g.stroke(&[p(3.,16.),p(3.,11.),p(4.,7.5),p(7.,4.5),p(12.,3.),p(17.,4.5),
                    p(20.,7.5),p(21.,11.),p(21.,16.)],1.8*s,ink);
                g.rounded(fill(2.,13.,5.,8.),2.*s,ink,None);
                g.rounded(fill(17.,13.,5.,8.),2.*s,ink,None);
            }
            Self::Monitor => {
                g.rounded(fill(2.,4.,20.,13.),2.*s,0,Some(ink));
                g.stroke(&[p(12.,17.),p(12.,21.)],1.5*s,ink);
                g.stroke(&[p(8.,21.),p(16.,21.)],1.5*s,ink);
            }
            Self::Dac => {
                g.rounded(fill(2.,6.,20.,12.),3.*s,0,Some(ink));
                g.circle(fill(6.,10.,4.,4.),ink);
                g.circle(fill(14.,10.,4.,4.),ink);
            }
        }
    }
}

pub(crate) fn button(g: &Painter, p: &Palette, r: RectF, radius: f32, fill: Color, focus: bool) {
    g.rounded(r,radius,fill,focus.then_some(p.focus));
}
pub(crate) fn close(g: &Painter, p: &Palette, x: f32, y: f32, hover: bool, focus: bool) {
    button(g,p,rect(x,y,26.,26.),7.,if hover { p.hover } else { 0 },focus);
    g.stroke(&[point(x+8.,y+8.),point(x+18.,y+18.)],1.5,p.secondary_ink);
    g.stroke(&[point(x+18.,y+8.),point(x+8.,y+18.)],1.5,p.secondary_ink);
}

#[derive(Clone, Copy)]
pub struct SettingsView {
    pub shortcut: Shortcut,
    pub mute_shortcut: Shortcut,
    pub startup: bool,
    pub tray_hover: bool,
    pub capture: bool,
    pub capture_mute: bool,
    pub feedback: &'static str,
    pub theme: Mode,
    pub language: Language,
}
pub const MODES: [Mode; 3] = [Mode::Light, Mode::Dark, Mode::System];
pub fn menu_controls() -> [(Action, RectF);5] {
    [(Action::Open,rect(4.,4.,184.,28.)),(Action::Mixer,rect(4.,32.,184.,28.)),
        (Action::Profiles,rect(4.,60.,184.,28.)),(Action::Settings,rect(4.,88.,184.,28.)),
        (Action::Exit,rect(4.,124.,184.,28.))]
}
pub fn menu(g: &Painter,p: &Palette,hover: Option<Action>,focus: Option<Action>) {
    g.rounded(rect(0.5,0.5,(MENU_WIDTH - 1) as f32,(MENU_HEIGHT - 1) as f32),10.,p.surface,Some(p.line));
    g.fill(rect(10.,118.,(MENU_WIDTH - 20) as f32,1.),p.line);
    for ((action,r), text) in menu_controls().into_iter().zip([tr("Устройства вывода"),tr("Микшер"),tr("Профили"),tr("Настройки"),tr("Выход")]) {
        if hover == Some(action) || focus == Some(action) { g.rounded(r,4.,p.hover,None); }
        g.text(text,rect(r.X+9.,r.Y,r.Width-9.,r.Height),12.,false,0,p.ink);
    }
}

pub fn toast(g: &Painter,p: &Palette,title: &str, text: &str) {
    let w = TOAST_WIDTH as f32;
    g.rounded(rect(0.5,0.5,w-1.,TOAST_HEIGHT as f32-1.),14.,p.surface,Some(p.line));
    g.rounded(rect(12.,12.,28.,28.),8.,p.active_fill,None);
    g.speaker(17.,17.,0.72,p.accent,false,false);
    g.text(title,rect(48.,7.,w-58.,15.),10.,true,0,p.secondary_ink);
    g.text(text,rect(48.,22.,w-58.,19.),12.,true,0,p.ink);
}

pub fn short_name(name: &str) -> &str {
    // Strip generic Windows endpoint prefixes, preserving nested model names such as Realtek(R).
    if let Some((kind, model)) = name.split_once(" (") {
        if matches!(kind, "Динамики" | "Наушники" | "Гарнитура" | "Speakers" | "Headphones" | "Headset") {
            if let Some(model) = model.strip_suffix(')').filter(|m| !m.is_empty()) { return model; }
        }
    }
    name
}

fn tray_name(name: &str) -> &str {
    let model = short_name(name);
    model.strip_suffix(" Gaming Headset").filter(|s| !s.is_empty()).unwrap_or(model)
}

fn tray_status_width(volume: Option<Volume>) -> i32 {
    if volume.is_some_and(|v| v.muted) { 68 } else { 36 }
}

pub fn tray_width(name: &str, volume: Option<Volume>) -> i32 {
    (tray_name(name).chars().count() as i32 * 7 + 56 + tray_status_width(volume)).clamp(170, 340)
}

pub fn tray_popup(g: &Painter, p: &Palette, name: &str, volume: Option<Volume>, adjusting: bool, w: f32) {
    g.use_panel_typography();
    let h = TRAY_HEIGHT as f32;
    let status = tray_status_width(volume) as f32;
    let level = match volume {
        Some(v) if v.muted => tr("Без звука").into(),
        Some(v) => format!("{}%", v.level),
        None => "—".into(),
    };
    g.rounded(rect(0.5, 0.5, w - 1., h - 1.), 9., p.surface, Some(p.line));
    OutputIcon::from_name(name).draw(g, 10., (h - 16.8) / 2., 0.7, p.ink);
    g.text(tray_name(name), rect(34., 0., w - 50. - status, h), 12., true, 0, p.ink);
    g.text(&level, rect(w - 10. - status, 0., status, h), 12., true, 2, p.secondary_ink);
    if let Some(v) = volume.filter(|_| adjusting) {
        let width = w - 22.;
        g.rounded(rect(11., h - 5., width, 2.), 1., p.volume_track, None);
        if !v.muted && v.level > 0 {
            g.rounded(rect(11., h - 5., width * v.level as f32 / 100., 2.), 1., p.tray_level, None);
        }
    }
}
