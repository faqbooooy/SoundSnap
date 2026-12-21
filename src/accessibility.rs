use alloc::{boxed::Box, format, rc::Rc, string::String, vec::Vec};
use core::{cell::{Cell, RefCell}, ffi::c_void, mem::zeroed, ptr::null_mut, slice};
use windows_sys::{
    core::{BSTR, GUID},
    Win32::{
        Foundation::{E_INVALIDARG, E_NOINTERFACE, E_NOTIMPL, E_OUTOFMEMORY, HWND, LRESULT,
            S_FALSE, S_OK, SysAllocStringLen, SysStringLen, WPARAM},
        System::Variant::{VARIANT, VT_I4},
        UI::{Accessibility::*, WindowsAndMessaging::*},
    },
};

use crate::{ceil_pixels, is_slider, locale::tr, profile_ui::{Page, View}, ui::Action, wide, App, WindowKind};

const ACCESSIBLE: GUID = GUID::from_u128(0x618736E0_3C3D_11CF_810C_00AA00389B71);
const UNKNOWN: GUID = GUID::from_u128(0x00000000_0000_0000_C000_000000000046);
const DISPATCH: GUID = GUID::from_u128(0x00020400_0000_0000_C000_000000000046);
const STATE_SYSTEM_FOCUSABLE: u32 = 0x0010_0000;
pub(crate) const COMMAND: u32 = WM_APP + 0x40;

#[derive(Clone, PartialEq)]
pub(crate) struct Entry {
    pub action: Action,
    pub name: String,
    pub value: Option<String>,
    pub role: u32,
    pub state: u32,
    pub bounds: [i32; 4],
}

#[derive(Default)]
struct Tree {
    revision: usize,
    title: String,
    entries: Vec<Entry>,
    bounds: [i32; 4],
    focused: i32,
}

#[derive(Default)]
pub(crate) struct Controls(Rc<RefCell<Tree>>);

impl Controls {
    pub fn publish(&self, hwnd: HWND, title: &str, entries: Vec<Entry>, bounds: [i32; 4], focus: Option<Action>) {
        let mut tree = self.0.borrow_mut();
        let focused = focus.and_then(|action| entries.iter().position(|entry| entry.action == action))
            .map_or(0, |index| index as i32 + 1);
        let reorder = tree.title != title || tree.entries.len() != entries.len()
            || tree.entries.iter().zip(&entries).any(|(old, new)| old.action != new.action || old.name != new.name);
        let focus_changed = tree.focused != focused || (reorder && focused != 0);
        let value_changed = focused > 0 && !reorder &&
            tree.entries[focused as usize - 1].value != entries[focused as usize - 1].value;
        if reorder { tree.revision = tree.revision.wrapping_add(1); }
        tree.title = title.into();
        tree.entries = entries;
        tree.bounds = bounds;
        tree.focused = focused;
        drop(tree);
        unsafe {
            if reorder { NotifyWinEvent(EVENT_OBJECT_REORDER, hwnd, OBJID_CLIENT, 0); }
            if focus_changed { NotifyWinEvent(EVENT_OBJECT_FOCUS, hwnd, OBJID_CLIENT, focused); }
            if value_changed { NotifyWinEvent(EVENT_OBJECT_VALUECHANGE, hwnd, OBJID_CLIENT, focused); }
        }
    }

    pub fn action(&self, revision: usize, packed: isize) -> Option<(Action, u8)> {
        let tree = self.0.borrow();
        if tree.revision != revision { return None; }
        let index = (packed as usize >> 8).checked_sub(1)?;
        Some((tree.entries.get(index)?.action, packed as u8))
    }

    pub fn object(&self, hwnd: HWND, wp: WPARAM) -> LRESULT {
        let object = Box::into_raw(Box::new(Provider {
            vtable: &VTABLE, refs: Cell::new(1), tree: self.0.clone(), hwnd,
        }));
        unsafe {
            let result = LresultFromObject(&ACCESSIBLE, wp, object.cast());
            release(object);
            result
        }
    }
}

// MSAA represents the drawn controls as simple children of the window's client
// object. COM marshals these calls back to the window's single-threaded apartment.
#[repr(C)]
struct Provider {
    vtable: &'static Vtable,
    refs: Cell<u32>,
    tree: Rc<RefCell<Tree>>,
    hwnd: HWND,
}

type Getter<T> = unsafe extern "system" fn(*mut Provider, VARIANT, *mut T) -> i32;
type Query = unsafe extern "system" fn(*mut Provider, *const GUID, *mut *mut c_void) -> i32;
type TypeInfo = unsafe extern "system" fn(*mut Provider, u32, u32, *mut *mut c_void) -> i32;
type DispatchIds = unsafe extern "system" fn(*mut Provider, *const GUID, *const *const u16, u32, u32, *mut i32) -> i32;
type DispatchInvoke = unsafe extern "system" fn(*mut Provider, i32, *const GUID, u32, u16,
    *mut c_void, *mut VARIANT, *mut c_void, *mut u32) -> i32;
type Location = unsafe extern "system" fn(*mut Provider, *mut i32, *mut i32, *mut i32, *mut i32, VARIANT) -> i32;
type Setter = unsafe extern "system" fn(*mut Provider, VARIANT, BSTR) -> i32;

#[repr(C)]
struct Vtable {
    query: Query,
    add_ref: unsafe extern "system" fn(*mut Provider) -> u32,
    release: unsafe extern "system" fn(*mut Provider) -> u32,
    type_count: unsafe extern "system" fn(*mut Provider, *mut u32) -> i32,
    type_info: TypeInfo,
    ids: DispatchIds,
    invoke: DispatchInvoke,
    parent: unsafe extern "system" fn(*mut Provider, *mut *mut c_void) -> i32,
    count: unsafe extern "system" fn(*mut Provider, *mut i32) -> i32,
    child: Getter<*mut c_void>,
    name: Getter<BSTR>,
    value: Getter<BSTR>,
    description: Getter<BSTR>,
    role: Getter<VARIANT>,
    state: Getter<VARIANT>,
    help: Getter<BSTR>,
    help_topic: unsafe extern "system" fn(*mut Provider, *mut BSTR, VARIANT, *mut i32) -> i32,
    shortcut: Getter<BSTR>,
    focus: unsafe extern "system" fn(*mut Provider, *mut VARIANT) -> i32,
    selection: unsafe extern "system" fn(*mut Provider, *mut VARIANT) -> i32,
    default_action: Getter<BSTR>,
    select: unsafe extern "system" fn(*mut Provider, i32, VARIANT) -> i32,
    location: Location,
    navigate: unsafe extern "system" fn(*mut Provider, i32, VARIANT, *mut VARIANT) -> i32,
    hit_test: unsafe extern "system" fn(*mut Provider, i32, i32, *mut VARIANT) -> i32,
    do_action: unsafe extern "system" fn(*mut Provider, VARIANT) -> i32,
    put_name: Setter,
    put_value: Setter,
}

unsafe extern "system" fn query(this: *mut Provider, iid: *const GUID, out: *mut *mut c_void) -> i32 {
    *out = null_mut();
    let matches = |id: &GUID| {
        let iid = &*iid;
        iid.data1 == id.data1 && iid.data2 == id.data2 && iid.data3 == id.data3 && iid.data4 == id.data4
    };
    if !matches(&ACCESSIBLE) && !matches(&UNKNOWN) && !matches(&DISPATCH) { return E_NOINTERFACE; }
    *out = this.cast();
    add_ref(this);
    S_OK
}

unsafe extern "system" fn add_ref(this: *mut Provider) -> u32 {
    let refs = (*this).refs.get() + 1;
    (*this).refs.set(refs);
    refs
}

unsafe extern "system" fn release(this: *mut Provider) -> u32 {
    let refs = (*this).refs.get() - 1;
    (*this).refs.set(refs);
    if refs == 0 { drop(Box::from_raw(this)); }
    refs
}

fn child_id(variant: VARIANT) -> Option<usize> {
    let value = unsafe { variant.Anonymous.Anonymous };
    if value.vt != VT_I4 { return None; }
    usize::try_from(unsafe { value.Anonymous.lVal }).ok()
}

fn integer(value: i32) -> VARIANT {
    let mut result: VARIANT = unsafe { zeroed() };
    result.Anonymous.Anonymous.vt = VT_I4;
    result.Anonymous.Anonymous.Anonymous.lVal = value;
    result
}

fn entry(tree: &Tree, child: VARIANT) -> Option<&Entry> {
    tree.entries.get(child_id(child)?.checked_sub(1)?)
}

unsafe fn string(out: *mut BSTR, value: Option<&str>) -> i32 {
    *out = core::ptr::null();
    let Some(value) = value else { return S_FALSE; };
    let value = wide(value);
    *out = SysAllocStringLen(value.as_ptr(), (value.len() - 1) as u32);
    if (*out).is_null() { E_OUTOFMEMORY } else { S_OK }
}

unsafe extern "system" fn name(this: *mut Provider, child: VARIANT, out: *mut BSTR) -> i32 {
    let tree = (*this).tree.borrow();
    string(out, if child_id(child) == Some(0) { Some(&tree.title) } else { entry(&tree, child).map(|row| row.name.as_str()) })
}

unsafe extern "system" fn value(this: *mut Provider, child: VARIANT, out: *mut BSTR) -> i32 {
    string(out, entry(&(*this).tree.borrow(), child).and_then(|row| row.value.as_deref()))
}

unsafe extern "system" fn role(this: *mut Provider, child: VARIANT, out: *mut VARIANT) -> i32 {
    *out = zeroed();
    let role = if child_id(child) == Some(0) { ROLE_SYSTEM_CLIENT }
        else if let Some(row) = entry(&(*this).tree.borrow(), child) { row.role }
        else { return E_INVALIDARG; };
    *out = integer(role as i32);
    S_OK
}

unsafe extern "system" fn state(this: *mut Provider, child: VARIANT, out: *mut VARIANT) -> i32 {
    *out = zeroed();
    let tree = (*this).tree.borrow();
    let row_state = if child_id(child) == Some(0) { 0 }
        else if let Some(row) = entry(&tree, child) { row.state }
        else { return E_INVALIDARG; };
    let focused = child_id(child) == Some(tree.focused as usize);
    *out = integer((row_state | STATE_SYSTEM_FOCUSABLE | if focused { STATE_SYSTEM_FOCUSED } else { 0 }) as i32);
    S_OK
}

unsafe extern "system" fn focus(this: *mut Provider, out: *mut VARIANT) -> i32 {
    *out = integer((*this).tree.borrow().focused);
    S_OK
}

unsafe extern "system" fn location(this: *mut Provider, x: *mut i32, y: *mut i32,
    width: *mut i32, height: *mut i32, child: VARIANT) -> i32 {
    let tree = (*this).tree.borrow();
    let [left, top, w, h] = if child_id(child) == Some(0) { tree.bounds }
        else if let Some(row) = entry(&tree, child) { row.bounds }
        else { return E_INVALIDARG; };
    *x = left; *y = top; *width = w; *height = h;
    S_OK
}

unsafe extern "system" fn hit(this: *mut Provider, x: i32, y: i32, out: *mut VARIANT) -> i32 {
    let tree = (*this).tree.borrow();
    let contains = |[left, top, w, h]: [i32; 4]| x >= left && x < left + w && y >= top && y < top + h;
    *out = zeroed();
    if !contains(tree.bounds) { return S_FALSE; }
    *out = integer(tree.entries.iter().position(|row| contains(row.bounds)).map_or(0, |index| index as i32 + 1));
    S_OK
}

unsafe extern "system" fn navigate(this: *mut Provider, direction: i32, child: VARIANT, out: *mut VARIANT) -> i32 {
    let count = (*this).tree.borrow().entries.len();
    *out = zeroed();
    let Some(id) = child_id(child) else { return E_INVALIDARG; };
    let next = match direction as u32 {
        NAVDIR_FIRSTCHILD if id == 0 => 1,
        NAVDIR_LASTCHILD if id == 0 => count,
        NAVDIR_NEXT if id > 0 => id + 1,
        NAVDIR_PREVIOUS if id > 1 => id - 1,
        _ => return S_FALSE,
    };
    if next == 0 || next > count { return S_FALSE; }
    *out = integer(next as i32);
    S_OK
}

unsafe fn command(this: *mut Provider, child: VARIANT, operation: u8) -> i32 {
    let tree = (*this).tree.borrow();
    let Some(id) = child_id(child).filter(|&id| id > 0 && id <= tree.entries.len()) else { return E_INVALIDARG; };
    if PostMessageW((*this).hwnd, COMMAND, tree.revision, ((id << 8) | operation as usize) as isize) == 0 {
        return E_NOTIMPL;
    }
    S_OK
}

unsafe extern "system" fn select(this: *mut Provider, flags: i32, child: VARIANT) -> i32 {
    if flags as u32 & SELFLAG_TAKEFOCUS == 0 { return S_FALSE; }
    command(this,child,0)
}

unsafe extern "system" fn activate(this: *mut Provider, child: VARIANT) -> i32 { command(this,child,1) }

unsafe extern "system" fn set_value(this: *mut Provider, child: VARIANT, input: BSTR) -> i32 {
    if input.is_null() || entry(&(*this).tree.borrow(),child).is_none_or(|row| row.role != ROLE_SYSTEM_SLIDER) {
        return E_INVALIDARG;
    }
    let input = String::from_utf16_lossy(slice::from_raw_parts(input, SysStringLen(input) as usize));
    let Ok(value @ 0..=100) = input.trim().trim_end_matches('%').parse::<u8>() else { return E_INVALIDARG; };
    command(this,child,value+2)
}

static VTABLE: Vtable = Vtable {
    query, add_ref, release,
    type_count: no_type_info, type_info: no_type, ids: no_ids, invoke: no_invoke,
    parent, count, child: simple_child, name, value, description: no_string, role, state,
    help: no_string, help_topic: no_help_topic, shortcut: no_string,
    focus, selection: no_selection, default_action, select,
    location, navigate, hit_test: hit, do_action: activate, put_name: no_set_name, put_value: set_value,
};

unsafe extern "system" fn no_type_info(_: *mut Provider, out: *mut u32) -> i32 { *out = 0; S_OK }
unsafe extern "system" fn no_type(_: *mut Provider, _: u32, _: u32, _: *mut *mut c_void) -> i32 { E_NOTIMPL }
unsafe extern "system" fn no_ids(_: *mut Provider, _: *const GUID, _: *const *const u16, _: u32, _: u32, _: *mut i32) -> i32 { E_NOTIMPL }
unsafe extern "system" fn no_invoke(_: *mut Provider, _: i32, _: *const GUID, _: u32, _: u16,
    _: *mut c_void, _: *mut VARIANT, _: *mut c_void, _: *mut u32) -> i32 { E_NOTIMPL }
unsafe extern "system" fn parent(this: *mut Provider, out: *mut *mut c_void) -> i32 {
    CreateStdAccessibleObject((*this).hwnd, OBJID_WINDOW as i32, &DISPATCH, out)
}
unsafe extern "system" fn count(this: *mut Provider, out: *mut i32) -> i32 {
    *out = (*this).tree.borrow().entries.len() as i32; S_OK
}
unsafe extern "system" fn simple_child(_: *mut Provider, _: VARIANT, out: *mut *mut c_void) -> i32 {
    *out = null_mut(); S_FALSE
}
unsafe extern "system" fn no_string(_: *mut Provider, _: VARIANT, out: *mut BSTR) -> i32 { string(out, None) }
unsafe extern "system" fn no_help_topic(_: *mut Provider, file: *mut BSTR, _: VARIANT, topic: *mut i32) -> i32 {
    *file = core::ptr::null(); *topic = -1; S_FALSE
}
unsafe extern "system" fn no_selection(_: *mut Provider, out: *mut VARIANT) -> i32 { *out = zeroed(); S_FALSE }
unsafe extern "system" fn default_action(this: *mut Provider, child: VARIANT, out: *mut BSTR) -> i32 {
    let tree = (*this).tree.borrow();
    string(out, entry(&tree, child).filter(|row| row.role != ROLE_SYSTEM_SLIDER).map(|_| tr("Выбрать")))
}
unsafe extern "system" fn no_set_name(_: *mut Provider, _: VARIANT, _: BSTR) -> i32 { E_NOTIMPL }

impl App {
    pub(crate) fn publish_accessibility(&self) {
        let view = self.profile_model();
        let entries = self.controls().into_iter().map(|(action, bounds)| {
            let (name, value, role, state) = self.accessible_properties(action, &view);
            Entry {
                action, name, value, role, state,
                bounds: [self.position.x + (bounds.X * self.scale) as i32,
                    self.position.y + (bounds.Y * self.scale) as i32,
                    ceil_pixels(bounds.Width * self.scale), ceil_pixels(bounds.Height * self.scale)],
            }
        }).collect();
        let bounds = [self.position.x, self.position.y,
            ceil_pixels(self.width as f32 * self.scale), ceil_pixels(self.height as f32 * self.scale)];
        self.accessibility.publish(self.window.hwnd, self.kind.title(), entries, bounds, self.focus);
    }

    fn accessible_properties(&self, action: Action, view: &View) -> (String, Option<String>, u32, u32) {
        use Action::*;
        let app = |index: usize| {
            if view.page == Page::Mixer { view.mixer_items.get(index).map(|row| row.name.as_str()) }
            else { view.draft.and_then(|draft| draft.apps.get(index)).map(|row| row.display_name()) }
        };
        let mut group_name = None;
        let label = match action {
            Tab(crate::shell::Tab::Output) => tr("Вывод"),
            Tab(crate::shell::Tab::Mixer) => tr("Микшер"),
            Tab(crate::shell::Tab::Profiles) => tr("Профили"),
            Pin(index) if self.cycle.get(index).copied().unwrap_or(true) => tr("Убрать из цикла"),
            Pin(_) => tr("Добавить в цикл"),
            Next => tr("Следующее устройство"),
            Device(_) | QuickDevice(_) | MixerOutputPick(_) | AppOutputPick(_) | ProfileOutputPick(_) =>
                self.output_label(action).unwrap_or(tr("Устройство вывода")),
            EditDevices if self.editing_devices => tr("Готово"),
            EditDevices => tr("Настроить список"),
            OtherDevices => tr("Все устройства"),
            Volume | MixerMaster => tr("Громкость"),
            Mute | MixerMasterMute if self.volume.is_some_and(|volume| volume.muted) => tr("Включить звук"),
            Mute | MixerMasterMute => tr("Выключить звук"),
            Close => tr("Закрыть"),
            Settings => tr("Настройки"),
            Back | ProfileBack => tr("Назад"),
            ProfileDone => tr("Готово"),
            ProfileCancelSelection | ProfileCancelDelete => tr("Отмена"),
            MuteShortcut => tr("Вкл./выкл. звук"),
            Shortcut | ProfileShortcut => tr("Сочетание клавиш"),
            Theme(index) => [tr("Светлая"), tr("Тёмная"), tr("Система")][index as usize],
            Language(crate::locale::Language::System) => tr("Авто"),
            Language(crate::locale::Language::Russian) => tr("Русский"),
            Language(crate::locale::Language::English) => "English",
            Startup => tr("Запускать при входе в Windows"),
            TrayHover => tr("Подсказка при наведении в трее"),
            Cancel => tr("Отмена"),
            Save => tr("Сохранить"),
            Open => tr("Устройства вывода"),
            Exit => tr("Выход"),
            Profiles => tr("Профили"),
            Mixer => tr("Микшер"),
            ProfileCapture => tr("Новый профиль"),
            ProfileApply(index) | ProfileEdit(index) => {
                group_name = view.list.get(index).map(|profile| profile.name.as_str());
                if matches!(action, ProfileEdit(_)) { tr("Редактировать профиль") } else { tr("Включить профиль") }
            }
            MixerOutputs => tr("Выход Windows"),
            MixerMenuClose => tr("Закрыть"),
            MixerSaveQuery => tr("Название профиля"),
            MixerSaveConfirm => tr("Сохранить"),
            MixerSaveCancel => tr("Отмена"),
            EditorTab(crate::profile_ui::EditorTab::Sound) => tr("Звук"),
            EditorTab(crate::profile_ui::EditorTab::Apps) => tr("Приложения"),
            EditorTab(crate::profile_ui::EditorTab::Trigger) => tr("Автоматизация"),
            EditorMenuClose => tr("Закрыть"),
            MixerSwitchNext => tr("На следующее устройство"),
            MixerActiveOnly => tr("Активные"),
            MixerShowAll => tr("Все"),
            MixerQuery | ProfileQuery => tr("Поиск приложений…"),
            MixerSaveProfile => tr("Сохранить как профиль"),
            MixerRefresh | ProfileRefreshApps => tr("Обновить список"),
            AppToggleGroup(index) | AppOutput(index) | AppVolume(index) | AppMute(index) | AppForget(index) => {
                group_name = app(index);
                match action {
                    AppToggleGroup(_) if view.mixer_items.get(index).is_some_and(|row| row.expanded) => tr("Свернуть сеансы"),
                    AppToggleGroup(_) => tr("Развернуть сеансы"),
                    AppOutput(_) => tr("Выход приложения"),
                    AppVolume(_) => tr("Громкость"),
                    AppMute(_) => tr("Без звука"),
                    _ => tr("Убрать приложение"),
                }
            }
            AppOutputDefault => tr("Устройство Windows"),
            ProfileName => tr("Название"),
            KeepEditing => tr("Продолжить"),
            DiscardDraft => tr("Не сохранять"),
            ClearFilters => tr("Сбросить фильтры"),
            ProfileSave if !view.editing_existing => tr("Создать профиль"),
            ProfileSave => tr("Сохранить"),
            ProfileDelete if view.confirm_delete => tr("Удалить"),
            ProfileDelete => tr("Удалить профиль"),
            ProfileDeactivate => tr("Выключить профиль"),
            ProfilePrimary | ProfileOutput => tr("Основное устройство"),
            ProfileFallback => tr("Запасное устройство"),
            ProfileMuteFallback => tr("Отключать звук"),
            ProfileReconnect => tr("Вернуться к основному устройству"),
            ProfileMaster => tr("Общая громкость"),
            ProfileMasterMute => tr("Без звука"),
            ProfileFallbackLevel => tr("Громкость запасного устройства"),
            ProfileApps => tr("Приложения"),
            ProfileImportApps => tr("Добавить приложения"),
            ProfileAppPick(index) => view.choices.get(index).map_or(tr("Приложения"), |choice| choice.name()),
            ProfilePreview if view.preview_active => tr("Вернуть звук как было"),
            ProfilePreview => view.preview_label(),
            ProfileSafety => tr("При отключении"),
            ProfileLaunch => tr("Когда включать"),
            ProfileTrigger => tr("При запуске приложения"),
            ProfileTriggerClear => tr("Только вручную"),
            ProfileAppSource(true) => tr("Популярные"),
            ProfileAppSource(false) => tr("Запущенные"),
            ProfileBrowseExe => tr("Обзор…"),
            ProfileRequireOutput => tr("Нужно основное устройство"),
            ProfileAutoReturn => tr("Вернуть прежний звук"),
            ProfilePriority(step) if step > 0 => tr("Повысить приоритет"),
            ProfilePriority(_) => tr("Понизить приоритет"),
            ProfileCopyMixer => tr("Копировать из микшера"),
            ProfilePrimaryCap | ProfileFallbackCap => tr("Максимальная громкость"),
            Help(help) => help.text(),
        };
        let name = group_name.map_or_else(|| label.into(), |name| format!("{label} · {name}"));
        let checked = match action {
            Startup => self.form.as_ref().map(|form| form.startup),
            TrayHover => self.form.as_ref().map(|form| form.tray_hover),
            Device(index) if self.editing_devices => self.excluded.get(index).map(|excluded| !excluded),
            Mute | MixerMasterMute => self.volume.map(|volume| volume.muted),
            OtherDevices => Some(self.other_expanded),
            MixerActiveOnly => Some(view.mixer_active_only),
            MixerShowAll => Some(!view.mixer_active_only),
            Pin(index) => self.cycle.get(index).copied(),
            EditorTab(tab) => Some(view.editor_tab == tab),
            ProfileMasterMute => view.draft.map(|profile| profile.volume.muted),
            ProfileReconnect => view.draft.map(|profile| profile.reconnect),
            ProfileRequireOutput => view.draft.map(|profile| profile.automation.require_output),
            ProfileAutoReturn => view.draft.map(|profile| profile.automation.restore),
            AppMute(index) if view.page == Page::Mixer => view.mixer_items.get(index).map(|app| app.volume.muted),
            AppMute(index) => view.draft.and_then(|profile| profile.apps.get(index)).map(|app| app.volume.muted),
            _ => None,
        };
        if let Some(checked) = checked {
            return (name, None, ROLE_SYSTEM_CHECKBUTTON, if checked { STATE_SYSTEM_CHECKED } else { 0 });
        }
        if is_slider(action) {
            let level = if action == Volume { self.volume.map(|volume| volume.level) }
                else { self.profile_slider_level(action) };
            return (name, level.map(|level| format!("{level}%")), ROLE_SYSTEM_SLIDER, 0);
        }
        let value = match action {
            Shortcut => self.form.as_ref().map(|form| form.shortcut.labels().join(" + ")),
            MuteShortcut => self.form.as_ref().map(|form| form.mute_shortcut.labels().join(" + ")),
            ProfileShortcut => view.draft.and_then(|draft| draft.shortcut).map(|shortcut| shortcut.labels().join(" + ")),
            MixerQuery => Some(view.mixer_query.into()),
            MixerSaveQuery => Some(view.mixer_save_name.into()),
            ProfileQuery => Some(view.query.into()),
            ProfileName => view.draft.map(|profile| profile.name.clone()),
            MixerOutputs | AppOutput(_) => self.output_label(action).map(String::from),
            _ => None,
        };
        let selected = match action {
            Device(index) | QuickDevice(index) => self.devices.get(index).is_some_and(|device| device.selected),
            MixerOutputPick(index) => view.mixer_outputs.get(index).or_else(|| view.outputs.get(index))
                .is_some_and(|device| device.selected),
            Theme(index) => self.form.as_ref().is_some_and(|form| form.theme == crate::ui::MODES[index as usize]),
            Language(language) => self.form.as_ref().is_some_and(|form| form.language == language)
                || (self.form.is_none() && crate::locale::current() == language),
            ProfileApply(index) => view.selected == Some(index),
            AppOutputPick(index) => view.mixer_outputs.get(index).or_else(|| view.outputs.get(index))
                .is_some_and(|device| view.routing_current == Some(device.id.as_str())),
            AppOutputDefault => view.routing_current.is_none(),
            Tab(crate::shell::Tab::Output) => self.kind == WindowKind::Popup,
            Tab(crate::shell::Tab::Mixer) => self.kind == WindowKind::Profiles && view.page == Page::Mixer,
            Tab(crate::shell::Tab::Profiles) => self.kind == WindowKind::Profiles && view.page != Page::Mixer,
            _ => false,
        };
        let role = if matches!(action, MixerQuery | MixerSaveQuery | ProfileQuery | ProfileName) { ROLE_SYSTEM_TEXT } else { ROLE_SYSTEM_PUSHBUTTON };
        (name, value, role, if selected { STATE_SYSTEM_SELECTED } else { 0 })
    }
}
