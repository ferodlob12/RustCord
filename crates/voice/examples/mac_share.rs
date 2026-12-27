//! Temporary: tries sharing on GitHub's Macs. Never merged.
#![allow(unsafe_code)]
#[cfg(not(target_os = "macos"))]
fn main() {}

#[cfg(target_os = "macos")]
fn main() {
    use objc2::{class, msg_send, runtime::AnyObject};
    #[link(name = "AppKit", kind = "framework")]
    unsafe extern "C" {}
    let _ = log::set_logger(&Print).map(|()| log::set_max_level(log::LevelFilter::Debug));
    let args: Vec<String> = std::env::args().skip(1).collect();
    println!("mac_share {args:?}");
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(500));
        let result = run(&args);
        println!("result: {result:?}");
        std::process::exit(i32::from(result.is_err()));
    });
    #[allow(unsafe_code)]
    unsafe {
        let app: *mut AnyObject = msg_send![class!(NSApplication), sharedApplication];
        let _: bool = msg_send![app, setActivationPolicy: 0isize];
        let _: () = msg_send![app, run];
    }
}

#[cfg(target_os = "macos")]
struct Print;

#[cfg(target_os = "macos")]
impl log::Log for Print {
    fn enabled(&self, _: &log::Metadata) -> bool {
        true
    }
    fn log(&self, record: &log::Record) {
        println!("[{}] {}", record.level(), record.args());
    }
    fn flush(&self) {}
}

#[cfg(target_os = "macos")]
fn run(args: &[String]) -> Result<(), String> {
    use std::sync::{Arc, atomic::AtomicBool};
    use voice::{StreamQuality, probe};
    let arg = |n: usize| args.get(n).map(String::as_str).unwrap_or_default();
    let seconds = |n: usize| arg(n).parse::<f32>().unwrap_or(4.0);
    println!("permission {}, lists windows {}", probe::permission(), voice::lists_windows());
    match arg(0) {
        "list" => {
            let begun = std::time::Instant::now();
            let sources = voice::screen_sources()?;
            println!("{} sources in {:?}", sources.len(), begun.elapsed());
            for (n, s) in sources.iter().enumerate() {
                let begun = std::time::Instant::now();
                let still = voice::screen_thumbnail(s, 448);
                println!("  {} {:?} window {} process {:?}: still {:?} in {:?}", s.id, s.name, s.is_window, voice::window_process(&s.id), still.as_ref().map(|f| (f.width, f.height)), begun.elapsed());
                if let Some(f) = still {
                    probe::save(&format!("{}-{n}.ppm", arg(1)), f.width as usize, f.height as usize, &f.bytes);
                }
            }
            Ok(())
        }
        "encode" => probe::encode(arg(1)),
        "display" => {
            let sources = voice::screen_sources()?;
            let screen = sources.iter().find(|s| !s.is_window).ok_or("no display")?;
            probe::share(screen, StreamQuality { max_height: 720, fps: 30 }, true, seconds(1), arg(2), true)
        }
        "window" => {
            let sources = voice::screen_sources()?;
            let window = sources.iter().find(|s| s.name.contains(arg(1))).ok_or("no such window")?;
            println!("sharing {:?}", window.name);
            probe::share(window, StreamQuality { max_height: 0, fps: 60 }, true, seconds(2), arg(3), false)
        }
        "pick" => {
            let begun = std::time::Instant::now();
            let picked = probe::portal().pick(Arc::new(AtomicBool::new(false)))?;
            println!("answered after {:?}: {picked:?}", begun.elapsed());
            let Some(source) = picked else { return Ok(()) };
            println!("picked {:?}", probe::picked_size(&source));
            probe::share(&source, StreamQuality { max_height: 1080, fps: 30 }, true, seconds(1), arg(2), true)
        }
        other => Err(format!("what is {other:?}?")),
    }
}
