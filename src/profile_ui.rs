use alloc::{collections::BTreeMap, format, string::String, vec::Vec};
use windows_sys::Win32::Graphics::GdiPlus::RectF;
use crate::{app_picker::Choice, audio::{Device, Volume}, gfx::{point, rect, rgb, Painter, WHITE}, locale::tr, palette::Palette,
    profiles::{Profile, Trigger, LIMIT}, ui::{button, close, draw_output_icon, Action}};

#[derive(Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)]
pub enum Page { List, Mixer, MixerOutputs, AppOutputPick, Edit, Primary, Apps, PickApps, Output, Safety, Fallback, Launch, TriggerPicker }

impl Page {
    pub fn is_app_picker(self) -> bool { matches!(self, Self::PickApps | Self::TriggerPicker) }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum MixerMenu { Outputs, Routing(usize) }

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum EditorTab { Sound, Apps, Trigger }

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum EditorMenu { Primary, Fallback }

#[derive(Clone, PartialEq, Eq)]
pub struct MixerItem {
    pub key: String,
    pub name: String,
    pub exe_path: Option<String>,
    pub volume: Volume,
    pub active: bool,
    pub peak: u8,
    pub count: usize,
    pub expanded: bool,
    pub is_child: bool,
    pub can_route: bool,
    pub routed_id: Option<String>,
    pub routed_name: Option<String>,
    pub instances: Vec<String>,
    pub pids: Vec<u32>,
}

#[derive(Clone)]
pub struct View<'a> {
    pub page: Page,
    pub editor_tab: EditorTab,
    pub editor_menu: Option<EditorMenu>,
    pub list: &'a [Profile],
    pub selected: Option<usize>,
    pub profile_modified: bool,
    pub draft: Option<&'a Profile>,
    pub edit_index: Option<usize>,
    pub editing_existing: bool,
    pub preview_active: bool,
    pub storage_failed: bool,
    pub confirm_delete: bool, pub confirm_exit: bool, pub menu_start: usize,
    pub choices: &'a [Choice],
    pub query: &'a str,
    pub show_popular: bool,
    pub resolved_popular: &'a BTreeMap<usize,String>,
    pub active_trigger: Option<&'a Trigger>,
    pub profile_running: bool,
    pub available_height: f32,
    pub outputs: &'a [Device],
    pub start: usize,
    pub typing: bool,
    pub capturing: bool,
    pub select_text: bool,
    pub error: &'a str,
    pub mixer_output: Option<&'a str>,
    pub mixer_outputs: &'a [Device],
    pub mixer_items: &'a [MixerItem],
    pub mixer_menu: Option<MixerMenu>,
    pub mixer_saving: bool,
    pub mixer_save_name: &'a str,
    pub mixer_master: Option<Volume>,
    pub mixer_active_only: bool,
    pub mixer_query: &'a str,
    pub mixer_active_count: usize,
    pub mixer_total_count: usize,
    pub routing_name: Option<&'a str>,
    pub routing_current: Option<&'a str>,
    pub mixer_loading: bool,
    pub mixer_unavailable: bool,
    pub mixer_incomplete: usize,
    pub mixer_write_failed: bool,
    pub mixer_route_error: Option<(&'a str, &'a str)>,
}

const MAX_ROWS: usize = 8;
const LEFT: f32 = 16.;
const WIDTH: f32 = 294.;
const MIXER_EXTRA_WIDTH: f32 = 64.;
const SLIDER_LEFT: f32 = 23.;
const SLIDER_WIDTH: f32 = 196.;
const MIXER_MASTER_LEFT: f32 = 46.;
const MIXER_MASTER_WIDTH: f32 = 176. + MIXER_EXTRA_WIDTH;
const MIXER_SLIDER_LEFT: f32 = 28.;
const MIXER_SLIDER_WIDTH: f32 = 230. + MIXER_EXTRA_WIDTH;
const CLOSE_X: f32 = 286.;
const HEADER_Y: f32 = 16.;

pub fn window_width(page: Page) -> i32 {
    crate::ui::PANEL_WIDTH + extra_width(page) as i32
}

fn extra_width(page: Page) -> f32 {
    if matches!(page, Page::Mixer | Page::MixerOutputs | Page::AppOutputPick) { MIXER_EXTRA_WIDTH } else { 0. }
}

impl View<'_> {
    pub fn menu_index(&self, slot: usize, pinned: bool) -> usize {
        let count = if self.editor_menu.is_some() { self.outputs.len() } else { self.mixer_outputs.len() };
        let reserved = usize::from(pinned);
        slot - reserved + self.menu_start.min((count + reserved).saturating_sub(6))
    }
    pub fn preview_label(&self) -> &'static str {
        tr(if self.preview_active { "Отмена" } else { "Проверить профиль" })
    }

    pub fn count(&self) -> usize {
        match self.page {
            Page::List => self.list.len(),
            Page::Mixer => self.mixer_items.len(),
            Page::Edit => self.draft.map_or(0, |profile| profile.apps.len()),
            Page::Apps => self.draft.map_or(0, |profile| profile.apps.len()),
            Page::PickApps | Page::TriggerPicker => self.choices.len(),
            Page::Output | Page::Fallback | Page::MixerOutputs | Page::AppOutputPick => self.outputs.len(),
            _ => 0,
        }
    }
    pub fn height(&self) -> i32 {
        match self.page {
            Page::List | Page::Mixer => crate::shell::HEIGHT,
            Page::Edit if self.confirm_delete => 174,
            Page::Edit | Page::PickApps | Page::TriggerPicker => crate::shell::HEIGHT,
            Page::Primary => 301,
            Page::Safety => if self.draft.is_some_and(|p| p.fallback.is_some()) {332} else {219},
            Page::Launch => 341,
            _ => (144. + self.route_extra() + self.search_extra()
                + self.count().clamp(1,self.rows()) as f32 * self.row_step()) as i32,
        }
    }
    pub fn rows(&self) -> usize {
        if self.page == Page::List {
            return 5;
        }
        if self.page == Page::Mixer {
            return 3;
        }
        if self.page == Page::Edit {
            return 4;
        }
        if self.page.is_app_picker() {
            return if self.page == Page::PickApps { 4 } else { 5 };
        }
        (((self.available_height - 164. - self.route_extra() - self.search_extra()) / self.row_step()) as usize).clamp(1,MAX_ROWS)
    }
    fn row_step(&self) -> f32 {
        match self.page { Page::List => 84., Page::Mixer => 62., Page::Apps => 48., _ => 39. }
    }
    fn mixer_extra(&self) -> f32 { if self.page == Page::Mixer { 95. } else { 0. } }
    fn route_extra(&self) -> f32 { if self.page == Page::AppOutputPick { 39. } else { 0. } }
    fn search_extra(&self) -> f32 {
        if self.page.is_app_picker() { 73. } else { 0. }
    }
    fn row_y(&self, row: usize) -> f32 { 87. + self.mixer_extra() + self.route_extra() + self.search_extra() + row as f32 * self.row_step() }
    fn footer(&self) -> f32 { self.height() as f32 - 46. }
}

pub fn slider_level(page: Page, action: Action, x: f32) -> i32 {
    let (left, width) = match (page, action) {
        (Page::Mixer, Action::MixerMaster) => (MIXER_MASTER_LEFT, MIXER_MASTER_WIDTH),
        (Page::Mixer, Action::AppVolume(_)) => crate::mixer_ui::track(false),
        (Page::Edit, _) => (crate::editor_ui::TRACK_LEFT, crate::editor_ui::TRACK_WIDTH),
        _ => (SLIDER_LEFT, SLIDER_WIDTH),
    };
    ((x - left) * 100. / width + 0.5).clamp(0., 100.) as i32
}
fn bar(y: f32) -> RectF { rect(SLIDER_LEFT-6.,y-9.,SLIDER_WIDTH+12.,18.) }
fn header(x: f32) -> RectF { rect(x,HEADER_Y,26.,26.) }
fn field(y: f32) -> RectF { rect(LEFT,y,WIDTH,31.) }
fn command(y: f32) -> RectF { rect(LEFT,y,WIDTH,32.) }

pub fn controls(v: &View) -> Vec<(Action, RectF)> {
    let extra = extra_width(v.page);
    if v.page == Page::Edit && v.confirm_delete {
        return alloc::vec![
            (Action::ProfileCancelDelete, rect(LEFT,v.footer(),142.,32.)),
            (Action::ProfileDelete, rect(168.,v.footer(),142.,32.)),
        ];
    }
    let mut controls = alloc::vec![(Action::ProfileBack,header(16.)), (Action::Close,header(CLOSE_X + extra))];
    match v.page {
        Page::List | Page::Mixer => {
            let tab = if v.page == Page::List {Action::Mixer} else {Action::Profiles};
            controls.push((tab, rect(208. + extra,HEADER_Y,73.,26.)));
            if v.page == Page::List && v.profile_running {
                controls.push((Action::ProfileDeactivate,rect(216.,58.,94.,22.)));
            }
            if v.page == Page::Mixer {
                controls.push((Action::MixerOutputs, rect(LEFT, 56., 258. + extra, 30.)));
                controls.push((Action::MixerSwitchNext, rect(278. + extra, 56., 32., 30.)));
                if v.mixer_master.is_some() {
                    controls.push((Action::MixerMaster, rect(MIXER_MASTER_LEFT - 6., 96., MIXER_MASTER_WIDTH + 12., 26.)));
                    controls.push((Action::MixerMasterMute, rect(266. + extra, 96., 38., 26.)));
                }
                controls.push((Action::MixerQuery, rect(LEFT, 132., 198. + extra, 26.)));
                controls.push((Action::MixerActiveOnly, rect(218. + extra, 132., 92., 26.)));
                controls.push((Action::MixerSaveProfile, rect(LEFT, v.footer(), 256. + extra, 32.)));
                controls.push((Action::MixerRefresh, rect(278. + extra, v.footer(), 32., 32.)));
            }
        }
        Page::AppOutputPick => {
            controls.push((Action::AppOutputDefault, rect(LEFT, 83., WIDTH + extra, 32.)));
            controls.push((Action::ProfileCancelSelection,rect(LEFT,v.footer(),WIDTH+extra,32.)));
        }
        Page::Edit => {
            setting(&mut controls, Action::ProfileName, Help::Name, field(78.));
            for (i, (action, help)) in [
                (Action::ProfilePrimary, Help::Output), (Action::ProfileApps, Help::Apps),
                (Action::ProfileSafety, Help::Fallback), (Action::ProfileLaunch, Help::Launch),
            ].into_iter().enumerate() {
                setting(&mut controls, action, help, tile(i,120.,82.));
            }
            controls.extend([
                (Action::ProfilePreview,rect(LEFT,298.,142.,31.)),
                (Action::ProfileSave,rect(168.,298.,142.,31.)),
            ]);
            if v.editing_existing { controls.push((Action::ProfileDelete,rect(LEFT,338.,142.,24.))); }
        }
        Page::Primary => {
            setting(&mut controls, Action::ProfileOutput, Help::Output, field(80.));
            controls.push((Action::ProfileMaster,bar(144.)));
            setting(&mut controls, Action::ProfileMasterMute, Help::Mute, field(166.));
            controls.push((Action::ProfilePrimaryCap,bar(229.)));
            controls.extend([tip(Help::Master, 119.), tip(Help::Cap, 204.), (Action::ProfileDone,command(v.footer()))]);
        }
        Page::Safety => {
            setting(&mut controls,Action::ProfileFallback,Help::Fallback,field(80.));
            if v.draft.is_some_and(|profile| profile.fallback.is_some()) {
                controls.extend([(Action::ProfileFallbackLevel,bar(144.)), tip(Help::FallbackLevel,119.),
                    (Action::ProfileFallbackCap,bar(198.)), tip(Help::FallbackCap,173.)]);
                setting(&mut controls,Action::ProfileReconnect,Help::Reconnect,field(232.));
            } else {
                setting(&mut controls,Action::ProfileReconnect,Help::Reconnect,field(124.));
            }
            controls.push((Action::ProfileDone,command(v.footer())));
        }
        Page::Launch => {
            setting(&mut controls,Action::ProfileShortcut,Help::Shortcut,field(79.));
            setting(&mut controls,Action::ProfileTrigger,Help::Trigger,field(120.));
            setting(&mut controls,Action::ProfileRequireOutput,Help::RequireOutput,field(161.));
            controls.extend([(Action::ProfilePriority(-1),rect(215.,202.,23.,31.)),
                (Action::ProfilePriority(1),rect(263.,202.,23.,31.)),tip(Help::Priority,209.)]);
            setting(&mut controls,Action::ProfileAutoReturn,Help::AutoReturn,field(243.));
            controls.push((Action::ProfileDone,command(v.footer())));
        }
        Page::Apps => {
            controls.push((Action::ProfileImportApps,rect(LEFT,v.footer(),139.,32.)));
            controls.push((Action::Help(Help::Copy),rect(288.,v.footer()+5.,22.,22.)));
            controls.push((Action::ProfileCopyMixer,rect(163.,v.footer(),122.,32.)));
        }
        Page::PickApps | Page::TriggerPicker => {
            controls.extend([
                (Action::ProfileAppSource(false),rect(LEFT,83.,127.,28.)),
                (Action::ProfileAppSource(true),rect(149.,83.,127.,28.)),
                (Action::ProfileBrowseExe,rect(LEFT,v.footer(),142.,32.)),
            ]);
            if !v.show_popular { controls.push((Action::ProfileRefreshApps,rect(282.,83.,28.,28.))); }
            setting(&mut controls,Action::ProfileQuery,Help::Search,field(119.));
            let right = if v.page == Page::PickApps {Action::ProfileDone} else {Action::ProfileTriggerClear};
            controls.push((right,rect(168.,v.footer(),142.,32.)));
        }
        Page::Fallback => controls.extend([
            (Action::ProfileCancelSelection,rect(LEFT,v.footer(),142.,32.)),
            (Action::ProfileMuteFallback,rect(168.,v.footer(),142.,32.)),
        ]),
        Page::MixerOutputs | Page::Output => controls.push((Action::ProfileCancelSelection,rect(LEFT,v.footer(),WIDTH+extra,32.))),
    }
    let can_create = v.page == Page::List && !v.storage_failed && v.list.len() < LIMIT;
    if can_create { controls.push((Action::ProfileCapture,tile(0,v.row_y(0),76.))); }
    let reserved = usize::from(can_create);
    for (row, index) in (v.start..(v.start + v.rows() - reserved).min(v.count() - reserved)).enumerate() {
        let y = v.row_y(row);
        match v.page {
            Page::List => {
                let r = tile(row+reserved,v.row_y(0),76.);
                controls.push((Action::ProfileEdit(index),rect(r.X+r.Width-30.,r.Y+6.,24.,23.)));
                controls.push((Action::ProfileApply(index),r));
            }
            Page::Mixer => {
                let item = &v.mixer_items[index];
                let x0 = if item.is_child { 22. } else { LEFT };
                let w0 = if item.is_child { 288. + extra } else { WIDTH + extra };
                if item.count > 1 && !item.is_child {
                    controls.push((Action::AppToggleGroup(index), rect(x0 + w0 - 176., y + 5., 28., 22.)));
                }
                if item.can_route {
                    controls.push((Action::AppOutput(index), rect(x0 + w0 - 144., y + 5., 110., 22.)));
                }
                controls.push((Action::AppMute(index), rect(x0 + w0 - 30., y + 5., 24., 22.)));
                controls.push((Action::AppVolume(index), rect(MIXER_SLIDER_LEFT - 6., y + 29., MIXER_SLIDER_WIDTH + 12., 22.)));
            }
            Page::Apps => {
                controls.push((Action::AppVolume(index),bar(y+32.)));
                controls.push((Action::AppMute(index),rect(260.,y+11.,v_mute_width(v.page),27.)));
                controls.push((Action::AppForget(index),rect(286.,y+11.,24.,27.)));
                controls.push((Action::Help(Help::AppRow(index)),rect(244.,y-3.,21.,21.)));
            }
            Page::Output | Page::Fallback => controls.push((Action::ProfileOutputPick(index),field(y))),
            Page::MixerOutputs => controls.push((Action::MixerOutputPick(index),rect(LEFT,y,WIDTH+extra,31.))),
            Page::AppOutputPick => controls.push((Action::AppOutputPick(index),rect(LEFT,y,WIDTH+extra,31.))),
            Page::PickApps | Page::TriggerPicker => controls.push((Action::ProfileAppPick(index),rect(LEFT,y,WIDTH,34.))),
            _ => (),
        }
    }
    controls
}

fn tile(index: usize, y: f32, height: f32) -> RectF {
    rect(LEFT + (index%2) as f32*151.,y + (index/2) as f32*(height+8.),143.,height)
}

fn setting(controls: &mut Vec<(Action,RectF)>, action: Action, help: Help, r: RectF) {
    controls.extend([
        (Action::Help(help),rect(r.X+r.Width-25.,r.Y+3.,22.,22.)),
        (action,r),
    ]);
}

fn tip(help: Help, y: f32) -> (Action,RectF) {
    (Action::Help(help),rect(287.,y-2.,22.,22.))
}

fn v_mute_width(page: Page) -> f32 { if page == Page::Apps {23.} else {42.} }

pub fn draw(g: &Painter, p: &Palette, v: &View, hover: Option<Action>, focus: Option<Action>) {
    let extra = extra_width(v.page);
    g.use_panel_typography();
    g.gradient(rect(0.5,0.5,325.+extra,v.height() as f32-1.),18.,p.glass_start,p.glass_end,p.glass_edge);
    if v.page == Page::Edit && v.confirm_delete {
        g.text(tr("Удалить профиль?"), rect(LEFT, 15., WIDTH, 30.), 16., true, 0, p.ink);
        if let Some(profile) = v.edit_index.and_then(|index| v.list.get(index)) {
            g.text(&profile.name, rect(LEFT, 53., WIDTH, 23.), 12., true, 0, p.ink);
        }
        let message = if v.error.is_empty() { tr("Профиль исчезнет из списка.") } else { v.error };
        g.wrapped_text(message, rect(LEFT, 82., WIDTH, 34.), 11.5, p.secondary_ink);
        for (action, r) in controls(v) {
            let delete = action == Action::ProfileDelete;
            let fill = match (delete, hover == Some(action)) {
                (true, true) => rgb(0x9E241E),
                (true, false) => rgb(0xB52E26),
                (false, true) => p.hover,
                (false, false) => p.elevated,
            };
            button(g,p,r,8.,fill,focus == Some(action));
            let label = if delete { tr("Удалить") } else { tr("Отмена") };
            g.text(label,r,11.5,true,1,if delete { WHITE } else { p.ink });
        }
        return;
    }
    let title = match v.page {
        Page::List => tr("Профили звука"), Page::Mixer => tr("Микшер"),
        Page::MixerOutputs => tr("Выход Windows"),
        Page::AppOutputPick => v.routing_name.unwrap_or(tr("Выход звука")),
        Page::Edit if !v.editing_existing => tr("Новый профиль"),
        Page::Edit => tr("Редактировать профиль"), Page::Apps => tr("Громкость приложений"),
        Page::PickApps => tr("Выбрать приложения"),
        Page::Output | Page::Primary => tr("Основное устройство"), Page::Fallback => tr("Запасное устройство"),
        Page::Safety => tr("Если устройство отключится"), Page::Launch => tr("Когда включать профиль"),
        Page::TriggerPicker => tr("Приложение для профиля"),
    };
    g.text(title,rect(52.,HEADER_Y,if matches!(v.page,Page::List | Page::Mixer) {152.+extra} else {224.+extra},26.),16.,true,0,p.ink);
    let icon_x = 29.;
    let icon_y = 29.;
    button(g,p,header(16.),7.,if hover == Some(Action::ProfileBack) {p.hover} else {p.elevated},
        focus == Some(Action::ProfileBack));
    g.stroke(&[point(icon_x+4.,icon_y),point(icon_x-4.,icon_y)],1.5,p.ink);
    g.stroke(&[point(icon_x,icon_y-4.),point(icon_x-4.,icon_y),point(icon_x,icon_y+4.)],1.5,p.ink);
    close(g,p,CLOSE_X+extra,HEADER_Y,hover == Some(Action::Close),focus == Some(Action::Close));
    g.fill(rect(LEFT,54.,WIDTH+extra,1.),p.line);

    let auto_status = v.active_trigger.map(|trigger| format!("{} · {}",tr("Авто"),trigger.name));
    let hint = if !v.error.is_empty() { v.error } else { match v.page {
        Page::List => if v.list.is_empty() { tr("Сохраните громкость и устройства в профиле.") }
            else if v.profile_running { auto_status.as_deref().unwrap_or(tr("Профиль включён")) }
            else { tr("Нажмите на профиль, чтобы включить его.") },
        Page::Mixer => "",
        Page::Edit if v.preview_active => tr("Профиль включён временно."),
        Page::MixerOutputs => tr("Выберите устройство вывода для Windows."),
        Page::AppOutputPick => tr("Выберите устройство для звука этого приложения"),
        Page::Apps => tr("Профиль запоминает громкость каждого приложения."),
        Page::PickApps | Page::TriggerPicker if v.show_popular => tr("Выберите приложение из списка"),
        Page::PickApps => tr("Запущенные приложения"),
        Page::TriggerPicker => tr("Профиль включится, когда вы запустите это приложение"),
        Page::Output => tr("Выберите устройство для этого профиля"),
        Page::Fallback => tr("Выберите устройство на случай отключения основного"),
        _ => "",
    }};
    if v.page == Page::Mixer {
        g.rounded(rect(LEFT, 92., WIDTH+extra, 34.), 8., p.card_fill, Some(p.card_edge));
        let count = format!("{}: {}", tr("В списке"), v.mixer_items.len());
        g.text(&count, rect(LEFT, 163., 110., 16.), 10., true, 0, p.secondary_ink);
        let status = if let Some((name, error)) = v.mixer_route_error {
            format!("{name} · {error}")
        } else if v.mixer_write_failed {
            tr("Не удалось изменить громкость.").into()
        } else if v.mixer_incomplete > 0 {
            format!("{}: {}",tr("Недоступно"),v.mixer_incomplete)
        } else { "".into() };
        g.text(&status, rect(128., 163., 182.+extra, 16.), 10., false, 2, p.secondary_ink);
        for (row, index) in (v.start..(v.start + v.rows()).min(v.count())).enumerate() {
            let item = &v.mixer_items[index];
            let y = v.row_y(row);
            let x0 = if item.is_child { 22. } else { LEFT };
            let w0 = if item.is_child { 288.+extra } else { WIDTH+extra };
            let card = rect(x0, y, w0, 56.);
            let edge = if item.active { p.hover_edge } else { p.card_edge };
            let fill = if item.active { p.active_fill } else { p.card_fill };
            g.rounded(card, 9., fill, Some(edge));
            if item.is_child {
                g.rounded(rect(LEFT + 1., y + 10., 2.5, 36.), 1.2, p.accent, None);
            }
            let drawn = item.exe_path.as_deref().is_some_and(|path| g.app_icon(path, x0 + 8., y + 7., 18.));
            if !drawn {
                g.rounded(rect(x0 + 8., y + 7., 18., 18.), 5., p.elevated, Some(p.border));
                g.speaker(x0 + 10.5, y + 9.5, 0.54, p.secondary_ink, false, false);
            }
            let right_reserved = if item.count > 1 && !item.is_child { 180. }
                else if item.can_route { 148. } else { 36. };
            if item.active {
                g.circle(rect(x0 + 29., y + 13., 5., 5.), p.success);
            }
            let title_x = x0 + if item.active { 38. } else { 31. };
            let title_w = (x0 + w0 - right_reserved - title_x).max(40.);
            g.text(&item.name, rect(title_x, y + 6., title_w, 20.), 11.5, true, 0, p.ink);
        }
    } else {
        g.text(hint,rect(LEFT,59.,if v.page == Page::List && v.profile_running {196.} else {WIDTH+extra},18.),
            10.5,false,0,p.secondary_ink);
    }
    if v.count() == 0 && !matches!(v.page, Page::Edit | Page::Primary | Page::Safety | Page::Launch) {
        let text = match v.page {
            Page::Mixer if v.mixer_loading => tr("Загрузка микшера…"),
            Page::Mixer if v.mixer_unavailable => tr("Не удалось загрузить данные микшера."),
            Page::Mixer if v.mixer_output.is_none() => tr("Нет устройств вывода"),
            Page::Mixer if v.mixer_active_only && v.mixer_total_count > 0 => tr("Сейчас ни одно приложение не играет."),
            Page::Mixer if !v.mixer_query.trim().is_empty() => tr("Ничего не найдено"),
            Page::Mixer => tr("Включите звук в приложении, чтобы оно появилось здесь."),
            Page::Apps => tr("Добавьте приложения в профиль."),
            Page::PickApps | Page::TriggerPicker if !v.query.is_empty() => tr("Ничего не найдено"),
            Page::PickApps | Page::TriggerPicker => tr("Запустите приложение или укажите его файл .exe."),
            Page::Output | Page::Fallback | Page::MixerOutputs | Page::AppOutputPick => tr("Других устройств вывода нет."),
            _ => "",
        };
        g.text(text,rect(LEFT,v.row_y(0)+4.,WIDTH+extra,28.),12.,false,1,p.secondary_ink);
    }
    let control = |action: Action, r: RectF, text: &str, primary: bool| {
        let fill = if hover == Some(action) {p.hover} else if primary {p.primary} else {p.elevated};
        let ink = if primary && hover != Some(action) { WHITE } else { p.ink };
        button(g,p,r,8.,fill,focus == Some(action));
        g.text(text,rect(r.X+3.,r.Y,r.Width-6.,r.Height),11.5,true,1,ink);
    };
    for (action, r) in controls(v) {
        match action {
            Action::Profiles => control(action,r,tr("Профили"),false),
            Action::Mixer => control(action,r,tr("Микшер"),false),
            Action::MixerOutputs => {
                button(g,p,r,8.,if hover == Some(action) {p.hover} else {p.elevated},focus == Some(action));
                let out_name = v.mixer_output.unwrap_or("—");
                draw_output_icon(g, out_name, r.X + 8., r.Y + 6., 0.72, p.accent);
                g.text(tr("Выход Windows"), rect(r.X + 30., r.Y + 1., r.Width - 52., 13.), 10., false, 0, p.secondary_ink);
                g.text(out_name, rect(r.X + 30., r.Y + 13., r.Width - 52., 16.), 11.5, true, 0, p.ink);
                g.text("›", rect(r.X + r.Width - 19., r.Y, 14., r.Height), 14., true, 1, p.accent);
            }
            Action::MixerSwitchNext => {
                button(g, p, r, 8., if hover == Some(action) {p.hover} else {p.elevated}, focus == Some(action));
                g.text("⇄", r, 13.5, true, 1, p.accent);
            }
            Action::MixerMaster => {
                let y = r.Y + r.Height / 2.;
                g.speaker(LEFT + 7., y - 8., 0.72, p.ink, false, false);
                let muted = v.mixer_master.is_some_and(|m| m.muted);
                let level = v.mixer_master.map_or(0, |m| m.level);
                draw_track(g, p, MIXER_MASTER_LEFT, y, MIXER_MASTER_WIDTH, level, 0, muted, 13., focus == Some(action), r);
                let label = v.mixer_master.map_or_else(|| "—".into(), |m| format!("{}%", m.level));
                g.text(&label, rect(226.+extra, y - 10., 34., 20.), 11., true, 2, p.ink);
            }
            Action::MixerMasterMute => {
                let muted = v.mixer_master.is_some_and(|m| m.muted);
                mute(g, p, r, muted, hover == Some(action), focus == Some(action));
            }
            Action::MixerQuery => {
                button(g, p, r, 7., if hover == Some(action) {p.hover} else {p.elevated}, focus == Some(action) || v.typing);
                let text = if v.typing && !v.select_text { format!("{}│", v.mixer_query) }
                    else if v.mixer_query.is_empty() { tr("Поиск приложений…").into() }
                    else { v.mixer_query.into() };
                if v.typing && v.select_text && !v.mixer_query.is_empty() {
                    let tint = (p.accent & 0x00FFFFFF) | 0x33000000;
                    g.rounded(rect(r.X + 6., r.Y + 4., r.Width - 12., r.Height - 8.), 4., tint, None);
                }
                g.text(&text, rect(r.X + 8., r.Y, r.Width - 16., r.Height), 11., false, 0,
                    if !v.typing && v.mixer_query.is_empty() { p.secondary_ink } else { p.ink });
            }
            Action::MixerActiveOnly => {
                let label = if v.mixer_active_only {
                    format!("{} ({})", tr("Активные"), v.mixer_active_count)
                } else {
                    format!("{} ({})", tr("Все"), v.mixer_total_count)
                };
                let fill = if hover == Some(action) { p.hover }
                    else if v.mixer_active_only { p.primary } else { p.elevated };
                let ink = if v.mixer_active_only && hover != Some(action) { WHITE } else { p.ink };
                button(g, p, r, 7., fill, focus == Some(action));
                g.text(&label, rect(r.X + 3., r.Y, r.Width - 6., r.Height), 10.5, true, 1, ink);
            }
            Action::MixerSaveProfile => control(action, r, tr("Сохранить как профиль"), true),
            Action::MixerRefresh => control(action, r, "↻", false),
            Action::AppToggleGroup(i) => {
                let item = &v.mixer_items[i];
                let fill = if hover == Some(action) { p.hover } else { p.elevated };
                button(g, p, r, 6., fill, focus == Some(action));
                let label = format!("×{}{}", item.count, if item.expanded { "▴" } else { "▾" });
                g.text(&label, r, 9.5, true, 1, p.accent);
            }
            Action::AppOutput(i) => {
                let item = &v.mixer_items[i];
                let custom = item.routed_name.is_some();
                let fill = if hover == Some(action) { p.hover }
                    else if custom { p.selected } else { p.elevated };
                button(g, p, r, 6., fill, focus == Some(action));
                let label = item.routed_name.as_deref().unwrap_or(tr("По умолчанию"));
                g.text(tr("Выход приложения"), rect(r.X + 5., r.Y, r.Width - 18., 10.), 8.5, false, 0, p.secondary_ink);
                g.text(label, rect(r.X + 5., r.Y + 10., r.Width - 18., 12.), 9.5, custom, 0,
                    if custom { p.accent } else { p.secondary_ink });
                g.text("▾", rect(r.X + r.Width - 13., r.Y, 10., r.Height), 9.5, true, 1,
                    if custom { p.accent } else { p.secondary_ink });
            }
            Action::AppOutputDefault => {
                let selected = v.routing_current.is_none();
                let fill = if hover == Some(action) { p.hover } else if selected { p.selected } else { p.card_fill };
                button(g, p, r, 7., fill, focus == Some(action));
                g.text(tr("Устройство Windows"), rect(r.X + 10., r.Y, r.Width - 36., r.Height), 11.5, true, 0, p.ink);
                if selected {
                    g.text("✓", rect(r.X + r.Width - 26., r.Y, 18., r.Height), 12., true, 1, p.accent);
                }
            }
            Action::ProfileCapture => {
                button(g,p,r,10.,if hover == Some(action) {p.hover} else {p.elevated},focus == Some(action));
                g.text("+",rect(r.X,r.Y+8.,r.Width,29.),22.,true,1,p.accent);
                g.text(tr("Новый профиль"),rect(r.X+5.,r.Y+38.,r.Width-10.,25.),11.5,true,1,p.ink);
            }
            Action::ProfileImportApps => control(action,r,tr("Добавить приложения"),true),
            Action::ProfileCopyMixer => control(action,r,tr("Копировать из микшера"),false),
            Action::ProfilePreview => control(action,r,v.preview_label(),false),
            Action::ProfileTriggerClear => control(action,r,tr("Только вручную"),false),
            Action::ProfileBrowseExe => control(action,r,tr("Обзор…"),false),
            Action::ProfileAppSource(popular) => {
                control(action,r,if popular {tr("Популярные")} else {tr("Запущенные")},v.show_popular == popular);
            }
            Action::ProfileDone => control(action,r,tr("Готово"),true),
            Action::ProfileCancelSelection => control(action,r,tr("Отмена"),false),
            Action::ProfileRefreshApps => control(action,r,"↻",false),

            Action::ProfileMuteFallback => control(action,r,tr("Отключать звук"),true),
            Action::ProfileSave => control(action,r,if v.editing_existing {tr("Сохранить")} else {tr("Создать профиль")},true),
            Action::ProfileDeactivate => control(action,r,tr("Выключить профиль"),false),
            Action::ProfileDelete => control(action,r,tr("Удалить профиль"),false),

            Action::ProfileApply(i) => {
                let profile = &v.list[i];
                let active = v.selected == Some(i);
                button(g,p,r,10.,if active {p.active_fill} else if hover == Some(action) {p.hover} else {p.card_fill},
                    focus == Some(action));
                g.text(&profile.name,rect(r.X+9.,r.Y+8.,r.Width-44.,19.),12.,true,0,p.ink);
                g.text(&profile.output.name,rect(r.X+9.,r.Y+29.,r.Width-18.,16.),10.,false,0,p.secondary_ink);
                let level = if profile.volume.muted {tr("Без звука").into()} else {
                    format!("{}%", profile.volume.level.min(profile.primary_cap.into()))
                };
                g.text(&level,rect(r.X+9.,r.Y+51.,r.Width-18.,17.),11.,true,0,if active {p.accent} else {p.ink});
                if active {
                    g.circle(rect(r.X+r.Width-16.,r.Y+57.,6.,6.),p.accent);
                }
            }
            Action::ProfileOutputPick(i) | Action::MixerOutputPick(i) | Action::AppOutputPick(i) => {
                let selected = match v.page {
                    Page::MixerOutputs => v.outputs[i].selected,
                    Page::AppOutputPick => v.routing_current.is_some_and(|id| v.outputs[i].id.eq_ignore_ascii_case(id)),
                    _ => false,
                };
                let fill = if hover == Some(action) {p.hover} else if selected {p.selected} else {p.card_fill};
                button(g,p,r,7.,fill,focus == Some(action));
                draw_output_icon(g, &v.outputs[i].name, r.X + 8., r.Y + 7., 0.72, if selected { p.accent } else { p.ink });
                g.text(&v.outputs[i].name,rect(r.X+30.,r.Y,r.Width-58.,r.Height),11.5,true,0,p.ink);
                if selected {
                    g.text("✓", rect(r.X + r.Width - 24., r.Y, 18., r.Height), 12., true, 1, p.accent);
                }
            }
            Action::ProfileAppPick(i) => {
                let choice = &v.choices[i];
                let key = match choice {
                    Choice::Running(app) => Some(app.key.as_str()),
                    Choice::Popular(i) => v.resolved_popular.get(i).map(String::as_str),
                };
                let checked = key.is_some_and(|key| v.draft.is_some_and(|draft| {
                    if v.page == Page::TriggerPicker {
                        draft.automation.trigger.as_ref().is_some_and(|app| crate::app_picker::same_application(&app.key,key))
                    } else { draft.apps.iter().any(|app| crate::app_picker::same_application(&app.key,key)) }
                }));
                button(g,p,r,7.,if hover == Some(action) {p.hover} else if checked {p.active_fill} else {p.card_fill},
                    focus == Some(action));
                let box_rect = rect(r.X+r.Width-27.,r.Y+8.,18.,18.);
                g.rounded(box_rect,4.,if checked {p.primary} else {p.surface},if checked {None} else {Some(p.border)});
                g.text(if checked {"✓"} else {"+"},box_rect,13.,true,1,if checked {WHITE} else {p.accent});
                g.text(choice.name(),rect(r.X+9.,r.Y,r.Width-48.,r.Height),11.5,true,0,p.ink);
            }
            Action::AppVolume(i) => {
                if v.page == Page::Mixer {
                    let item = &v.mixer_items[i];
                    let y = r.Y + 9.;
                    draw_track(g, p, MIXER_SLIDER_LEFT, y, MIXER_SLIDER_WIDTH,
                        item.volume.level, item.peak, item.volume.muted, 13., focus == Some(action), r);
                    let pct_x = if item.is_child { 262.+extra } else { 264.+extra };
                    let text = format!("{}%", item.volume.level);
                    g.text(&text, rect(pct_x, y - 9., 40., 18.), 10.5, true, 2,
                        if item.volume.muted { p.secondary_ink } else { p.ink });
                } else {
                    let app = &v.draft.unwrap().apps[i];
                    let y = r.Y-21.;
                    let status = if app.volume.muted {tr("Без звука")} else {""};
                    let title_width = if status.is_empty() {228.} else {174.};
                    g.text(app.display_name(),rect(LEFT,y,title_width,19.),11.5,true,0,p.ink);
                    if !status.is_empty() {
                        g.text(status,rect(190.,y,51.,19.),9.5,false,2,p.secondary_ink);
                    }
                    slider(g,p,r,app.volume.level,app.volume.muted,focus == Some(action));
                }
            }
            Action::AppMute(i) => {
                let muted = if v.page == Page::Apps { v.draft.unwrap().apps[i].volume.muted }
                    else { v.mixer_items[i].volume.muted };
                mute(g,p,r,muted,hover == Some(action),focus == Some(action));
            }
            Action::AppForget(_) => control(action,r,"×",false),
            _ => (),
        }
    }
    if let Some(profile) = v.draft {
        draw_settings(g,p,v,profile,hover,focus);
    }
    for (action,r) in controls(v) {
        match action {
            Action::ProfileEdit(_) => control(action,r,"✎",false),
            Action::Help(_) => draw_help(g,p,r,hover == Some(action),focus == Some(action)),
            _ => (),
        }
    }
    if v.count() > v.rows() {
        let rows = if v.page == Page::List {v.rows()/2} else {v.rows()};
        let track = rows as f32 * v.row_step() - 6.;
        let thumb = (track * v.rows() as f32/v.count() as f32).max(11.);
        let y = v.row_y(0) + (track-thumb)*v.start as f32/(v.count()-v.rows()) as f32;
        g.rounded(rect(318.+extra,y,2.,thumb),1.,p.secondary_ink,None);
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Help {
    Name, Output, Apps, Fallback, Launch, Master, Mute, Cap, FallbackLevel, FallbackCap,
    Reconnect, Shortcut, Trigger, RequireOutput, Priority, AutoReturn, Copy, Search, AppRow(usize),
}

impl Help {
    pub fn text(self) -> &'static str {
        match self {
            Self::Name => t("Это название видно в списке профилей и в уведомлениях.", "This name appears in the profile list and in notifications."),
            Self::Output => t("Сюда пойдёт звук, когда вы включите профиль.", "This device plays audio when the profile turns on."),
            Self::Apps => t("Настройте громкость отдельно для каждого приложения.", "Set the volume for each app, or mute it."),
            Self::Fallback => t("Если основное устройство отключится, звук пойдёт на запасное. Если запасного нет, звук отключится.", "If the main device disconnects, audio switches to the backup. Without a backup, audio is muted."),
            Self::Launch => t("Назначьте сочетание клавиш или выберите приложение, которое будет включать профиль.", "Set a shortcut or choose an app that turns on this profile."),
            Self::Master => t("Такой будет громкость основного устройства при включении профиля.", "This is the main device's volume when the profile turns on."),
            Self::Mute => t("Когда профиль включится, основное устройство будет без звука.", "Mute the main device when the profile turns on."),
            Self::Cap => t("Основное устройство не станет громче этого уровня, пока включён профиль.", "The main device can't go above this volume while the profile is on."),
            Self::FallbackLevel => t("Такой будет громкость при переключении на запасное устройство.", "This is the volume when audio switches to the backup device."),
            Self::FallbackCap => t("Запасное устройство не станет громче этого уровня, пока включён профиль.", "The backup device can't go above this volume while the profile is on."),
            Self::Reconnect => t("Вернуть звук на основное устройство, когда оно снова подключится.", "Switch audio back when the main device reconnects."),
            Self::Shortcut => t("Это сочетание включает профиль даже при закрытой панели.", "Use this shortcut to turn on the profile even when the panel is closed."),
            Self::Trigger => t("Профиль включается, пока выбранное приложение запущено.", "Turn on this profile while the selected app is running."),
            Self::RequireOutput => t("Включать профиль автоматически, только если основное устройство подключено.", "Turn on this profile automatically only when the main device is connected."),
            Self::Priority => t("Если подходят несколько профилей, включится профиль с наибольшим приоритетом.", "If several profiles match, the one with the highest priority turns on."),
            Self::AutoReturn => t("Когда приложение закроется, вернуть прежние настройки звука, если вы не переключали звук вручную.", "Restore the previous audio settings when the app closes, unless you switched audio manually."),
            Self::Copy => t("Перенести громкость приложений из микшера и запомнить, у каких выключен звук.", "Copy each app's volume and whether it's muted from the mixer."),
            Self::Search => t("Введите название приложения или имя его файла .exe.", "Search by app name or .exe filename."),
            Self::AppRow(_) => t("Ползунок регулирует громкость, динамик включает и выключает звук, крестик убирает приложение.", "Use the slider for volume, the speaker to mute or unmute, and × to remove the app."),
        }
    }
}

pub fn draw_help(g: &Painter, p: &Palette, r: RectF, hover: bool, focus: bool) {
    if hover || focus { button(g,p,r,6.,p.hover,focus); }
    g.rounded(rect(r.X+(r.Width-14.)/2.,r.Y+(r.Height-14.)/2.,14.,14.),7.,0,Some(p.accent));
    g.text("!",r,10.,true,1,p.accent);
}

pub fn draw_tooltip(g: &Painter, p: &Palette, help: Help, anchor: RectF, panel_height: f32) {
    const HEIGHT: f32 = 58.;
    const GAP: f32 = 6.;
    let below = anchor.Y + anchor.Height + GAP;
    let y = if below + HEIGHT <= panel_height - LEFT { below } else { anchor.Y - GAP - HEIGHT };
    let y = y.clamp(LEFT, panel_height - LEFT - HEIGHT);
    g.use_panel_typography();
    g.rounded(rect(LEFT,y,WIDTH,HEIGHT),9.,p.surface,Some(p.focus));
    g.wrapped_text(help.text(),rect(LEFT+10.,y+4.,WIDTH-20.,HEIGHT-8.),12.,p.ink);
}

fn t(ru: &'static str,en: &'static str) -> &'static str {
    if crate::locale::current() == crate::locale::Language::Russian {ru} else {en}
}

fn draw_settings(g: &Painter, p: &Palette, v: &View, profile: &Profile, hover: Option<Action>, focus: Option<Action>) {
    let yes = |enabled| if enabled {tr("Да")} else {tr("Нет")};
    let row = |action, y, label, value: &str| {
        pair(g,p,field(y),label,value,hover == Some(action),focus == Some(action));
    };
    let volume = |action, y, label: &str, level, muted| {
        g.text(label,rect(LEFT,y-25.,254.,18.),11.,false,0,p.secondary_ink);
        slider(g,p,bar(y),level,muted,focus == Some(action));
    };
    let backup = profile.fallback.as_ref().map_or(tr("Без звука"),|out| out.name.as_str());
    let trigger = profile.automation.trigger.as_ref().map_or(tr("Только вручную"),|app| app.name.as_str());
    match v.page {
        Page::Edit => {
            let name = if v.typing && !v.select_text {format!("{}│",profile.name)} else {profile.name.clone()};
            pair_field(g,p,field(78.),tr("Название"),&name,hover == Some(Action::ProfileName),
                focus == Some(Action::ProfileName) || v.typing,v.typing && v.select_text && !profile.name.is_empty());
            let output = format!("{} · {}%",profile.output.name,profile.volume.level.min(profile.primary_cap.into()));
            let apps = format!("{}: {}",tr("Выбрано"),profile.apps.len());
            let sections = [
                (Action::ProfilePrimary, "◖", tr("Основное устройство"), output.as_str()),
                (Action::ProfileApps, "≡", tr("Приложения"), apps.as_str()),
                (Action::ProfileSafety, "↻", tr("При отключении"), backup),
                (Action::ProfileLaunch, "↗", tr("Когда включать"), trigger),
            ];
            for (i,(action,icon,label,detail)) in sections.into_iter().enumerate() {
                let r = tile(i,120.,82.);
                let fill = if hover == Some(action) {p.hover} else {p.card_fill};
                button(g,p,r,10.,fill,focus == Some(action));
                g.text(icon,rect(r.X+10.,r.Y+5.,24.,22.),17.,true,0,p.accent);
                g.text(label,rect(r.X+10.,r.Y+30.,r.Width-18.,18.),11.5,true,0,p.ink);
                g.text(detail,rect(r.X+10.,r.Y+51.,r.Width-18.,19.),10.,false,0,p.secondary_ink);
            }
        }
        Page::Primary => {
            row(Action::ProfileOutput,80.,tr("Устройство вывода"),&profile.output.name);
            volume(Action::ProfileMaster,144.,tr("Общая громкость"),profile.volume.level,profile.volume.muted);
            row(Action::ProfileMasterMute,166.,tr("Без звука"),yes(profile.volume.muted));
            volume(Action::ProfilePrimaryCap,229.,tr("Максимальная громкость"),profile.primary_cap.into(),false);
        }
        Page::Safety => {
            row(Action::ProfileFallback,80.,tr("Запасное устройство"),backup);
            let y = if profile.fallback.is_some() {
                volume(Action::ProfileFallbackLevel,144.,tr("Громкость запасного устройства"),profile.fallback_level.into(),false);
                volume(Action::ProfileFallbackCap,198.,tr("Максимальная громкость"),profile.fallback_cap.into(),false);
                232.
            } else {124.};
            row(Action::ProfileReconnect,y,tr("Вернуться к основному устройству"),yes(profile.reconnect));
        }
        Page::Launch => {
            let shortcut = if v.capturing {tr("Нажмите сочетание клавиш…").into()}
                else {profile.shortcut.map_or_else(|| tr("Не задано").into(),|key| key.labels().join(" + "))};
            row(Action::ProfileShortcut,79.,tr("Сочетание клавиш"),&shortcut);
            row(Action::ProfileTrigger,120.,tr("При запуске приложения"),trigger);
            row(Action::ProfileRequireOutput,161.,tr("Нужно основное устройство"),yes(profile.automation.require_output));
            g.rounded(field(202.),7.,p.elevated,None);
            g.text(tr("Приоритет"),rect(23.,202.,153.,31.),10.5,false,0,p.secondary_ink);
            g.text(&format!("{}",profile.automation.priority),rect(239.,202.,23.,31.),11.5,true,1,p.ink);
            for (step,x,label) in [(-1,215.,"−"),(1,263.,"+")] {
                let action = Action::ProfilePriority(step);
                let r = rect(x,204.,23.,27.);
                button(g,p,r,6.,if hover == Some(action) {p.hover} else {p.card_fill},focus == Some(action));
                g.text(label,r,13.,true,1,p.accent);
            }
            row(Action::ProfileAutoReturn,243.,tr("Вернуть прежний звук"),yes(profile.automation.restore));
        }
        Page::PickApps | Page::TriggerPicker => {
            let action = Action::ProfileQuery;
            let r = field(119.);
            button(g,p,r,7.,if hover == Some(action) {p.hover} else {p.elevated},focus == Some(action) || v.typing);
            let text = if v.typing && !v.select_text {format!("{}│",v.query)}
                else if v.query.is_empty() {tr("Поиск приложений…").into()} else {v.query.into()};
            if v.typing && v.select_text && !v.query.is_empty() {
                let tint = (p.accent & 0x00FFFFFF) | 0x33000000;
                g.rounded(rect(r.X+6.,r.Y+5.,r.Width-34.,r.Height-10.),4.,tint,None);
            }
            g.text(&text,rect(r.X+9.,r.Y,r.Width-38.,r.Height),11.5,false,0,
                if !v.typing && v.query.is_empty() {p.secondary_ink} else {p.ink});
        }
        _ => (),
    }
}

fn pair_field(g: &Painter, p: &Palette, r: RectF, label: &str, value: &str, hover: bool, focus: bool, selected: bool) {
    button(g,p,r,7.,if hover {p.hover} else {p.elevated},focus);
    let value_x = if value == tr("Да") || value == tr("Нет") { r.Width - 68. } else { 150. };
    if selected {
        let tint = (p.accent & 0x00FFFFFF) | 0x33000000;
        g.rounded(rect(r.X+value_x,r.Y+5.,r.Width-value_x-30.,r.Height-10.),4.,tint,None);
    }
    g.text(label,rect(r.X+7.,r.Y,value_x-9.,r.Height),10.5,false,0,p.secondary_ink);
    g.text(value,rect(r.X+value_x,r.Y,r.Width-value_x-30.,r.Height),11.5,true,2,p.ink);
}

fn pair(g: &Painter, p: &Palette, r: RectF, label: &str, value: &str, hover: bool, focus: bool) {
    pair_field(g,p,r,label,value,hover,focus,false);
}

fn slider(g: &Painter, p: &Palette, r: RectF, value: i32, muted: bool, focus: bool) {
    let y = r.Y + r.Height/2.;
    draw_track(g, p, SLIDER_LEFT, y, SLIDER_WIDTH, value, 0, muted, 8., focus, r);
    g.text(&format!("{value}%"),rect(225.,y-10.,31.,20.),10.5,true,2,p.ink);
}

fn draw_track(g: &Painter, p: &Palette, left: f32, y: f32, width: f32, value: i32, peak: u8, muted: bool, thumb: f32, focus: bool, hit: RectF) {
    let fill = width * value.clamp(0, 100) as f32 / 100.;
    let ink = if muted { p.secondary_ink } else { p.accent };
    g.rounded(rect(left, y - 2., width, 4.), 2., p.volume_track, None);
    if fill > 0. { g.rounded(rect(left, y - 2., fill, 4.), fill.min(4.) / 2., ink, None); }
    if peak > 0 && !muted {
        let meter = width * peak.min(100) as f32 / 100.;
        let peak_color = if peak > 85 { p.warning } else { p.success };
        g.rounded(rect(left, y + 4., width, 2.5), 1.2, p.line, None);
        g.rounded(rect(left, y + 4., meter, 2.5), meter.min(2.5) / 2., peak_color, None);
    }
    if thumb > 10. {
        g.rounded(rect(left + fill - thumb / 2., y - thumb / 2., thumb, thumb), thumb / 2., p.thumb, Some(ink));
    } else {
        g.circle(rect(left + fill - thumb / 2., y - thumb / 2., thumb, thumb), ink);
    }
    if focus { g.rounded(hit, 5., 0, Some(p.focus)); }
}

fn mute(g: &Painter, p: &Palette, r: RectF, muted: bool, hover: bool, focus: bool) {
    let fill = if hover {p.hover} else if muted {p.active_fill} else {p.card_fill};
    button(g,p,r,7.,fill,focus);
    g.speaker(r.X + (r.Width-16.)/2., r.Y+5.,0.66,if muted {p.accent} else {p.ink},muted,false);
}
