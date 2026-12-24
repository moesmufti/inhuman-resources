//! Inhuman Resources: an office of all the agents that work in T3 Code.

mod battery;
mod board;
mod demo;
mod draw;
mod far;
mod feed;
mod font;
#[cfg(target_os = "macos")]
mod lock;
mod office;
#[cfg(target_os = "macos")]
mod pages;
mod people;
mod props;
mod room;
mod screen;
mod season;
mod tokens;
mod update;
#[cfg(target_os = "macos")]
mod window;

use std::ffi::{c_char, c_int, c_long};
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use office::{STEPS_PER_SECOND, Style};

const HELP: &str = "\
Inhuman Resources: an office of all the agents that work in T3 Code.

  inhuman-resources            open the window
  --demo                       show made-up agents
  --shot FILE.png              write one picture and stop, without a window
  --size 1600x900              the size of that picture
  --after SECONDS              let the office run first (default 3)
  --clock 18:30                the time of day in that picture
  --date 2027-03-28            the date in that picture
  --mouse 800x300              the place of the mouse in that picture
  --style studio|pixel         the style to start with

In the window: f = full screen, s = the other style. Put the mouse on somebody to see the title, and
click to open the thread in T3 Code.";

pub fn unix_now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

/// The time on the clocks of this Mac, as if it was UTC.
pub fn local(unix: i64) -> i64 {
    #[repr(C)]
    struct Tm {
        date: [c_int; 9],
        utc_offset: c_long,
        zone: *const c_char,
    }
    unsafe extern "C" {
        fn localtime_r(unix: *const i64, tm: *mut Tm) -> *mut Tm;
    }
    let mut tm = Tm { date: [0; 9], utc_offset: 0, zone: std::ptr::null() };
    unsafe { localtime_r(&unix, &mut tm) };
    unix + tm.utc_offset as i64
}

/// Where T3 Code keeps its state.
fn t3_home() -> PathBuf {
    let home = std::env::var_os("T3CODE_HOME").filter(|h| !h.is_empty()).map(PathBuf::from);
    home.unwrap_or_else(|| PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".t3")).join("userdata")
}

fn main() {
    let (mut demo, mut shot, mut size, mut mouse) = (false, None, (1600, 900), None);
    let (mut after, mut now, mut style) = (3.0, unix_now(), None);
    let pair = |s: String| s.split_once('x').and_then(|(w, h)| Some((w.parse().ok()?, h.parse().ok()?)));
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        let mut value = || args.next().unwrap_or_default();
        let ok = match arg.as_str() {
            "--demo" => {
                demo = true;
                true
            }
            "--shot" => {
                shot = Some(value()).filter(|s| !s.is_empty());
                shot.is_some()
            }
            "--size" => pair(value())
                .filter(|&(w, h)| (1..=8192).contains(&w) && (1..=8192).contains(&h))
                .map(|s| size = s)
                .is_some(),
            "--mouse" => {
                mouse = pair(value());
                mouse.is_some()
            }
            "--style" => {
                style = match value().as_str() {
                    "studio" => Some(Style::Studio),
                    "pixel" => Some(Style::Pixel),
                    _ => None,
                };
                style.is_some()
            }
            "--after" => value().parse().map(|s| after = s).is_ok(),
            "--clock" => value()
                .split_once(':')
                .and_then(|(h, m)| Some((h.parse::<i64>().ok()?, m.parse::<i64>().ok()?)))
                .map(|(h, m)| now += h * 3600 + m * 60 - local(now) % 86400)
                .is_some(),
            "--date" => season::day(&value()).map(|d| now += (d - local(now).div_euclid(86400)) * 86400).is_some(),
            _ => false,
        };
        if !ok {
            println!("{HELP}");
            std::process::exit(if arg == "--help" { 0 } else { 2 });
        }
    }
    match shot {
        Some(file) => picture(&file, demo, style.unwrap_or_default(), size, mouse, after, now),
        #[cfg(not(target_os = "macos"))]
        None => {
            eprintln!("The window needs macOS. Use --shot FILE.png to save a picture.");
            std::process::exit(2);
        }
        #[cfg(target_os = "macos")]
        None if demo => {
            let start = std::time::Instant::now();
            let news = move || Some(demo::at(start.elapsed().as_secs_f32(), unix_now()));
            window::run(Box::new(news), Box::new(|_| {}), style);
        }
        #[cfg(target_os = "macos")]
        None => {
            use std::sync::atomic::{AtomicBool, Ordering};
            use std::sync::{Arc, mpsc};

            let hidden = Arc::new(AtomicBool::new(true)); // Until the window is there.
            let (out, news) = mpsc::channel();
            let flag = hidden.clone();
            let reader = std::thread::spawn(move || feed::watch(t3_home(), flag, out));
            let seen = move |seen: bool| {
                hidden.store(!seen, Ordering::Relaxed);
                reader.thread().unpark();
            };
            window::run(Box::new(move || news.try_iter().last()), Box::new(seen), style);
        }
    }
}

/// One picture without a window, for a test or a document.
fn picture(file: &str, demo: bool, style: Style, (w, h): (i32, i32), mouse: Option<(i32, i32)>, after: f32, now: i64) {
    let mut office = office::Office::new();
    office.mouse = mouse;
    office.set_style(style);
    office.resize(w, h);
    if !demo {
        match feed::Source::new(&t3_home()).poll() {
            Ok(news) => office.update(news.unwrap_or_default()),
            Err(e) => {
                eprintln!("Cannot read T3 Code: {e}");
                std::process::exit(1);
            }
        }
    }
    let mut canvas = draw::Canvas::new(1, 1);
    for i in 0..(after * STEPS_PER_SECOND as f32) as u64 {
        if demo && i % STEPS_PER_SECOND == 0 {
            office.update(demo::at((i / STEPS_PER_SECOND) as f32, now));
        }
        office.tick(now);
    }
    office.paint(&mut canvas, now);
    // As macOS does it in the window: it scales a picture that has fewer pixels. Large pixels stay sharp.
    let (scale, (wide, high)) = (canvas.fine / office.plan().zoom, canvas.size());
    let at = |v: i32, most: i32| {
        let v = ((v as f32 + 0.5) * scale - 0.5).max(0.0);
        let v = if style == Style::Pixel { (v + 0.5).floor() } else { v };
        ((v as i32).min(most - 1), (v as i32 + 1).min(most - 1), v.fract())
    };
    let mut rgb = Vec::with_capacity((w * h * 3) as usize);
    for y in 0..h {
        for x in 0..w {
            let ((left, right, a), (top, end, b)) = (at(x, wide), at(y, high));
            let px = |x: i32, y: i32| canvas.px[(y * wide + x) as usize];
            let p =
                draw::mix(draw::mix(px(left, top), px(right, top), a), draw::mix(px(left, end), px(right, end), a), b);
            rgb.extend([(p >> 16) as u8, (p >> 8) as u8, p as u8]);
        }
    }
    let write = |out| {
        let mut png = png::Encoder::new(out, w as u32, h as u32);
        png.set_color(png::ColorType::Rgb);
        png.write_header().and_then(|mut p| p.write_image_data(&rgb)).map_err(std::io::Error::other)
    };
    if let Err(e) = std::fs::File::create(file).and_then(write) {
        eprintln!("Cannot write {file}: {e}");
        std::process::exit(1);
    }
}
