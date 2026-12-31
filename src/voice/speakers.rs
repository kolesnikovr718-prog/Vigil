//! Кто говорит. Нужен, чтобы у разных людей в видео были разные голоса перевода.
//!
//! Это не опознание личности: фразы сравниваются между собой по высоте и окраске голоса, номера живут до
//! остановки перевода и никуда не записываются.
use super::segment::RATE;

/// Больше голосов ухо в переводе всё равно не различит.
const MOST: usize = 4;
const BANDS: [f32; 9] = [200.0, 350.0, 550.0, 850.0, 1250.0, 1800.0, 2600.0, 3700.0, 5200.0];

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Who {
    /// Номер говорящего по порядку появления.
    pub n: usize,
    /// Высокий голос, обычно женский или детский.
    pub high: bool,
    /// Который по счёту среди голосов своей высоты.
    pub slot: usize,
}

impl Who {
    /// По субтитрам высоту голоса не узнать: просто чередуем.
    pub fn named(n: usize) -> Self {
        Who { n, high: n % 2 == 1, slot: n / 2 }
    }
}

/// Каким голосом говорить: номер в списке и высота. `high` — высокие ли голоса списка, `mine` — выбранный человеком.
pub fn cast(high: &[bool], mine: usize, who: Who) -> (usize, f64) {
    // Выбранный голос достаётся первому подходящему по высоте.
    let mut fit: Vec<usize> = (0..high.len()).filter(|&i| high[i] == who.high).collect();
    fit.sort_by_key(|&i| i != mine);
    if fit.is_empty() {
        // Подходящих нет: меняем высоту того, что есть.
        let k = if who.high { 1.28 } else { 0.78 };
        return (mine, k * (1.0 - 0.09 * who.slot as f64));
    }
    // Голосов меньше, чем людей: различаем их высотой.
    let round = who.slot / fit.len();
    (fit[who.slot % fit.len()], [1.0, if who.high { 1.16 } else { 0.86 }, if who.high { 0.9 } else { 1.1 }][round.min(2)])
}

#[derive(Clone, Debug)]
struct Print {
    /// Высота в октавах.
    pitch: f32,
    /// Окраска: как энергия распределена по полосам, без общей громкости.
    tint: [f32; BANDS.len()],
}

struct Person {
    print: Print,
    heard: f32,
    /// Решается один раз: голос перевода не должен меняться посреди разговора.
    high: bool,
    slot: usize,
}

#[derive(Default)]
pub struct Room {
    people: Vec<Person>,
    last: Who,
}

/// Высота голоса в кадре: повтор волны через 1/60…1/400 секунды.
fn pitch(frame: &[f32]) -> Option<f32> {
    let n = frame.len();
    let mean = frame.iter().sum::<f32>() / n as f32;
    let x: Vec<f32> = frame.iter().map(|v| v - mean).collect();
    let (lo, hi) = (RATE as usize / 400, RATE as usize / 65);
    let half = n - hi;
    let power = |from: usize| x[from..from + half].iter().map(|v| v * v).sum::<f32>();
    let e0 = power(0);
    if e0 / (half as f32) < 1e-6 {
        return None;
    }
    let r: Vec<f32> = (lo..=hi).map(|d| x[..half].iter().zip(&x[d..]).map(|(a, b)| a * b).sum::<f32>() / (e0 * power(d)).sqrt().max(1e-9)).collect();
    let best = r.iter().copied().fold(0.0, f32::max);
    if best < 0.6 {
        return None;
    }
    // Первый почти такой же сильный пик: иначе голос казался бы вдвое ниже.
    let i = (1..r.len() - 1).find(|&i| r[i] > best * 0.9 && r[i] >= r[i - 1] && r[i] >= r[i + 1])?;
    Some(RATE as f32 / (lo + i) as f32)
}

/// Энергия вокруг частоты (алгоритм Гёрцеля).
fn tone(x: &[f32], f: f32) -> f32 {
    let w = 2.0 * (std::f32::consts::TAU * f / RATE as f32).cos();
    let (mut a, mut b) = (0.0f32, 0.0f32);
    for (i, v) in x.iter().enumerate() {
        let win = 0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / x.len() as f32).cos();
        (a, b) = (v * win + w * a - b, a);
    }
    a * a + b * b - w * a * b
}

fn print(pcm: &[f32]) -> Option<(Print, f32)> {
    let size = RATE as usize / 20;
    let mut pitches = vec![];
    let mut sum = [0.0f32; BANDS.len()];
    for f in pcm.chunks_exact(size) {
        let Some(p) = pitch(f) else { continue };
        pitches.push(p);
        for (s, band) in sum.iter_mut().zip(BANDS) {
            // Несколько точек на полосу: одиночная попала бы между гармониками.
            *s += [0.88, 0.94, 1.0, 1.06, 1.12].iter().map(|k| tone(f, band * k)).sum::<f32>();
        }
    }
    // Меньше четверти секунды голоса: судить не по чему.
    if pitches.len() < 5 {
        return None;
    }
    pitches.sort_by(f32::total_cmp);
    let mut tint = sum.map(|s| (s / pitches.len() as f32 + 1e-9).log10());
    let mean = tint.iter().sum::<f32>() / tint.len() as f32;
    tint.iter_mut().for_each(|t| *t -= mean);
    Some((Print { pitch: pitches[pitches.len() / 2].log2(), tint }, pitches.len() as f32 * 0.05))
}

fn far(a: &Print, b: &Print) -> f32 {
    let tint = a.tint.iter().zip(&b.tint).map(|(x, y)| (x - y).powi(2)).sum::<f32>() / a.tint.len() as f32;
    // Полтона туда-сюда бывает у одного человека, четверть октавы уже редкость.
    ((a.pitch - b.pitch).abs() / 0.28).powi(2) + tint / 0.16
}

impl Room {
    pub fn hear(&mut self, pcm: &[f32]) -> Who {
        let Some((p, secs)) = print(pcm) else { return self.last };
        let near = self.people.iter().enumerate().map(|(i, x)| (i, far(&x.print, &p))).min_by(|a, b| a.1.total_cmp(&b.1));
        let n = match near {
            Some((i, d)) if d < 1.6 => i,
            // Короткая реплика не повод завести нового человека: слишком легко ошибиться.
            Some((i, _)) if secs < 0.6 || self.people.len() >= MOST => i,
            _ => {
                let high = p.pitch > 165f32.log2();
                let slot = self.people.iter().filter(|x| x.high == high).count();
                self.people.push(Person { print: p.clone(), heard: 0.0, high, slot });
                self.people.len() - 1
            }
        };
        let x = &mut self.people[n];
        // Чем дольше слушаем человека, тем меньше одна фраза меняет представление о нём.
        let k = secs / (x.heard + secs).min(12.0).max(secs);
        if near.is_none_or(|(i, d)| i != n || d < 2.5) {
            x.print.pitch += (p.pitch - x.print.pitch) * k;
            for (a, b) in x.print.tint.iter_mut().zip(p.tint) {
                *a += (b - *a) * k;
            }
            x.heard += secs;
        }
        self.last = Who { n, high: x.high, slot: x.slot };
        self.last
    }
}

/// Говорящий, названный прямо в субтитрах: «ИМЯ: реплика», «[Имя] реплика», «>> новая реплика».
#[derive(Default)]
pub struct Cast {
    names: Vec<String>,
    now: usize,
}

impl Cast {
    /// Возвращает номер говорящего и текст без пометки.
    pub fn read<'a>(&mut self, line: &'a str) -> (usize, &'a str) {
        let t = line.trim();
        if let Some(rest) = t.strip_prefix(">>") {
            let rest = rest.trim_start_matches('>').trim();
            let (n, text) = self.read(rest);
            if text.len() == rest.len() {
                // Имени нет: известно только, что заговорил другой.
                self.now = if self.now == 0 { 1 } else { 0 };
                return (self.now, rest);
            }
            return (n, text);
        }
        let named = t
            .strip_prefix('[')
            .and_then(|x| x.split_once(']'))
            .filter(|(n, r)| !r.trim().is_empty() && plain(n))
            .or_else(|| t.split_once(':').filter(|(n, r)| r.starts_with(' ') && !r.trim().is_empty() && plain(n) && n.chars().filter(|c| c.is_alphabetic()).all(char::is_uppercase)));
        let Some((name, rest)) = named else { return (self.now, t) };
        let name = name.trim().to_uppercase();
        self.now = match self.names.iter().position(|n| *n == name) {
            Some(i) => i,
            None => {
                self.names.push(name);
                self.names.len() - 1
            }
        } % MOST;
        (self.now, rest.trim())
    }
}

/// Похоже на имя, а не на обычные слова перед двоеточием.
fn plain(n: &str) -> bool {
    let n = n.trim();
    (2..=24).contains(&n.chars().count()) && n.split_whitespace().count() <= 3 && n.chars().all(|c| c.is_alphanumeric() || " .'-".contains(c)) && n.chars().any(char::is_alphabetic)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Искусственный голос: импульсы с заданной высотой через три резонанса, как у гласной.
    fn voice(f0: f32, formants: [f32; 3], secs: f32, seed: u32) -> Vec<f32> {
        let n = (secs * RATE as f32) as usize;
        let (mut out, mut phase, mut rnd) = (vec![0.0f32; n], 0.0f32, seed);
        let mut state = [(0.0f32, 0.0f32); 3];
        for (i, o) in out.iter_mut().enumerate() {
            let t = i as f32 / RATE as f32;
            phase += f0 * (1.0 + 0.03 * (t * 9.0 + seed as f32).sin()) / RATE as f32;
            rnd = rnd.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let mut x = if phase >= 1.0 { phase -= 1.0; 1.0 } else { 0.0 } + (rnd >> 16) as f32 / 65536.0 * 0.004;
            for (s, f) in state.iter_mut().zip(formants) {
                let r = 0.97f32;
                let y = x + 2.0 * r * (std::f32::consts::TAU * f * (1.0 + 0.04 * (t * 3.0 + seed as f32).cos()) / RATE as f32).cos() * s.0 - r * r * s.1;
                (s.1, s.0) = (s.0, y);
                x = y * 0.25;
            }
            *o = x * 0.5;
        }
        out
    }
    const HIM: (f32, [f32; 3]) = (115.0, [600.0, 1100.0, 2400.0]);
    const HER: (f32, [f32; 3]) = (215.0, [750.0, 1500.0, 2900.0]);
    const OLD: (f32, [f32; 3]) = (88.0, [450.0, 900.0, 2100.0]);
    fn say(v: (f32, [f32; 3]), seed: u32) -> Vec<f32> {
        voice(v.0, v.1, 1.8, seed)
    }

    #[test]
    fn pitch_is_measured() {
        for f in [90.0, 130.0, 180.0, 240.0] {
            let p = print(&voice(f, HIM.1, 1.0, 3)).unwrap().0.pitch.exp2();
            assert!((p / f - 1.0).abs() < 0.06, "{f}: {p}");
        }
    }

    #[test]
    fn a_dialogue_gets_steady_voices() {
        let mut r = Room::default();
        let got: Vec<Who> = [HIM, HER, HIM, HIM, HER, OLD, HIM, HER, OLD].iter().zip(1..).map(|(v, i)| r.hear(&say(*v, i))).collect();
        assert_eq!(got.iter().map(|w| w.n).collect::<Vec<_>>(), [0, 1, 0, 0, 1, 2, 0, 1, 2]);
        assert!(got[1].high && !got[0].high);
    }

    #[test]
    fn one_person_stays_one_person() {
        let mut r = Room::default();
        for i in 1..20 {
            // Интонация гуляет в пределах трёх полутонов.
            let f = HIM.0 * (1.0 + 0.09 * ((i * 7 % 5) as f32 - 2.0) / 2.0);
            assert_eq!(r.hear(&voice(f, HIM.1, 1.2, i)).n, 0, "фраза {i}");
        }
        // Шум, тишина и короткий возглас нового человека не заводят.
        assert_eq!(r.hear(&vec![0.0; 16000]).n, 0);
        assert_eq!(r.hear(&voice(HER.0, HER.1, 0.4, 5)).n, 0);
    }

    #[test]
    fn number_of_people_is_limited() {
        let mut r = Room::default();
        for (i, f) in [80.0, 120.0, 170.0, 240.0, 330.0, 100.0, 200.0].into_iter().enumerate() {
            assert!(r.hear(&voice(f, [400.0 + 60.0 * i as f32, 1000.0 + 150.0 * i as f32, 2400.0], 1.5, i as u32 + 1)).n < MOST);
        }
    }

    /// Настоящие записи: файлы f32 16 кГц, имя после «_» — кто говорит. VIGIL_TEST_VOICES — папка с ними.
    #[test]
    #[ignore = "нужны записи"]
    fn recorded_dialogue() {
        let Ok(d) = std::env::var("VIGIL_TEST_VOICES") else { return };
        let mut f: Vec<_> = std::fs::read_dir(d).unwrap().map(|e| e.unwrap().path()).collect();
        f.sort();
        let mut r = Room::default();
        for p in f {
            let pcm: Vec<f32> = std::fs::read(&p).unwrap().chunks_exact(4).map(|b| f32::from_le_bytes(b.try_into().unwrap())).collect();
            let (x, _) = print(&pcm).unwrap();
            let d: Vec<String> = r.people.iter().map(|q| format!("{:.2}", far(&q.print, &x))).collect();
            println!("{} -> {:?}, {:.0} Гц, расстояния {d:?}", p.file_stem().unwrap().to_string_lossy(), r.hear(&pcm), x.pitch.exp2());
        }
    }

    #[test]
    fn everyone_gets_own_voice() {
        let (m, w) = (|slot| Who { n: 0, high: false, slot }, |slot| Who { n: 0, high: true, slot });
        // Два мужских и один женский, выбран второй мужской.
        let v = [false, false, true];
        assert_eq!([cast(&v, 1, m(0)), cast(&v, 1, m(1)), cast(&v, 1, w(0))], [(1, 1.0), (0, 1.0), (2, 1.0)]);
        assert_eq!(cast(&v, 1, w(1)).0, 2);
        assert_ne!(cast(&v, 1, w(1)).1, 1.0, "второй женщине голос того же диктора, но другой высоты");
        // Единственный голос в системе.
        let all: std::collections::HashSet<String> = [m(0), m(1), w(0), w(1)].iter().map(|x| format!("{:?}", cast(&[false], 0, *x))).collect();
        assert_eq!(all.len(), 4);
    }

    #[test]
    fn names_in_subtitles() {
        let mut c = Cast::default();
        assert_eq!(c.read("ANNA: Where are you?"), (0, "Where are you?"));
        assert_eq!(c.read("Still here."), (0, "Still here."));
        assert_eq!(c.read("[Mark] I'm late."), (1, "I'm late."));
        assert_eq!(c.read("ANNA: Again?"), (0, "Again?"));
        assert_eq!(c.read(">> So what?"), (1, "So what?"));
        assert_eq!(c.read(">> ANNA: Yes."), (0, "Yes."));
        // Обычные двоеточия, время и описания звука именами не считаются.
        for t in ["Note: this matters", "It is 12:30 now", "[music]", "https://a.b/c: d"] {
            assert_eq!(c.read(t), (0, t));
        }
    }
}
