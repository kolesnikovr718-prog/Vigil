Что входит в Vigil и на каких условиях

Vigil.exe
  Библиотеки Rust          rust-libraries.txt. У библиотек под MPL-2.0 (adblock, symphonia) исходный код лежит
                           по указанным там адресам, Vigil его не менял.
  Стандартная библиотека   Rust, https://github.com/rust-lang/rust, MIT или Apache-2.0.
  SQLite                   https://sqlite.org, общественное достояние.
  Шрифты                   папка fonts, SIL Open Font License 1.1.

WebView2Loader.dll или тот же код внутри Vigil.exe
  Microsoft Edge WebView2 SDK, https://www.nuget.org/packages/Microsoft.Web.WebView2

    Copyright (C) Microsoft Corporation. All rights reserved.

    Redistribution and use in source and binary forms, with or without modification, are permitted provided that the
    following conditions are met:

       * Redistributions of source code must retain the above copyright notice, this list of conditions and the
         following disclaimer.
       * Redistributions in binary form must reproduce the above copyright notice, this list of conditions and the
         following disclaimer in the documentation and/or other materials provided with the distribution.
       * The name of Microsoft Corporation, or the names of its contributors may not be used to endorse or promote
         products derived from this software without specific prior written permission.

    THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS "AS IS" AND ANY EXPRESS OR IMPLIED WARRANTIES,
    INCLUDING, BUT NOT LIMITED TO, THE IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE
    DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT OWNER OR CONTRIBUTORS BE LIABLE FOR ANY DIRECT, INDIRECT, INCIDENTAL,
    SPECIAL, EXEMPLARY, OR CONSEQUENTIAL DAMAGES (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR
    SERVICES; LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND ON ANY THEORY OF LIABILITY,
    WHETHER IN CONTRACT, STRICT LIABILITY, OR TORT (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE
    OF THIS SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.

Установщик
  NSIS, https://nsis.sourceforge.io, лицензия zlib/libpng.
  Загрузчик WebView2 Runtime, если вложен: Microsoft, на условиях, которые Microsoft показывает для WebView2 Runtime.

В поставку не входит, скачивается самим Vigil по вашей кнопке
  whisper.cpp и llama.cpp  https://github.com/ggml-org, MIT.
  Модели речи Whisper      https://huggingface.co/ggerganov/whisper.cpp, MIT.
  Детектор голоса Silero   https://huggingface.co/ggml-org/whisper-vad, MIT.
  Модель перевода Hy-MT2   https://huggingface.co/tencent/Hy-MT2-1.8B-GGUF, Apache-2.0.
  Списки EasyList          https://easylist.to, GPL-3.0 или CC BY-SA 3.0. Скачиваются для блокировки рекламы.
