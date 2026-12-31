//! Подставная игра для проверок Vigil.
//!
//!     vigil-stand game windowed|borderless|exclusive <секунды> <журнал>
//!     vigil-stand measure <секунды> <журнал> <подпись>
//!
//! Игра рисует кадры через Direct3D 11 и пишет в журнал щелчки, смену фокуса и частоту кадров.
//! Замер складывает процессы Vigil.exe из той же папки, что и сама программа, вместе с их WebView2.
#[cfg(not(windows))]
fn main() {
    eprintln!("только для Windows");
}

#[cfg(windows)]
fn main() -> windows::core::Result<()> {
    win::main()
}

#[cfg(windows)]
mod win {
    use std::collections::HashMap;
    use std::io::Write;
    use std::sync::Mutex;
    use std::time::{Duration, Instant};
    use windows::core::*;
    use windows::Win32::Foundation::*;
    use windows::Win32::Graphics::Direct3D::*;
    use windows::Win32::Graphics::Direct3D11::*;
    use windows::Win32::Graphics::Dxgi::Common::*;
    use windows::Win32::Graphics::Dxgi::*;
    use windows::Win32::System::Diagnostics::ToolHelp::*;
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::System::ProcessStatus::*;
    use windows::Win32::System::Threading::*;
    use windows::Win32::UI::HiDpi::*;
    use windows::Win32::UI::WindowsAndMessaging::*;

    static LOG: Mutex<Option<std::fs::File>> = Mutex::new(None);

    fn log(s: &str) {
        println!("{s}");
        if let Some(f) = LOG.lock().unwrap().as_mut() {
            let _ = writeln!(f, "{s}");
        }
    }

    pub fn main() -> Result<()> {
        let a: Vec<String> = std::env::args().collect();
        let secs = |i: usize| a.get(i).and_then(|s| s.parse().ok()).unwrap_or(20);
        let open = |i: usize| *LOG.lock().unwrap() = a.get(i).and_then(|p| std::fs::OpenOptions::new().create(true).append(true).open(p).ok());
        match a.get(1).map(String::as_str) {
            Some("game") => {
                open(4);
                game(a.get(2).map_or("borderless", String::as_str), secs(3))
            }
            Some("measure") => {
                open(3);
                measure(secs(2), a.get(4).map_or("", String::as_str));
                Ok(())
            }
            _ => {
                println!("vigil-stand game windowed|borderless|exclusive <секунды> <журнал>\nvigil-stand measure <секунды> <журнал> <подпись>");
                Ok(())
            }
        }
    }

    unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
        unsafe {
            match m {
                WM_LBUTTONDOWN => log(&format!("щелчок {} {}", (l.0 & 0xffff) as i16, (l.0 >> 16) as i16)),
                WM_ACTIVATE => log(if w.0 & 0xffff == 0 { "фокус ушёл" } else { "фокус у игры" }),
                WM_DESTROY => PostQuitMessage(0),
                _ => return DefWindowProcW(h, m, w, l),
            }
            LRESULT(0)
        }
    }

    /// Какие окна лежат над точкой, сверху вниз: класс, программа и расширенный стиль.
    fn over(x: i32, y: i32) {
        unsafe extern "system" fn each(h: HWND, l: LPARAM) -> BOOL {
            unsafe {
                let (p, out) = &mut *(l.0 as *mut (POINT, Vec<String>));
                let mut r = RECT::default();
                let _ = GetWindowRect(h, &mut r);
                if IsWindowVisible(h).as_bool() && p.x >= r.left && p.x < r.right && p.y >= r.top && p.y < r.bottom {
                    out.push(name(h));
                }
                BOOL::from(!out.last().is_some_and(|s| s.starts_with("VigilStand")))
            }
        }
        unsafe {
            let mut d: (POINT, Vec<String>) = (POINT { x, y }, vec![]);
            let _ = EnumWindows(Some(each), LPARAM(&mut d as *mut _ as isize));
            log(&format!("точка {x},{y}: щелчок получит [{}]; сверху вниз: {}", name(WindowFromPoint(d.0)), d.1.join(" > ")));
        }
    }

    fn name(h: HWND) -> String {
        unsafe {
            let (mut c, mut pid) = ([0u16; 128], 0u32);
            let n = GetClassNameW(h, &mut c) as usize;
            GetWindowThreadProcessId(h, Some(&mut pid));
            let exe = look(pid).map(|x| x.2.rsplit('\\').next().unwrap_or("").to_string()).unwrap_or_default();
            format!("{} {exe} {:08x}", String::from_utf16_lossy(&c[..n]), GetWindowLongPtrW(h, GWL_EXSTYLE) as u32)
        }
    }

    fn game(mode: &str, secs: u64) -> Result<()> {
        unsafe {
            let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
            let me: HINSTANCE = GetModuleHandleW(None)?.into();
            let class = w!("VigilStand");
            RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(proc), hInstance: me, lpszClassName: class, hCursor: LoadCursorW(None, IDC_ARROW)?, ..Default::default() });
            let (sw, sh) = (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN));
            let (style, x, y, w, h) = if mode == "windowed" { (WS_OVERLAPPEDWINDOW, sw / 6, sh / 6, sw * 2 / 3, sh * 2 / 3) } else { (WS_POPUP, 0, 0, sw, sh) };
            let hwnd = CreateWindowExW(WINDOW_EX_STYLE(0), class, w!("Vigil: подставная игра"), style | WS_VISIBLE, x, y, w, h, None, None, Some(me), None)?;
            let _ = SetForegroundWindow(hwnd);
            let desc = DXGI_SWAP_CHAIN_DESC {
                BufferDesc: DXGI_MODE_DESC { Width: w as u32, Height: h as u32, Format: DXGI_FORMAT_R8G8B8A8_UNORM, ..Default::default() },
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
                BufferCount: 1,
                OutputWindow: hwnd,
                Windowed: true.into(),
                // Старый способ показа: только он даёт настоящий эксклюзивный режим.
                SwapEffect: DXGI_SWAP_EFFECT_DISCARD,
                Flags: DXGI_SWAP_CHAIN_FLAG_ALLOW_MODE_SWITCH.0 as u32,
            };
            let (mut chain, mut dev, mut ctx) = (None, None, None);
            D3D11CreateDeviceAndSwapChain(None, D3D_DRIVER_TYPE_HARDWARE, HMODULE::default(), Default::default(), None, D3D11_SDK_VERSION, Some(&desc), Some(&mut chain), Some(&mut dev), None, Some(&mut ctx))?;
            let (chain, dev, ctx): (IDXGISwapChain, ID3D11Device, ID3D11DeviceContext) = (chain.unwrap(), dev.unwrap(), ctx.unwrap());
            log(&format!("игра {mode}: {w}x{h}"));
            if mode == "exclusive" {
                match chain.SetFullscreenState(true, None) {
                    Ok(()) => chain.ResizeBuffers(0, 0, 0, DXGI_FORMAT_UNKNOWN, DXGI_SWAP_CHAIN_FLAG_ALLOW_MODE_SWITCH)?,
                    Err(e) => log(&format!("эксклюзивный режим не включился: {e}")),
                }
            }
            let target = |chain: &IDXGISwapChain| -> Result<Option<ID3D11RenderTargetView>> {
                let back: ID3D11Texture2D = chain.GetBuffer(0)?;
                let mut v = None;
                dev.CreateRenderTargetView(&back, None, Some(&mut v))?;
                Ok(v)
            };
            let mut view = target(&chain)?;
            let (start, mut mark, mut frames, mut own) = (Instant::now(), Instant::now(), 0u32, mode == "exclusive");
            let mut m = MSG::default();
            'run: while start.elapsed() < Duration::from_secs(secs) {
                while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
                    if m.message == WM_QUIT {
                        break 'run;
                    }
                    let _ = TranslateMessage(&m);
                    DispatchMessageW(&m);
                }
                let t = start.elapsed().as_secs_f32();
                ctx.ClearRenderTargetView(view.as_ref().unwrap(), &[0.10 + 0.08 * t.sin(), 0.22 + 0.08 * (t * 0.7).cos(), 0.16, 1.0]);
                let _ = chain.Present(1, DXGI_PRESENT(0));
                frames += 1;
                if mode == "exclusive" {
                    let mut on = BOOL(0);
                    let _ = chain.GetFullscreenState(Some(&mut on), None);
                    if on.as_bool() != own {
                        own = on.as_bool();
                        log(if own { "эксклюзивный режим вернулся" } else { "эксклюзивный режим потерян" });
                        view = None;
                        ctx.ClearState();
                        chain.ResizeBuffers(0, 0, 0, DXGI_FORMAT_UNKNOWN, DXGI_SWAP_CHAIN_FLAG_ALLOW_MODE_SWITCH)?;
                        view = target(&chain)?;
                    }
                }
                if mark.elapsed() > Duration::from_secs(5) {
                    log(&format!("кадров в секунду: {:.0}", frames as f64 / mark.elapsed().as_secs_f64()));
                    for (x, y) in [(sw * 9 / 10, sh / 8), (sw / 8, sh * 7 / 8), (sw / 2, sh / 2)] {
                        over(x, y);
                    }
                    (mark, frames) = (Instant::now(), 0);
                }
            }
            let _ = chain.SetFullscreenState(false, None);
            log("игра закрыта");
            Ok(())
        }
    }

    struct Proc {
        name: String,
        mem: u64,
        cpu: u64,
    }

    fn look(pid: u32) -> Option<(u64, u64, String)> {
        unsafe {
            let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
            let mut m = PROCESS_MEMORY_COUNTERS_EX::default();
            let ok = GetProcessMemoryInfo(h, &mut m as *mut _ as *mut _, size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32).is_ok();
            let mut t = [FILETIME::default(); 4];
            let [a, b, k, u] = &mut t;
            let _ = GetProcessTimes(h, a, b, k, u);
            let mut buf = [0u16; 1024];
            let mut n = buf.len() as u32;
            let _ = QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut n);
            let _ = CloseHandle(h);
            let ns = |t: &FILETIME| (t.dwHighDateTime as u64) << 32 | t.dwLowDateTime as u64;
            ok.then(|| (m.PrivateUsage as u64, ns(&t[2]) + ns(&t[3]), String::from_utf16_lossy(&buf[..n as usize]).to_lowercase()))
        }
    }

    /// Vigil из этой же папки и всё, что он запустил.
    fn tree() -> HashMap<u32, Proc> {
        let here = std::env::current_exe().ok().and_then(|p| p.parent().map(|p| p.to_string_lossy().to_lowercase())).unwrap_or_default();
        let mut all: Vec<(u32, u32, String)> = vec![];
        unsafe {
            if let Ok(s) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) {
                let mut e = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
                let mut on = Process32FirstW(s, &mut e).is_ok();
                while on {
                    let n = e.szExeFile.iter().position(|c| *c == 0).unwrap_or(0);
                    all.push((e.th32ProcessID, e.th32ParentProcessID, String::from_utf16_lossy(&e.szExeFile[..n]).to_lowercase()));
                    on = Process32NextW(s, &mut e).is_ok();
                }
                let _ = CloseHandle(s);
            }
        }
        let mut mine: Vec<u32> = all.iter().filter(|p| p.2 == "vigil.exe" && look(p.0).is_some_and(|x| x.2.starts_with(&here))).map(|p| p.0).collect();
        loop {
            let more: Vec<u32> = all.iter().filter(|p| mine.contains(&p.1) && !mine.contains(&p.0)).map(|p| p.0).collect();
            if more.is_empty() {
                break;
            }
            mine.extend(more);
        }
        all.into_iter().filter(|p| mine.contains(&p.0)).filter_map(|p| look(p.0).map(|x| (p.0, Proc { name: p.2, mem: x.0, cpu: x.1 }))).collect()
    }

    fn measure(secs: u64, label: &str) {
        let (first, at) = (tree(), Instant::now());
        let (mut last, mut mem, mut top, mut n, mut cpu) = (first, 0u64, 0u64, 0u64, 0u64);
        while at.elapsed() < Duration::from_secs(secs) {
            std::thread::sleep(Duration::from_secs(1));
            let now = tree();
            let m: u64 = now.values().map(|p| p.mem).sum();
            cpu += now.iter().map(|(id, p)| p.cpu.saturating_sub(last.get(id).map_or(0, |l| l.cpu))).sum::<u64>();
            (mem, top, n, last) = (mem + m, top.max(m), n + 1, now);
        }
        let cores = std::thread::available_parallelism().map_or(1, |n| n.get()) as f64;
        let share = cpu as f64 / 1e7 / at.elapsed().as_secs_f64() * 100.0;
        let mut by: Vec<(&String, u64)> = last.values().map(|p| (&p.name, p.mem >> 20)).collect();
        by.sort_by_key(|p| std::cmp::Reverse(p.1));
        log(&format!(
            "{label}: процессор {:.1}% одного ядра ({:.2}% от всех {cores}), память в среднем {} МБ, наибольшая {} МБ, процессов {}, {} с. {by:?}",
            share, share / cores, (mem / n.max(1)) >> 20, top >> 20, last.len(), secs
        ));
    }
}
