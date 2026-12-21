use alloc::{format, string::{String, ToString}, vec::Vec};
use core::ptr::null_mut;
use windows_sys::Win32::System::Registry::*;
use crate::{locale::Language, runtime, wide};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Mode { System, Light, Dark }

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Shortcut { pub key: u32, pub mods: u32 }

#[derive(Clone, Copy)]
pub struct Settings {
    pub shortcut: Shortcut,
    pub mute_shortcut: Shortcut,
    pub theme: Mode,
    pub language: Language,
    pub tray_hover: bool,
}

const CONTROL: i32 = 0x20000;
const ALT: i32 = 0x40000;
const SHIFT: i32 = 0x10000;
const PERSONALIZE: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize";
const RUN: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
const ENTRY: &str = "SoftAudioSwitch";
const DEVICES: &str = "Software\\SoftAudioSwitch\\Devices";

fn read_device_value(kind: &str, id: &str) -> Option<u32> {
    let mut value = 0u32;
    let mut bytes = 4u32;
    let name = wide(&format!("{kind}:{id}"));
    let status = unsafe { RegGetValueW(HKEY_CURRENT_USER, wide(DEVICES).as_ptr(), name.as_ptr(),
        RRF_RT_REG_DWORD, null_mut(), (&mut value as *mut u32).cast(), &mut bytes) };
    (status == 0).then_some(value)
}

fn write_device_value(kind: &str, id: &str, value: u32) -> bool {
    let name = wide(&format!("{kind}:{id}"));
    unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, wide(DEVICES).as_ptr(), name.as_ptr(),
        REG_DWORD, (&value as *const u32).cast(), 4) == 0 }
}

pub fn set_device_hidden(id: &str, hidden: bool) -> bool {
    write_device_value("Hidden", id, u32::from(hidden))
}

pub fn device_cycle(id: &str) -> bool {
    read_device_value("Cycle", id).map_or_else(|| read_device_value("Hidden", id) != Some(1),
        |value| value != 0)
}

pub fn set_device_cycle(id: &str, enabled: bool) -> bool {
    write_device_value("Cycle", id, u32::from(enabled))
}

pub fn device_volume(id: &str) -> Option<f32> {
    read_device_value("Volume", id).map(f32::from_bits).filter(|value| (0.0..=1.0).contains(value))
}

pub fn remember_volume(id: &str, scalar: f32) {
    if (0.0..=1.0).contains(&scalar) && device_volume(id) != Some(scalar) {
        write_device_value("Volume", id, scalar.to_bits());
    }
}

fn json_int(text: &str, name: &str) -> Option<i32> {
    let bytes = text.as_bytes();
    let mut i = 0usize;
    let mut depth = 0usize;
    let read_string = |pos: &mut usize| -> Option<&str> {
        if bytes.get(*pos) != Some(&b'"') { return None; }
        *pos += 1;
        let start = *pos;
        while *pos < bytes.len() {
            if bytes[*pos] == b'\\' { *pos += 2; continue; }
            if bytes[*pos] == b'"' {
                let end = *pos;
                *pos += 1;
                return core::str::from_utf8(&bytes[start..end]).ok();
            }
            *pos += 1;
        }
        None
    };
    while i < bytes.len() {
        match bytes[i] {
            b'"' => {
                let key = read_string(&mut i)?;
                let mut rest = i;
                while rest < bytes.len() && bytes[rest].is_ascii_whitespace() { rest += 1; }
                if depth == 1 && bytes.get(rest) == Some(&b':') && key == name {
                    rest += 1;
                    while rest < bytes.len() && bytes[rest].is_ascii_whitespace() { rest += 1; }
                    let start = rest;
                    if bytes.get(rest) == Some(&b'-') { rest += 1; }
                    while rest < bytes.len() && bytes[rest].is_ascii_digit() { rest += 1; }
                    if matches!(bytes.get(rest), None | Some(b',' | b'}')) || bytes.get(rest).is_some_and(u8::is_ascii_whitespace) {
                        return core::str::from_utf8(&bytes[start..rest]).ok()?.parse().ok();
                    }
                    return None;
                }
            }
            b'{' | b'[' => { depth += 1; i += 1; }
            b'}' | b']' => { depth = depth.saturating_sub(1); i += 1; }
            _ => i += 1,
        }
    }
    None
}

impl Settings {
    pub fn load() -> Self {
        let mut settings = Self { shortcut: Shortcut { key: 0x78, mods: 3 },
            mute_shortcut: Shortcut { key: 0x4D, mods: 3 },
            theme: Mode::System, language: Language::System, tray_hover: true };
        let Some(text) = runtime::read_settings() else { return settings };
        let read = |name: &str| json_int(&text, name);
        if let (Some(key @ 1..=254), Some(mods)) = (read("HotkeyKey"), read("HotkeyModifiers")) {
            if mods & !(CONTROL | ALT | SHIFT) == 0 {
                settings.shortcut = Shortcut { key: key as u32, mods:
                    u32::from(mods & ALT != 0) | (u32::from(mods & CONTROL != 0) << 1) | (u32::from(mods & SHIFT != 0) << 2) };
            }
        }
        if let (Some(key @ 1..=254), Some(mods)) = (read("MuteHotkeyKey"), read("MuteHotkeyModifiers")) {
            if mods & !(CONTROL | ALT | SHIFT) == 0 {
                settings.mute_shortcut = Shortcut { key: key as u32, mods:
                    u32::from(mods & ALT != 0) | (u32::from(mods & CONTROL != 0) << 1) | (u32::from(mods & SHIFT != 0) << 2) };
            }
        }
        settings.theme = match read("ThemeMode") { Some(1) => Mode::Light, Some(2) => Mode::Dark, _ => Mode::System };
        settings.tray_hover = read("TrayHover") != Some(0);
        settings.language = match read("LanguageMode") {
            Some(1) => Language::Russian, Some(2) => Language::English, _ => Language::System,
        };
        settings
    }

    pub fn save(self) -> bool {
        let mods = (if self.shortcut.mods & 1 != 0 { ALT } else { 0 })
            | (if self.shortcut.mods & 2 != 0 { CONTROL } else { 0 })
            | (if self.shortcut.mods & 4 != 0 { SHIFT } else { 0 });
        let mute_mods = (if self.mute_shortcut.mods & 1 != 0 { ALT } else { 0 })
            | (if self.mute_shortcut.mods & 2 != 0 { CONTROL } else { 0 })
            | (if self.mute_shortcut.mods & 4 != 0 { SHIFT } else { 0 });
        runtime::write_settings(&format!(
            "{{\n  \"HotkeyKey\": {},\n  \"HotkeyModifiers\": {},\n  \"MuteHotkeyKey\": {},\n  \"MuteHotkeyModifiers\": {},\n  \"ThemeMode\": {},\n  \"LanguageMode\": {},\n  \"TrayHover\": {}\n}}",
            self.shortcut.key, mods, self.mute_shortcut.key, mute_mods, self.theme as u8, self.language as u8,
            u8::from(self.tray_hover)))
    }
}

impl Shortcut {
    pub fn labels(self) -> Vec<String> {
        let mut labels = Vec::with_capacity(4);
        if self.mods & 2 != 0 { labels.push("Ctrl".into()); }
        if self.mods & 1 != 0 { labels.push("Alt".into()); }
        if self.mods & 4 != 0 { labels.push("Shift".into()); }
        let key = match self.key {
            0x70..=0x87 => format!("F{}", self.key - 0x6F),
            0x30..=0x39 | 0x41..=0x5A => char::from_u32(self.key).unwrap().to_string(),
            vk => {
                use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetKeyNameTextW, MapVirtualKeyW};
                let mut name = [0u16; 64];
                let scan = unsafe { MapVirtualKeyW(vk, 4) };
                let code = ((scan & 0xff) << 16) | (u32::from(scan & 0xff00 != 0) << 24);
                let count = unsafe { GetKeyNameTextW(code as i32, name.as_mut_ptr(), name.len() as i32) };
                if count > 0 { String::from_utf16_lossy(&name[..count as usize]) } else { format!("VK {vk}") }
            }
        };
        labels.push(key);
        labels
    }
}

fn read_preference(value: &str) -> Option<bool> {
    let mut data = 0u32;
    let mut bytes = 4u32;
    let status = unsafe { RegGetValueW(HKEY_CURRENT_USER, wide(PERSONALIZE).as_ptr(), wide(value).as_ptr(),
        RRF_RT_REG_DWORD, null_mut(), (&mut data as *mut u32).cast(), &mut bytes) };
    (status == 0).then_some(data != 0)
}
pub fn dark(mode: Mode) -> bool {
    match mode { Mode::System => read_preference("AppsUseLightTheme") == Some(false),
        Mode::Light => false, Mode::Dark => true }
}
pub fn taskbar_dark() -> bool { read_preference("SystemUsesLightTheme") != Some(true) }

pub fn startup_value() -> Option<String> {
    let mut buffer = [0u16; 8192];
    let mut bytes = (buffer.len() * 2) as u32;
    let status = unsafe { RegGetValueW(HKEY_CURRENT_USER, wide(RUN).as_ptr(), wide(ENTRY).as_ptr(),
        RRF_RT_REG_SZ, null_mut(), buffer.as_mut_ptr().cast(), &mut bytes) };
    if status != 0 { return None; }
    let length = buffer.iter().position(|&c| c == 0).unwrap_or(buffer.len());
    Some(String::from_utf16_lossy(&buffer[..length]))
}

pub fn launched_on_startup() -> bool {
    runtime::executable_path().zip(startup_value()).is_some_and(|(exe, value)|
        value.trim().trim_matches('"').eq_ignore_ascii_case(&exe))
}

pub fn set_startup_value(value: Option<&str>) -> bool {
    let branch = wide(RUN);
    let entry = wide(ENTRY);
    unsafe {
        match value {
            Some(command) => {
                let chars = wide(command);
                RegSetKeyValueW(HKEY_CURRENT_USER, branch.as_ptr(), entry.as_ptr(), REG_SZ, chars.as_ptr().cast(),
                    (chars.len() * 2) as u32) == 0
            }
            None => matches!(RegDeleteKeyValueW(HKEY_CURRENT_USER, branch.as_ptr(), entry.as_ptr()), 0 | 2),
        }
    }
}

pub fn set_startup(enabled: bool) -> bool {
    if !enabled { return set_startup_value(None); }
    runtime::executable_path().is_some_and(|exe| set_startup_value(Some(&format!("\"{exe}\""))))
}
