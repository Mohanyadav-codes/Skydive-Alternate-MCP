//! Window-scoped input. Coordinates use physical client pixels, never desktop guesses.
use super::{
    desktop::{activate, Target},
    err, native, pid, private, Reply, Session,
};
use serde::Deserialize;
use serde_json::json;
use std::{
    mem::size_of,
    ptr::null_mut,
    thread,
    time::{Duration, Instant},
};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Gdi::ClientToScreen,
    UI::{
        Input::{KeyboardAndMouse::*, *},
        WindowsAndMessaging::*,
    },
};
type Check = Result<(), String>;

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Step {
    Move {
        x: i32,
        y: i32,
    },
    Click {
        x: i32,
        y: i32,
    },
    Double {
        x: i32,
        y: i32,
    },
    Right {
        x: i32,
        y: i32,
    },
    Scroll {
        x: i32,
        y: i32,
        ticks: i32,
    },
    Drag {
        x: i32,
        y: i32,
        to_x: i32,
        to_y: i32,
    },
    Type {
        text: String,
    },
    Key {
        keys: String,
    },
    Hold {
        keys: String,
        ms: u32,
    },
    Wait {
        ms: u32,
    },
    Focus {
        id: usize,
    },
    Element {
        id: usize,
    },
}
fn chord(keys: &str) -> Result<Vec<u16>, String> {
    let mut out = vec![];
    for part in keys.split('+') {
        let key = part.trim().to_ascii_uppercase();
        let k = match key.as_str() {
            "CTRL" => VK_CONTROL,
            "SHIFT" => VK_SHIFT,
            "ALT" => VK_MENU,
            "ENTER" => VK_RETURN,
            "TAB" => VK_TAB,
            "SPACE" => VK_SPACE,
            "BACKSPACE" => VK_BACK,
            "DELETE" => VK_DELETE,
            "LEFT" => VK_LEFT,
            "RIGHT" => VK_RIGHT,
            "UP" => VK_UP,
            "DOWN" => VK_DOWN,
            "HOME" => VK_HOME,
            "END" => VK_END,
            "PAGEUP" => VK_PRIOR,
            "PAGEDOWN" => VK_NEXT,
            "ESC" => VK_ESCAPE,
            "INSERT" => VK_INSERT,
            _ if key.len() == 1 && key.as_bytes()[0].is_ascii_alphanumeric() => {
                key.as_bytes()[0] as u16
            }
            _ if key.starts_with('F') => match key[1..].parse::<u16>() {
                Ok(n @ 1..=12) if n != 8 => VK_F1 + n - 1,
                _ => return Err("F8 is reserved. Use F1–F12 except F8.".into()),
            },
            _ => return Err(format!("Unknown key: {key}")),
        };
        if out.contains(&k)
            || out
                .last()
                .is_some_and(|v| !matches!(*v, VK_CONTROL | VK_SHIFT | VK_MENU))
        {
            return Err("Use modifiers followed by one key.".into());
        }
        out.push(k)
    }
    if out.contains(&VK_MENU)
        && out
            .iter()
            .any(|k| matches!(*k, VK_TAB | VK_ESCAPE | VK_F4 | VK_SPACE))
        || out.contains(&VK_CONTROL) && out.contains(&VK_ESCAPE)
    {
        return Err("Use the window panel to switch or close windows.".into());
    }
    Ok(out)
}
fn key(v: u16, up: bool) -> INPUT {
    let mut flags = if up { KEYEVENTF_KEYUP } else { 0 };
    if matches!(v, VK_PRIOR..=VK_DOWN | VK_INSERT | VK_DELETE) {
        flags |= KEYEVENTF_EXTENDEDKEY
    }
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: v,
                dwFlags: flags,
                ..Default::default()
            },
        },
    }
}
fn character(unit: u16, up: bool) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wScan: unit,
                dwFlags: KEYEVENTF_UNICODE | if up { KEYEVENTF_KEYUP } else { 0 },
                ..Default::default()
            },
        },
    }
}
fn mouse(flags: u32, data: i32) -> INPUT {
    INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT {
                dwFlags: flags,
                mouseData: data as u32,
                ..Default::default()
            },
        },
    }
}
fn send(inputs: &[INPUT]) -> Check {
    if unsafe {
        SendInput(
            inputs.len() as u32,
            inputs.as_ptr(),
            size_of::<INPUT>() as i32,
        )
    } == inputs.len() as u32
    {
        Ok(())
    } else {
        Err("Windows rejected input. Check application permissions.".into())
    }
}
#[derive(Default)]
struct Held(Vec<INPUT>);
impl Held {
    fn down(&mut self, input: INPUT, release: INPUT) -> Check {
        send(&[input])?;
        self.0.push(release);
        Ok(())
    }
    fn release(&mut self) -> Check {
        while let Some(i) = self.0.last() {
            send(&[*i])?;
            self.0.pop();
        }
        Ok(())
    }
}
impl Drop for Held {
    fn drop(&mut self) {
        for &i in self.0.iter().rev() {
            let _ = send(&[i]);
        }
    }
}

// Detect device activity only during a run. No key identities are examined or retained.
struct Monitor(HWND);
impl Monitor {
    unsafe fn start() -> Result<Self, String> {
        let w = CreateWindowExW(
            0,
            windows_sys::core::w!("STATIC"),
            null_mut(),
            0,
            0,
            0,
            0,
            0,
            HWND_MESSAGE,
            null_mut(),
            null_mut(),
            null_mut(),
        );
        if w.is_null() {
            return Err("Cannot create input monitor.".into());
        }
        let m = Self(w);
        if RegisterHotKey(w, 1, MOD_NOREPEAT, VK_F8.into()) == 0 {
            return Err("Global F8 is busy. Release that shortcut first.".into());
        }
        let devices = [2, 6].map(|u| RAWINPUTDEVICE {
            usUsagePage: 1,
            usUsage: u,
            dwFlags: RIDEV_INPUTSINK,
            hwndTarget: w,
        });
        if RegisterRawInputDevices(devices.as_ptr(), 2, size_of::<RAWINPUTDEVICE>() as u32) == 0 {
            return Err("Cannot detect user takeover.".into());
        }
        Ok(m)
    }
    unsafe fn interrupted(&self) -> bool {
        let mut msg = MSG::default();
        let mut hit = false;
        while PeekMessageW(&mut msg, self.0, 0, 0, PM_REMOVE) != 0 {
            if msg.message == WM_INPUT {
                // Ignore device notifications with no usable motion or button change.
                let mut data = RAWINPUT::default();
                let mut bytes = size_of::<RAWINPUT>() as u32;
                if GetRawInputData(
                    msg.lParam as _,
                    RID_INPUT,
                    &mut data as *mut _ as _,
                    &mut bytes,
                    size_of::<RAWINPUTHEADER>() as u32,
                ) == u32::MAX
                {
                    hit = true;
                } else if !data.header.hDevice.is_null() {
                    if data.header.dwType == RIM_TYPEMOUSE {
                        let m = data.data.mouse;
                        hit |= m.lLastX != 0 || m.lLastY != 0 || m.Anonymous.ulButtons != 0;
                    } else {
                        hit = true
                    }
                }
            }
            if msg.message == WM_HOTKEY {
                hit = true
            }
            DispatchMessageW(&msg);
        }
        hit || GetAsyncKeyState(VK_F8 as i32) < 0 || super::cancelled()
    }
}
impl Drop for Monitor {
    fn drop(&mut self) {
        unsafe {
            let remove = [2, 6].map(|u| RAWINPUTDEVICE {
                usUsagePage: 1,
                usUsage: u,
                dwFlags: RIDEV_REMOVE,
                hwndTarget: null_mut(),
            });
            RegisterRawInputDevices(remove.as_ptr(), 2, size_of::<RAWINPUTDEVICE>() as u32);
            UnregisterHotKey(self.0, 1);
            DestroyWindow(self.0);
        }
    }
}
struct Runner<'a> {
    s: &'a Session,
    monitor: Monitor,
    start: Instant,
}
impl Runner<'_> {
    unsafe fn check(&self) -> Check {
        if self.monitor.interrupted() {
            return Err("Stopped by user input.".into());
        }
        if self.start.elapsed() > Duration::from_secs(8) {
            return Err("Sequence exceeded 8 seconds.".into());
        }
        let w = native(self.s.hwnd);
        if GetForegroundWindow() != w.0 || pid(w) != self.s.owner || IsIconic(w.0) != 0 {
            return Err("Target lost focus. Remaining steps cancelled.".into());
        }
        Ok(())
    }
    unsafe fn pause(&self, ms: u32) -> Check {
        let until = Instant::now() + Duration::from_millis(ms.into());
        loop {
            self.check()?;
            if Instant::now() >= until {
                return Ok(());
            }
            thread::sleep(Duration::from_millis(6))
        }
    }
    unsafe fn at(&self, p: POINT) -> Check {
        self.check()?;
        if GetAncestor(WindowFromPoint(p), GA_ROOT) != native(self.s.hwnd).0 {
            return Err("Point outside target or covered by another window.".into());
        }
        Ok(())
    }
    unsafe fn point(&self, x: i32, y: i32) -> Result<POINT, String> {
        let h = native(self.s.hwnd).0;
        let mut r = RECT::default();
        let mut p = POINT { x, y };
        if GetClientRect(h, &mut r) == 0
            || x < 0
            || y < 0
            || x >= r.right
            || y >= r.bottom
            || ClientToScreen(h, &mut p) == 0
        {
            return Err("Point outside the client area.".into());
        }
        self.at(p)?;
        Ok(p)
    }
    unsafe fn move_to(&self, p: POINT) -> Check {
        self.at(p)?;
        if SetPhysicalCursorPos(p.x, p.y) == 0 {
            return Err("Could not position pointer.".into());
        }
        self.pause(12)?;
        self.cursor(p)
    }
    unsafe fn cursor(&self, p: POINT) -> Check {
        let mut q = POINT::default();
        if GetPhysicalCursorPos(&mut q) == 0 || p.x != q.x || p.y != q.y {
            return Err(format!(
                "Pointer moved. Action cancelled. Expected ({}, {}), got ({}, {}).",
                p.x, p.y, q.x, q.y
            ));
        }
        self.at(q)
    }
    unsafe fn click(&self, p: POINT, right: bool, double: bool) -> Check {
        self.move_to(p)?;
        let (down, up) = if right {
            (MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP)
        } else {
            (MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP)
        };
        for i in 0..if double { 2 } else { 1 } {
            if i != 0 {
                self.pause(50)?
            }
            self.cursor(p)?;
            let mut held = Held::default();
            held.down(mouse(down, 0), mouse(up, 0))?;
            held.release()?;
        }
        Ok(())
    }
    unsafe fn safe_focus(&self) -> Check {
        let el = self.s.api.GetFocusedElement().map_err(err)?;
        self.s.check_element(&el)?;
        self.check()
    }
    unsafe fn run(&self, step: &Step) -> Check {
        self.check()?;
        match step {
            Step::Move { x, y } => self.move_to(self.point(*x, *y)?)?,
            Step::Click { x, y } | Step::Double { x, y } | Step::Right { x, y } => self.click(
                self.point(*x, *y)?,
                matches!(step, Step::Right { .. }),
                matches!(step, Step::Double { .. }),
            )?,
            Step::Scroll { x, y, ticks } => {
                self.move_to(self.point(*x, *y)?)?;
                send(&[mouse(MOUSEEVENTF_WHEEL, ticks * 120)])?;
            }
            Step::Drag { x, y, to_x, to_y } => {
                let a = self.point(*x, *y)?;
                let b = self.point(*to_x, *to_y)?;
                self.move_to(a)?;
                let mut held = Held::default();
                held.down(mouse(MOUSEEVENTF_LEFTDOWN, 0), mouse(MOUSEEVENTF_LEFTUP, 0))?;
                for i in 1..=18 {
                    self.move_to(POINT {
                        x: a.x + (b.x - a.x) * i / 18,
                        y: a.y + (b.y - a.y) * i / 18,
                    })?
                }
                held.release()?;
            }
            Step::Type { text } => {
                self.safe_focus()?;
                for (i, c) in text.chars().enumerate() {
                    if i > 0 && i % 24 == 0 {
                        self.pause(12)?;
                        self.safe_focus()?
                    }
                    self.check()?;
                    let mut buf = [0u16; 2];
                    for &unit in c.encode_utf16(&mut buf).iter() {
                        send(&[character(unit, false), character(unit, true)])?
                    }
                }
            }
            Step::Key { keys } | Step::Hold { keys, .. } => {
                self.safe_focus()?;
                let mut held = Held::default();
                for v in chord(keys)? {
                    self.check()?;
                    held.down(key(v, false), key(v, true))?
                }
                if let Step::Hold { ms, .. } = step {
                    self.pause(*ms)?
                }
                held.release()?;
            }
            Step::Wait { ms } => self.pause(*ms)?,
            Step::Focus { id } | Step::Element { id } => {
                let entry = self.s.items.get(*id).ok_or("Unknown control.")?;
                let el = &entry.el;
                self.s.check_element(el)?;
                if private(el)
                    || !el.CurrentIsEnabled().map_err(err)?.as_bool()
                    || el.CurrentIsOffscreen().map_err(err)?.as_bool()
                    || super::short(el.CurrentName().map_err(err)?.to_string())
                        != entry.info["name"]
                {
                    return Err("Control changed or protected. Rescan.".into());
                }
                self.check()?;
                if matches!(step, Step::Focus { .. }) {
                    el.SetFocus().map_err(err)?;
                    self.pause(45)?;
                    if !el.CurrentHasKeyboardFocus().map_err(err)?.as_bool() {
                        return Err("Control did not receive keyboard focus.".into());
                    }
                } else {
                    let r = el.CurrentBoundingRectangle().map_err(err)?;
                    if r.right <= r.left || r.bottom <= r.top {
                        return Err("Control has no usable bounds.".into());
                    }
                    let p = POINT {
                        x: r.left + (r.right - r.left) / 2,
                        y: r.top + (r.bottom - r.top) / 2,
                    };
                    let hit = self
                        .s
                        .api
                        .ElementFromPoint(windows::Win32::Foundation::POINT { x: p.x, y: p.y })
                        .map_err(err)?;
                    if !self.s.api.CompareElements(el, &hit).map_err(err)?.as_bool() {
                        return Err("A different control covers the center.".into());
                    }
                    self.click(p, false, false)?;
                }
            }
        }
        Ok(())
    }
}
pub unsafe fn sequence(s: &Session, target: Target, session: &str, steps: Vec<Step>) -> Reply {
    if session.is_empty()
        || session != s.stamp
        || s.hwnd != target.hwnd
        || s.owner != target.pid
        || steps.is_empty()
        || steps.len() > 24
    {
        return Err("Scan the target first and queue 1–24 steps.".into());
    }
    let h = target.check(s)?;
    let mut delay = 0;
    for step in &steps {
        match step {
            Step::Key { keys } | Step::Hold { keys, .. } => {
                chord(keys)?;
            }
            Step::Type { text }
                if text.is_empty() || text.len() > 2048 || text.chars().any(char::is_control) =>
            {
                return Err("Use up to 2048 bytes of single-line text.".into())
            }
            Step::Scroll { ticks, .. } if !(1..=20).contains(&ticks.unsigned_abs()) => {
                return Err("Choose 1–20 scroll ticks in either direction.".into())
            }
            Step::Focus { id } | Step::Element { id }
                if *id == 0 || *id >= s.items.len() || s.items[*id].info["protected"] == true =>
            {
                return Err("Invalid or protected control.".into())
            }
            _ => {}
        }
        if let Step::Hold { ms, .. } | Step::Wait { ms } = step {
            if *ms == 0 || *ms > 3000 {
                return Err("Wait or hold for 1–3000 ms.".into());
            }
            delay += *ms;
        }
    }
    if delay > 5500 {
        return Err("Combined waits and holds cannot exceed 5.5 seconds.".into());
    }
    for vk in [
        VK_CONTROL, VK_SHIFT, VK_MENU, VK_LWIN, VK_RWIN, VK_LBUTTON, VK_RBUTTON,
    ] {
        if GetAsyncKeyState(vk.into()) < 0 {
            return Err("Release keys and mouse buttons first.".into());
        }
    }
    let runner = Runner {
        s,
        monitor: Monitor::start()?,
        start: Instant::now(),
    };
    activate(h)?;
    runner.pause(110)?;
    for (i, step) in steps.iter().enumerate() {
        if i > 0 {
            runner.pause(80)?
        }
        runner
            .run(step)
            .map_err(|e| format!("Step {}: {e}", i + 1))?;
    }
    Ok(json!({"sent":steps.len(),"ms":runner.start.elapsed().as_millis()}))
}
