//! Что именно скачивает браузер. Версии и суммы SHA-256 закреплены здесь и меняются только вместе с программой.
//!
//! Как обновить: взять размер и `digest` файла со страницы релиза на GitHub, а для моделей `size` и `oid`
//! из указателя Git LFS на Hugging Face, затем проверить перевод с новыми файлами.

pub struct Pin {
    pub label: &'static str,
    pub file: &'static str,
    pub url: &'static str,
    pub size: u64,
    pub sha256: &'static str,
}

/// whisper.cpp v1.9.2
pub const WHISPER: Pin = Pin {
    label: "Движок распознавания",
    file: "whisper-bin-x64.zip",
    url: "https://github.com/ggml-org/whisper.cpp/releases/download/v1.9.2/whisper-bin-x64.zip",
    size: 8_194_445,
    sha256: "49dcc16de826f20bd53d44f947a1ae49dfa81f86cad67a64d80820cb192d674a",
};

/// llama.cpp b12939
pub const LLAMA_CPU: Pin = Pin {
    label: "Движок перевода",
    file: "llama-b12939-bin-win-cpu-x64.zip",
    url: "https://github.com/ggml-org/llama.cpp/releases/download/b12939/llama-b12939-bin-win-cpu-x64.zip",
    size: 25_586_205,
    sha256: "68a6b1fa1c3ed2ee6e0944fb2b377b6f751c6f6942d45d12ba186773332978be",
};
pub const LLAMA_VULKAN: Pin = Pin {
    label: "Движок перевода",
    file: "llama-b12939-bin-win-vulkan-x64.zip",
    url: "https://github.com/ggml-org/llama.cpp/releases/download/b12939/llama-b12939-bin-win-vulkan-x64.zip",
    size: 38_115_951,
    sha256: "c12b1deb323c3ec7158d6c16184fcd701b7da2ec5ad1c7d929c50931d3c14edf",
};

#[cfg(target_os = "macos")]
pub const LLAMA_MAC: Pin = if cfg!(target_arch = "aarch64") {
    Pin {
        label: "Движок перевода",
        file: "llama-b12939-bin-macos-arm64.tar.gz",
        url: "https://github.com/ggml-org/llama.cpp/releases/download/b12939/llama-b12939-bin-macos-arm64.tar.gz",
        size: 17_064_534,
        sha256: "040040768b96fb282c6529b8df45d4b09e63bfb94e895d550c2ef1bf3143a917",
    }
} else {
    Pin {
        label: "Движок перевода",
        file: "llama-b12939-bin-macos-x64.tar.gz",
        url: "https://github.com/ggml-org/llama.cpp/releases/download/b12939/llama-b12939-bin-macos-x64.tar.gz",
        size: 12_777_238,
        sha256: "d498bccf0c597adfda09a1c32b546c52ec5015dda067ccbf867169d206b60c63",
    }
};

macro_rules! whisper {
    ($file:literal, $size:literal, $sha:literal) => {
        Pin {
            label: "Модель речи",
            file: $file,
            url: concat!("https://huggingface.co/ggerganov/whisper.cpp/resolve/5359861c739e955e79d9a303bcbc70fb988958b1/", $file),
            size: $size,
            sha256: $sha,
        }
    };
}

static SPEECH: [Pin; 3] = [
    whisper!("ggml-base-q5_1.bin", 59_707_625, "422f1ae452ade6f30a004d7e5c6a43195e4433bc370bf23fac9cc591f01a8898"),
    whisper!("ggml-small-q5_1.bin", 190_085_487, "ae85e4a935d7a567bd102fe55afc16bb595bdb618e11b2fc7591bc08120411bb"),
    whisper!("ggml-large-v3-turbo-q5_0.bin", 574_041_195, "394221709cd5ad1f40c46e6031ca61bce88931e6e088c188294c6d5a55ffa7e2"),
];

macro_rules! translator {
    ($repo:literal, $file:literal, $size:literal, $sha:literal) => {
        Pin { label: "Модель перевода", file: $file, url: concat!("https://huggingface.co/tencent/", $repo, "/", $file), size: $size, sha256: $sha }
    };
}

/// Модели перевода от лёгкой к точной: название в настройках и файл.
pub static TRANSLATORS: [(&str, Pin); 3] = [
    ("fast", translator!("Hy-MT2-1.8B-GGUF/resolve/a0c709d9fac510f2c807aa3af52872340dc37a4a", "Hy-MT2-1.8B-Q4_K_M.gguf", 1_133_080_448, "dc5f44fcf1fa496ee7ad725982c0c8c553a4de00259b53af84c4b89fb0c06699")),
    ("balanced", translator!("Hy-MT2-1.8B-GGUF/resolve/a0c709d9fac510f2c807aa3af52872340dc37a4a", "Hy-MT2-1.8B-Q8_0.gguf", 1_908_528_192, "5c3fe0b1408a5ceb0143184ef247b11b579c525f4b02b060e6c851bb76fef1a4")),
    ("best", translator!("Hy-MT2-7B-GGUF/resolve/0924f827befbb4f3db4cea8a07dc74fa94024662", "Hy-MT2-7B-Q4_K_M.gguf", 4_624_648_896, "9f96256500f3fc1ab4d64336b58f52a949a95ad7516b0c229476eef782f9f77b")),
];

pub fn translator(quality: &str) -> &'static Pin {
    &TRANSLATORS.iter().find(|t| t.0 == quality).unwrap_or(&TRANSLATORS[0]).1
}

/// Всё, что ложится в папку моделей.
pub fn models() -> impl Iterator<Item = &'static Pin> {
    SPEECH.iter().chain(TRANSLATORS.iter().map(|t| &t.1)).chain([&DETECTOR])
}

/// Детектор голоса Silero: по нему движок речи пропускает музыку и шум, не запуская распознавание.
pub static DETECTOR: Pin = Pin {
    label: "Детектор голоса",
    file: "ggml-silero-v6.2.0.bin",
    url: "https://huggingface.co/ggml-org/whisper-vad/resolve/9ffd54a1e1ee413ddf265af9913beaf518d1639b/ggml-silero-v6.2.0.bin",
    size: 885_098,
    sha256: "2aa269b785eeb53a82983a20501ddf7c1d9c48e33ab63a41391ac6c9f7fb6987",
};

pub fn speech(quality: &str) -> &'static Pin {
    let file = super::engines::stt_file(quality);
    SPEECH.iter().find(|p| p.file == file).unwrap_or(&SPEECH[1])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pins_are_complete_and_never_point_to_a_moving_target() {
        for p in models().chain([&WHISPER, &LLAMA_CPU, &LLAMA_VULKAN]) {
            assert!(p.sha256.len() == 64 && p.sha256.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)), "{}", p.file);
            assert!(p.url.starts_with("https://") && p.url.ends_with(p.file) && p.size > 1 << 19, "{}", p.file);
            assert!(!p.url.contains("/main/") && !p.url.contains("/latest/"), "{}", p.file);
        }
        for q in ["fast", "balanced", "best"] {
            assert_eq!(speech(q).file, super::super::engines::stt_file(q));
        }
    }
}
