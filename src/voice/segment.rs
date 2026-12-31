//! Нарезка живого звука на фразы: находит речь по уровню над шумом и режет по паузам.

pub const RATE: usize = 16_000;
const FRAME: usize = RATE / 50; // 20 мс

#[derive(Debug)]
pub struct Utterance {
    pub pcm: Vec<f32>,
}

pub struct Segmenter {
    pending: Vec<f32>,
    /// Немного звука до начала речи, чтобы не терять первый слог.
    preroll: Vec<f32>,
    speech: Vec<f32>,
    noise: f32,
    voiced: usize,
    silent: usize,
    /// Место самой тихой точки во второй половине длинной фразы.
    quietest: (f32, usize),
}

const PREROLL: usize = RATE / 4;
const SILENCE_END: usize = 16; // 320 мс
const MIN_VOICED: usize = 12; // 240 мс
const SOFT_MAX: usize = RATE * 7 / 2;
const HARD_MAX: usize = RATE * 6;

impl Default for Segmenter {
    fn default() -> Self {
        Self {
            pending: vec![],
            preroll: vec![],
            speech: vec![],
            noise: 0.003,
            voiced: 0,
            silent: 0,
            quietest: (f32::MAX, 0),
        }
    }
}

impl Segmenter {
    pub fn push(&mut self, samples: &[f32], mut emit: impl FnMut(Utterance)) {
        self.pending.extend_from_slice(samples);
        let whole = self.pending.len() / FRAME * FRAME;
        let data: Vec<f32> = self.pending.drain(..whole).collect();
        for frame in data.chunks_exact(FRAME) {
            if let Some(u) = self.frame(frame) {
                emit(u);
            }
        }
    }

    #[cfg(test)]
    pub fn finish(&mut self) -> Option<Utterance> {
        self.cut(self.speech.len())
    }

    fn frame(&mut self, f: &[f32]) -> Option<Utterance> {
        let rms = (f.iter().map(|x| x * x).sum::<f32>() / f.len() as f32).sqrt();
        // Шумовой порог быстро падает и медленно растёт.
        self.noise = if rms < self.noise {
            self.noise * 0.8 + rms * 0.2
        } else {
            self.noise * 0.9985 + rms * 0.0015
        }
        .clamp(0.0004, 0.05);
        let is_speech = rms > (self.noise * 2.6).max(0.003);

        if self.speech.is_empty() {
            if !is_speech {
                self.preroll.extend_from_slice(f);
                let extra = self.preroll.len().saturating_sub(PREROLL);
                self.preroll.drain(..extra);
                return None;
            }
            self.speech.append(&mut self.preroll);
        }
        self.speech.extend_from_slice(f);
        if is_speech {
            self.voiced += 1;
            self.silent = 0;
        } else {
            self.silent += 1;
        }
        let len = self.speech.len();
        if len > SOFT_MAX / 2 && rms <= self.quietest.0 {
            self.quietest = (rms, len);
        }
        // Чем длиннее фраза, тем короче пауза, на которой её можно разрезать.
        let pause = if len > SOFT_MAX { SILENCE_END / 3 } else { SILENCE_END };
        if self.silent >= pause {
            return self.cut(len);
        }
        if len >= HARD_MAX {
            return self.cut(self.quietest.1.max(RATE));
        }
        None
    }

    fn cut(&mut self, at: usize) -> Option<Utterance> {
        let rest = self.speech.split_off(at.min(self.speech.len()));
        let mut pcm = std::mem::replace(&mut self.speech, rest);
        let enough = self.voiced >= MIN_VOICED;
        // Остаток после жёсткого разреза: это продолжающаяся речь.
        self.voiced = self.speech.len() / FRAME;
        self.silent = 0;
        self.quietest = (f32::MAX, 0);
        if !enough || pcm.is_empty() {
            return None;
        }
        normalize(&mut pcm);
        Some(Utterance { pcm })
    }
}

/// Поднимает тихий звук: пока говорит перевод, громкость видео снижена.
fn normalize(pcm: &mut [f32]) {
    let peak = pcm.iter().fold(0f32, |m, x| m.max(x.abs()));
    if peak > 0.001 {
        let gain = (0.8 / peak).min(20.0);
        pcm.iter_mut().for_each(|x| *x *= gain);
    }
}

/// 48 кГц стерео -> 16 кГц моно с усреднением (простой фильтр от наложения частот).
#[derive(Default)]
pub struct Downsampler {
    acc: f32,
    n: u8,
}

impl Downsampler {
    pub fn push(&mut self, interleaved: &[f32], out: &mut Vec<f32>) {
        for lr in interleaved.chunks_exact(2) {
            self.acc += (lr[0] + lr[1]) * 0.5;
            self.n += 1;
            if self.n == 3 {
                out.push(self.acc / 3.0);
                self.acc = 0.0;
                self.n = 0;
            }
        }
    }
}

/// Любой несжатый моно- или стереозвук в тот вид, который ждёт распознаватель.
pub fn to_speech(w: &[u8]) -> Option<Vec<u8>> {
    let u16_at = |i: usize| Some(u16::from_le_bytes(w.get(i..i + 2)?.try_into().ok()?));
    let u32_at = |i: usize| Some(u32::from_le_bytes(w.get(i..i + 4)?.try_into().ok()?));
    if w.get(..4)? != b"RIFF" {
        return None;
    }
    let (mut i, mut rate, mut ways) = (12, 0usize, 1usize);
    loop {
        let (id, len) = (w.get(i..i + 4)?, u32_at(i + 4)? as usize);
        match id {
            b"fmt " => {
                (ways, rate) = (u16_at(i + 10)? as usize, u32_at(i + 12)? as usize);
                if u16_at(i + 22)? != 16 || ways == 0 {
                    return None;
                }
            }
            b"data" if rate > 0 => {
                let raw = &w[i + 8..w.len().min(i + 8 + len)];
                let pcm: Vec<f32> = raw.chunks_exact(2 * ways).map(|b| i16::from_le_bytes([b[0], b[1]]) as f32 / 32768.0).collect();
                let n = pcm.len() * RATE / rate;
                return Some(wav(&(0..n).map(|k| pcm[k * rate / RATE]).collect::<Vec<_>>()));
            }
            _ => {}
        }
        i = i.checked_add(8 + len + len % 2)?;
    }
}

pub fn wav(pcm: &[f32]) -> Vec<u8> {
    let bytes = (pcm.len() * 2) as u32;
    let mut v = Vec::with_capacity(44 + pcm.len() * 2);
    v.extend_from_slice(b"RIFF");
    v.extend_from_slice(&(36 + bytes).to_le_bytes());
    v.extend_from_slice(b"WAVEfmt ");
    v.extend_from_slice(&16u32.to_le_bytes());
    v.extend_from_slice(&1u16.to_le_bytes());
    v.extend_from_slice(&1u16.to_le_bytes());
    v.extend_from_slice(&(RATE as u32).to_le_bytes());
    v.extend_from_slice(&(RATE as u32 * 2).to_le_bytes());
    v.extend_from_slice(&2u16.to_le_bytes());
    v.extend_from_slice(&16u16.to_le_bytes());
    v.extend_from_slice(b"data");
    v.extend_from_slice(&bytes.to_le_bytes());
    for s in pcm {
        v.extend_from_slice(&((s.clamp(-1.0, 1.0) * 32767.0) as i16).to_le_bytes());
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    /// «Речь»: тон со слоговой модуляцией.
    fn speech(sec: f32, amp: f32) -> Vec<f32> {
        (0..(sec * RATE as f32) as usize)
            .map(|i| {
                let t = i as f32 / RATE as f32;
                (t * 1400.0).sin() * amp * (0.6 + 0.4 * (t * 25.0).sin())
            })
            .collect()
    }
    fn silence(sec: f32) -> Vec<f32> {
        (0..(sec * RATE as f32) as usize).map(|i| if i % 2 == 0 { 0.0005 } else { -0.0005 }).collect()
    }
    fn run(chunks: &[Vec<f32>]) -> Vec<Utterance> {
        let mut s = Segmenter::default();
        let mut out = vec![];
        for c in chunks {
            for part in c.chunks(777) {
                s.push(part, |u| out.push(u));
            }
        }
        out.extend(s.finish());
        out
    }

    #[test]
    fn splits_on_pauses() {
        let u = run(&[silence(1.0), speech(2.0, 0.3), silence(0.8), speech(1.5, 0.3), silence(1.0)]);
        assert_eq!(u.len(), 2);
        let sec = u[0].pcm.len() as f32 / RATE as f32;
        assert!((2.0..3.0).contains(&sec), "{sec}");
    }

    #[test]
    fn ignores_silence_and_clicks() {
        assert!(run(&[silence(3.0), speech(0.05, 0.5), silence(3.0)]).is_empty());
    }

    #[test]
    fn long_monologue_is_cut_without_losing_audio() {
        let u = run(&[silence(0.5), speech(30.0, 0.3), silence(1.0)]);
        assert!(u.len() >= 3);
        assert!(u.iter().all(|x| x.pcm.len() <= HARD_MAX));
        let total: usize = u.iter().map(|x| x.pcm.len()).sum();
        assert!(total >= 30 * RATE, "{total}");
    }

    #[test]
    fn ducked_audio_is_still_heard_and_normalized() {
        let u = run(&[silence(1.0), speech(2.0, 0.03), silence(1.0)]);
        assert_eq!(u.len(), 1);
        assert!(u[0].pcm.iter().fold(0f32, |m, x| m.max(x.abs())) > 0.5);
    }

    #[test]
    fn any_voice_becomes_16_khz() {
        let mut w = wav(&vec![0.5; 22_050]);
        w[24..28].copy_from_slice(&22_050u32.to_le_bytes());
        assert_eq!(to_speech(&w).unwrap().len(), wav(&vec![0.5; 16_000]).len());
        assert!(to_speech(b"ID3").is_none());
    }

    #[test]
    fn downsampler_keeps_phase_between_calls() {
        let (mut a, mut b) = (vec![], vec![]);
        let data: Vec<f32> = (0..9600).map(|i| (i as f32 * 0.01).sin()).collect();
        Downsampler::default().push(&data, &mut a);
        let mut d = Downsampler::default();
        data.chunks(334).for_each(|c| d.push(c, &mut b));
        assert_eq!(a, b);
        assert_eq!(a.len(), 1600);
    }
}
