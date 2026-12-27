//! Android, through `Bridge.kt`: Android's own services speak Java, so each question goes to a small function there.
pub use super::media::{copy_tree, length, samples, square_image, wallpaper_image};
use jni::{JNIEnv, JavaVM, objects::{GlobalRef, JClass, JObject, JString, JValue}};
use std::{path::PathBuf, sync::OnceLock};

struct Host { vm: JavaVM, bridge: GlobalRef, _app: GlobalRef, files: PathBuf, cache: PathBuf, libs: PathBuf }
static HOST: OnceLock<Host> = OnceLock::new();

/// Called by `Bridge.start` before anything else of Lockin runs.
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_epicn_lockin_Bridge_init<'a>(mut env: JNIEnv<'a>, class: JClass<'a>, app: JObject<'a>, files: JString<'a>, cache: JString<'a>, libs: JString<'a>) {
    let mut p = |s: &JString| PathBuf::from(env.get_string(s).map(String::from).unwrap_or_default());
    let (files, cache, libs) = (p(&files), p(&cache), p(&libs));
    let (Ok(vm), Ok(bridge), Ok(app)) = (env.get_java_vm(), env.new_global_ref(class), env.new_global_ref(app)) else { return };
    // the sound library finds Android through this; `_app` keeps the reference alive for good
    unsafe { ndk_context::initialize_android_context(vm.get_java_vm_pointer().cast(), app.as_obj().as_raw().cast()); }
    // (no other thread is running yet)
    unsafe { std::env::set_var("HOME", &files); std::env::set_var("TMPDIR", &cache); }
    let _ = HOST.set(Host { vm, bridge, _app: app, files, cache, libs });
}
/// Buttons on the lock screen and headphones, calls coming in, and the app being shown or hidden.
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_epicn_lockin_Bridge_command<'a>(mut env: JNIEnv<'a>, _: JClass<'a>, what: JString<'a>, value: i64) {
    let what: String = env.get_string(&what).map(String::from).unwrap_or_default();
    let _ = std::panic::catch_unwind(|| crate::state::command(what, value));
}
fn with<R>(f: impl FnOnce(&mut JNIEnv, &JClass) -> jni::errors::Result<R>) -> Option<R> {
    let h = HOST.get()?;
    let mut env = h.vm.attach_current_thread_as_daemon().ok()?;
    // (without a frame, a thread that never returns to Java would keep every answer in memory)
    let r = env.with_local_frame(16, |env| { let c: &JClass = h.bridge.as_obj().into(); f(env, c) });
    if env.exception_check().unwrap_or(false) { let _ = env.exception_describe(); let _ = env.exception_clear(); }
    r.map_err(|e| eprintln!("android: {e}")).ok()
}
fn run(name: &str) { with(|e, c| e.call_static_method(c, name, "()V", &[]).map(|_| ())); }

pub fn start() -> bool { true }
pub fn roots() -> (PathBuf, PathBuf) { let f = HOST.get().map(|h| h.files.clone()).unwrap_or_default(); (f.join("support"), f.join("documents")) }
pub fn cache() -> PathBuf { HOST.get().map(|h| h.cache.clone()).unwrap_or_default() }
/// Where Android put the programs that came with the app; only there may they run.
pub fn lib_dir() -> Option<PathBuf> { HOST.get().map(|h| h.libs.clone()) }
pub fn cue(name: &str) -> PathBuf { super::media::cue(&roots().0.join("sounds"), name) }
/// Other apps' time comes from Android's own log instead: `usage`.
pub fn front() -> Option<(String, String)> { None }
pub fn trusted() -> bool { with(|e, c| e.call_static_method(c, "trusted", "()Z", &[])?.z()).unwrap_or(false) }
pub fn ask_access() { run("askAccess"); }
pub fn ask_notices() { run("askNotices"); }
pub fn power() -> (bool, u32, bool) {
    let s = with(|e, c| { let s: JString = e.call_static_method(c, "power", "()Ljava/lang/String;", &[])?.l()?.into(); Ok(String::from(e.get_string(&s)?)) }).unwrap_or_default();
    let mut p = s.split('|').map(|x| x.parse::<u32>().unwrap_or(0));
    if s.is_empty() { return (false, 100, false); }
    (p.next() == Some(1), p.next().unwrap_or(100), p.next() == Some(1))
}
/// Apps used since `from` (ms), oldest first, and when the one now open was opened.
pub fn usage(from: i64) -> Option<(i64, Vec<(i64, i64, String)>)> {
    let s = with(|e, c| { let s: JString = e.call_static_method(c, "usage", "(J)Ljava/lang/String;", &[JValue::Long(from)])?.l()?.into(); Ok(String::from(e.get_string(&s)?)) })?;
    let mut l = s.lines();
    let open = l.next()?.parse().ok()?;
    Some((open, l.filter_map(|l| { let mut p = l.splitn(3, '\t'); Some((p.next()?.parse().ok()?, p.next()?.parse().ok()?, p.next()?.to_string())) }).collect()))
}
pub fn tell(title: String, body: String) { with(|e, c| { let (t, b) = (e.new_string(title)?, e.new_string(body)?); e.call_static_method(c, "tell", "(Ljava/lang/String;Ljava/lang/String;)V", &[(&t).into(), (&b).into()]).map(|_| ()) }); }
pub fn alarm(at: i64) { with(|e, c| e.call_static_method(c, "alarm", "(J)V", &[JValue::Long(at)]).map(|_| ())); }
/// What the lock screen shows.
pub fn media(title: &str, sub: &str, cover: &str, playing: bool, pos: f64, dur: f64) {
    with(|e, c| { let (t, s, p) = (e.new_string(title)?, e.new_string(sub)?, e.new_string(cover)?);
        e.call_static_method(c, "media", "(Ljava/lang/String;Ljava/lang/String;Ljava/lang/String;ZJJ)V", &[(&t).into(), (&s).into(), (&p).into(), JValue::Bool(playing as u8), JValue::Long((pos * 1000.0) as i64), JValue::Long((dur * 1000.0) as i64)]).map(|_| ()) });
}
pub fn fetching(on: bool) { with(|e, c| e.call_static_method(c, "fetching", "(Z)V", &[JValue::Bool(on as u8)]).map(|_| ())); }
pub fn media_off() { run("mediaOff"); }
pub fn end_process(pid: u32) { let p = pid.to_string(); for (bin, a) in [("/system/bin/pkill", vec!["-P", &p]), ("/system/bin/kill", vec![p.as_str()])] { let _ = std::process::Command::new(bin).args(a).status(); } }
