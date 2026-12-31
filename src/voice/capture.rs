//! Захват звука только браузера (не игры и не Discord) через WASAPI process loopback.
use std::sync::atomic::AtomicBool;

/// Пишет 16 кГц моно в `sink`, пока не выставлен `stop`. `pid` — главный процесс WebView2.
#[cfg(windows)]
pub fn run(pid: u32, stop: &AtomicBool, mut sink: impl FnMut(&[f32])) -> Result<(), String> {
    use super::segment::Downsampler;
    use std::collections::VecDeque;
    use std::sync::atomic::Ordering;
    use wasapi::*;

    crate::platform::init_com();
    let e = |what: &'static str| move |e: WasapiError| format!("{what}: {e}");
    let fmt = WaveFormat::new(32, 32, SampleType::Float, 48_000, 2, None);
    let mut client = AudioClient::new_application_loopback_client(pid, true)
        .join()
        .map_err(e("захват звука браузера недоступен (нужна Windows 10 2004 или новее)"))?;
    let mode = StreamMode::EventsShared { autoconvert: true, buffer_duration_hns: 0 };
    client.initialize_client(&fmt, Direction::Capture, mode, None).map_err(e("захват звука"))?;
    let event = client.set_get_eventhandle().map_err(e("захват звука"))?;
    let cap = client.get_audiocaptureclient().map_err(e("захват звука"))?;
    client.start_stream().map_err(e("захват звука"))?;

    let mut raw: VecDeque<u8> = VecDeque::new();
    let (mut stereo, mut mono, mut down) = (vec![], vec![], Downsampler::default());
    while !stop.load(Ordering::Relaxed) {
        // Когда ничего не играет, событий нет: это не ошибка, а тишина, и её надо
        // передать дальше, иначе последняя фраза зависнет до следующего звука.
        if event.wait_for_event(100).is_err() {
            sink(&[0.0; 1600]);
            continue;
        }
        while cap.get_next_packet_size().map_err(e("захват звука"))?.unwrap_or(0) > 0 {
            cap.read_from_device_to_deque(&mut raw).map_err(e("захват звука"))?;
        }
        let whole = raw.len() / 8 * 8;
        stereo.clear();
        stereo.extend(
            raw.drain(..whole).collect::<Vec<u8>>().chunks_exact(4).map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]])),
        );
        mono.clear();
        down.push(&stereo, &mut mono);
        sink(&mono);
    }
    let _ = client.stop_stream();
    Ok(())
}

/// В macOS звук отдаёт система, а для разработки он берётся из файла `VIGIL_TEST_PCM` (f32, 16 кГц, моно).
#[cfg(not(windows))]
#[cfg_attr(not(target_os = "macos"), allow(unused_variables))]
pub fn run(pid: u32, stop: &AtomicBool, mut sink: impl FnMut(&[f32])) -> Result<(), String> {
    use std::sync::atomic::Ordering;
    #[cfg(target_os = "macos")]
    if std::env::var_os("VIGIL_TEST_PCM").is_none() {
        return crate::platform::capture(pid, stop, sink);
    }
    let path = std::env::var("VIGIL_TEST_PCM").map_err(|_| "захват звука работает только в Windows и macOS")?;
    let raw = std::fs::read(path).map_err(|e| e.to_string())?;
    let pcm: Vec<f32> = raw.chunks_exact(4).map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]])).collect();
    for c in pcm.chunks(1600) {
        if stop.load(Ordering::Relaxed) {
            return Ok(());
        }
        sink(c);
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    while !stop.load(Ordering::Relaxed) {
        sink(&[0.0; 1600]);
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    Ok(())
}
