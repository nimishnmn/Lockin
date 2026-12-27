//! Windows 10 and 11.
pub use super::media::{copy_tree, length, samples, square_image, wallpaper_image};
use std::{collections::HashMap, path::{Path, PathBuf}, sync::Mutex};
use windows_sys::Win32::{Foundation::{CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HWND, LPARAM}, Graphics::Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute}, Storage::FileSystem::{GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW},
    System::{Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS}, Threading::{CreateMutexW, OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW}},
    UI::WindowsAndMessaging::{EnumChildWindows, FindWindowW, GetForegroundWindow, GetWindowTextW, GetWindowThreadProcessId, SW_RESTORE, SetForegroundWindow, ShowWindow}};

fn wide(s: &str) -> Vec<u16> { s.encode_utf16().chain([0]).collect() }
fn text(b: &[u16]) -> String { String::from_utf16_lossy(&b[..b.iter().position(|c| *c == 0).unwrap_or(b.len())]) }

/// Before the first window. False: Lockin is already open, and now in front.
pub fn start() -> bool {
    if std::env::args().len() > 1 || std::env::var_os("LOCKIN2_HOME").is_some() { return true; }
    unsafe {
        CreateMutexW(std::ptr::null(), 0, wide("Local\\com.epicn.lockin").as_ptr());
        if GetLastError() != ERROR_ALREADY_EXISTS { return true; }
        let w = FindWindowW(std::ptr::null(), wide("Lockin").as_ptr());
        if !w.is_null() { ShowWindow(w, SW_RESTORE); SetForegroundWindow(w); }
    }
    false
}
fn env(k: &str) -> PathBuf { PathBuf::from(std::env::var_os(k).unwrap_or_else(|| ".".into())) }
/// (settings, documents). Not the Documents that OneDrive may have moved: songs and films would all be uploaded.
pub fn roots() -> (PathBuf, PathBuf) { (env("APPDATA"), env("USERPROFILE").join("Documents")) }
/// Where programs and other things that can be made again go.
pub fn cache() -> PathBuf { env("LOCALAPPDATA").join("Lockin") }
pub fn cue(name: &str) -> PathBuf { super::media::cue(&cache().join("sounds"), name) }

/// The app in front: its name and its window's title.
pub fn front() -> Option<(String, String)> {
    unsafe {
        let w = GetForegroundWindow();
        if w.is_null() { return None; }
        let mut off = 0u32;
        if DwmGetWindowAttribute(w, DWMWA_CLOAKED as u32, (&raw mut off).cast(), 4) == 0 && off != 0 { return None; }
        let mut b = [0u16; 512];
        let n = GetWindowTextW(w, b.as_mut_ptr(), 512).max(0) as usize;
        let title = String::from_utf16_lossy(&b[..n]);
        let mut pid = 0;
        GetWindowThreadProcessId(w, &mut pid);
        let mut exe = program(pid)?;
        // Store apps sit inside a frame that belongs to Windows; the app itself is a window within it
        if exe.file_name().is_some_and(|f| f.eq_ignore_ascii_case("ApplicationFrameHost.exe")) {
            let mut inner = (pid, 0u32);
            EnumChildWindows(w, Some(other), &raw mut inner as LPARAM);
            exe = if inner.1 != 0 { program(inner.1)? } else { return Some((title.clone(), title)) };
        }
        let name = exe.file_stem()?.to_string_lossy().to_string();
        // the empty desktop, the taskbar, the lock screen: nobody is using an app
        if matches!(name.to_lowercase().as_str(), "lockapp" | "searchhost" | "startmenuexperiencehost" | "shellexperiencehost" | "logonui") || (name.eq_ignore_ascii_case("explorer") && matches!(title.as_str(), "" | "Program Manager")) { return None; }
        Some((called(&exe).unwrap_or(name), title))
    }
}
unsafe extern "system" fn other(w: HWND, out: LPARAM) -> i32 { unsafe {
    let out = &mut *(out as *mut (u32, u32));
    let mut pid = 0;
    GetWindowThreadProcessId(w, &mut pid);
    if pid != out.0 { out.1 = pid; return 0; }
    1
} }
unsafe fn program(pid: u32) -> Option<PathBuf> { unsafe {
    let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
    if h.is_null() { return None; }
    let (mut b, mut n) = ([0u16; 1024], 1024u32);
    let ok = QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, b.as_mut_ptr(), &mut n);
    CloseHandle(h);
    (ok != 0).then(|| PathBuf::from(String::from_utf16_lossy(&b[..n as usize])))
} }
/// The name a program gives itself ("Google Chrome", not "chrome"), looked up once.
fn called(exe: &Path) -> Option<String> {
    static KNOWN: Mutex<Option<HashMap<PathBuf, Option<String>>>> = Mutex::new(None);
    if let Some(n) = KNOWN.lock().unwrap().get_or_insert_with(HashMap::new).get(exe) { return n.clone(); }
    let n = unsafe { described(exe) }.map(|n| n.trim().trim_end_matches(".exe").to_string()).filter(|n| !n.is_empty() && n.chars().count() < 60);
    KNOWN.lock().unwrap().get_or_insert_with(HashMap::new).insert(exe.to_path_buf(), n.clone());
    n
}
unsafe fn described(exe: &Path) -> Option<String> { unsafe {
    let p = wide(&exe.to_string_lossy());
    let n = GetFileVersionInfoSizeW(p.as_ptr(), std::ptr::null_mut());
    if n == 0 { return None; }
    let mut b = vec![0u8; n as usize];
    if GetFileVersionInfoW(p.as_ptr(), 0, n, b.as_mut_ptr().cast()) == 0 { return None; }
    let (mut at, mut len) = (std::ptr::null_mut(), 0u32);
    if VerQueryValueW(b.as_ptr().cast(), wide("\\VarFileInfo\\Translation").as_ptr(), &mut at, &mut len) == 0 || len < 4 { return None; }
    let (lang, page) = (*(at as *const u16), *(at as *const u16).add(1));
    if VerQueryValueW(b.as_ptr().cast(), wide(&format!("\\StringFileInfo\\{lang:04x}{page:04x}\\FileDescription")).as_ptr(), &mut at, &mut len) == 0 || len == 0 { return None; }
    Some(text(std::slice::from_raw_parts(at as *const u16, len as usize)))
} }
/// Windows lets any app read window titles.
pub fn trusted() -> bool { true }
/// (on battery, charge %, Windows' own battery saver)
pub fn power() -> (bool, u32, bool) {
    let mut s: SYSTEM_POWER_STATUS = unsafe { std::mem::zeroed() };
    if unsafe { GetSystemPowerStatus(&mut s) } == 0 { return (false, 100, false); }
    (s.ACLineStatus == 0, if s.BatteryLifePercent > 100 { 100 } else { s.BatteryLifePercent as u32 }, s.SystemStatusFlag == 1)
}
pub fn ask_access() {}
pub fn tell(_: String, _: String) {}
pub fn end_process(pid: u32) { let _ = super::quiet("taskkill").args(["/T", "/F", "/PID", &pid.to_string()]).status(); }
