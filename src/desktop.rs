//! Native window operations. No shell, command lines or force-kill.
use super::{native, pid, title, Reply, Session};
use serde::Deserialize;
use serde_json::{json, Value};
use std::{
    mem::size_of,
    path::PathBuf,
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};
use windows_sys::Win32::{
    Foundation::*,
    System::{Diagnostics::ToolHelp::*, Threading::*},
    UI::WindowsAndMessaging::*,
};

pub fn processes() -> Reply {
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap == INVALID_HANDLE_VALUE {
            return Err("Cannot list processes.".into());
        }
        let mut p = PROCESSENTRY32W::default();
        p.dwSize = size_of::<PROCESSENTRY32W>() as u32;
        let mut out = vec![];
        let mut ok = Process32FirstW(snap, &mut p);
        while ok != 0 {
            let end = p
                .szExeFile
                .iter()
                .position(|c| *c == 0)
                .unwrap_or(p.szExeFile.len());
            out.push(
                json!({"pid":p.th32ProcessID,"exe":String::from_utf16_lossy(&p.szExeFile[..end])}),
            );
            ok = Process32NextW(snap, &mut p);
        }
        let _ = CloseHandle(snap);
        Ok(Value::Array(out))
    }
}
pub unsafe fn info(h: HWND) -> Value {
    let mut r = RECT::default();
    let mut c = RECT::default();
    GetWindowRect(h, &mut r);
    GetClientRect(h, &mut c);
    let w = windows::Win32::Foundation::HWND(h);
    let id = pid(w);
    let proc = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, id);
    let mut path = [0u16; 1024];
    let mut len = path.len() as u32;
    let mut exe = String::new();
    if !proc.is_null() {
        if QueryFullProcessImageNameW(proc, 0, path.as_mut_ptr(), &mut len) != 0 {
            exe = String::from_utf16_lossy(&path[..len as usize])
                .rsplit('\\')
                .next()
                .unwrap_or_default()
                .to_string();
        }
        CloseHandle(proc);
    }
    let state = if IsIconic(h) != 0 {
        "minimized"
    } else if IsZoomed(h) != 0 {
        "maximized"
    } else {
        "normal"
    };
    json!({"hwnd":h as isize,"pid":id,"exe":exe,"title":title(w),"active":GetForegroundWindow()==h,"state":state,
 "x":r.left,"y":r.top,"width":r.right-r.left,"height":r.bottom-r.top,"clientWidth":c.right,"clientHeight":c.bottom})
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Target {
    pub hwnd: isize,
    pub pid: u32,
    pub title: String,
}
impl Target {
    pub(super) unsafe fn check(&self, s: &Session) -> Result<HWND, String> {
        let w = native(self.hwnd);
        let h = w.0;
        if self.pid == 0
            || self.pid == s.exclude
            || self.pid == std::process::id()
            || pid(w) != self.pid
            || IsWindowVisible(h) == 0
            || GetAncestor(h, GA_ROOT) != h
            || self.title.is_empty()
            || title(w) != self.title
            || h == GetShellWindow()
        {
            return Err(
                "Target changed or unavailable. Refresh windows and select it again.".into(),
            );
        }
        Ok(h)
    }
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Bounds {
    x: i32,
    y: i32,
    width: i32,
    height: i32,
}
pub unsafe fn wait(mut test: impl FnMut() -> bool) -> bool {
    let start = Instant::now();
    while !test() {
        if start.elapsed() > Duration::from_millis(950) || super::cancelled() {
            return false;
        }
        thread::sleep(Duration::from_millis(18))
    }
    true
}
pub unsafe fn activate(h: HWND) -> Result<(), String> {
    if IsIconic(h) != 0 {
        ShowWindowAsync(h, SW_RESTORE);
        wait(|| IsIconic(h) == 0);
    }
    if GetForegroundWindow() != h {
        SetForegroundWindow(h);
    }
    if !wait(|| GetForegroundWindow() == h && IsIconic(h) == 0) {
        return Err("Windows denied focus. Activate the target, then try again.".into());
    }
    Ok(())
}
pub unsafe fn manage(s: &Session, t: Target, action: &str, bounds: Option<Bounds>) -> Reply {
    let h = t.check(s)?;
    let mut matched = true;
    let ok = match action {
        "focus" => {
            activate(h)?;
            true
        }
        "close" => {
            if PostMessageW(h, WM_CLOSE, 0, 0) == 0 {
                return Err("Close request denied.".into());
            }
            let closed = wait(|| {
                IsWindow(h) == 0 || pid(native(t.hwnd)) != t.pid || IsWindowVisible(h) == 0
            });
            return Ok(json!({"closed":closed,"verified":closed}));
        }
        "restore" | "minimize" | "maximize" => {
            let mode = match action {
                "restore" => SW_RESTORE,
                "maximize" => SW_MAXIMIZE,
                _ => SW_MINIMIZE,
            };
            ShowWindowAsync(h, mode);
            wait(|| match action {
                "minimize" => IsIconic(h) != 0,
                "maximize" => IsZoomed(h) != 0 && IsIconic(h) == 0,
                _ => IsIconic(h) == 0 && IsZoomed(h) == 0,
            })
        }
        "bounds" => {
            let b = bounds.ok_or("Missing dimensions.")?;
            if !(120..=16384).contains(&b.width)
                || !(80..=16384).contains(&b.height)
                || b.x.unsigned_abs() > 100000
                || b.y.unsigned_abs() > 100000
            {
                return Err("Invalid size or position.".into());
            }
            let rect = RECT {
                left: b.x,
                top: b.y,
                right: b.x + b.width,
                bottom: b.y + b.height,
            };
            let title_area = RECT {
                bottom: b.y + 30,
                ..rect
            };
            use windows_sys::Win32::Graphics::Gdi::{MonitorFromRect, MONITOR_DEFAULTTONULL};
            if MonitorFromRect(&title_area, MONITOR_DEFAULTTONULL).is_null() {
                return Err("Keep the title bar on a monitor.".into());
            }
            if IsZoomed(h) != 0 || IsIconic(h) != 0 {
                ShowWindowAsync(h, SW_RESTORE);
                if !wait(|| IsIconic(h) == 0 && IsZoomed(h) == 0) {
                    return Err("Restore the window first.".into());
                }
            }
            if SetWindowPos(
                h,
                std::ptr::null_mut(),
                b.x,
                b.y,
                b.width,
                b.height,
                SWP_NOZORDER | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS,
            ) == 0
            {
                return Err("Move or resize denied.".into());
            }
            matched = wait(|| {
                let mut r = RECT::default();
                GetWindowRect(h, &mut r) != 0
                    && r.left.abs_diff(rect.left) <= 2
                    && r.right.abs_diff(rect.right) <= 2
                    && r.top.abs_diff(rect.top) <= 2
                    && r.bottom.abs_diff(rect.bottom) <= 2
            });
            true
        }
        _ => return Err("Unsupported window operation.".into()),
    };
    if !ok {
        return Err("Window did not reach the requested state.".into());
    }
    Ok(json!({"verified":matched,"window":info(h)}))
}
pub fn launch(path: String) -> Reply {
    let p = match path.as_str() {
        "lab" => std::env::current_exe()
            .map_err(|e| e.to_string())?
            .with_file_name("BranchLab.exe"),
        "notepad" => PathBuf::from(std::env::var_os("SystemRoot").ok_or("No Windows directory.")?)
            .join("System32")
            .join("notepad.exe"),
        _ => PathBuf::from(path),
    };
    if !p.is_absolute()
        || p.to_string_lossy().starts_with(r"\\")
        || !p.extension().is_some_and(|e| e.eq_ignore_ascii_case("exe"))
        || !p.is_file()
    {
        return Err("Choose an existing local .exe file without arguments.".into());
    }
    let child = Command::new(&p)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("Unable to start application: {e}"))?;
    Ok(json!({"pid":child.id()}))
}
