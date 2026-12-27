//! Temporary: tries sharing on GitHub's Macs. Never merged.
#![allow(missing_docs)]
use super::*;
use openh264::formats::YUVSource;
use std::io::Write;
use std::time::{Duration, Instant};
use tokio::sync::mpsc::error::TryRecvError;

/// A source that macOS' chooser fills.
pub fn portal() -> ScreenSource {
    ScreenSource { id: "portal".into(), name: "Screen or window".into(), is_window: false, system_picker: true, game: false, picked: None }
}

pub fn picked_size(source: &ScreenSource) -> Option<(u32, u32)> {
    source.picked.as_ref().map(|pick| pick.size())
}

pub fn permission() -> bool {
    objc2_core_graphics::CGPreflightScreenCaptureAccess()
}

pub fn save(path: &str, width: usize, height: usize, rgba: &[u8]) {
    let mut out = std::io::BufWriter::new(std::fs::File::create(path).unwrap());
    write!(out, "P6\n{width} {height}\n255\n").unwrap();
    for pixel in rgba.chunks_exact(4) {
        out.write_all(&pixel[..3]).unwrap();
    }
}

fn save_yuv(path: &str, picture: &openh264::decoder::DecodedYUV<'_>) {
    let (width, height) = picture.dimensions();
    let mut rgba = vec![0; width * height * 4];
    let (y_stride, u_stride, v_stride) = picture.strides();
    let planes = video_rgba::Planes {
        width,
        height,
        y: picture.y(),
        y_stride,
        chroma: video_rgba::Chroma::Planar { u: picture.u(), v: picture.v(), u_stride, v_stride },
    };
    video_rgba::to_rgba(&planes, width, height, &mut Vec::new(), &mut rgba).unwrap();
    save(path, width, height, &rgba);
}

/// Shares `source` like a stream does, and decodes what a viewer would get.
pub fn share(source: &ScreenSource, quality: StreamQuality, audio: bool, seconds: f32, out: &str, change: bool) -> Result<(), String> {
    let id = screen::SourceId::parse(&source.id).ok_or("unknown source")?;
    let size = screen::share_size(id, source.picked.as_ref(), quality)?;
    let mut settings = screen::Settings::new(id, size, quality, audio)?;
    settings.share = true;
    println!("{out}: source {size:?}, sent {}x{} at {}", settings.width, settings.height, settings.fps);
    let preview = video_receive::Output::new(|| {});
    let wanted = Arc::new(AtomicBool::new(true));
    let begun = Instant::now();
    let (worker, mut video) = screen::Worker::start(settings, source.picked.clone(), preview.clone(), wanted.clone(), Arc::default())?;
    video.ready.store(true, Ordering::Release);
    let mut decoder = openh264::decoder::Decoder::new().map_err(|e| e.to_string())?;
    let (mut frames, mut bytes, mut keys, mut chunks, mut samples, mut peak) = (0u32, 0usize, 0u32, 0u32, 0usize, 0f32);
    let mut second = 1;
    let mut largest = 0;
    let mut changed = !change;
    loop {
        loop {
            match video.frames.try_recv() {
                Ok(frame) => {
                    if frames + keys == 0 {
                        println!("{out}: first picture after {:?}", begun.elapsed());
                    }
                    frames += 1;
                    keys += u32::from(frame.keyframe);
                    bytes += frame.data.len();
                    largest = largest.max(frame.data.len());
                    let sent = video_sps::normalize(&frame.data)?;
                    match decoder.decode(&video_sps::in_order(&sent)) {
                        Ok(Some(picture)) => {
                            if begun.elapsed().as_secs() >= second as u64 {
                                save_yuv(&format!("{out}-{second}.ppm"), &picture);
                            }
                        }
                        Ok(None) => println!("{out}: no picture yet"),
                        Err(e) => println!("{out}: a viewer can't decode it: {e}"),
                    }
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    println!("{out}: ended after {:?}: {:?}", begun.elapsed(), video.failure.get());
                    return Ok(());
                }
            }
        }
        if let Some(audio) = &mut video.audio {
            while let Ok(chunk) = audio.try_recv() {
                chunks += 1;
                samples += chunk.samples.len();
                peak = chunk.samples.iter().fold(peak, |peak, s| peak.max(s.abs()));
            }
        }
        if begun.elapsed().as_secs() >= second as u64 {
            let stats = preview.stats.snapshot();
            println!(
                "{out}: {second} s: {frames} pictures ({keys} keyframes, largest {largest}), {} kB, sound {chunks} chunks {samples} samples peak {peak:.3}, encoder {:?}, dropped {}",
                bytes / 1000, preview.stats.engine().name(), stats.dropped
            );
            wanted.store(true, Ordering::Release);
            second += 1;
            if second == 3 {
                // A viewer who has just come.
                video.keyframe.store(true, Ordering::Release);
            }
            if second == 4 && !changed {
                changed = true;
                let quality = StreamQuality { max_height: 480, fps: 15 };
                let mut smaller = screen::Settings::new(id, size, quality, audio)?;
                smaller.share = true;
                let outcome = worker.change(smaller, source.picked.clone()).recv_timeout(Duration::from_secs(15));
                println!("{out}: changed to 480p at 15: {outcome:?}");
            }
        }
        if begun.elapsed().as_secs_f32() > seconds {
            break;
        }
        std::thread::sleep(Duration::from_millis(3));
    }
    if let Some(frame) = preview.latest() {
        println!("{out}: preview {}x{}", frame.width, frame.height);
        save(&format!("{out}-preview.ppm"), frame.width as usize, frame.height as usize, &frame.bytes);
    }
    let stopping = Instant::now();
    drop(worker);
    while !matches!(video.frames.try_recv(), Err(TryRecvError::Disconnected)) {
        std::thread::sleep(Duration::from_millis(2));
        if stopping.elapsed() > Duration::from_secs(10) {
            return Err("the capture didn't end".into());
        }
    }
    println!("{out}: stopped in {:?}", stopping.elapsed());
    Ok(())
}

/// Writes what Apple's encoders make of a moving picture, and tries this crate's software
/// decoder on it.
pub fn encode(out: &str) -> Result<(), String> {
    use screen::{HardwareConfig as Config, hardware::Encoder};
    let config = Config { width: 640, height: 360, fps: 30, bit_rate: 2_000_000, max_bytes: 2 * 1024 * 1024, keyframe_interval: 150 };
    for hardware in [true, false] {
        let mut encoder = match Encoder::open(config, hardware) {
            Ok(encoder) => encoder,
            Err(e) => {
                println!("hardware {hardware}: {e}");
                continue;
            }
        };
        let mut decoder = openh264::decoder::Decoder::new().map_err(|e| e.to_string())?;
        let name = if hardware { "hardware" } else { "software" };
        let mut file = std::fs::File::create(format!("{out}-{name}.h264")).map_err(|e| e.to_string())?;
        let mut sizes = String::new();
        for index in 0..40usize {
            let force = index == 20;
            let (data, keyframe) = encoder.encode_with(640 * 360 * 3 / 2, force, |picture| {
                let (luma, chroma) = picture.split_at_mut(640 * 360);
                for (at, y) in luma.iter_mut().enumerate() {
                    let (x, row) = (at % 640, at / 640);
                    *y = if x.abs_diff(index * 14) < 30 && row.abs_diff(180) < 50 { 235 } else { (40 + (x / 8 + row / 4) % 150) as u8 };
                }
                chroma.fill(128);
                Ok(())
            })?;
            let kinds: Vec<u8> = data.windows(4).filter(|w| w[..3] == [0, 0, 1]).map(|w| w[3]).collect();
            let result = match video_sps::normalize(&data) {
                Ok(sent) => match decoder.decode(&video_sps::in_order(&sent)) {
                    Ok(Some(picture)) => format!("picture {:?}", picture.dimensions()),
                    Ok(None) => "no picture".into(),
                    Err(e) => format!("{e}"),
                },
                Err(e) => e.into(),
            };
            println!("{name} {index}: {} bytes, keyframe {keyframe}, parts {kinds:x?}: {result}", data.len());
            sizes += &format!("{} {keyframe}\n", data.len());
            file.write_all(&data).map_err(|e| e.to_string())?;
        }
        std::fs::write(format!("{out}-{name}.txt"), sizes).map_err(|e| e.to_string())?;
    }
    Ok(())
}
