//! С какими параметрами запускаются локальные движки. Здесь только то, что умеют whisper-server и llama-server.
use crate::config::Voice;
use serde_json::{json, Value};

#[derive(Clone, Debug, PartialEq)]
pub struct Plan {
    /// eco | balanced | fast
    pub preset: String,
    pub threads: usize,
    /// Сколько переводов идёт одновременно (`-np`).
    pub parallel: usize,
    /// Модель речи: fast | balanced | best
    pub quality: String,
    pub gpu: bool,
    /// Экономный режим хотел маленькую модель речи, но она не скачана.
    pub no_small: bool,
}

/// Места на один перевод: вопрос, подсказки словаря и ответ.
const CONTEXT: usize = 4096;

impl Plan {
    pub fn new(v: &Voice, preset: &str, cores: usize, has_small: bool) -> Self {
        let (threads, parallel) = match preset {
            "eco" => ((cores / 4).clamp(1, 4), 1),
            "fast" => ((cores * 3 / 4).clamp(2, 12), 2),
            // Так Vigil запускал движки до версии 0.8.
            _ => ((cores / 2).clamp(2, 8), 2),
        };
        let small = preset == "eco" && v.stt_quality != "fast";
        Self {
            preset: if matches!(preset, "eco" | "fast") { preset.into() } else { "balanced".into() },
            threads,
            parallel,
            quality: if small && has_small { "fast".into() } else { v.stt_quality.clone() },
            gpu: v.use_gpu,
            no_small: small && !has_small,
        }
    }

    pub fn context(&self) -> usize {
        CONTEXT * self.parallel
    }

    pub fn json(&self) -> Value {
        json!({"preset": self.preset, "threads": self.threads, "parallel": self.parallel, "quality": self.quality, "gpu": self.gpu, "no_small": self.no_small})
    }
}

/// Что движок рассказал о себе при запуске.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Device {
    /// Название видеокарты; пусто — процессор.
    pub name: String,
    pub layers: Option<(u32, u32)>,
}

impl Device {
    /// Читает строку журнала движка. Ничего, кроме сведений об ускорении, из неё не берётся.
    pub fn learn(&mut self, line: &str) {
        if let Some(r) = line.split("using device ").nth(1) {
            // llama.cpp: «using device Vulkan0 (NVIDIA GeForce RTX 3060) (…) - 11000 MiB free»
            let name = r.split_once('(').and_then(|(_, x)| x.split_once(')')).map_or(r, |x| x.0);
            self.name = name.trim().chars().take(80).collect();
        } else if let Some(r) = line.split("offloaded ").nth(1) {
            let mut n = r.split([' ', '/']).filter_map(|x| x.parse().ok());
            if let (Some(a), Some(b)) = (n.next(), n.next()) {
                self.layers = Some((a, b));
            }
        } else if let Some(r) = line.split("whisper_backend_init_gpu: using ").nth(1) {
            self.name = r.trim_end_matches(" backend").trim().chars().take(80).collect();
        }
    }

    pub fn on_gpu(&self) -> bool {
        !self.name.is_empty() && self.layers.is_none_or(|l| l.0 > 0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn balanced_starts_engines_as_before() {
        let v = Voice::default();
        for (cores, threads) in [(2, 2), (8, 4), (16, 8), (32, 8)] {
            let p = Plan::new(&v, "balanced", cores, true);
            assert_eq!((p.threads, p.parallel, p.context(), p.quality.as_str(), p.gpu), (threads, 2, 8192, "balanced", true));
        }
    }

    #[test]
    fn presets_differ_and_keep_the_users_choices() {
        let v = Voice { stt_quality: "best".into(), use_gpu: false, ..Voice::default() };
        let (e, f) = (Plan::new(&v, "eco", 16, true), Plan::new(&v, "fast", 16, true));
        assert_eq!((e.threads, e.parallel, e.quality.as_str()), (4, 1, "fast"));
        assert_eq!((f.threads, f.parallel, f.quality.as_str()), (12, 2, "best"));
        assert!(!e.gpu && !f.gpu);
        let no = Plan::new(&v, "eco", 16, false);
        assert_eq!((no.quality.as_str(), no.no_small), ("best", true));
    }

    #[test]
    fn learns_the_device_from_engine_logs() {
        let mut d = Device::default();
        d.learn("llama_prepare_model_devices: using device Vulkan0 (NVIDIA GeForce RTX 3060) (0000:01:00.0) - 11264 MiB free");
        d.learn("load_tensors: offloaded 33/33 layers to GPU");
        assert_eq!((d.name.as_str(), d.layers, d.on_gpu()), ("NVIDIA GeForce RTX 3060", Some((33, 33)), true));
        let mut c = Device::default();
        c.learn("load_tensors: offloaded 0/33 layers to GPU");
        c.learn("whisper_backend_init_gpu: no GPU found");
        assert!(!c.on_gpu());
        let mut w = Device::default();
        w.learn("whisper_backend_init_gpu: using Vulkan0 backend");
        assert_eq!(w.name, "Vulkan0");
    }
}
