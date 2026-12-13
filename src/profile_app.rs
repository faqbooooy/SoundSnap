use alloc::{collections::{BTreeMap, BTreeSet}, format, string::{String, ToString}, vec::Vec};
use crate::{app_picker::{self, Choice, ExeSelection}, audio::{Device, Session, Volume}, automation, locale::tr, mixer,
    profile_ui::{EditorMenu, EditorTab, MixerItem, MixerMenu, Page, View}, profiles::{self, AppLevel, Output, Profile, Trigger}, settings::Shortcut, ui::Action, App, WindowKind};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{RegisterHotKey, UnregisterHotKey, MOD_NOREPEAT};
use windows_sys::Win32::UI::WindowsAndMessaging::{KillTimer,SetTimer};
const HOTKEY_BASE: i32 = 1000;
const HOTKEY_PROBE: i32 = 2000;
const PROFILE_STORAGE_ERROR: &str = "Не удалось загрузить профили. Сохранение недоступно.";

#[derive(Clone)]
struct Running {
    index: Option<usize>,
    profile: Profile,
    output: Option<String>,
    degraded: bool,
    apps_allowed: bool,
}

struct Pending { serial: u64, volume: Volume }

struct Preview {
    output: crate::audio::PreviewOutput,
    sessions: Vec<(Session, Volume)>,
    plan: Option<mixer::Plan>,
}

pub struct ProfileState {
    list: Vec<Profile>,
    storage_failed: bool,
    draft: Option<Profile>,
    draft_index: Option<usize>,
    running: Option<Running>,
    before_automation: Option<Running>,
    preview: Option<Preview>,
    modified: bool,
    pub page: Page,
    editor_tab: EditorTab,
    editor_menu: Option<EditorMenu>,
    pub entry: Page,
    pub typing: bool,
    pub capturing: bool,
    automation: automation::State,
    query: String,
    pre_edit_text: String,
    select_text: bool,
    pub browsing: bool,
    running_apps: Vec<Trigger>,
    resolved_popular: BTreeMap<usize, String>,
    show_popular: bool,
    start: usize,
    outputs: Vec<Device>,
    choices: Vec<Choice>,
    mixer: Option<mixer::Worker>,
    mixer_rows: Vec<mixer::Row>,
    mixer_items: Vec<MixerItem>,
    mixer_menu: Option<MixerMenu>,
    mixer_saving: bool,
    mixer_save_name: String,
    mixer_resets: BTreeSet<String>,
    mixer_expanded: BTreeSet<String>,
    mixer_outputs: Vec<Device>,
    mixer_active_only: bool,
    mixer_query: String,
    mixer_active_count: usize,
    mixer_total_count: usize,
    routing_target: Option<(String, Option<String>, Vec<u32>)>,
    mixer_output: Option<Output>,
    mixer_watched: Vec<String>,
    mixer_epoch: u64,
    mixer_serial: u64,
    mixer_pending: BTreeMap<String,Pending>,
    mixer_deferred: Option<mixer::Snapshot>,
    mixer_loading: bool,
    mixer_unavailable: bool,
    mixer_incomplete: usize,
    mixer_failed: BTreeSet<String>,
    mixer_write_failed: bool,
    mixer_route_error: Option<(String, &'static str)>,
    original: Option<Profile>,
    confirm_exit: bool,
    menu_start: usize,
    confirm_delete: bool,
    error: &'static str,
    pending_surrogate: Option<u16>,
    registered_hotkeys: Vec<i32>,
}

impl ProfileState {
    pub fn new() -> Self {
        let loaded = profiles::load();
        let storage_failed = loaded.is_err();
        Self { list: loaded.unwrap_or_default(), storage_failed, draft: None, draft_index: None, running: None, before_automation: None, preview: None,
            page: Page::List, modified: false, editor_tab: EditorTab::Sound, editor_menu: None, entry: Page::List, typing: false, capturing: false,
            automation: automation::State::default(), query: String::new(), pre_edit_text: String::new(), select_text:false, browsing:false,
            running_apps:Vec::new(), resolved_popular:BTreeMap::new(), show_popular:false, start: 0, outputs: Vec::new(),
            choices: Vec::new(), mixer: None, mixer_rows: Vec::new(),
            mixer_items: Vec::new(), mixer_menu: None,
            mixer_saving: false, mixer_save_name: String::new(),
            mixer_resets: BTreeSet::new(), mixer_expanded: BTreeSet::new(), mixer_outputs: Vec::new(),
            mixer_active_only: false, mixer_query: String::new(), mixer_active_count: 0, mixer_total_count: 0,
            routing_target: None, mixer_output: None, mixer_watched: Vec::new(), mixer_epoch: 0, mixer_serial: 0,
            mixer_pending: BTreeMap::new(), mixer_deferred: None, mixer_loading: false, mixer_unavailable: false,
            mixer_incomplete: 0, mixer_failed: BTreeSet::new(), mixer_write_failed: false, mixer_route_error: None,
            original: None, confirm_exit: false, menu_start: 0, confirm_delete: false, error: "",
            pending_surrogate: None, registered_hotkeys: Vec::new() }
    }
    pub fn name(&self) -> Option<&str> {
        self.running.as_ref().map(|running| running.profile.name.as_str())
    }
    pub fn preview_active(&self) -> bool { self.preview.is_some() }
    pub fn modified(&self) -> bool { self.modified }
    pub fn mixer_slider_level(&self, action: Action, x: f32) -> i32 {
        if let Action::AppVolume(index) = action {
            if let Some(item) = self.mixer_items.get(index) {
                let (left, width) = if item.is_child { (44., 238.) } else { (24., 258.) };
                return ((x - left) * 100. / width + 0.5).clamp(0., 100.) as i32;
            }
        }
        crate::profile_ui::slider_level(self.page, action, x)
    }
    pub fn view(&self, available_height: f32, mixer_master: Option<Volume>) -> View<'_> {
        View {
            page: self.page, editor_tab: self.editor_tab, editor_menu: self.editor_menu,
            list: &self.list, selected: self.running.as_ref().and_then(|running| running.index),
            profile_modified: self.modified,
            draft: self.draft.as_ref(), edit_index: self.draft_index, editing_existing: self.draft_index.is_some(), start: self.start,
            preview_active: self.preview_active(), storage_failed: self.storage_failed,
            outputs: &self.outputs, choices: &self.choices, available_height,
            typing: self.typing, capturing: self.capturing, select_text: self.select_text,
            error: if self.storage_failed && self.page == Page::List { tr(PROFILE_STORAGE_ERROR) } else { self.error },
            confirm_delete: self.confirm_delete, confirm_exit: self.confirm_exit, menu_start: self.menu_start,
            query: &self.query, show_popular: self.show_popular, resolved_popular: &self.resolved_popular,
            active_trigger: self.automation.active.and_then(|i| self.list.get(i)).and_then(|profile| profile.automation.trigger.as_ref()),
            profile_running: self.running.is_some(),
            mixer_output: self.mixer_output.as_ref().map(|output| output.name.as_str()),
            mixer_outputs: &self.mixer_outputs,
            mixer_items: &self.mixer_items, mixer_menu: self.mixer_menu,
            mixer_saving: self.mixer_saving, mixer_save_name: &self.mixer_save_name,
            mixer_master, mixer_active_only: self.mixer_active_only,
            mixer_query: &self.mixer_query, mixer_active_count: self.mixer_active_count, mixer_total_count: self.mixer_total_count,
            routing_name: self.routing_target.as_ref().map(|(name, _, _)| name.as_str()),
            routing_current: self.routing_target.as_ref().and_then(|(_, current, _)| current.as_deref()),
            mixer_loading: self.mixer_loading,
            mixer_unavailable: self.mixer_unavailable, mixer_incomplete: self.mixer_incomplete,
            mixer_write_failed: self.mixer_write_failed,
            mixer_route_error: self.mixer_route_error.as_ref().map(|(name, error)| (name.as_str(), tr(error))),
        }
    }
    pub fn close(&mut self) {
        self.draft = None;
        self.draft_index = None;
        self.typing = false;
        self.capturing = false;
        self.pending_surrogate = None;
        self.confirm_delete = false;
        self.confirm_exit = false;
        self.original = None;
        self.select_text = false;
        self.pre_edit_text.clear();
        self.query.clear();
        self.mixer_query.clear();
        self.mixer_menu = None;
        self.mixer_saving = false;
        self.mixer_save_name.clear();
        self.mixer_resets.clear();
        self.editor_menu = None;
        self.editor_tab = EditorTab::Sound;
        self.routing_target = None;
        self.running_apps.clear();
        self.resolved_popular.clear();
        self.choices.clear();
        self.outputs.clear();
    }
}

impl App {
    pub(crate) fn profile_height_budget(&self) -> f32 {
        (self.area.bottom - self.area.top) as f32 / self.scale
    }

    pub(crate) fn profile_model(&self) -> View<'_> {
        self.profiles.view(self.profile_height_budget(), self.volume)
    }

    pub(crate) fn profile_output_label(&self, action: Action) -> Option<&str> {
        match action {
            Action::ProfileOutput => self.profiles.draft.as_ref().map(|d| d.output.name.as_str()),
            Action::ProfileFallback => self.profiles.draft.as_ref()?.fallback.as_ref().map(|d| d.name.as_str()),
            Action::ProfileOutputPick(index) =>
                self.profiles.outputs.get(index).map(|device| device.name.as_str()),
            Action::MixerOutputPick(index) | Action::AppOutputPick(index) =>
                self.profiles.mixer_outputs.get(index)
                    .or_else(|| self.profiles.outputs.get(index))
                    .map(|device| device.name.as_str()),
            Action::MixerOutputs => self.profiles.mixer_output.as_ref().map(|output| output.name.as_str()),
            Action::AppOutput(index) if self.profiles.page == Page::Mixer =>
                self.profiles.mixer_items.get(index)?.routed_name.as_deref(),
            _ => None,
        }
    }

    pub(crate) fn reset_profile_view(&mut self) {
        self.profiles.close();
        self.profiles.page = self.profiles.entry;
        self.profiles.start = self.initial_profile_row();
        self.profiles.error = "";
    }

    fn initial_profile_row(&self) -> usize {
        let v = self.profile_model();
        if v.page != Page::List { return 0; }
        v.selected.unwrap_or(0).saturating_sub(v.rows()-1).min(v.count().saturating_sub(v.rows()))
    }
    fn profile_page(&mut self, page: Page) {
        self.hide_hint();
        self.profiles.page = page;
        self.profiles.confirm_exit = false;
        if page == Page::List { self.profiles.original = None; }
        self.profiles.editor_menu = None;
        self.profiles.mixer_menu = None;
        self.profiles.mixer_saving = false;
        self.profiles.mixer_save_name.clear();
        self.profiles.start = self.initial_profile_row();
        self.profiles.typing = false;
        self.profiles.capturing = false;
        self.profiles.pending_surrogate = None;
        self.profiles.select_text = false;
        self.profiles.pre_edit_text.clear();
        self.profiles.query.clear();
        self.profiles.confirm_delete = false;
        self.profiles.error = "";
        self.focus = None;
        self.hover = None;
        match page {
            Page::MixerOutputs | Page::AppOutputPick => self.refresh_profile_outputs(),
            Page::Output | Page::Fallback => self.refresh_profile_outputs(),
            Page::PickApps | Page::TriggerPicker => {
                self.profiles.show_popular = false;
                self.profiles.resolved_popular.clear();
                if let Some(draft) = &self.profiles.draft {
                    let keys = if page == Page::TriggerPicker {
                        draft.automation.trigger.iter().map(|trigger| trigger.key.as_str()).collect::<Vec<_>>()
                    } else { draft.apps.iter().map(|app| app.key.as_str()).collect() };
                    self.profiles.resolved_popular.extend(keys.into_iter()
                        .filter_map(|key| app_picker::popular_index(key).map(|index| (index,key.into()))));
                }
                self.scan_running_apps();
            }
            _ => (),
        }
        self.sync_mixer_watch();
        self.geometry();
        self.begin_page_motion();
        self.draw_window();
    }

    pub(crate) fn profile_back(&mut self) {
        if self.profiles.confirm_delete || self.profiles.confirm_exit {
            self.cancel_profile_step();
            return;
        }
        match self.profiles.page {
            Page::List | Page::Mixer if self.opened_from_menu => self.hide(),
            Page::List => self.show(WindowKind::Popup,self.anchor),
            Page::Mixer => self.show(WindowKind::Popup,self.anchor),
            Page::MixerOutputs | Page::AppOutputPick => {
                self.profiles.routing_target = None;
                self.profile_page(Page::Mixer);
            }
            Page::Edit => {
                if !self.finish_profile_preview() { return; }
                if self.profiles.draft != self.profiles.original {
                    self.profiles.confirm_exit = true;
                    self.profiles.editor_menu = None;
                    self.profiles.typing = false;
                    self.profiles.capturing = false;
                    self.focus = Some(Action::KeepEditing);
                    self.hover = None;
                    self.hide_hint();
                    self.draw_window();
                    return;
                }
                self.profiles.draft = None;
                self.profiles.draft_index = None;
                self.profile_page(Page::List);
            }
            Page::Primary | Page::Safety | Page::Launch | Page::Apps => self.profile_page(Page::Edit),
            Page::Output => self.profile_page(Page::Primary),
            Page::Fallback => self.profile_page(Page::Safety),
            Page::TriggerPicker => {
                self.profiles.editor_tab = EditorTab::Trigger;
                self.profile_page(Page::Edit);
            }
            Page::PickApps => {
                self.profiles.editor_tab = EditorTab::Apps;
                self.profile_page(Page::Edit);
            }
        }
    }

    fn refresh_profile_outputs(&mut self) {
        let mut outputs = self.audio.devices().unwrap_or_default();
        if self.profiles.page == Page::Fallback || self.profiles.editor_menu == Some(EditorMenu::Fallback) {
            if let Some(profile) = &self.profiles.draft {
                outputs.retain(|output| !same(&output.id,&profile.output.id));
            }
        }
        self.profiles.outputs = outputs;
        self.clamp_profile_scroll();
    }

    pub(crate) fn profile_language_changed(&mut self) {
        match self.profiles.page {
            Page::Mixer if self.pressed.is_none() => {
                self.rebuild_mixer_rows();
                self.draw_window();
            }
            Page::PickApps | Page::TriggerPicker => self.filter_catalog(),
            Page::Output | Page::Fallback | Page::MixerOutputs | Page::AppOutputPick => self.refresh_profile_outputs(),
            _ => (),
        }
    }

    pub(crate) fn clamp_profile_scroll(&mut self) {
        let view = self.profile_model();
        self.profiles.start = self.profiles.start.min(view.count().saturating_sub(view.rows()));
    }

    // Special rows (default routing / mute on disconnect) stay pinned above the devices.
    fn output_menu(&self) -> Option<(usize, usize, Option<usize>)> {
        let v = self.profile_model();
        if let Some(menu) = v.editor_menu {
            let fallback = menu == EditorMenu::Fallback;
            let id = v.draft.and_then(|d| if fallback { d.fallback.as_ref() } else { Some(&d.output) });
            let selected = id.and_then(|d| v.outputs.iter().position(|o| same(&o.id,&d.id)));
            Some((v.outputs.len(), usize::from(fallback), selected))
        } else {
            let routing = matches!(v.mixer_menu?, MixerMenu::Routing(_));
            let selected = v.mixer_outputs.iter().position(|o| if routing {
                v.routing_current.is_some_and(|id| same(id,&o.id))
            } else { o.selected });
            Some((v.mixer_outputs.len(), usize::from(routing), selected))
        }
    }

    fn open_output_menu(&mut self) {
        self.profiles.typing = false;
        self.profiles.capturing = false;
        self.profiles.error = "";
        let Some((len, pinned, selected)) = self.output_menu() else { return };
        let row = selected.map_or(0, |i| i + pinned);
        self.profiles.menu_start = row.saturating_sub(3).min((len+pinned).saturating_sub(6));
        self.hover = None;
        self.hide_hint();
        self.focus = self.menu_actions().get(if row < pinned { 0 } else { row-self.profiles.menu_start }).copied();
    }

    fn menu_actions(&self) -> Vec<Action> {
        self.controls().into_iter().map(|(a,_)| a).filter(|a| matches!(a,
            Action::MixerOutputPick(_) | Action::AppOutputPick(_) | Action::ProfileOutputPick(_)
            | Action::AppOutputDefault | Action::ProfileMuteFallback)).collect()
    }

    pub(crate) fn move_output_menu(&mut self, step: i32, keyboard: bool) -> bool {
        let Some((len,pinned,_)) = self.output_menu() else { return false };
        let total = len + pinned;
        if total == 0 { return true; }
        let max_start = total.saturating_sub(6);
        let start = self.profiles.menu_start.min(max_start);
        self.hover = None;
        self.hide_hint();
        if keyboard {
            let actions = self.menu_actions();
            let current = actions.iter().position(|a| Some(*a) == self.focus)
                .map(|slot| if slot < pinned { slot } else { start+slot });
            let row = current.map_or(0, |i| (i as i32+step).rem_euclid(total as i32) as usize);
            let next = if row < pinned { 0 } else { start.clamp(row.saturating_sub(5),row-pinned) };
            self.profiles.menu_start = next;
            self.focus = self.menu_actions().get(row-next).copied();
            self.focus_changed();
        } else {
            self.profiles.menu_start = (start as i32+step).clamp(0,max_start as i32) as usize;
            self.focus = None;
            self.draw_window();
        }
        true
    }

    pub(crate) fn profile_scroll(&mut self, delta: i32) {
        let view = self.profile_model();
        let max = view.count().saturating_sub(view.rows());
        let next = if delta < 0 { (self.profiles.start+1).min(max) }
            else { self.profiles.start.saturating_sub(1) };
        if next != self.profiles.start {
            self.hide_hint();
            self.profiles.start = next;
            self.focus = None;
            self.hover = None;
            self.draw_window();
        }
    }

    pub(crate) fn profile_action(&mut self, action: Action) {
        if self.profiles.page == Page::Edit && action != Action::ProfileName {
            self.profiles.typing = false;
            self.profiles.select_text = false;
            self.profiles.capturing = false;
            self.profiles.error = "";
        }
        if self.profiles.editor_menu.is_some() || self.profiles.mixer_menu.is_some() {
            self.focus = None;
            self.hide_hint();
        }
        match action {
            Action::Profiles | Action::Mixer if self.kind != WindowKind::Profiles => {
                self.profiles.entry = if action == Action::Mixer {Page::Mixer} else {Page::List};
                self.show(WindowKind::Profiles, self.anchor);
            }
            Action::Profiles => self.profile_page(Page::List),
            Action::Mixer => self.profile_page(Page::Mixer),
            Action::MixerOutputs => {
                if self.profiles.mixer_menu == Some(MixerMenu::Outputs) {
                    self.profiles.mixer_menu = None;
                } else {
                    self.profiles.mixer_menu = Some(MixerMenu::Outputs);
                self.open_output_menu();
                }
                self.draw_window();
            }
            Action::MixerMenuClose => {
                self.profiles.mixer_menu = None;
                self.draw_window();
            }
            Action::MixerOutputPick(i) => {
                if let Some(device) = self.profiles.mixer_outputs.get(i).cloned() {
                    if !device.selected { self.select_device(&device, false, None); }
                    self.profiles.mixer_menu = None;
                    self.draw_window();
                } else if let Some(device) = self.profiles.outputs.get(i).cloned() {
                    if !device.selected { self.select_device(&device, false, None); }
                    self.profile_page(Page::Mixer);
                }
            }
            Action::MixerSwitchNext => {
                self.switch_next(false, None);
                if self.kind == WindowKind::Profiles && self.profiles.page == Page::Mixer {
                    self.sync_mixer_watch();
                    self.draw_window();
                }
            }
            Action::MixerMasterMute => {
                self.note_manual_change();
                let _ = self.audio.toggle_mute();
                self.refresh_volume();
                self.draw_window();
            }
            Action::MixerActiveOnly => {
                self.profiles.mixer_active_only = true;
                self.profiles.start = 0;
                self.rebuild_mixer_rows();
                self.draw_window();
            }
            Action::MixerShowAll => {
                self.profiles.mixer_active_only = false;
                self.profiles.start = 0;
                self.rebuild_mixer_rows();
                self.draw_window();
            }
            Action::MixerQuery => {
                if self.profiles.mixer_saving { self.cancel_mixer_save(); }
                self.profiles.pre_edit_text = self.profiles.mixer_query.clone();
                self.profiles.typing = true;
                self.profiles.select_text = !self.profiles.mixer_query.is_empty();
                self.draw_window();
            }
            Action::MixerRefresh => {
                self.sync_mixer_watch();
                if let Some(worker) = &self.profiles.mixer { worker.reconcile(); }
                self.refresh_volume();
                self.draw_window();
            }
            Action::MixerSaveProfile => self.start_mixer_save(),
            Action::MixerSaveQuery => {
                self.profiles.mixer_saving = true;
                self.profiles.typing = true;
                self.profiles.select_text = true;
                self.draw_window();
            }
            Action::MixerSaveConfirm => self.confirm_mixer_save(),
            Action::MixerSaveCancel => self.cancel_mixer_save(),
            Action::AppToggleGroup(i) => {
                if let Some(item) = self.profiles.mixer_items.get(i).filter(|item| item.count > 1 && !item.is_child) {
                    let key = item.key.clone();
                    if !self.profiles.mixer_expanded.remove(&key) {
                        self.profiles.mixer_expanded.insert(key);
                    }
                    self.rebuild_mixer_rows();
                    self.geometry();
                    self.draw_window();
                }
            }
            Action::AppOutput(i) => {
                if let Some(item) = self.profiles.mixer_items.get(i).filter(|item| item.can_route) {
                    self.profiles.routing_target = Some((item.name.clone(), item.routed_id.clone(), item.pids.clone()));
                    self.profiles.mixer_menu = Some(MixerMenu::Routing(i));
                self.open_output_menu();
                    self.draw_window();
                }
            }
            Action::AppOutputDefault => {
                self.profiles.mixer_menu = None;
                self.route_app_output(None);
            }
            Action::AppOutputPick(i) => {
                let id = self.profiles.mixer_outputs.get(i).map(|output| output.id.clone())
                    .or_else(|| self.profiles.outputs.get(i).map(|output| output.id.clone()));
                self.profiles.mixer_menu = None;
                if let Some(id) = id {
                    self.route_app_output(Some(id));
                }
            }
            Action::ProfileBack | Action::ProfileDone | Action::ProfileCancelSelection => {
                if self.profiles.editor_menu.take().is_some() {
                    self.draw_window();
                } else if self.profiles.mixer_menu.take().is_some() {
                    self.draw_window();
                } else if self.profiles.mixer_saving {
                    self.cancel_mixer_save();
                } else {
                    self.profile_back();
                }
            }
            Action::ProfileCapture => self.capture_profile(),
            Action::ProfileApply(i) => self.activate_profile(i),
            Action::ProfileDeactivate => {
                self.deactivate_profile();
                self.focus = None;
                self.hover = None;
                self.draw_window();
            }
            Action::ProfileEdit(i) => {
                self.profiles.draft = self.profiles.list.get(i).cloned();
                self.profiles.original = self.profiles.draft.clone();
                self.profiles.draft_index = Some(i);
                self.profiles.editor_tab = EditorTab::Sound;
                self.profiles.start = 0;
                self.profile_page(Page::Edit);
            }
            Action::ProfileName => {
                self.profiles.pre_edit_text = self.profiles.draft.as_ref().map_or_else(String::new, |draft| draft.name.clone());
                self.profiles.typing = true;
                self.profiles.select_text = true;
                self.profiles.capturing = false;
                self.profiles.error = tr("Введите название и нажмите Enter.");
                self.draw_window();
            }
            Action::KeepEditing => { self.cancel_profile_step(); }
            Action::DiscardDraft if self.profiles.confirm_exit => {
                self.profiles.draft = None;
                self.profiles.draft_index = None;
                self.profile_page(Page::List);
            }
            Action::ClearFilters => {
                self.profiles.mixer_active_only = false;
                self.profiles.mixer_query.clear();
                self.profiles.typing = false;
                self.profiles.start = 0;
                self.focus = None;
                self.rebuild_mixer_rows();
                self.draw_window();
            }
            Action::ProfileSave => {
                self.profiles.confirm_exit = false;
                self.save_profile();
            }
            Action::ProfileDelete => self.delete_profile(),
            Action::ProfileCancelDelete => { self.cancel_profile_step(); }
            Action::ProfilePreview => self.preview_profile(),
            Action::ProfilePrimary => self.profile_page(Page::Primary),
            Action::ProfileSafety => self.profile_page(Page::Safety),
            Action::ProfileLaunch if self.profiles.page == Page::Edit => {
                self.profiles.editor_tab = EditorTab::Trigger;
                self.draw_window();
            }
            Action::ProfileLaunch => self.profile_page(Page::Launch),
            Action::ProfileOutput if self.profiles.page == Page::Edit => {
                self.refresh_profile_outputs();
                self.profiles.editor_menu = Some(EditorMenu::Primary);
                self.open_output_menu();
                self.draw_window();
            }
            Action::ProfileOutput => self.profile_page(Page::Output),
            Action::ProfileFallback if self.profiles.page == Page::Edit => {
                self.profiles.editor_menu = Some(EditorMenu::Fallback);
                self.refresh_profile_outputs();
                self.open_output_menu();
                self.draw_window();
            }
            Action::ProfileFallback => self.profile_page(Page::Fallback),
            Action::ProfileApps if self.profiles.page == Page::Edit => {
                self.profiles.editor_tab = EditorTab::Apps;
                self.draw_window();
            }
            Action::ProfileApps => self.profile_page(Page::Apps),
            Action::EditorTab(tab) => {
                self.profiles.start = 0;
                self.profiles.editor_tab = tab;
                self.profiles.editor_menu = None;
                self.draw_window();
            }
            Action::EditorMenuClose => {
                self.profiles.editor_menu = None;
                self.draw_window();
            }
            Action::ProfileReconnect => {
                if let Some(draft) = &mut self.profiles.draft { draft.reconnect = !draft.reconnect; }
                self.draw_window();
            }
            Action::ProfileShortcut => {
                self.profiles.typing = false;
                self.profiles.capturing = true;
                self.profile_error(tr("Нажмите сочетание. Backspace сбрасывает его."));
            }
            Action::ProfileMasterMute => {
                if let Some(draft) = &mut self.profiles.draft { draft.volume.muted = !draft.volume.muted; }
                self.draw_window();
            }
            Action::ProfileOutputPick(i) => {
                if let Some(menu) = self.profiles.editor_menu.take() {
                    let Some(device) = self.profiles.outputs.get(i) else { return; };
                    let output = output_data(device);
                    if let Some(draft) = &mut self.profiles.draft {
                        match menu {
                            EditorMenu::Primary => {
                                if draft.fallback.as_ref().is_some_and(|fallback| same(&fallback.id, &output.id)) {
                                    draft.fallback = None;
                                }
                                draft.output = output;
                            }
                            EditorMenu::Fallback => draft.fallback = Some(output),
                        }
                    }
                    self.draw_window();
                } else {
                    self.pick_profile_output(i);
                }
            }
            Action::ProfileMuteFallback if self.profiles.page == Page::Edit => {
                if let Some(draft) = &mut self.profiles.draft { draft.fallback = None; }
                self.profiles.editor_menu = None;
                self.draw_window();
            }
            Action::ProfileMuteFallback => {
                if let Some(draft) = &mut self.profiles.draft { draft.fallback = None; }
                self.profile_page(Page::Safety);
            }
            Action::ProfileTrigger => self.profile_page(Page::TriggerPicker),
            Action::ProfileTriggerClear => {
                if let Some(draft) = &mut self.profiles.draft { draft.automation.trigger = None; }
                if matches!(self.profiles.page, Page::Edit | Page::TriggerPicker) {
                    self.profiles.editor_tab = EditorTab::Trigger;
                    self.profile_page(Page::Edit);
                } else {
                    self.profile_page(Page::Launch);
                }
            }
            Action::ProfileRequireOutput | Action::ProfileAutoReturn | Action::ProfilePriority(_) => {
                if let Some(draft) = &mut self.profiles.draft {
                    let options = &mut draft.automation;
                    match action {
                        Action::ProfileRequireOutput => options.require_output = !options.require_output,
                        Action::ProfileAutoReturn => options.restore = !options.restore,
                        Action::ProfilePriority(step) => options.priority = (i16::from(options.priority)+i16::from(step)).clamp(1,9) as u8,
                        _ => (),
                    }
                }
                self.draw_window();
            }
            Action::ProfileQuery => {
                self.profiles.pre_edit_text = self.profiles.query.clone();
                self.profiles.typing = true;
                self.profiles.select_text = false;
                self.draw_window();
            }
            Action::ProfileCopyMixer => self.copy_mixer_levels(),
            Action::ProfileImportApps => self.profile_page(Page::PickApps),
            Action::ProfileAppPick(i) => self.pick_application(i),
            Action::ProfileBrowseExe => self.browse_application(),
            Action::ProfileAppSource(popular) => {
                self.profiles.show_popular = popular;
                self.profiles.start = 0;
                self.profiles.typing = false;
                self.profiles.error = "";
                if popular {
                    self.filter_catalog();
                    self.geometry();
                    self.draw_window();
                } else { self.refresh_running_picker(); }
            }
            Action::ProfileRefreshApps => self.refresh_running_picker(),
            Action::AppMute(i) => self.change_app(i, None, true),
            Action::AppForget(i) => {
                if let Some(draft) = &mut self.profiles.draft {
                    if i < draft.apps.len() { draft.apps.remove(i); }
                }
                self.focus = None;
                self.hover = None;
                self.clamp_profile_scroll();
                self.geometry();
                self.draw_window();
            }
            _ => (),
        }
    }

    pub(crate) fn profile_slider(&mut self, action: Action, level: i32) {
        let level = level.clamp(0, 100);
        if self.profile_slider_level(action) == Some(level) { return; }
        match action {
            Action::MixerMaster => self.set_volume_level(level),
            Action::ProfileMaster => {
                if let Some(draft) = &mut self.profiles.draft { draft.volume.level = level; }
                self.draw_window();
            }
            Action::ProfileFallbackLevel => {
                if let Some(draft) = &mut self.profiles.draft { draft.fallback_level = level as u8; }
                self.draw_window();
            }
            Action::ProfilePrimaryCap | Action::ProfileFallbackCap => {
                if let Some(draft) = &mut self.profiles.draft {
                    if action == Action::ProfilePrimaryCap { draft.primary_cap = level as u8; }
                    else { draft.fallback_cap = level as u8; }
                }
                self.draw_window();
            }
            Action::AppVolume(i) => self.change_app(i, Some(level), false),
            _ => (),
        }
    }

    pub(crate) fn profile_slider_level(&self, action: Action) -> Option<i32> {
        let draft = self.profiles.draft.as_ref();
        match action {
            Action::MixerMaster => self.volume.map(|v| v.level),
            Action::ProfileMaster => draft.map(|p| p.volume.level),
            Action::ProfileFallbackLevel => draft.map(|p| p.fallback_level.into()),
            Action::ProfilePrimaryCap => draft.map(|p| p.primary_cap.into()),
            Action::ProfileFallbackCap => draft.map(|p| p.fallback_cap.into()),
            Action::AppVolume(i) => {
                if matches!(self.profiles.page, Page::Apps | Page::Edit) {
                    draft?.apps.get(i).map(|app| app.volume.level)
                } else {
                    self.profiles.mixer_items.get(i).map(|item| item.volume.level)
                }
            }
            _ => None,
        }
    }

    fn change_app(&mut self, index: usize, level: Option<i32>, toggle: bool) {
        if matches!(self.profiles.page, Page::Apps | Page::Edit) {
            if let Some(app) = self.profiles.draft.as_mut().and_then(|profile| profile.apps.get_mut(index)) {
                if let Some(level) = level { app.volume.level = level; }
                if toggle { app.volume.muted = !app.volume.muted; }
            }
        } else {
            self.mixer_change(index,level,toggle,true);
            return;
        }
        self.draw_window();
    }

    fn capture_profile(&mut self) {
        self.start_captured_profile(Vec::new());
    }

    fn mixer_capture_apps(&self) -> Vec<AppLevel> {
        let mut by_key = BTreeMap::<String, (AppLevel, bool)>::new();
        for row in &self.profiles.mixer_rows {
            if row.value.key.starts_with("pid:") { continue; }
            let mut value = row.value.clone();
            if let Some(pending) = self.profiles.mixer_pending.get(&row.instance) {
                value.volume = pending.volume;
            }
            let entry = by_key.entry(value.key.clone()).or_insert((value.clone(), row.active));
            if row.active && !entry.1 {
                *entry = (value, true);
            }
        }
        let mut apps: Vec<_> = by_key.into_values().map(|(app, _)| app).collect();
        apps.sort_by_cached_key(|row| row.name.to_lowercase());
        apps.truncate(profiles::APP_LIMIT);
        apps
    }

    fn start_mixer_save(&mut self) {
        if self.profiles.storage_failed {
            self.notify(tr(PROFILE_STORAGE_ERROR), "");
            return;
        }
        if self.profiles.list.len() >= profiles::LIMIT {
            self.notify(tr("В списке профилей нет места"), "");
            return;
        }
        let name = (1..).map(|index| format!("{} {index}", tr("Профиль")))
            .find(|name| !self.profiles.list.iter().any(|profile| &profile.name == name))
            .unwrap_or_else(|| tr("Профиль").into());
        self.profiles.mixer_save_name = name.clone();
        self.profiles.pre_edit_text = name;
        self.profiles.mixer_saving = true;
        self.profiles.typing = true;
        self.profiles.select_text = true;
        self.focus = Some(Action::MixerSaveQuery);
        self.hover = None;
        self.draw_window();
    }

    fn confirm_mixer_save(&mut self) {
        if self.profiles.storage_failed {
            self.notify(tr(PROFILE_STORAGE_ERROR), "");
            return;
        }
        let name = self.profiles.mixer_save_name.trim().to_string();
        if name.is_empty() {
            self.notify(tr("Введите название профиля."), "");
            return;
        }
        let key = name.to_lowercase();
        if self.profiles.list.iter().any(|profile| profile.name.to_lowercase() == key) {
            self.notify(tr("Профиль с таким названием уже есть."), "");
            return;
        }
        if self.profiles.list.len() >= profiles::LIMIT {
            self.notify(tr("В списке профилей нет места"), "");
            return;
        }
        let apps = self.mixer_capture_apps();
        let Ok(outputs) = self.audio.devices() else {
            self.notify(tr("Не удалось определить устройство вывода."), "");
            return;
        };
        let (Some(output), Ok(volume)) = (outputs.iter().find(|output| output.selected), self.audio.volume()) else {
            self.notify(tr("Сначала выберите подключённое устройство."), "");
            return;
        };
        let profile = Profile {
            name: name.clone(), output: output_data(output), volume, apps,
            fallback: None, fallback_level: 20, reconnect: true, shortcut: None,
            primary_cap: 100, fallback_cap: 100, automation: profiles::Automation::default(),
        };
        let mut next = self.profiles.list.clone();
        next.push(profile);
        if !profiles::save(&next) {
            self.notify(tr("Не удалось сохранить профиль."), "");
            return;
        }
        self.profiles.list = next;
        self.profiles.mixer_saving = false;
        self.profiles.typing = false;
        self.profiles.select_text = false;
        self.profiles.pre_edit_text.clear();
        self.profiles.mixer_save_name.clear();
        self.profiles.pending_surrogate = None;
        self.focus = None;
        self.notify(tr("Профиль сохранён"), &name);
        self.draw_window();
    }

    fn cancel_mixer_save(&mut self) {
        self.profiles.mixer_saving = false;
        self.profiles.typing = false;
        self.profiles.select_text = false;
        self.profiles.pre_edit_text.clear();
        self.profiles.mixer_save_name.clear();
        self.profiles.pending_surrogate = None;
        self.profiles.error = "";
        if self.focus == Some(Action::MixerSaveQuery) { self.focus = None; }
        self.draw_window();
    }

    fn start_captured_profile(&mut self, apps: Vec<AppLevel>) {
        if self.profiles.list.len() >= profiles::LIMIT { return; }
        let Ok(outputs) = self.audio.devices() else {
            self.profile_error(tr("Не удалось определить устройство вывода."));
            return;
        };
        let (Some(output), Ok(volume)) = (outputs.iter().find(|output| output.selected), self.audio.volume()) else {
            self.profile_error(tr("Сначала выберите подключённое устройство."));
            return;
        };
        let label = (1..).map(|n| format!("{} {n}",tr("Профиль"))).find(|name| {
            !self.profiles.list.iter().any(|profile| &profile.name == name)
        }).unwrap();
        self.profiles.draft_index = None;
        self.profiles.editor_tab = EditorTab::Sound;
        self.profiles.start = 0;
        self.profiles.draft = Some(Profile {
            name: label, output: output_data(output), volume, apps,
            fallback: None, fallback_level: 20, reconnect: true, shortcut: None,
            primary_cap:100, fallback_cap:100, automation:profiles::Automation::default(),
        });
        self.profiles.original = self.profiles.draft.clone();
        self.profile_page(Page::Edit);
    }

    fn route_app_output(&mut self, output: Option<String>) {
        if self.profiles.running.is_some() { self.profiles.modified = true; }
        if let Some((name, _, pids)) = self.profiles.routing_target.take() {
            self.profiles.mixer_route_error = None;
            if !pids.is_empty() && self.ensure_mixer_worker() {
                if let Some(worker) = &self.profiles.mixer {
                    worker.route(mixer::Route { epoch: self.profiles.mixer_epoch, name, pids, output });
                }
            } else {
                self.notify(tr("Не удалось сменить устройство приложения"), &name);
                self.profiles.mixer_route_error = Some((name, "Устройство не изменилось"));
            }
        }
        self.profile_page(Page::Mixer);
    }

    fn pick_profile_output(&mut self, index: usize) {
        let (Some(device), Some(profile)) = (self.profiles.outputs.get(index), &mut self.profiles.draft) else { return };
        let output = output_data(device);
        if self.profiles.page == Page::Fallback {
            profile.fallback = Some(output);
        } else {
            if profile.fallback.as_ref().is_some_and(|fallback| same(&fallback.id,&output.id)) {
                profile.fallback = None;
            }
            profile.output = output;
        }
        self.profile_page(if self.profiles.page == Page::Fallback {Page::Safety} else {Page::Primary});
    }

    fn scan_running_apps(&mut self) {
        self.profiles.running_apps = automation::applications();
        self.filter_catalog();
    }

    pub(crate) fn refresh_running_picker(&mut self) {
        if self.profiles.show_popular { return; }
        self.scan_running_apps();
        self.hover = None;
        self.focus = None;
        self.geometry();
        self.draw_window();
    }

    fn filter_catalog(&mut self) {
        let query = self.profiles.query.trim().to_lowercase();
        self.profiles.choices = if self.profiles.show_popular {
            app_picker::POPULAR.iter().enumerate().map(|(i,_)| Choice::Popular(i))
                .filter(|row| matches_query(row.name(),row.path(),&query)).collect()
        } else {
            self.profiles.running_apps.iter().filter(|row| matches_query(&row.name,&row.key,&query))
                .cloned().map(Choice::Running).collect()
        };
        self.clamp_profile_scroll();
    }

    fn pick_application(&mut self, index: usize) {
        match self.profiles.choices.get(index).cloned() {
            Some(Choice::Running(app)) => self.add_application(app,true),
            Some(Choice::Popular(i)) => {
                let preferred = self.profiles.resolved_popular.get(&i).map(String::as_str);
                if let Some(app) = app_picker::locate(i,preferred,&self.profiles.running_apps) {
                    self.profiles.resolved_popular.insert(i,app.key.clone());
                    self.add_application(app,true);
                } else {
                    self.profiles.resolved_popular.remove(&i);
                    self.profile_error(tr("Не удалось найти приложение. Укажите его файл .exe."));
                }
            }
            None => (),
        }
    }

    fn browse_application(&mut self) {
        if self.profiles.browsing { return; }
        self.profiles.typing = false;
        self.hide_hint();
        unsafe { windows_sys::Win32::UI::WindowsAndMessaging::PostMessageW(self.host, crate::WM_BROWSE_EXE, 0, 0); }
    }

    pub(crate) fn apply_exe_selection(&mut self, selection: ExeSelection) {
        if self.kind != WindowKind::Profiles || !self.profiles.page.is_app_picker() { return; }
        match selection {
            ExeSelection::Cancelled => { self.draw_window(); }
            ExeSelection::Invalid => self.profile_error(tr("Выберите файл приложения с расширением .exe.")),
            ExeSelection::Failed => self.profile_error(tr("Не удалось открыть окно выбора файла.")),
            ExeSelection::Selected(app) => self.add_application(app,false),
        }
    }

    fn copy_mixer_levels(&mut self) {
        let Ok(sessions) = self.audio.sessions(None) else {
            self.profile_error(tr("Обновите список в микшере."));
            return;
        };
        let apps = saved_apps(&sessions);
        if apps.is_empty() {
            self.profile_error(tr("Включите звук в приложении, чтобы оно появилось здесь."));
            return;
        }
        if let Some(draft) = &mut self.profiles.draft {
            for app in apps {
                if let Some(existing) = draft.apps.iter_mut().find(|r| app_picker::same_application(&r.key,&app.key)) { *existing = app; }
                else if draft.apps.len() < profiles::APP_LIMIT { draft.apps.push(app); }
            }
            draft.apps.sort_by_cached_key(|row| row.name.to_lowercase());
        }
        if self.profiles.page == Page::PickApps { self.profile_page(Page::Edit); }
        self.clamp_profile_scroll();
        self.geometry();
        self.profile_error(tr("Настройки звука скопированы из микшера."));
    }

    fn add_application(&mut self, app: Trigger, toggle: bool) {
        let Some(profile) = &mut self.profiles.draft else { return; };
        if self.profiles.page == Page::TriggerPicker {
            profile.automation.trigger = Some(app);
            self.profiles.editor_tab = EditorTab::Trigger;
            self.profile_page(Page::Edit);
            return;
        }
        let message = if let Some(index) = profile.apps.iter().position(|row| app_picker::same_application(&row.key,&app.key)) {
            if toggle {
                profile.apps.remove(index);
                ""
            } else { tr("Приложение уже добавлено.") }
        } else if profile.apps.len() < profiles::APP_LIMIT {
            profile.apps.push(AppLevel {key:app.key,name:app.name,volume:Volume {level:100,muted:false}});
            profile.apps.sort_by_cached_key(|row| row.name.to_lowercase());
            tr("Приложение добавлено.")
        } else { tr("В профиле больше нет места для приложений.") };
        self.profile_error(message);
    }

    pub(crate) fn cancel_typing(&mut self) {
        if !self.profiles.typing { return; }
        if self.profiles.mixer_saving {
            self.cancel_mixer_save();
            return;
        }
        let search = self.profiles.page.is_app_picker();
        let mixer_search = self.profiles.page == Page::Mixer;
        let previous = core::mem::take(&mut self.profiles.pre_edit_text);
        if search {
            self.profiles.query = previous;
            self.profiles.start = 0;
            self.filter_catalog();
            self.geometry();
        } else if mixer_search {
            self.profiles.mixer_query = previous;
            self.profiles.start = 0;
            self.rebuild_mixer_rows();
            self.geometry();
        } else if let Some(draft) = &mut self.profiles.draft {
            draft.name = previous;
        }
        self.profiles.typing = false;
        self.profiles.select_text = false;
        self.profiles.pending_surrogate = None;
        self.profiles.error = "";
        self.draw_window();
    }

    pub(crate) fn profile_char(&mut self, code: u16) {
        if !self.profiles.typing { return; }
        if self.profiles.mixer_saving {
            if code == 13 { self.confirm_mixer_save(); return; }
            if code == 27 { self.cancel_mixer_save(); return; }
            let text = &mut self.profiles.mixer_save_name;
            match code {
                8 => {
                    self.profiles.pending_surrogate = None;
                    if core::mem::take(&mut self.profiles.select_text) { text.clear(); }
                    else { text.pop(); }
                }
                0x7F => {
                    self.profiles.pending_surrogate = None;
                    if core::mem::take(&mut self.profiles.select_text) {
                        text.clear();
                    } else {
                        while text.chars().last().is_some_and(char::is_whitespace) { text.pop(); }
                        while text.chars().last().is_some_and(|value| !value.is_whitespace()) { text.pop(); }
                    }
                }
                1 => self.profiles.select_text = true,
                0xD800..=0xDBFF => self.profiles.pending_surrogate = Some(code),
                _ => {
                    let mut pair = [code, 0];
                    let units = if let Some(high) = self.profiles.pending_surrogate.take() {
                        pair = [high, code];
                        &pair[..]
                    } else { &pair[..1] };
                    for value in char::decode_utf16(units.iter().copied()).flatten() {
                        if value.is_control() { continue; }
                        if core::mem::take(&mut self.profiles.select_text) { text.clear(); }
                        if text.chars().count() < 60 { text.push(value); }
                    }
                }
            }
            self.draw_window();
            return;
        }
        let search = self.profiles.page.is_app_picker();
        let mixer_search = self.profiles.page == Page::Mixer;
        if code == 13 {
            self.profiles.typing = false;
            self.profiles.select_text = false;
            self.profiles.pending_surrogate = None;
            self.profiles.pre_edit_text.clear();
            self.profiles.error = "";
            self.draw_window();
            return;
        }
        let text = if search { &mut self.profiles.query }
            else if mixer_search { &mut self.profiles.mixer_query }
            else if let Some(draft) = &mut self.profiles.draft { &mut draft.name }
            else { return; };
        match code {
            8 => {
                self.profiles.pending_surrogate = None;
                if core::mem::take(&mut self.profiles.select_text) { text.clear(); }
                else { text.pop(); }
            }
            0x7F => {
                self.profiles.pending_surrogate = None;
                if core::mem::take(&mut self.profiles.select_text) {
                    text.clear();
                } else {
                    while text.chars().last().is_some_and(char::is_whitespace) { text.pop(); }
                    while text.chars().last().is_some_and(|c| !c.is_whitespace()) { text.pop(); }
                }
            }
            1 => self.profiles.select_text = true,
            0xD800..=0xDBFF => self.profiles.pending_surrogate = Some(code),
            _ => {
                let mut pair = [code,0];
                let units = if let Some(high) = self.profiles.pending_surrogate.take() {
                    pair = [high,code];
                    &pair[..]
                } else { &pair[..1] };
                for value in char::decode_utf16(units.iter().copied()).flatten() {
                    if value.is_control() { continue; }
                    if core::mem::take(&mut self.profiles.select_text) { text.clear(); }
                    if text.chars().count() < 60 { text.push(value); }
                }
            }
        }
        if search {
            self.profiles.start = 0;
            self.filter_catalog();
            self.geometry();
        } else if mixer_search {
            self.profiles.start = 0;
            self.rebuild_mixer_rows();
            self.geometry();
        }
        self.draw_window();
    }

    pub(crate) fn stop_shortcut_capture(&mut self) {
        self.profiles.capturing = false;
        self.profile_error("");
    }

    pub(crate) fn profile_shortcut(&mut self, value: Option<Shortcut>) {
        if let Some(draft) = &mut self.profiles.draft { draft.shortcut = value; }
        self.stop_shortcut_capture();
    }

    pub(crate) fn profile_hotkey(&mut self, id: i32) {
        if self.kind == WindowKind::Settings || self.profiles.draft.is_some()
            || self.profiles.typing || self.profiles.capturing || self.profiles.browsing
            || self.form.as_ref().is_some_and(|form| form.capture) { return; }
        if self.profiles.registered_hotkeys.contains(&id) { self.activate_profile((id-HOTKEY_BASE) as usize); }
    }

    pub(crate) fn sync_profile_hotkeys(&mut self) {
        for id in self.profiles.registered_hotkeys.drain(..) {
            unsafe { UnregisterHotKey(self.host,id); }
        }
        for (index, profile) in self.profiles.list.iter().enumerate() {
            if let Some(shortcut) = profile.shortcut {
                let id = HOTKEY_BASE + index as i32;
                if unsafe { RegisterHotKey(self.host,id,shortcut.mods|MOD_NOREPEAT,shortcut.key) } != 0 {
                    self.profiles.registered_hotkeys.push(id);
                }
            }
        }
    }

    fn shortcut_available(&self, index: Option<usize>, shortcut: Shortcut) -> bool {
        if self.profiles.list.iter().enumerate().any(|(i,p)| Some(i) != index && p.shortcut == Some(shortcut)) {
            return false;
        }
        if index.is_some_and(|i| self.profiles.list[i].shortcut == Some(shortcut)
            && self.profiles.registered_hotkeys.contains(&(HOTKEY_BASE+i as i32))) {
            return true;
        }
        unsafe {
            if RegisterHotKey(self.host,HOTKEY_PROBE,shortcut.mods|MOD_NOREPEAT,shortcut.key) == 0 {
                return false;
            }
            UnregisterHotKey(self.host,HOTKEY_PROBE);
        }
        true
    }

    fn save_profile(&mut self) {
        if self.profiles.storage_failed { self.profile_error(tr(PROFILE_STORAGE_ERROR)); return; }
        let Some(mut draft) = self.profiles.draft.clone() else { return; };
        draft.name = draft.name.trim().into();
        if draft.name.is_empty() {
            self.profile_error(tr("Введите название профиля."));
            return;
        }
        let index = self.profiles.draft_index;
        let name = draft.name.to_lowercase();
        if self.profiles.list.iter().enumerate().any(|(i,p)| Some(i) != index && p.name.to_lowercase() == name) {
            self.profile_error(tr("Профиль с таким названием уже есть."));
            return;
        }
        if draft.shortcut.is_some_and(|shortcut| !self.shortcut_available(index,shortcut)) {
            self.profile_error(tr("Это сочетание уже используется."));
            return;
        }
        if !self.finish_profile_preview() { return; }
        let mut next = self.profiles.list.clone();
        if let Some(i) = index { next[i] = draft; } else { next.push(draft); }
        if !profiles::save(&next) {
            self.profile_error(tr("Не удалось сохранить профиль."));
            return;
        }
        self.profiles.list = next;
        self.sync_profile_hotkeys();
        if let Some(i) = index.filter(|&i| Some(i) == self.profiles.running.as_ref().and_then(|running| running.index)) {
            if self.profiles.automation.active == Some(i) {
                let updated = self.profiles.list[i].clone();
                let devices = self.audio.devices().ok();
                let still_matches = automation::running(&self.profiles.list).is_some_and(|mut running| {
                    automation::discard_suppressed(&mut running, &mut self.profiles.automation.suppressed);
                    updated.automation.trigger.as_ref().is_some_and(|t| running.contains_key(&t.key))
                        && (!updated.automation.require_output
                            || devices.as_ref().is_some_and(|list| list.iter().any(|d| same(&d.id, &updated.output.id))))
                });
                if still_matches && self.route_profile(Some(i), &updated, true) {
                    if let Some(baseline) = &mut self.profiles.automation.baseline {
                        baseline.restore |= updated.automation.restore;
                    }
                } else {
                    self.automation_tick();
                }
            } else {
                let updated = self.profiles.list[i].clone();
                if !self.route_profile(Some(i), &updated, true) { self.deactivate_profile(); }
            }
        }
        self.sync_automation_timer();
        self.profiles.draft = None;
        self.profiles.draft_index = None;
        self.profile_page(Page::List);
    }

    fn delete_profile(&mut self) {
        self.profiles.editor_menu = None;
        if self.profiles.storage_failed { self.profile_error(tr(PROFILE_STORAGE_ERROR)); return; }
        let Some(index) = self.profiles.draft_index else { return; };
        if !self.profiles.confirm_delete {
            if !self.finish_profile_preview() { return; }
            self.profiles.confirm_delete = true;
            self.profiles.error = "";
            self.focus = Some(Action::ProfileCancelDelete);
            self.hover = None;
            self.hide_hint();
            self.geometry();
            self.draw_window();
            return;
        }
        if !self.finish_profile_preview() { return; }
        let mut next = self.profiles.list.clone();
        next.remove(index);
        if !profiles::save(&next) {
            self.profile_error(tr("Не удалось удалить профиль."));
            return;
        }
        self.profiles.list = next;
        self.sync_profile_hotkeys();
        if self.profiles.running.as_ref().and_then(|running| running.index) == Some(index) {
            self.deactivate_profile();
        } else {
            if let Some(running) = &mut self.profiles.running {
                if let Some(i) = &mut running.index { if *i > index { *i -= 1; } }
            }
            if let Some(i) = &mut self.profiles.automation.active { if *i > index { *i -= 1; } }
        }
        if let Some(previous) = &mut self.profiles.before_automation {
            if previous.index == Some(index) {
                self.profiles.before_automation = None;
            } else if let Some(i) = &mut previous.index { if *i > index { *i -= 1; } }
        }
        self.profiles.automation.last_failed = None;
        self.sync_automation_timer();
        self.profiles.draft = None;
        self.profiles.draft_index = None;
        self.profile_page(Page::List);
    }

    pub(crate) fn cancel_profile_step(&mut self) -> bool {
        if self.profiles.confirm_exit {
            self.profiles.confirm_exit = false;
            self.focus = None;
            self.hover = None;
            self.draw_window();
            return true;
        }
        if let Some(menu) = self.profiles.editor_menu.take() {
            self.focus = Some(if menu == EditorMenu::Primary { Action::ProfileOutput } else { Action::ProfileFallback });
            self.hide_hint();
            self.draw_window();
        } else if let Some(menu) = self.profiles.mixer_menu.take() {
            self.focus = Some(match menu { MixerMenu::Routing(i) => Action::AppOutput(i), MixerMenu::Outputs => Action::MixerOutputs });
            self.hide_hint();
            self.draw_window();
        } else if self.profiles.mixer_saving {
            self.cancel_mixer_save();
        } else if self.profiles.confirm_delete {
            self.profile_page(Page::Edit);
            self.focus = Some(Action::ProfileDelete);
            self.draw_window();
        } else if self.profiles.page == Page::Edit && self.profiles.preview_active() {
            self.finish_profile_preview();
            self.profile_error("");
        } else {
            return false;
        }
        true
    }

    fn profile_error(&mut self, text: &'static str) {
        self.profiles.error = text;
        self.draw_window();
    }

    fn activate_profile(&mut self, index: usize) {
        if !self.finish_profile_preview() { return; }
        let Some(profile) = self.profiles.list.get(index).cloned() else { return; };
        if self.route_profile(Some(index), &profile, true) {
            self.cancel_automation();
            let status = match self.profiles.running.as_ref() {
                Some(running) if running.degraded && running.apps_allowed => tr("Звук на запасном устройстве"),
                Some(running) if running.degraded => tr("Профиль включён, звук выключен"),
                _ => tr("Профиль включён"),
            };
            self.notify(status, &profile.name);
            self.profiles.error = "";
            self.draw_window();
        } else {
            self.profile_error(tr("Не удалось включить профиль."));
        }
    }

    fn preview_profile(&mut self) {
        if self.profiles.preview_active() {
            self.cancel_profile_step();
            return;
        }
        let Some(profile) = self.profiles.draft.clone() else {return;};
        let Ok(devices) = self.audio.devices() else {
            self.profile_error(tr("Не удалось включить профиль."));
            return;
        };
        let (target, mut volume, _) = automation::route(&profile, true, |id| {
            devices.iter().any(|device| same(&device.id,id))
        });
        if target.is_none() {
            let Ok(current) = self.audio.volume() else {
                self.profile_error(tr("Не удалось включить профиль."));
                return;
            };
            volume = Volume { muted: true, ..current };
        }
        let plan = self.profiles.mixer.as_ref().and_then(mixer::Worker::pause_plan);
        let Ok(output) = self.audio.preview_output(target.map(|target| target.id.as_str()), volume) else {
            if let Some(worker) = &self.profiles.mixer { worker.plan(plan); }
            self.profile_error(tr("Не удалось включить профиль."));
            return;
        };
        let mut sessions = Vec::new();
        if let Some(target) = target {
            restore_apps(&mut self.audio, &target.id, &profile.apps, &mut BTreeSet::new(), Some(&mut sessions));
        }
        self.profiles.preview = Some(Preview { output, sessions, plan });
        self.refresh_volume();
        self.profile_error("");
    }

    pub(crate) fn finish_profile_preview(&mut self) -> bool {
        let Some(preview) = self.profiles.preview.take() else { return true; };
        let mut restored = self.audio.end_preview(&preview.output);
        for (session, previous) in preview.sessions {
            if session.still_exists() {
                restored &= session.set(Some(previous.level), Some(previous.muted));
            }
        }
        if let Some(worker) = &self.profiles.mixer { worker.plan(preview.plan); }
        self.refresh_volume();
        if !restored { self.notify(tr("Не все настройки звука удалось вернуть"), ""); }
        restored
    }

    fn route_profile(&mut self, index: Option<usize>, profile: &Profile, allow_primary: bool) -> bool {
        let Ok(devices) = self.audio.devices() else { return false; };
        let connected = |id: &str| devices.iter().any(|device| same(&device.id,id));
        let (target,level,degraded) = automation::route(profile,allow_primary,connected);
        let previous_plan = self.profiles.mixer.as_ref().and_then(mixer::Worker::pause_plan);
        let mut seen = BTreeSet::new();
        let routed = if let Some(target) = target {
            let mut rollback = Vec::new();
            restore_apps(&mut self.audio, &target.id, &profile.apps, &mut seen, Some(&mut rollback));
            if matches!(self.audio.select_with_volume(&target.id, Some(level)), Ok(true)) {
                restore_apps(&mut self.audio, &target.id, &profile.apps, &mut seen, None);
                Ok(Some(target.id.clone()))
            } else {
                for (session, previous) in rollback {
                    session.set(Some(previous.level), Some(previous.muted));
                }
                Err(())
            }
        } else {
            self.audio.default_id(1).map_err(|_| ()).and_then(|current| {
                let current = current.filter(|id| connected(id));
                if current.is_some() { self.audio.mute_output().map_err(|_| ())?; }
                Ok(current)
            })
        };
        let Ok(output) = routed else {
            if let Some(worker) = &self.profiles.mixer { worker.plan(previous_plan); }
            return false;
        };
        self.profiles.running = Some(Running { index, profile:profile.clone(), output, degraded, apps_allowed: target.is_some() });
        self.profiles.modified = false;
        self.refresh_volume();
        self.sync_mixer_plan(seen);
        true
    }

    pub(crate) fn note_manual_change(&mut self) {
        if self.profiles.running.is_some() { self.profiles.modified = true; }
    }

    pub(crate) fn deactivate_profile(&mut self) {
        self.profiles.modified = false;
        self.cancel_automation();
        self.clear_running_profile();
    }

    fn clear_running_profile(&mut self) {
        self.profiles.running = None;
        self.profiles.modified = false;
        self.sync_mixer_plan(BTreeSet::new());
    }

    pub(crate) fn profile_endpoint_changed(&mut self) {
        if self.profiles.preview_active() { return; }
        if let Some(running) = &self.profiles.running {
            let index = running.index;
            let profile = running.profile.clone();
            if let (Ok(current), Ok(devices)) = (self.audio.default_id(1),self.audio.devices()) {
                let connected = |id: &str| devices.iter().any(|device| same(&device.id,id));
                let unchanged = same_output(current.as_deref(),running.output.as_deref());
                let route_connected = running.output.as_ref().is_some_and(|id| connected(id));
                let action = automation::endpoint_action(&profile,running.degraded,running.apps_allowed,
                    unchanged,route_connected,connected);
                match action {
                    automation::EndpointAction::Apply {allow_primary} => {
                        if !self.route_profile(index,&profile,allow_primary) {
                            let _ = self.audio.mute_output();
                            self.deactivate_profile();
                            self.notify(tr("Не удалось переключить устройство профиля"), &profile.name);
                        }
                    }
                    automation::EndpointAction::ManualOverride => self.deactivate_profile(),
                    automation::EndpointAction::Stay => (),
                }
            }
        }
        if self.kind == WindowKind::Profiles && matches!(self.profiles.page, Page::Output | Page::Fallback | Page::MixerOutputs | Page::AppOutputPick) {
            self.refresh_profile_outputs();
            self.geometry();
        }
        if self.mixer_visible() {
            self.sync_mixer_watch();
            if let Some(worker) = &self.profiles.mixer { worker.reconcile(); }
        }
    }

    pub(crate) fn profile_cap(&self) -> i32 {
        self.profiles.running.as_ref().filter(|running| running.apps_allowed).map_or(100,|running| {
            if running.degraded { running.profile.fallback_cap.into() } else { running.profile.primary_cap.into() }
        })
    }

    pub(crate) fn cap_applies_to_current_output(&mut self) -> bool {
        let Some(id) = self.profiles.running.as_ref().and_then(|r| r.output.as_deref()) else {return false;};
        self.audio.default_id(1).ok().flatten().is_some_and(|current| same(id,&current))
    }

    pub(crate) fn sync_automation_timer(&mut self) {
        let watch = self.profiles.list.iter().any(|p| p.automation.trigger.is_some());
        if self.profiles.automation.watching != watch {
            unsafe {
                if watch {
                    self.profiles.automation.watching = SetTimer(self.host,automation::TIMER,automation::INTERVAL,None) != 0;
                } else {
                    KillTimer(self.host,automation::TIMER);
                    self.profiles.automation.watching = false;
                }
            }
        }
    }

    fn cancel_automation(&mut self) {
        self.profiles.before_automation = None;
        let state = &mut self.profiles.automation;
        state.active = None;
        state.baseline = None;
        state.restore_pending = None;
        state.last_failed = None;
        if state.watching {
            if let Some(running) = automation::running(&self.profiles.list) {
                state.suppressed.extend(running);
            }
        }
    }

    pub(crate) fn automation_tick(&mut self) {
        if self.pressed.is_some() || self.profiles.preview_active() { return; }
        let Some(mut running) = automation::running(&self.profiles.list) else {return;};
        automation::discard_suppressed(&mut running,&mut self.profiles.automation.suppressed);
        let old = self.profiles.automation.active;
        let needs_outputs = self.profiles.list.iter().enumerate().any(|(i,profile)| {
            Some(i) != old && profile.automation.require_output
                && profile.automation.trigger.as_ref().is_some_and(|trigger| running.contains_key(&trigger.key))
        });
        let connected = if needs_outputs {
            let Ok(devices) = self.audio.devices() else { return; };
            devices
        } else { Vec::new() };
        let winner = automation::best(&self.profiles.list,&running,old,
            |id| connected.iter().any(|output| same(id,&output.id)));
        if old == winner {
            if winner.is_none() {
                self.profiles.automation.last_failed = None;
                self.retry_baseline_sessions();
            }
            return;
        }
        if let Some(index) = winner {
            let previously_failed = self.profiles.automation.last_failed == Some(index);
            if previously_failed && self.profiles.automation.retry_after > 0 {
                self.profiles.automation.retry_after -= 1;
                return;
            }
            self.profiles.automation.restore_pending = None;
            let profile = self.profiles.list[index].clone();
            let baseline = if old.is_none() { self.capture_baseline() } else {None};
            if profile.automation.restore && old.is_none() && baseline.is_none() {
                self.profiles.automation.last_failed = Some(index);
                self.profiles.automation.retry_after = 4;
                if !previously_failed { self.notify(tr("Не удалось сохранить настройки звука"),&profile.name); }
                return;
            }
            let before = old.is_none().then(|| self.profiles.running.clone()).flatten();
            if self.route_profile(Some(index),&profile,true) {
                self.profiles.automation.active = Some(index);
                self.profiles.automation.last_failed = None;
                if old.is_none() {
                    self.profiles.automation.baseline = baseline;
                    self.profiles.before_automation = before;
                }
                if let Some(baseline) = &mut self.profiles.automation.baseline {
                    baseline.restore |= profile.automation.restore;
                }
                let trigger = profile.automation.trigger.as_ref().map_or("",|trigger| trigger.name.as_str());
                self.notify(tr("Профиль включён автоматически"),&alloc::format!("{} · {trigger}",profile.name));
                self.draw_window();
            } else {
                self.profiles.automation.last_failed = Some(index);
                self.profiles.automation.retry_after = 4;
                if !previously_failed { self.notify(tr("Не удалось включить профиль."),&profile.name); }
            }
        } else if let Some(_index) = old {
            self.profiles.automation.active = None;
            self.profiles.automation.last_failed = None;
            let baseline = self.profiles.automation.baseline.take();
            let restore = baseline.as_ref().is_some_and(|b| b.restore);
            let previous = self.profiles.before_automation.take();
            self.clear_running_profile();
            if let Some(mut baseline) = baseline.filter(|_| restore) {
                if matches!(self.audio.select_with_volume(&baseline.output.id,Some(baseline.volume)),Ok(true)) {
                    restore_baseline_sessions(&mut self.audio,&mut baseline);
                    self.profiles.running = previous.filter(|previous| previous.output.as_deref()
                        .is_some_and(|id| same(id,&baseline.output.id)));
                    let name = self.profiles.running.as_ref()
                        .map_or_else(|| baseline.output.name.clone(),|running| running.profile.name.clone());
                    if self.profiles.running.is_some() {
                        self.sync_mixer_plan(baseline.restored);
                    } else {
                        self.profiles.automation.restore_pending = Some((baseline,2));
                    }
                    self.notify(tr("Прежние настройки звука возвращены"),&name);
                } else { self.notify(tr("Прежнее устройство недоступно"),&baseline.output.name); }
            }
            if self.kind == WindowKind::Popup { self.refresh_devices(); } else {self.refresh_volume();}
            self.draw_window();
        }
    }

    fn capture_baseline(&mut self) -> Option<automation::Baseline> {
        let devices = self.audio.devices().ok()?;
        let output = output_data(devices.iter().find(|d| d.selected)?);
        let volume = self.audio.volume_at(&output.id).ok()?;
        let sessions = self.audio.sessions(Some(&output.id)).ok()?.into_iter().map(|session| automation::SavedSession {
            instance:session.instance,key:session.value.key,volume:session.value.volume,
        }).collect();
        self.audio.default_id(1).ok().flatten().filter(|current| same(current,&output.id))?;
        Some(automation::Baseline {output,volume,sessions,restored:BTreeSet::new(),restore:false})
    }

    fn retry_baseline_sessions(&mut self) {
        let Some((mut baseline,attempts)) = self.profiles.automation.restore_pending.take() else {return;};
        if self.audio.default_id(1).ok().flatten().is_some_and(|id| same(&id,&baseline.output.id)) {
            restore_baseline_sessions(&mut self.audio,&mut baseline);
            if attempts > 1 { self.profiles.automation.restore_pending = Some((baseline,attempts-1)); }
        }
    }
}
impl App {
    fn mixer_visible(&self) -> bool {
        self.kind == WindowKind::Profiles && matches!(self.profiles.page,Page::Mixer | Page::MixerOutputs | Page::AppOutputPick)
    }

    fn ensure_mixer_worker(&mut self) -> bool {
        if self.profiles.mixer.is_none() { self.profiles.mixer = mixer::Worker::start(self.host); }
        self.profiles.mixer.is_some()
    }

    pub(crate) fn stop_mixer_worker(&mut self) { self.profiles.mixer = None; }

    pub(crate) fn sync_mixer_watch(&mut self) {
        if !self.mixer_visible() {
            // Keep the watch alive until the final value of a just-ended drag is applied.
            if self.profiles.mixer_pending.is_empty() && !self.profiles.mixer_watched.is_empty() {
                self.replace_mixer_watch(None, Vec::new());
            }
            return;
        }
        let outputs = match self.audio.devices() {
            Ok(outputs) => outputs,
            Err(_) => {
                self.profiles.mixer_outputs.clear();
                self.replace_mixer_watch(None, Vec::new());
                self.profiles.mixer_unavailable = true;
                return;
            }
        };
        self.profiles.mixer_outputs = outputs.clone();
        let output = outputs.iter().find(|output| output.selected).map(output_data);
        let ids: Vec<String> = outputs.into_iter().map(|output| output.id).collect();
        let ids_changed = self.profiles.mixer_watched.len() != ids.len()
            || !self.profiles.mixer_watched.iter().zip(&ids).all(|(a, b)| same(a, b));
        if ids_changed || (self.profiles.mixer_output.is_none() && output.is_some()) {
            self.replace_mixer_watch(output, ids);
        } else {
            if output.is_none() { self.profiles.mixer_unavailable = false; }
            self.profiles.mixer_output = output;
            self.rebuild_mixer_rows();
        }
    }

    fn replace_mixer_watch(&mut self, output: Option<Output>, watched: Vec<String>) {
        let p = &mut self.profiles;
        p.mixer_epoch = p.mixer_epoch.wrapping_add(1);
        p.mixer_output = output;
        p.mixer_watched = watched.clone();
        p.mixer_rows.clear();
        p.mixer_items.clear();
        p.mixer_pending.clear();
        p.mixer_deferred = None;
        p.mixer_loading = !watched.is_empty();
        p.mixer_unavailable = false;
        p.mixer_incomplete = 0;
        p.mixer_failed.clear();
        p.mixer_write_failed = false;
        p.mixer_active_count = 0;
        p.mixer_total_count = 0;
        p.start = 0;
        if self.kind == WindowKind::Profiles && self.profiles.page == Page::Mixer {
            self.focus = None;
            self.hover = None;
            if matches!(self.pressed,Some(Action::AppVolume(_) | Action::AppMute(_))) {
                self.pressed = None;
                unsafe {
                    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetCapture,ReleaseCapture};
                    if GetCapture() == self.window.hwnd { ReleaseCapture(); }
                }
            }
        }
        let watch = (!watched.is_empty()).then(|| mixer::Watch {
            epoch: self.profiles.mixer_epoch, outputs: watched,
        });
        if watch.is_some() && !self.ensure_mixer_worker() {
            self.profiles.mixer_loading = false;
            self.profiles.mixer_unavailable = true;
        }
        if let Some(worker) = &self.profiles.mixer { worker.watch(watch); }
    }

    fn sync_mixer_plan(&mut self, seen: BTreeSet<String>) {
        let plan = self.profiles.running.as_ref().and_then(|running| {
            let profile = &running.profile;
            if !running.apps_allowed || profile.apps.is_empty() { return None; }
            Some(mixer::Plan {output:running.output.clone()?,apps:profile.apps.clone(),seen})
        });
        if plan.is_some() { self.ensure_mixer_worker(); }
        if let Some(worker) = &self.profiles.mixer { worker.plan(plan); }
    }

    pub(crate) fn profile_drag(&mut self, action: Action, level: i32, final_value: bool) {
        match action {
            Action::MixerMaster => self.set_volume_level(level),
            Action::AppVolume(i) if self.profiles.page == Page::Mixer => self.mixer_change(i,Some(level),false,final_value),
            _ => self.profile_slider(action,level),
        }
    }

    pub(crate) fn mixer_reset(&mut self, index: usize) {
        let Some(item) = self.profiles.mixer_items.get(index) else { return; };
        if item.volume.level == 100 && !item.volume.muted { return; }
        self.mixer_set(index, Some(100), Some(false), true);
    }

    pub(crate) fn mixer_step(&mut self, index: usize, delta: i32) {
        let Some(item) = self.profiles.mixer_items.get(index) else { return; };
        let next = (item.volume.level + delta).clamp(0, 100);
        if next != item.volume.level {
            self.mixer_set(index, Some(next), None, true);
        }
    }

    fn mixer_change(&mut self, index: usize, level: Option<i32>, toggle: bool, final_value: bool) {
        let mute = toggle.then(|| {
            self.profiles.mixer_items.get(index).is_some_and(|item| !item.volume.muted)
        });
        self.mixer_set(index, level, mute, final_value);
    }

    fn mixer_set(&mut self, index: usize, level: Option<i32>, mute: Option<bool>, final_value: bool) {
        let p = &mut self.profiles;
        let (Some(worker), Some(item)) = (p.mixer.as_ref(), p.mixer_items.get(index).cloned()) else { return; };
        let preview = Volume {
            level: level.unwrap_or(item.volume.level).clamp(0,100),
            muted: mute.unwrap_or(item.volume.muted),
        };
        let changed = preview != item.volume;
        let has_pending = item.instances.iter().any(|inst| p.mixer_pending.contains_key(inst));
        if !changed && !(final_value && has_pending) { return; }
        if p.running.is_some() { p.modified = true; }
        for instance in &item.instances {
            p.mixer_serial = p.mixer_serial.wrapping_add(1);
            let serial = p.mixer_serial;
            p.mixer_pending.insert(instance.clone(), Pending { serial, volume: preview });
            if let Some(row) = p.mixer_rows.iter_mut().find(|r| r.instance == *instance) {
                row.value.volume = preview;
            }
            worker.write(mixer::Change {
                epoch: p.mixer_epoch, instance: instance.clone(), serial,
                level: level.map(|_| preview.level), mute, final_value,
            });
        }
        self.rebuild_mixer_rows();
        if changed { self.draw_window(); }
    }

    pub(crate) fn mixer_updates(&mut self) {
        let Some(worker) = &self.profiles.mixer else { return; };
        let updates = worker.updates();
        let mut redraw = false;
        for (name, result) in updates.routes {
            use crate::audio::RouteResult;
            let (message, error) = match result {
                RouteResult::Applied => ("Устройство приложения изменено", None),
                RouteResult::Failed => ("Не удалось сменить устройство приложения", Some("Устройство не изменилось")),
                RouteResult::Incomplete => ("Проверьте звук в приложении", Some("Часть изменений не применилась")),
            };
            self.notify(tr(message), &name);
            self.profiles.mixer_route_error = error.map(|error| (name, error));
            redraw = true;
        }
        let mut snapshot_applied = false;
        if let Some(snapshot) = updates.snapshot.filter(|s| s.epoch == self.profiles.mixer_epoch) {
            if self.pressed.is_some() && self.kind == WindowKind::Profiles && self.profiles.page == Page::Mixer {
                self.profiles.mixer_deferred = Some(snapshot);
            } else {
                redraw |= self.apply_mixer_snapshot(snapshot);
                snapshot_applied = true;
            }
        }
        let mut ack_changed = false;
        for ack in updates.applied.into_iter().filter(|ack| ack.epoch == self.profiles.mixer_epoch) {
            if !self.profiles.mixer_pending.get(&ack.instance).is_some_and(|pending| pending.serial <= ack.serial) { continue; }
            self.profiles.mixer_pending.remove(&ack.instance);
            if ack.volume.is_none() { self.profiles.mixer_failed.insert(ack.instance.clone()); }
            else { self.profiles.mixer_failed.remove(&ack.instance); }
            if let Some(row) = self.profiles.mixer_rows.iter_mut().find(|row| row.instance == ack.instance) {
                if !snapshot_applied {
                    if let Some(volume) = ack.volume {
                        ack_changed |= row.value.volume != volume;
                        row.value.volume = volume;
                    }
                }
            }
        }
        if ack_changed {
            self.rebuild_mixer_rows();
            redraw = true;
        }
        let error = !self.profiles.mixer_failed.is_empty();
        redraw |= error != self.profiles.mixer_write_failed;
        self.profiles.mixer_write_failed = error;
        if !self.mixer_visible() { self.sync_mixer_watch(); }
        if redraw && self.kind == WindowKind::Profiles && self.profiles.page == Page::Mixer {
            if self.height != self.profile_model().height() { self.geometry(); }
            self.draw_window();
        }
    }

    pub(crate) fn finish_mixer_gesture(&mut self, pressed: Option<Action>) {
        if self.kind != WindowKind::Profiles || self.profiles.page != Page::Mixer { return; }
        if let Some(Action::AppVolume(i)) = pressed {
            if let Some(level) = self.profile_slider_level(Action::AppVolume(i)) {
                self.mixer_change(i,Some(level),false,true);
            }
        }
        if let Some(snapshot) = self.profiles.mixer_deferred.take() {
            if self.apply_mixer_snapshot(snapshot) {
                if self.height != self.profile_model().height() { self.geometry(); }
                self.draw_window();
            }
        }
    }

    fn apply_mixer_snapshot(&mut self, snapshot: mixer::Snapshot) -> bool {
        let previous_items = core::mem::take(&mut self.profiles.mixer_items);
        let status_changed = self.profiles.mixer_loading || self.profiles.mixer_unavailable != snapshot.unavailable
            || self.profiles.mixer_incomplete != snapshot.incomplete;
        let previous_focus = self.focus;
        let previous_start = self.profiles.start;
        let focused = match self.focus {
            Some(Action::AppVolume(i)) => previous_items.get(i).map(|r| (r.key.clone(), r.is_child, r.instances.first().cloned(), 0u8)),
            Some(Action::AppMute(i)) => previous_items.get(i).map(|r| (r.key.clone(), r.is_child, r.instances.first().cloned(), 1u8)),
            Some(Action::AppOutput(i)) => previous_items.get(i).map(|r| (r.key.clone(), r.is_child, r.instances.first().cloned(), 2u8)),
            _ => None,
        };
        if matches!(self.focus,Some(Action::AppVolume(_) | Action::AppMute(_) | Action::AppOutput(_))) { self.focus = None; }
        self.profiles.mixer_loading = false;
        self.profiles.mixer_unavailable = snapshot.unavailable;
        self.profiles.mixer_incomplete = snapshot.incomplete;
        self.profiles.mixer_rows = snapshot.rows;
        let mut missing = BTreeMap::<String, Vec<u32>>::new();
        for row in &self.profiles.mixer_rows {
            if row.pid == 0 { continue; }
            if let Some(id) = &row.routed_output {
                if !self.profiles.mixer_outputs.iter().any(|device| same(&device.id, id)) {
                    let pids = missing.entry(row.value.display_name().to_string()).or_default();
                    if !pids.contains(&row.pid) { pids.push(row.pid); }
                }
            }
        }
        let missing_names: BTreeSet<String> = missing.keys().cloned().collect();
        self.profiles.mixer_resets.retain(|name| missing_names.contains(name));
        for (name, pids) in missing {
            if self.profiles.mixer_resets.insert(name.clone()) {
                if let Some(worker) = &self.profiles.mixer {
                    worker.route(mixer::Route { epoch: self.profiles.mixer_epoch, name: name.clone(), pids, output: None });
                }
                self.notify(tr("Устройство отключено"), &name);
            }
        }
        self.profiles.mixer_failed.retain(|id| self.profiles.mixer_rows.iter().any(|row| row.instance == *id));
        self.rebuild_mixer_rows();
        if let Some((key, is_child, inst, kind)) = focused {
            let pos = self.profiles.mixer_items.iter().position(|item| {
                if is_child { item.is_child && item.instances.first() == inst.as_ref() }
                else { !item.is_child && item.key == key }
            });
            if let Some(i) = pos {
                self.focus = Some(match kind { 1 => Action::AppMute(i), 2 => Action::AppOutput(i), _ => Action::AppVolume(i) });
                let rows = self.profile_model().rows();
                if i < self.profiles.start { self.profiles.start = i; }
                else if i >= self.profiles.start+rows { self.profiles.start = i+1-rows; }
                self.clamp_profile_scroll();
            }
        }
        let structure_changed = previous_items.len() != self.profiles.mixer_items.len()
            || previous_items.iter().zip(&self.profiles.mixer_items).any(|(a, b)| a.key != b.key || a.is_child != b.is_child);
        if structure_changed && matches!(self.hover,Some(Action::AppVolume(_) | Action::AppMute(_) | Action::AppOutput(_) | Action::AppToggleGroup(_))) {
            self.hover = None;
        }
        status_changed || previous_items != self.profiles.mixer_items
            || previous_focus != self.focus || previous_start != self.profiles.start
    }

    fn rebuild_mixer_rows(&mut self) {
        let p = &mut self.profiles;
        let query = p.mixer_query.trim().to_lowercase();
        let mut groups = BTreeMap::<String, Vec<mixer::Row>>::new();
        for row in &p.mixer_rows {
            let group_key = if row.value.key.starts_with("pid:") {
                format!("inst:{}", row.instance)
            } else {
                row.value.key.clone()
            };
            let mut copy = row.clone();
            if let Some(pending) = p.mixer_pending.get(&copy.instance) {
                copy.value.volume = pending.volume;
            }
            groups.entry(group_key).or_default().push(copy);
        }
        p.mixer_expanded.retain(|key| groups.get(key).is_some_and(|list| list.len() > 1));

        struct GroupEntry {
            key: String,
            name: String,
            exe_path: Option<String>,
            volume: Volume,
            active: bool,
            peak: u8,
            routed_id: Option<String>,
            routed_name: Option<String>,
            can_route: bool,
            children: Vec<mixer::Row>,
            pids: Vec<u32>,
        }

        let resolve_device_name = |id: &str| -> Option<String> {
            p.mixer_outputs.iter().find(|d| same(&d.id, id)).map(|d| d.name.clone())
        };

        let mut built = Vec::with_capacity(groups.len());
        let mut active_total = 0usize;
        for (key, mut children) in groups {
            children.sort_by(|a, b| b.active.cmp(&a.active).then_with(|| a.instance.cmp(&b.instance)));
            let active = children.iter().any(|c| c.active);
            if active { active_total += 1; }
            let peak = children.iter().map(|c| c.peak).max().unwrap_or(0);
            let primary = &children[0];
            let name = primary.value.display_name().into();
            let exe_path = children.iter().find_map(|c| c.exe_path.clone());
            let volume = primary.value.volume;
            let mut pids = Vec::new();
            for c in &children {
                if c.pid != 0 && !pids.contains(&c.pid) { pids.push(c.pid); }
            }
            let can_route = key != "system" && !pids.is_empty();
            let routed_id = children.iter().find_map(|c| c.routed_output.clone());
            let routed_name = routed_id.as_deref().and_then(resolve_device_name);
            built.push(GroupEntry {
                key, name, exe_path, volume, active, peak,
                routed_id, routed_name, can_route, children, pids,
            });
        }
        p.mixer_total_count = built.len();
        p.mixer_active_count = active_total;

        built.retain(|g| {
            (!p.mixer_active_only || g.active)
                && (query.is_empty()
                    || g.name.to_lowercase().contains(&query)
                    || g.routed_name.as_deref().is_some_and(|n| n.to_lowercase().contains(&query)))
        });
        built.sort_by(|a, b| {
            b.active.cmp(&a.active)
                .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
                .then_with(|| a.key.cmp(&b.key))
        });

        let mut items = Vec::new();
        for g in built {
            let count = g.children.len();
            let expanded = count > 1 && p.mixer_expanded.contains(&g.key);
            let instances: Vec<String> = g.children.iter().map(|c| c.instance.clone()).collect();
            items.push(MixerItem {
                key: g.key.clone(),
                name: g.name.clone(),
                exe_path: g.exe_path.clone(),
                volume: g.volume,
                active: g.active,
                peak: g.peak,
                count,
                expanded,
                is_child: false,
                can_route: g.can_route,
                routed_id: g.routed_id.clone(),
                routed_name: g.routed_name.clone(),
                instances,
                pids: g.pids,
            });
            if expanded {
                for (idx, child) in g.children.into_iter().enumerate() {
                    let child_route = child.routed_output.clone();
                    let child_route_name = child_route.as_deref().and_then(resolve_device_name);
                    let child_pids = if child.pid != 0 { alloc::vec![child.pid] } else { Vec::new() };
                    items.push(MixerItem {
                        key: g.key.clone(),
                        name: format!("{} · {}", g.name, idx + 1),
                        exe_path: child.exe_path.or_else(|| g.exe_path.clone()),
                        volume: child.value.volume,
                        active: child.active,
                        peak: child.peak,
                        count: 1,
                        expanded: false,
                        is_child: true,
                        can_route: g.can_route && !child_pids.is_empty(),
                        routed_id: child_route,
                        routed_name: child_route_name,
                        instances: alloc::vec![child.instance],
                        pids: child_pids,
                    });
                }
            }
        }
        p.mixer_items = items;
        self.clamp_profile_scroll();
    }
}

fn same(a: &str, b: &str) -> bool { a.eq_ignore_ascii_case(b) }
pub(crate) fn restore_baseline_sessions(audio: &mut crate::audio::Audio, baseline: &mut automation::Baseline) {
    if let Ok(sessions) = audio.sessions(Some(&baseline.output.id)) {
        for session in sessions {
            if baseline.restored.contains(&session.instance) { continue; }
            let saved = baseline.sessions.iter().find(|r| r.instance == session.instance).or_else(|| {
                if session.value.key.starts_with("pid:") {return None;}
                let mut matches = baseline.sessions.iter()
                    .filter(|row| app_picker::same_application(&row.key,&session.value.key));
                matches.next().filter(|_| matches.next().is_none())
            });
            if saved.is_some_and(|saved| saved.volume == session.value.volume
                || session.set(Some(saved.volume.level),Some(saved.volume.muted))) {
                baseline.restored.insert(session.instance);
            }
        }
    }
}
fn matches_query(name: &str, key: &str, query: &str) -> bool {
    query.is_empty() || name.to_lowercase().contains(query) || key.to_lowercase().contains(query)
}
fn same_output(a: Option<&str>, b: Option<&str>) -> bool {
    match (a,b) { (Some(a),Some(b)) => same(a,b), _ => a == b }
}
fn output_data(device: &Device) -> Output { Output { id: device.id.clone(), name: device.name.clone() } }

fn saved_apps(sessions: &[Session]) -> Vec<AppLevel> {
    let mut values = BTreeMap::<_, &Session>::new();
    for session in sessions.iter().filter(|row| !row.value.key.starts_with("pid:")) {
        let best = values.entry(session.value.key.as_str()).or_insert(session);
        if session.active && !best.active { *best = session; }
    }
    let mut rows: Vec<_> = values.into_values().collect();
    rows.sort_by_cached_key(|row| row.value.name.to_lowercase());
    rows.into_iter().take(profiles::APP_LIMIT).map(|row| row.value.clone()).collect()
}

pub(crate) fn restore_apps(audio: &mut crate::audio::Audio, output: &str, apps: &[AppLevel], seen: &mut BTreeSet<String>,
    mut rollback: Option<&mut Vec<(Session,Volume)>>) {
    if apps.is_empty() { return; }
    let Ok(sessions) = audio.sessions(Some(output)) else { return };
    let mut present = BTreeSet::new();
    for session in sessions {
        let Some(saved) = apps.iter().find(|app| app.key == session.value.key)
            .or_else(|| apps.iter().find(|app| app_picker::controls_session(&app.key,&session.value.key))) else { continue; };
        let previous = session.value.volume;
        if seen.contains(&session.instance) || previous == saved.volume {
            present.insert(session.instance);
            continue;
        }
        if session.set(Some(saved.volume.level),Some(saved.volume.muted)) {
            present.insert(session.instance.clone());
        }
        if let Some(rollback) = rollback.as_deref_mut() {
            rollback.push((session,previous));
        }
    }
    *seen = present;
}
