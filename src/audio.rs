use alloc::{boxed::Box, format, string::String, vec, vec::Vec};
use core::{ffi::c_void, ptr::null_mut, sync::atomic::{AtomicU32, Ordering}};
use windows_sys::{core::GUID, Win32::{Foundation::{CloseHandle, HWND}, System::{
    Com::{CoCreateInstance, CoTaskMemFree},
    LibraryLoader::{GetModuleHandleW, GetProcAddress, LoadLibraryW},
    Threading::{OpenProcess, QueryFullProcessImageNameW, PROCESS_QUERY_LIMITED_INFORMATION}},
    UI::WindowsAndMessaging::PostMessageW}};
use crate::{locale::tr, profiles::AppLevel, settings, wide};

pub const WM_ENDPOINTS: u32 = 0x8031;
pub const WM_VOLUME: u32 = 0x8032;
const RENDER: i32 = 0;
const MULTIMEDIA: i32 = 1;
const CLSCTX_ALL: u32 = 23;
const NO_ENDPOINT: i32 = 0x80070490_u32 as i32;
const ENUMERATOR_CLASS: GUID = guid(0xBCDE0395_E52F_467C_8E3D_C4579291692E);
const ENUMERATOR_IID: GUID = guid(0xA95664D2_9614_4F35_A746_DE8DB63617E6);
const POLICY_CLASS: GUID = guid(0x870AF99C_171D_4F9E_AF0D_E63DF40C2BC9);
const POLICY_IID: GUID = guid(0xF8679F50_850A_41CF_9C72_430F290290C8);
const VOLUME_IID: GUID = guid(0x5CDF2C82_841E_4546_9722_0CF74078229A);
const SESSION_MANAGER_IID: GUID = guid(0x77AA99A0_1BD6_484F_8BC7_2C654C9A9B6F);
const SESSION_CONTROL_IID: GUID = guid(0xBFB7FF88_7239_4FC9_8FA2_07C950BE9C6D);
const SESSION_VOLUME_IID: GUID = guid(0x87CE5498_68D6_44E5_9215_6DA47EF883D8);
const METER_IID: GUID = guid(0xC02216F6_8C67_4B5B_9D00_D008E73E0064);
const POLICY_CONFIG_21H2: GUID = guid(0xAB3D4648_E242_459F_B02F_541C70306324);
const POLICY_CONFIG_DOWNLEVEL: GUID = guid(0x2A59116D_6C4F_45E0_A74F_707E3FEF9258);
const NOTIFY_IID: GUID = guid(0x7991EEC9_7E89_4D85_8390_6C703CEC60C0);
const VOLUME_NOTIFY_IID: GUID = guid(0x657804FA_D6AD_4496_8A60_352752AF4F89);
const IUNKNOWN: GUID = guid(0x00000000_0000_0000_C000_000000000046);
const OWN_VOLUME: GUID = guid(0x21E22B88_9DF1_4287_AE8B_49101C760735);
const NAME_PROPERTY: PropertyKey = PropertyKey { guid: guid(0xA45C254E_DF1C_4EFD_8020_67D146A850E0), id: 14 };

const fn guid(value: u128) -> GUID {
    GUID { data1: (value >> 96) as u32, data2: (value >> 80) as u16, data3: (value >> 64) as u16,
        data4: (value as u64).to_be_bytes() }
}
fn same(left: &GUID, right: &GUID) -> bool {
    left.data1 == right.data1 && left.data2 == right.data2 && left.data3 == right.data3 && left.data4 == right.data4
}
#[repr(C)]
struct PropertyKey { guid: GUID, id: u32 }
#[repr(C, align(8))]
struct Variant([u64; 3]);
#[link(name = "ole32")]
extern "system" { fn PropVariantClear(value: *mut Variant) -> i32; }

type Raw = *mut c_void;
type Result<T> = core::result::Result<T, i32>;
fn checked(hr: i32) -> Result<()> { if hr < 0 { Err(hr) } else { Ok(()) } }

// These slots correspond to the COM ABI including the three IUnknown methods.
macro_rules! call {
    ($obj:expr, $slot:expr, [$($arg_ty:ty),*] [$($arg:expr),*], $ret:ty) => {{
        let object = $obj;
        let vtable = *(object as *const *const *const ());
        let func: unsafe extern "system" fn(Raw, $($arg_ty),*) -> $ret =
            core::mem::transmute(*vtable.add($slot));
        func(object, $($arg),*)
    }};
}

#[path = "audio_monitor.rs"]
mod monitor;
pub use monitor::{SessionMonitor, Signal};

struct Com(Raw);
impl Com {
    fn create(class: &GUID, iid: &GUID) -> Result<Self> {
        let mut raw = null_mut();
        checked(unsafe { CoCreateInstance(class, null_mut(), CLSCTX_ALL, iid, &mut raw) })?;
        Self::from_raw(raw)
    }
    fn from_raw(raw: Raw) -> Result<Self> {
        if raw.is_null() { Err(0x80004003_u32 as i32) } else { Ok(Self(raw)) }
    }
    fn query(&self, iid: &GUID) -> Result<Self> {
        let mut raw = null_mut();
        checked(unsafe { call!(self.0, 0, [*const GUID, *mut Raw] [iid, &mut raw], i32) })?;
        Self::from_raw(raw)
    }
}
impl Drop for Com {
    fn drop(&mut self) { unsafe { call!(self.0, 2, [] [], u32); } }
}

#[derive(Clone, Debug)]
pub struct Device { pub id: String, pub name: String, pub selected: bool }
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Volume { pub level: i32, pub muted: bool }

pub(crate) struct PreviewOutput {
    defaults: [Option<String>; 2],
    target: String,
    state: (f32, bool),
}

pub struct Session {
    pub value: AppLevel,
    pub instance: String,
    pub pid: u32,
    pub exe_path: Option<String>,
    pub active: bool,
    pub peak: f32,
    placeholder: bool,
    control: Com,
    interface: Com,
    meter: Option<Com>,
}
impl Session {
    pub(crate) fn still_exists(&self) -> bool { session_state(&self.control) != Ok(2) }
    fn sample(&mut self) -> Result<bool> {
        let state = session_state(&self.control)?;
        if state == 2 { return Ok(false); }
        self.active = state == 1;
        self.value.volume = session_volume(&self.interface)?;
        self.read_peak();
        Ok(true)
    }
    pub fn read_peak(&mut self) {
        self.peak = if self.active {
            self.meter.as_ref().and_then(|meter| {
                let mut level = 0.0f32;
                (unsafe { call!(meter.0, 3, [*mut f32] [&mut level], i32) } >= 0)
                    .then(|| level.clamp(0.0, 1.0))
            }).unwrap_or(0.0)
        } else { 0.0 };
    }
    fn refresh_process_identity(&mut self) {
        if !self.active { return; }
        let Some(pid) = self.value.key.strip_prefix("pid:").and_then(|value| value.parse::<u32>().ok()) else { return; };
        let Some(path) = process_path(pid) else { return; };
        let file = path.rsplit('\\').next().unwrap_or(&path);
        if self.placeholder {
            self.value.name = readable_process_name(file);
            self.placeholder = false;
        }
        self.value.key = crate::app_picker::path_key(&path);
        self.exe_path = Some(path);
    }
    pub fn set(&self, level: Option<i32>, muted: Option<bool>) -> bool {
        let interface = self.interface.0;
        let mute = |value| checked(unsafe { call!(interface, 5, [i32, *const GUID] [i32::from(value), &OWN_VOLUME], i32) }).is_ok();
        if muted == Some(true) && !mute(true) { return false; }
        if let Some(level) = level {
            let scalar = level.clamp(0, 100) as f32 / 100.;
            if unsafe { call!(interface, 3, [f32, *const GUID] [scalar, &OWN_VOLUME], i32) } < 0 { return false; }
        }
        muted != Some(false) || mute(false)
    }
}

struct EndpointVolume { id: String, interface: Com, notify: Option<*mut Callback> }
impl Drop for EndpointVolume {
    fn drop(&mut self) {
        if let Some(notification) = self.notify.take() {
            unsafe {
                call!(self.interface.0, 4, [*mut Callback] [notification], i32);
                release(notification);
            }
        }
    }
}

#[derive(Default)]
pub struct Audio {
    enumerator: Option<Com>,
    volume: Option<EndpointVolume>,
    notification: Option<*mut Callback>,
    watching: Option<HWND>,
}

impl Audio {
    fn enumerator(&mut self) -> Result<Raw> {
        if self.enumerator.is_none() { self.enumerator = Some(Com::create(&ENUMERATOR_CLASS, &ENUMERATOR_IID)?); }
        Ok(self.enumerator.as_ref().unwrap().0)
    }

    fn default_device(&mut self, role: i32) -> Result<Com> {
        let enumerator = self.enumerator()?;
        let mut raw: Raw = null_mut();
        checked(unsafe { call!(enumerator, 4, [i32, i32, *mut Raw] [RENDER, role, &mut raw], i32) })?;
        Com::from_raw(raw)
    }
    pub fn default_id(&mut self, role: i32) -> Result<Option<String>> {
        match self.default_device(role) {
            Ok(device) => id(&device).map(Some),
            Err(NO_ENDPOINT) => Ok(None),
            Err(error) => Err(error),
        }
    }
    pub fn devices(&mut self) -> Result<Vec<Device>> {
        let enumerator = self.enumerator()?;
        let mut raw: Raw = null_mut();
        checked(unsafe { call!(enumerator, 3, [i32, u32, *mut Raw] [RENDER, 1, &mut raw], i32) })?;
        let collection = Com::from_raw(raw)?;
        let mut count = 0u32;
        checked(unsafe { call!(collection.0, 3, [*mut u32] [&mut count], i32) })?;
        let selected = self.default_id(MULTIMEDIA)?;
        let mut devices = Vec::with_capacity(count as usize);
        for index in 0..count {
            let mut raw: Raw = null_mut();
            if unsafe { call!(collection.0, 4, [u32, *mut Raw] [index, &mut raw], i32) } < 0 { continue }
            let Ok(device) = Com::from_raw(raw) else { continue };
            let Ok(id) = id(&device) else { continue };
            let name = friendly_name(&device).unwrap_or_else(|| tr("Устройство вывода").into());
            let active = selected.as_ref().is_some_and(|current| current.eq_ignore_ascii_case(&id));
            devices.push(Device { id, name, selected: active });
        }
        devices.sort_by_cached_key(|device| (device.name.to_lowercase(), device.id.to_ascii_lowercase()));
        Ok(devices)
    }
    pub fn select_output(&mut self, target: &str, remember_current: bool) -> Result<bool> {
        self.select_with_options(target, None, remember_current)
    }
    pub fn select_with_volume(&mut self, target: &str, volume: Option<Volume>) -> Result<bool> {
        self.select_with_options(target, volume, true)
    }
    pub(crate) fn preview_output(&mut self, target: Option<&str>, volume: Volume) -> Result<PreviewOutput> {
        let defaults = [self.default_id(0)?, self.default_id(MULTIMEDIA)?];
        let default = defaults[1].as_deref().ok_or(NO_ENDPOINT)?;
        let id = target.unwrap_or(default);
        let endpoint = activate_volume(&self.device_by_id(id)?)?;
        let state = (volume_scalar(endpoint.0)?, endpoint_muted(endpoint.0)?);
        let scalar = if target.is_some() { volume.level as f32 / 100. } else { state.0 };
        if let Err(error) = set_endpoint_state(endpoint.0, scalar, volume.muted, state) {
            restore_endpoint_state(endpoint.0, state);
            return Err(error);
        }
        let preview = PreviewOutput { target: id.into(), defaults, state };
        if target.is_some() {
            for (index, role) in [0, MULTIMEDIA].into_iter().enumerate() {
                if preview.defaults[index].as_deref().is_none_or(|old| old.eq_ignore_ascii_case(&preview.target)) { continue; }
                if let Err(error) = Self::set_default_role(&preview.target, role) {
                    self.end_preview(&preview);
                    return Err(error);
                }
            }
        }
        Ok(preview)
    }

    pub(crate) fn end_preview(&mut self, preview: &PreviewOutput) -> bool {
        let mut defaults_restored = true;
        for (index, role) in [0, MULTIMEDIA].into_iter().enumerate().rev() {
            let Some(old) = &preview.defaults[index] else { continue; };
            if old.eq_ignore_ascii_case(&preview.target) { continue; }
            defaults_restored &= match self.default_id(role) {
                Ok(Some(id)) if id.eq_ignore_ascii_case(&preview.target) => Self::set_default_role(old, role).is_ok(),
                Ok(_) => true,
                Err(_) => false,
            };
        }
        let state_restored = self.device_by_id(&preview.target).and_then(|device| activate_volume(&device))
            .and_then(|endpoint| {
                let current = (volume_scalar(endpoint.0)?, endpoint_muted(endpoint.0)?);
                set_endpoint_state(endpoint.0, preview.state.0, preview.state.1, current)
            }).is_ok();
        defaults_restored && state_restored
    }

    fn set_default_role(target: &str, role: i32) -> Result<()> {
        let policy = Com::create(&POLICY_CLASS, &POLICY_IID)?;
        checked(unsafe { call!(policy.0, 13, [*const u16, i32] [wide(target).as_ptr(), role], i32) })
    }
    fn select_with_options(&mut self, target: &str, volume: Option<Volume>, remember_current: bool) -> Result<bool> {
        let roles = [0, MULTIMEDIA];
        let previous = [self.default_id(0)?, self.default_id(MULTIMEDIA)?];
        let policy = Com::create(&POLICY_CLASS, &POLICY_IID)?;
        let encoded = wide(target);
        if remember_current {
            if let (Some(current), Ok(endpoint)) = (&previous[1], self.endpoint_volume()) {
                if self.volume.as_ref().is_some_and(|volume| volume.id.eq_ignore_ascii_case(current)) {
                    if let Ok(scalar) = volume_scalar(endpoint) { settings::remember_volume(current, scalar); }
                }
            }
        }
        let saved = volume.map(|volume| volume.level.clamp(0,100) as f32 / 100.)
            .or_else(|| settings::device_volume(target));
        let prepared = if let Some(saved) = saved {
            let device = self.device_by_id(target)?;
            let endpoint = activate_volume(&device)?;
            let original = (volume_scalar(endpoint.0)?, endpoint_muted(endpoint.0)?);
            let mute = volume.map_or(original.1,|volume| volume.muted);
            let change = set_endpoint_state(endpoint.0, saved, mute, original);
            if let Err(error) = change {
                restore_endpoint_state(endpoint.0, original);
                return Err(error);
            }
            Some((endpoint,original))
        } else { None };
        let mut changed = 0u8;
        let selected = (|| {
            for (index, role) in roles.into_iter().enumerate() {
                if previous[index].as_ref().is_some_and(|old| old.eq_ignore_ascii_case(target)) { continue; }
                checked(unsafe { call!(policy.0, 13, [*const u16, i32] [encoded.as_ptr(), role], i32) })?;
                changed |= 1 << index;
            }
            Ok(self.default_id(MULTIMEDIA)?.is_some_and(|id| id.eq_ignore_ascii_case(target)))
        })();
        if selected != Ok(true) {
            for (index, role) in roles.into_iter().enumerate().rev() {
                if changed & (1 << index) == 0 { continue; }
                if let Some(old) = &previous[index] {
                    unsafe { call!(policy.0, 13, [*const u16, i32] [wide(old).as_ptr(), role], i32); }
                }
            }
            if let Some((endpoint,original)) = prepared { restore_endpoint_state(endpoint.0,original); }
        }
        selected
    }
    fn device_by_id(&mut self, id: &str) -> Result<Com> {
        let enumerator = self.enumerator()?;
        let mut raw = null_mut();
        checked(unsafe { call!(enumerator, 5, [*const u16, *mut Raw] [wide(id).as_ptr(), &mut raw], i32) })?;
        Com::from_raw(raw)
    }

    pub fn sessions(&mut self, output: Option<&str>) -> Result<Vec<Session>> {
        let device = match output {
            Some(id) => self.device_by_id(id)?,
            None => self.default_device(MULTIMEDIA)?,
        };
        let manager = activate(&device, &SESSION_MANAGER_IID)?;
        let mut raw = null_mut();
        checked(unsafe { call!(manager.0, 5, [*mut Raw] [&mut raw], i32) })?;
        let sessions = Com::from_raw(raw)?;
        let mut count = 0i32;
        checked(unsafe { call!(sessions.0, 3, [*mut i32] [&mut count], i32) })?;
        let mut result = Vec::new();
        for index in 0..count {
            let mut raw = null_mut();
            if unsafe { call!(sessions.0, 4, [i32, *mut Raw] [index, &mut raw], i32) } < 0 { continue; }
            if let Ok(control) = Com::from_raw(raw) {
                if let Some(session) = read_session(control) { result.push(session); }
            }
        }
        Ok(result)
    }
    pub fn watch(&mut self, hwnd: HWND) {
        self.stop();
        self.watching = Some(hwnd);
        if let Ok(enumerator) = self.enumerator() {
            let notify = Callback::new(hwnd, false);
            if unsafe { call!(enumerator, 6, [*mut Callback] [notify], i32) } >= 0 {
                self.notification = Some(notify);
            } else { unsafe { release(notify); } }
        }
    }
    pub fn stop(&mut self) {
        self.watching = None;
        self.volume = None;
        if let Some(notify) = self.notification.take() {
            unsafe {
                if let Some(owner) = &self.enumerator { call!(owner.0, 7, [*mut Callback] [notify], i32); }
                release(notify);
            }
        }
    }
    fn endpoint_volume(&mut self) -> Result<Raw> {
        let device = self.default_device(MULTIMEDIA)?;
        let id = id(&device)?;
        if let Some(volume) = &self.volume {
            if volume.id.eq_ignore_ascii_case(&id) { return Ok(volume.interface.0) }
        }
        self.volume = None;
        let interface = activate_volume(&device)?;
        let raw = interface.0;
        let notify = self.watching.and_then(|hwnd| {
            let callback = Callback::new(hwnd, true);
            if unsafe { call!(interface.0, 3, [*mut Callback] [callback], i32) } >= 0 { Some(callback) }
            else { unsafe { release(callback); } None }
        });
        self.volume = Some(EndpointVolume { id, interface, notify });
        Ok(raw)
    }
    pub fn volume(&mut self) -> Result<Volume> {
        let endpoint = self.endpoint_volume()?;
        let result = (|| {
            let scalar = volume_scalar(endpoint)?;
            let mut muted = 0i32;
            checked(unsafe { call!(endpoint, 15, [*mut i32] [&mut muted], i32) })?;
            Ok(Volume { level: (scalar * 100. + 0.5).clamp(0., 100.) as i32, muted: muted != 0 })
        })();
        if result.is_err() { self.volume = None; }
        result
    }
    pub fn volume_at(&mut self, id: &str) -> Result<Volume> {
        let device = self.device_by_id(id)?;
        let endpoint = activate_volume(&device)?;
        Ok(Volume {
            level: (volume_scalar(endpoint.0)? * 100. + 0.5).clamp(0.,100.) as i32,
            muted: endpoint_muted(endpoint.0)?,
        })
    }

    pub fn set_volume(&mut self, level: i32) -> Result<()> {
        let endpoint = self.endpoint_volume()?;
        let scalar = level.clamp(0,100) as f32 / 100.;
        let result = set_scalar(endpoint, scalar);
        if result.is_ok() {
            if let Some(volume) = &self.volume {
                settings::remember_volume(&volume.id, volume_scalar(endpoint).unwrap_or(scalar));
            }
        } else { self.volume = None; }
        result
    }
    pub fn toggle_mute(&mut self) -> Result<()> {
        let endpoint = self.endpoint_volume()?;
        let result = (|| {
            let mut muted = 0;
            checked(unsafe { call!(endpoint, 15, [*mut i32] [&mut muted], i32) })?;
            set_mute(endpoint, muted == 0)
        })();
        if result.is_err() { self.volume = None; }
        result
    }
    pub fn mute_output(&mut self) -> Result<()> {
        let endpoint = self.endpoint_volume()?;
        let result = set_mute(endpoint, true);
        if result.is_err() { self.volume = None; }
        result
    }
}
impl Drop for Audio { fn drop(&mut self) { self.stop(); } }

fn activate_volume(device: &Com) -> Result<Com> {
    activate(device, &VOLUME_IID)
}
fn activate(device: &Com, iid: &GUID) -> Result<Com> {
    let mut raw = null_mut();
    checked(unsafe { call!(device.0, 3, [*const GUID, u32, Raw, *mut Raw]
        [iid, CLSCTX_ALL, null_mut(), &mut raw], i32) })?;
    Com::from_raw(raw)
}

fn volume_scalar(endpoint: Raw) -> Result<f32> {
    let mut scalar = 0.0;
    checked(unsafe { call!(endpoint, 9, [*mut f32] [&mut scalar], i32) })?;
    Ok(scalar)
}

fn endpoint_muted(endpoint: Raw) -> Result<bool> {
    let mut muted = 0i32;
    checked(unsafe { call!(endpoint, 15, [*mut i32] [&mut muted], i32) })?;
    Ok(muted != 0)
}

fn set_endpoint_state(endpoint: Raw, scalar: f32, muted: bool, previous: (f32,bool)) -> Result<()> {
    if muted && !previous.1 { set_mute(endpoint,true)?; }
    if scalar != previous.0 { set_scalar(endpoint,scalar)?; }
    if !muted && previous.1 { set_mute(endpoint,false)?; }
    Ok(())
}

fn restore_endpoint_state(endpoint: Raw, previous: (f32,bool)) {
    if let (Ok(scalar),Ok(muted)) = (volume_scalar(endpoint),endpoint_muted(endpoint)) {
        let _ = set_endpoint_state(endpoint,previous.0,previous.1,(scalar,muted));
    }
}

fn set_scalar(endpoint: Raw, scalar: f32) -> Result<()> {
    checked(unsafe { call!(endpoint, 7, [f32, *const GUID] [scalar, &OWN_VOLUME], i32) })
}
fn set_mute(endpoint: Raw, muted: bool) -> Result<()> {
    checked(unsafe { call!(endpoint, 14, [i32, *const GUID] [i32::from(muted), &OWN_VOLUME], i32) })
}

fn read_session(control: Com) -> Option<Session> {
    let state = session_state(&control).ok()?;
    if state == 2 { return None; }
    let control2 = control.query(&SESSION_CONTROL_IID).ok()?;
    let system = unsafe { call!(control2.0, 15, [] [], i32) } == 0;
    let instance = session_text(&control2,13)?;
    read_session_identity(control,control2,state,system,instance)
}

fn read_session_identity(control: Com, control2: Com, state: i32, system: bool, instance: String) -> Option<Session> {
    let (pid, exe_path, key, name, placeholder) = if system {
        (0, None, "system".into(), tr("Системные звуки").into(), false)
    } else {
        let mut pid = 0u32;
        unsafe { call!(control2.0,14,[*mut u32] [&mut pid],i32); }
        let custom = session_text(&control,4).filter(|name| !name.trim().is_empty() && !name.starts_with('@'));
        if let Some(path) = process_path(pid) {
            let file = path.rsplit('\\').next().unwrap_or(&path);
            let name = custom.unwrap_or_else(|| readable_process_name(file));
            (pid, Some(path.clone()), crate::app_picker::path_key(&path), name, false)
        } else {
            let placeholder = custom.is_none();
            let name = custom.unwrap_or_else(|| format!("{} · {pid}",tr("Приложение")));
            (pid, None, format!("pid:{pid}"), name, placeholder)
        }
    };
    let interface = control.query(&SESSION_VOLUME_IID).ok()?;
    let volume = session_volume(&interface).ok()?;
    let meter = control.query(&METER_IID).ok();
    let mut session = Session {
        value: AppLevel { key, name, volume }, instance, pid, exe_path,
        active: state == 1, peak: 0.0, placeholder, control, interface, meter,
    };
    session.read_peak();
    Some(session)
}

fn session_state(control: &Com) -> Result<i32> {
    let mut state = 0i32;
    checked(unsafe { call!(control.0,3,[*mut i32] [&mut state],i32) })?;
    Ok(state)
}

fn session_text(control: &Com, slot: usize) -> Option<String> {
    let mut pointer = null_mut();
    checked(unsafe { call!(control.0,slot,[*mut *mut u16] [&mut pointer],i32) }).ok()?;
    unsafe {
        let value = decode(pointer);
        CoTaskMemFree(pointer.cast());
        value
    }
}

fn session_volume(interface: &Com) -> Result<Volume> {
    let mut level = 0f32;
    let mut muted = 0i32;
    checked(unsafe { call!(interface.0, 4, [*mut f32] [&mut level], i32) })?;
    checked(unsafe { call!(interface.0, 6, [*mut i32] [&mut muted], i32) })?;
    Ok(Volume { level: (level * 100. + 0.5).clamp(0.,100.) as i32, muted: muted != 0 })
}

pub(crate) fn readable_process_name(file: &str) -> String {
    let name = file.get(..file.len().saturating_sub(4)).filter(|_| {
        file.as_bytes().get(file.len().saturating_sub(4)..).is_some_and(|ext| ext.eq_ignore_ascii_case(b".exe"))
    }).unwrap_or(file);
    match name.to_ascii_lowercase().as_str() {
        "chrome" => "Google Chrome".into(),
        "msedge" => "Microsoft Edge".into(),
        "steam" => "Steam".into(),
        "firefox" => "Firefox".into(),
        _ => name.into(),
    }
}

pub(crate) fn process_path(pid: u32) -> Option<String> {
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if process.is_null() { return None; }
        let mut path = [0u16; 512];
        let mut length = path.len() as u32;
        let result = QueryFullProcessImageNameW(process, 0, path.as_mut_ptr(), &mut length);
        let value = if result != 0 {
            Some(String::from_utf16_lossy(&path[..length as usize]))
        } else if windows_sys::Win32::Foundation::GetLastError() == 122 {
            let mut long = vec![0u16; 32768];
            length = long.len() as u32;
            (QueryFullProcessImageNameW(process,0,long.as_mut_ptr(),&mut length) != 0)
                .then(|| String::from_utf16_lossy(&long[..length as usize]))
        } else { None };
        CloseHandle(process);
        value
    }
}

unsafe fn decode(pointer: *const u16) -> Option<String> {
    if pointer.is_null() { return None }
    let mut length = 0;
    while *pointer.add(length) != 0 { length += 1; }
    Some(String::from_utf16_lossy(core::slice::from_raw_parts(pointer, length)))
}
fn id(device: &Com) -> Result<String> {
    let mut pointer: *mut u16 = null_mut();
    checked(unsafe { call!(device.0, 5, [*mut *mut u16] [&mut pointer], i32) })?;
    unsafe {
        let decoded = decode(pointer);
        CoTaskMemFree(pointer.cast());
        decoded.ok_or(0x80004003_u32 as i32)
    }
}
fn friendly_name(device: &Com) -> Option<String> {
    let mut raw: Raw = null_mut();
    checked(unsafe { call!(device.0, 4, [u32, *mut Raw] [0, &mut raw], i32) }).ok()?;
    let properties = Com::from_raw(raw).ok()?;
    let mut variant = Variant([0; 3]);
    let result = unsafe { call!(properties.0, 5, [*const PropertyKey, *mut Variant] [&NAME_PROPERTY, &mut variant], i32) };
    unsafe {
        let text = if result >= 0 && matches!(variant.0[0] as u16, 31 | 8) { decode(variant.0[1] as *const u16) } else { None };
        PropVariantClear(&mut variant);
        text
    }
}

#[repr(C)]
struct Callback { vtable: *const (), refs: AtomicU32, hwnd: HWND, volume: bool }
impl Callback {
    fn new(hwnd: HWND, volume: bool) -> *mut Self {
        let vtable = if volume { (&VOLUME_CALLBACK as *const VolumeVtable).cast() }
            else { (&DEVICE_CALLBACK as *const DeviceVtable).cast() };
        Box::into_raw(Box::new(Self { vtable, refs: AtomicU32::new(1), hwnd, volume }))
    }
}
#[repr(C)]
struct UnknownVtable {
    query: unsafe extern "system" fn(*mut Callback, *const GUID, *mut Raw) -> i32,
    add: unsafe extern "system" fn(*mut Callback) -> u32,
    release: unsafe extern "system" fn(*mut Callback) -> u32,
}
#[repr(C)]
struct DeviceVtable {
    unknown: UnknownVtable,
    state: unsafe extern "system" fn(*mut Callback, *const u16, u32) -> i32,
    added: unsafe extern "system" fn(*mut Callback, *const u16) -> i32,
    removed: unsafe extern "system" fn(*mut Callback, *const u16) -> i32,
    default: unsafe extern "system" fn(*mut Callback, i32, i32, *const u16) -> i32,
    property: unsafe extern "system" fn(*mut Callback, *const u16, PropertyKey) -> i32,
}
#[repr(C)]
struct VolumeNotify {
    event_context: GUID,
    muted: i32,
    master_volume: f32,
    channels: u32,
    channel_volumes: [f32; 1],
}
#[repr(C)]
struct VolumeVtable { unknown: UnknownVtable, notify: unsafe extern "system" fn(*mut Callback, *const VolumeNotify) -> i32 }
const UNKNOWN: UnknownVtable = UnknownVtable { query, add, release };
static DEVICE_CALLBACK: DeviceVtable = DeviceVtable { unknown: UNKNOWN, state, added: changed, removed: changed,
    default: default_changed, property };
static VOLUME_CALLBACK: VolumeVtable = VolumeVtable { unknown: UNKNOWN, notify: volume_changed };
unsafe extern "system" fn query(this: *mut Callback, iid: *const GUID, out: *mut Raw) -> i32 {
    if out.is_null() || iid.is_null() { return 0x80004003_u32 as i32; }
    let supported = if (*this).volume { &VOLUME_NOTIFY_IID } else { &NOTIFY_IID };
    if same(&*iid, &IUNKNOWN) || same(&*iid, supported) {
        *out = this.cast(); add(this); 0
    } else { *out = null_mut(); 0x80004002_u32 as i32 }
}
unsafe extern "system" fn add(this: *mut Callback) -> u32 { (*this).refs.fetch_add(1, Ordering::Relaxed) + 1 }
unsafe extern "system" fn release(this: *mut Callback) -> u32 {
    let count = (*this).refs.fetch_sub(1, Ordering::AcqRel) - 1;
    if count == 0 { drop(Box::from_raw(this)); }
    count
}
unsafe extern "system" fn changed(this: *mut Callback, _: *const u16) -> i32 { PostMessageW((*this).hwnd, WM_ENDPOINTS, 0, 0); 0 }
unsafe extern "system" fn state(this: *mut Callback, id: *const u16, _: u32) -> i32 { changed(this, id) }
unsafe extern "system" fn default_changed(this: *mut Callback, flow: i32, role: i32, id: *const u16) -> i32 {
    if flow == RENDER && role == MULTIMEDIA { changed(this, id); } 0
}
unsafe extern "system" fn property(this: *mut Callback, id: *const u16, property: PropertyKey) -> i32 {
    if property.id == NAME_PROPERTY.id && same(&property.guid, &NAME_PROPERTY.guid) { changed(this, id); } 0
}
unsafe extern "system" fn volume_changed(this: *mut Callback, data: *const VolumeNotify) -> i32 {
    if !data.is_null() && !same(&(*data).event_context, &OWN_VOLUME) { PostMessageW((*this).hwnd, WM_VOLUME, 0, 0); } 0
}

type FnRoGetActivationFactory = unsafe extern "system" fn(*mut c_void, *const GUID, *mut Raw) -> i32;
type FnWindowsCreateString = unsafe extern "system" fn(*const u16, u32, *mut *mut c_void) -> i32;
type FnWindowsDeleteString = unsafe extern "system" fn(*mut c_void) -> i32;
type FnWindowsGetStringRawBuffer = unsafe extern "system" fn(*mut c_void, *mut u32) -> *const u16;

pub struct PolicyRouter {
    factory: Com,
    create_string: FnWindowsCreateString,
    delete_string: FnWindowsDeleteString,
    get_buffer: FnWindowsGetStringRawBuffer,
}
#[derive(Clone, Copy)]
pub enum RouteResult { Applied, Failed, Incomplete }

impl PolicyRouter {
    pub fn open() -> Option<Self> {
        unsafe {
            let name = wide("combase.dll");
            let mut module = GetModuleHandleW(name.as_ptr());
            if module.is_null() { module = LoadLibraryW(name.as_ptr()); }
            if module.is_null() { return None; }
            let get_factory: FnRoGetActivationFactory = core::mem::transmute(
                GetProcAddress(module, b"RoGetActivationFactory\0".as_ptr())?);
            let create_string: FnWindowsCreateString = core::mem::transmute(
                GetProcAddress(module, b"WindowsCreateString\0".as_ptr())?);
            let delete_string: FnWindowsDeleteString = core::mem::transmute(
                GetProcAddress(module, b"WindowsDeleteString\0".as_ptr())?);
            let get_buffer: FnWindowsGetStringRawBuffer = core::mem::transmute(
                GetProcAddress(module, b"WindowsGetStringRawBuffer\0".as_ptr())?);
            let class_name = wide("Windows.Media.Internal.AudioPolicyConfig");
            let mut class_id = null_mut();
            if create_string(class_name.as_ptr(), (class_name.len() - 1) as u32, &mut class_id) < 0 {
                return None;
            }
            let mut raw = null_mut();
            let mut hr = get_factory(class_id, &POLICY_CONFIG_21H2, &mut raw);
            if hr < 0 || raw.is_null() {
                raw = null_mut();
                hr = get_factory(class_id, &POLICY_CONFIG_DOWNLEVEL, &mut raw);
            }
            delete_string(class_id);
            if hr < 0 { return None; }
            let factory = Com::from_raw(raw).ok()?;
            Some(Self { factory, create_string, delete_string, get_buffer })
        }
    }

    pub fn app_output(&self, pid: u32) -> Option<String> {
        self.app_output_for_role(pid, MULTIMEDIA).ok().flatten()
    }

    fn app_output_for_role(&self, pid: u32, role: i32) -> Result<Option<String>> {
        if pid == 0 { return Err(NO_ENDPOINT); }
        let mut hstr = null_mut();
        let hr = unsafe {
            call!(self.factory.0, 26, [u32, i32, i32, *mut *mut c_void] [pid, RENDER, role, &mut hstr], i32)
        };
        if hr == NO_ENDPOINT { return Ok(None); }
        checked(hr)?;
        if hstr.is_null() { return Ok(None); }
        let mut len = 0u32;
        let ptr = unsafe { (self.get_buffer)(hstr, &mut len) };
        let text = if !ptr.is_null() && len > 0 {
            Some(String::from_utf16_lossy(unsafe { core::slice::from_raw_parts(ptr, len as usize) }))
        } else { None };
        unsafe { (self.delete_string)(hstr); }
        let Some(raw) = text else { return Ok(None); };
        let trimmed = raw.strip_prefix(r"\\?\SWD#MMDEVAPI#").unwrap_or(&raw);
        let cleaned = trimmed.strip_suffix("#{e6327cad-dcec-4949-ae8a-991e976a79d2}")
            .or_else(|| trimmed.strip_suffix("#{E6327CAD-DCEC-4949-AE8A-991E976A79D2}"))
            .unwrap_or(trimmed);
        Ok((!cleaned.is_empty()).then(|| cleaned.into()))
    }

    pub fn set_app_output(&self, pids: &[u32], output: Option<&str>) -> RouteResult {
        let mut previous = Vec::new();
        for &pid in pids {
            for role in [MULTIMEDIA, 0] {
                let Ok(current) = self.app_output_for_role(pid, role) else { return RouteResult::Failed; };
                if !same_route(current.as_deref(), output) { previous.push((pid, role, current)); }
            }
        }
        for (index, (pid, role, _)) in previous.iter().enumerate() {
            if self.write_app_output(*pid, *role, output) && self.has_app_output(*pid, *role, output) {
                continue;
            }
            let mut restored = true;
            for (pid, role, old) in previous[..=index].iter().rev() {
                if !self.has_app_output(*pid, *role, old.as_deref()) {
                    restored &= self.write_app_output(*pid, *role, old.as_deref())
                        && self.has_app_output(*pid, *role, old.as_deref());
                }
            }
            return if restored { RouteResult::Failed } else { RouteResult::Incomplete };
        }
        RouteResult::Applied
    }

    fn has_app_output(&self, pid: u32, role: i32, expected: Option<&str>) -> bool {
        self.app_output_for_role(pid, role).is_ok_and(|current| same_route(current.as_deref(), expected))
    }

    fn write_app_output(&self, pid: u32, role: i32, device_id: Option<&str>) -> bool {
        let mut hstr = null_mut();
        if let Some(id) = device_id {
            let full = wide(&format!(r"\\?\SWD#MMDEVAPI#{id}#{{e6327cad-dcec-4949-ae8a-991e976a79d2}}"));
            if unsafe { (self.create_string)(full.as_ptr(), (full.len() - 1) as u32, &mut hstr) } < 0 {
                return false;
            }
        }
        let ok = unsafe { call!(self.factory.0, 25, [u32, i32, i32, *mut c_void] [pid, RENDER, role, hstr], i32) >= 0 };
        if !hstr.is_null() { unsafe { (self.delete_string)(hstr); } }
        ok
    }
}

fn same_route(left: Option<&str>, right: Option<&str>) -> bool {
    match (left, right) {
        (Some(left), Some(right)) => left.eq_ignore_ascii_case(right),
        (None, None) => true,
        _ => false,
    }
}
