//! Single-threaded UIA session. All COM pointers stay on the worker's MTA thread.
use serde::Deserialize;
use serde_json::{json, Value};
use std::time::{Duration, Instant};
use windows::{
    core::{BOOL, BSTR},
    Win32::{
        Foundation::{HWND, LPARAM},
        System::Com::*,
        UI::{Accessibility::*, WindowsAndMessaging::*},
    },
};

type Reply = Result<Value, String>;
#[path = "desktop.rs"]
mod desktop;
#[path = "input.rs"]
mod input;
use std::sync::atomic::{AtomicBool, Ordering};
static STOP: AtomicBool = AtomicBool::new(false);
fn cancelled() -> bool {
    STOP.load(Ordering::SeqCst)
}
type Element = IUIAutomationElement;
const CAP: usize = 500;
const DEPTH: usize = 28;
fn short(s: String) -> String {
    s.chars().take(180).collect()
}
fn native(h: isize) -> HWND {
    HWND(h as *mut _)
}
fn pid(h: HWND) -> u32 {
    let mut id = 0;
    unsafe { GetWindowThreadProcessId(h, Some(&mut id)) };
    id
}
fn title(h: HWND) -> String {
    let mut buf = [0u16; 512];
    let len = unsafe { GetWindowTextW(h, &mut buf) };
    String::from_utf16_lossy(&buf[..len.max(0) as usize])
}
struct Windows {
    exclude: u32,
    list: Vec<Value>,
}
unsafe extern "system" fn collect(h: HWND, data: LPARAM) -> BOOL {
    let out = &mut *(data.0 as *mut Windows);
    let id = pid(h);
    if id != 0 && id != out.exclude && IsWindowVisible(h).as_bool() {
        let name = title(h);
        if !name.trim().is_empty() && name != "Program Manager" {
            out.list.push(desktop::info(h.0));
        }
    }
    BOOL(1)
}
#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub enum Request {
    Windows,
    Processes,
    Launch {
        path: String,
        confirmed: bool,
    },
    Window {
        target: desktop::Target,
        action: String,
        bounds: Option<desktop::Bounds>,
        confirmed: bool,
    },
    Sequence {
        target: desktop::Target,
        session: String,
        steps: Vec<input::Step>,
        confirmed: bool,
    },
    Scan {
        hwnd: isize,
        pid: u32,
    },
    Act {
        session: String,
        id: usize,
        action: String,
        #[serde(default)]
        text: String,
        confirmed: bool,
    },
    Clear,
}
struct Entry {
    el: Element,
    info: Value,
}
struct Session {
    api: IUIAutomation,
    walker: IUIAutomationTreeWalker,
    items: Vec<Entry>,
    hwnd: isize,
    owner: u32,
    exclude: u32,
    stamp: String,
    seq: u64,
    partial: bool,
}
fn err(e: windows::core::Error) -> String {
    format!("Windows accessibility error: {e}")
}
fn private(el: &Element) -> bool {
    unsafe { el.CurrentIsPassword().map(|b| b.as_bool()).unwrap_or(true) }
}
unsafe fn describe(el: &Element, id: usize, depth: usize, parent: Option<usize>) -> Value {
    let role = el
        .CurrentLocalizedControlType()
        .map(|v| v.to_string())
        .unwrap_or_default();
    if private(el) {
        return json!({"id":id,"depth":depth,"parent":parent,"role":role,"name":"Protected control","protected":true,"actions":[]});
    }
    let name = short(el.CurrentName().map(|v| v.to_string()).unwrap_or_default());
    let key = short(
        el.CurrentAutomationId()
            .map(|v| v.to_string())
            .unwrap_or_default(),
    );
    let enabled = el.CurrentIsEnabled().is_ok_and(|b| b.as_bool());
    let offscreen = el.CurrentIsOffscreen().map(|b| b.as_bool()).unwrap_or(true);
    let control = el.CurrentControlType().unwrap_or_default();
    let mut actions = vec![];
    let mut state = None;
    if enabled && !offscreen && depth > 0 {
        if let Ok(t) = el.GetCurrentPatternAs::<IUIAutomationTogglePattern>(UIA_TogglePatternId) {
            actions.push("toggle");
            state = t.CurrentToggleState().ok().map(|s| s.0);
        } else if control == UIA_ButtonControlTypeId
            && el
                .GetCurrentPatternAs::<IUIAutomationInvokePattern>(UIA_InvokePatternId)
                .is_ok()
        {
            actions.push("invoke");
        }
        if control == UIA_EditControlTypeId
            && el
                .GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId)
                .and_then(|v| v.CurrentIsReadOnly())
                .is_ok_and(|v| !v.as_bool())
        {
            actions.push("set")
        }
        if el
            .GetCurrentPatternAs::<IUIAutomationSelectionItemPattern>(UIA_SelectionItemPatternId)
            .is_ok()
        {
            actions.push("select")
        }
    }
    json!({"id":id,"depth":depth,"role":role,"name":name,"key":key,"enabled":enabled,"offscreen":offscreen,"actions":actions,"state":state,"parent":parent})
}
impl Session {
    unsafe fn init(exclude: u32) -> Result<Self, String> {
        let api: IUIAutomation =
            CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER).map_err(err)?;
        let walker = api.ControlViewWalker().map_err(err)?;
        Ok(Self {
            api,
            walker,
            exclude,
            items: vec![],
            hwnd: 0,
            owner: 0,
            seq: 0,
            stamp: String::new(),
            partial: false,
        })
    }
    fn clear(&mut self) {
        self.items.clear();
        self.stamp.clear();
    }
    unsafe fn visit(&mut self, el: Element, depth: usize, parent: Option<usize>, start: Instant) {
        if self.items.len() >= CAP || start.elapsed() > Duration::from_secs(8) {
            self.partial = true;
            return;
        }
        let id = self.items.len();
        let info = describe(&el, id, depth, parent);
        let protected = info["protected"] == true;
        self.items.push(Entry {
            el: el.clone(),
            info,
        });
        if protected {
            return;
        }
        let mut child = self.walker.GetFirstChildElement(&el);
        while let Ok(node) = child {
            if depth >= DEPTH {
                self.partial = true;
                break;
            }
            self.visit(node.clone(), depth + 1, Some(id), start);
            if self.items.len() >= CAP || start.elapsed() > Duration::from_secs(8) {
                self.partial = true;
                break;
            }
            child = self.walker.GetNextSiblingElement(&node);
        }
    }
    unsafe fn root(&self) -> Result<Element, String> {
        let h = native(self.hwnd);
        if self.owner == 0
            || self.owner == self.exclude
            || pid(h) != self.owner
            || !IsWindowVisible(h).as_bool()
            || GetAncestor(h, GA_ROOT) != h
            || title(h).is_empty()
        {
            return Err("Window unavailable. Refresh the window list.".into());
        }
        self.api.ElementFromHandle(h).map_err(err)
    }
    unsafe fn check_element(&self, el: &Element) -> Result<(), String> {
        let root = self.root()?;
        let stale = "Window or control changed. Scan again.";
        let original = self.items.first().ok_or(stale)?;
        if !self
            .api
            .CompareElements(&root, &original.el)
            .map_err(err)?
            .as_bool()
        {
            return Err(stale.into());
        }
        let mut cursor = el.clone();
        for _ in 0..=DEPTH {
            if private(&cursor) {
                return Err("Protected control.".into());
            }
            if self
                .api
                .CompareElements(&cursor, &root)
                .map_err(err)?
                .as_bool()
            {
                return Ok(());
            }
            cursor = self.walker.GetParentElement(&cursor).map_err(err)?;
        }
        Err(stale.into())
    }
    unsafe fn act(
        &self,
        session: &str,
        id: usize,
        action: &str,
        text: &str,
        confirmed: bool,
    ) -> Reply {
        if !confirmed || self.stamp.is_empty() || self.stamp != session || id == 0 {
            return Err("Confirmation or current scan required.".into());
        }
        let entry = self.items.get(id).ok_or("Unknown control.")?;
        let el = &entry.el;
        let stale = "Window or control changed. Scan again.";
        self.check_element(el)?;
        let current = describe(el, id, 1, None);
        for k in ["name", "role", "key", "state", "actions"] {
            if entry.info[k] != current[k] {
                return Err(stale.into());
            }
        }
        if !current["actions"]
            .as_array()
            .is_some_and(|a| a.iter().any(|v| v == action))
        {
            return Err("Unsupported action.".into());
        }
        let verified = match action {
            "toggle" => {
                let t = el
                    .GetCurrentPatternAs::<IUIAutomationTogglePattern>(UIA_TogglePatternId)
                    .map_err(err)?;
                let before = t.CurrentToggleState().map_err(err)?;
                t.Toggle().map_err(err)?;
                t.CurrentToggleState().is_ok_and(|v| v != before)
            }
            "set" => {
                if text.trim().is_empty() || text.len() > 1024 || text.contains('\0') {
                    return Err("Provide 1 to 1024 bytes of plain text.".into());
                }
                let v = el
                    .GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId)
                    .map_err(err)?;
                v.SetValue(&BSTR::from(text)).map_err(err)?;
                v.CurrentValue().is_ok_and(|s| s.to_string() == text)
            }
            "invoke" => {
                el.GetCurrentPatternAs::<IUIAutomationInvokePattern>(UIA_InvokePatternId)
                    .map_err(err)?
                    .Invoke()
                    .map_err(err)?;
                false // Invocation alone cannot establish the app-specific outcome.
            }
            "select" => {
                let p = el
                    .GetCurrentPatternAs::<IUIAutomationSelectionItemPattern>(
                        UIA_SelectionItemPatternId,
                    )
                    .map_err(err)?;
                p.Select().map_err(err)?;
                p.CurrentIsSelected().is_ok_and(|v| v.as_bool())
            }
            _ => return Err("Unknown action.".into()),
        };
        Ok(json!({"verified":verified}))
    }
    unsafe fn process(&mut self, r: Request) -> Reply {
        if cancelled() {
            return Err("Stopped.".into());
        }
        match r {
            Request::Processes => desktop::processes(),
            Request::Launch {
                path,
                confirmed: true,
            } => {
                self.clear();
                desktop::launch(path)
            }
            Request::Window {
                target,
                action,
                bounds,
                confirmed: true,
            } => {
                self.clear();
                desktop::manage(self, target, &action, bounds)
            }
            Request::Sequence {
                target,
                session,
                steps,
                confirmed: true,
            } => {
                let result = input::sequence(self, target, &session, steps);
                self.clear();
                result
            }
            Request::Launch { .. } | Request::Window { .. } | Request::Sequence { .. } => {
                Err("Confirmation required.".into())
            }
            Request::Windows => {
                let mut all = Windows {
                    exclude: self.exclude,
                    list: vec![],
                };
                EnumWindows(Some(collect), LPARAM(&mut all as *mut Windows as isize))
                    .map_err(err)?;
                Ok(Value::Array(all.list))
            }
            Request::Clear => {
                self.clear();
                Ok(json!({}))
            }
            Request::Scan { hwnd, pid } => {
                self.clear();
                self.hwnd = hwnd;
                self.owner = pid;
                let root = self.root()?;
                self.seq += 1;
                self.partial = false;
                let start = Instant::now();
                self.visit(root, 0, None, start);
                self.stamp = format!("{}-{}", std::process::id(), self.seq);
                Ok(
                    json!({"nodes":self.items.iter().map(|e|&e.info).collect::<Vec<_>>(),"session":self.stamp,"partial":self.partial,"ms":start.elapsed().as_millis()}),
                )
            }
            Request::Act {
                session,
                id,
                action,
                text,
                confirmed,
            } => {
                let result = self.act(&session, id, &action, &text, confirmed);
                self.clear();
                result
            }
        }
    }
}
pub fn worker(exclude: u32) -> Result<(), String> {
    use std::io::{self, Write};
    unsafe {
        CoInitializeEx(None, COINIT_MULTITHREADED)
            .ok()
            .map_err(err)?;
    }
    let mut session = unsafe { Session::init(exclude)? };
    unsafe {
        windows_sys::Win32::UI::HiDpi::SetThreadDpiAwarenessContext(
            windows_sys::Win32::UI::HiDpi::DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
        );
    }
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        for line in io::stdin().lines().map_while(Result::ok) {
            if line == "STOP" || tx.send(line).is_err() {
                break;
            }
        }
        STOP.store(true, Ordering::SeqCst);
    });
    for line in rx {
        let r = serde_json::from_str::<Request>(&line)
            .map_err(|_| "Invalid request.".to_string())
            .and_then(|r| unsafe { session.process(r) });
        let reply = match r {
            Ok(v) => json!({"data":v}),
            Err(e) => json!({"error":e}),
        };
        if writeln!(io::stdout(), "{reply}")
            .and_then(|_| io::stdout().flush())
            .is_err()
        {
            break;
        }
    }
    drop(session);
    unsafe { CoUninitialize() }
    Ok(())
}
