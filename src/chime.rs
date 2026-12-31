//! Звуки интерфейса. Их делает сам Vigil: готовых записей внутри нет.
use crate::voice::segment;
use std::io::Cursor;
use std::sync::mpsc::{channel, Sender};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Sound {
    /// Щелчок по кнопке.
    Click,
    /// Вкладка открылась или закрылась.
    Open,
    Close,
    /// Файл скачан.
    Done,
    /// Начался эфир или пришло уведомление.
    Bell,
}

const RATE: f32 = 16_000.0;

/// Затухающие тона: частота, громкость, скорость затухания и начало в секундах.
fn tones(long: f32, list: &[(f32, f32, f32, f32)]) -> Vec<f32> {
    let n = (RATE * long) as usize;
    (0..n)
        .map(|i| {
            let t = i as f32 / RATE;
            let s: f32 = list
                .iter()
                .filter(|x| t >= x.3)
                .map(|(f, a, d, from)| {
                    let t = t - from;
                    // Мягкое начало: без него слышен щелчок динамика.
                    (std::f32::consts::TAU * f * t).sin() * a * (-t * d).exp() * (t * 400.0).min(1.0)
                })
                .sum();
            s * ((long - t) * 60.0).min(1.0)
        })
        .collect()
}

pub fn samples(s: Sound) -> Vec<f32> {
    match s {
        Sound::Click => tones(0.05, &[(1900.0, 0.16, 130.0, 0.0), (760.0, 0.12, 90.0, 0.0)]),
        Sound::Open => tones(0.16, &[(523.0, 0.16, 34.0, 0.0), (784.0, 0.15, 30.0, 0.045)]),
        Sound::Close => tones(0.15, &[(659.0, 0.14, 36.0, 0.0), (440.0, 0.15, 32.0, 0.045)]),
        Sound::Done => tones(0.7, &[(587.0, 0.18, 9.0, 0.0), (880.0, 0.18, 7.5, 0.11)]),
        // Обертоны колокола: гудящий, основной, минорная терция, квинта и октава.
        Sound::Bell => tones(2.6, &[(146.8, 0.16, 1.5, 0.0), (293.7, 0.2, 1.9, 0.0), (349.2, 0.13, 2.4, 0.0), (440.0, 0.09, 3.0, 0.0), (587.3, 0.13, 2.7, 0.0), (1174.7, 0.05, 5.5, 0.0), (1568.0, 0.03, 8.0, 0.0)]),
    }
}

static OUT: OnceLock<Sender<(Sound, f32)>> = OnceLock::new();

/// Играет звук, не задерживая окно. `volume` от 0 до 1.
pub fn play(s: Sound, volume: f32) {
    let _ = OUT.get_or_init(start).send((s, volume.clamp(0.0, 1.0)));
}

fn start() -> Sender<(Sound, f32)> {
    let (tx, rx) = channel::<(Sound, f32)>();
    std::thread::spawn(move || {
        let mut out: Option<rodio::MixerDeviceSink> = None;
        let mut last = Instant::now() - Duration::from_secs(1);
        loop {
            // В простое звуковое устройство отпускаем: наушники и игры не любят лишних хозяев.
            let (s, volume) = match rx.recv_timeout(Duration::from_secs(if out.is_some() { 6 } else { 3600 })) {
                Ok(x) => x,
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                    out = None;
                    continue;
                }
                Err(_) => return,
            };
            // Несколько щелчков в одно мгновение слились бы в треск.
            if s != Sound::Bell && last.elapsed() < Duration::from_millis(45) {
                continue;
            }
            last = Instant::now();
            if out.is_none() {
                out = rodio::DeviceSinkBuilder::open_default_sink().ok().map(|mut d| {
                    d.log_on_drop(false);
                    d
                });
            }
            let Some(d) = &out else { continue };
            if let Ok(src) = rodio::Decoder::new(Cursor::new(segment::wav(&samples(s)))) {
                let p = rodio::Player::connect_new(d.mixer());
                p.set_volume(volume);
                p.append(src);
                p.detach();
            }
        }
    });
    tx
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sounds_are_quiet_and_end_in_silence() {
        for s in [Sound::Click, Sound::Open, Sound::Close, Sound::Done, Sound::Bell] {
            let v = samples(s);
            let top = v.iter().fold(0f32, |a, b| a.max(b.abs()));
            assert!(top > 0.05 && top < 0.85, "{s:?}: {top}");
            assert!(v[0].abs() < 0.01 && v.last().unwrap().abs() < 0.01, "{s:?} щёлкнет");
        }
    }
}
