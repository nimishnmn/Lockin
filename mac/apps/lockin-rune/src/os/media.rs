//! Pictures and sound for the systems without macOS's helpers.
use std::path::{Path, PathBuf};
use image::{GenericImageView, imageops::FilterType};

fn open(src: &Path) -> Result<image::DynamicImage, String> {
    let bad = |_| "That image could not be opened. Choose a PNG or JPG file.".to_string();
    let mut r = image::ImageReader::open(src).map_err(|e| e.to_string())?.with_guessed_format().map_err(|e| e.to_string())?;
    r.limits(image::Limits::default());
    let mut d = r.into_decoder().map_err(bad)?;
    // photos from phones say which way is up
    let turn = image::ImageDecoder::orientation(&mut d).ok();
    let mut p = image::DynamicImage::from_decoder(d).map_err(bad)?;
    if let Some(t) = turn { p.apply_orientation(t); }
    Ok(p)
}
fn save(p: &image::DynamicImage, dst: &Path) -> Result<(), String> { p.save_with_format(dst, image::ImageFormat::Png).map_err(|_| "That image could not be converted.".to_string()) }
/// Centre square PNG, 512 × 512, or the source's own edge if smaller.
pub fn square_image(src: &Path, dst: &Path) -> Result<(), String> {
    let p = open(src)?;
    let (w, h) = p.dimensions();
    let e = w.min(h);
    let p = p.crop_imm((w - e) / 2, (h - e) / 2, e, e);
    save(&if e > 512 { p.resize_exact(512, 512, FilterType::Triangle) } else { p }, dst)
}
/// PNG no larger than 2560 × 1600.
pub fn wallpaper_image(src: &Path, dst: &Path) -> Result<(), String> {
    let p = open(src)?;
    let (w, h) = p.dimensions();
    save(&if w > 2560 || h > 1600 { p.resize(2560, 1600, FilterType::Triangle) } else { p }, dst)
}
/// Mono 32 kHz samples of a file the usual decoders can't read (Opus).
pub fn samples(path: &str, _: impl Fn(&str) -> Option<Vec<i16>>) -> Option<Vec<i16>> {
    // the whole file has to be read for this, so not for long films
    if std::fs::metadata(path).ok()?.len() > 60_000_000 { return None; }
    let a = rune_audio::decode(&std::fs::read(path).ok()?).ok()?;
    let ch = (a.info.channels as usize).max(1);
    let (v, step) = (a.samples(), a.info.sample_rate as f64 / 32000.0);
    let n = v.len() / ch;
    let at = |i: usize| { let i = i.min(n - 1) * ch; v[i..i + ch].iter().sum::<f32>() / ch as f32 };
    (n > 0).then(|| (0..(n as f64 / step) as usize).map(|k| { let x = k as f64 * step; let t = x.fract() as f32; ((at(x as usize) * (1.0 - t) + at(x as usize + 1) * t).clamp(-1.0, 1.0) * 32767.0) as i16 }).collect())
}
/// A song's length in seconds.
pub fn length(p: &Path) -> f64 {
    use symphonia::core::{formats::FormatOptions, io::MediaSourceStream, meta::MetadataOptions, probe::Hint};
    use rodio::Source;
    let Ok(f) = std::fs::File::open(p) else { return 0.0 };
    let mut hint = Hint::new();
    if let Some(e) = p.extension().and_then(|e| e.to_str()) { hint.with_extension(e); }
    let quick = symphonia::default::get_probe().format(&hint, MediaSourceStream::new(Box::new(f), Default::default()), &FormatOptions::default(), &MetadataOptions::default()).ok()
        .and_then(|x| { let c = &x.format.default_track()?.codec_params; Some(match c.time_base { Some(b) => { let t = b.calc_time(c.n_frames?); t.seconds as f64 + t.frac } None => c.n_frames? as f64 / c.sample_rate? as f64 }) });
    // (an MP3 without a length written in it has to be counted)
    quick.filter(|x| *x > 0.0).unwrap_or_else(|| std::fs::File::open(p).ok().and_then(|f| rodio::Decoder::try_from(f).ok()).map_or(0.0, |d| match d.total_duration() { Some(t) => t.as_secs_f64(), None => { let per = d.sample_rate() as f64 * d.channels().max(1) as f64; d.count() as f64 / per } }))
}
/// The app's own bell and warning, written out once.
pub fn cue(dir: &Path, name: &str) -> PathBuf {
    let p = dir.join(format!("{name}.wav"));
    if !p.is_file() { let _ = std::fs::create_dir_all(dir); let _ = std::fs::write(&p, super::tones::wav(name)); }
    p
}
pub fn copy_tree(from: &Path, to: &Path) -> bool {
    if std::fs::create_dir_all(to).is_err() { return false; }
    let Ok(d) = std::fs::read_dir(from) else { return false };
    d.flatten().all(|e| { let (a, b) = (e.path(), to.join(e.file_name())); if a.is_dir() { copy_tree(&a, &b) } else { std::fs::copy(&a, &b).is_ok() } })
}
