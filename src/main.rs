#![windows_subsystem = "windows"]
mod contracts;
mod engine;
mod mcp;
mod programs;
mod relay;
mod voice;
use serde_json::Value;
use std::{
    io::{BufRead, BufReader, Write},
    os::windows::process::CommandExt,
    process::{Child, Command, Stdio},
    sync::{mpsc, Arc, Mutex},
    time::Duration,
};
use tauri::Manager;
type Reply = Result<Value, String>;
#[derive(Default, Clone)]
struct Bridge(Arc<Mutex<Option<Worker>>>);
struct Worker {
    child: Child,
    responses: Arc<Mutex<mpsc::Receiver<String>>>,
}
impl Drop for Worker {
    fn drop(&mut self) {
        if let Some(mut stdin) = self.child.stdin.take() {
            let _ = writeln!(stdin, "STOP");
        }
        for _ in 0..20 {
            if let Ok(Some(_)) = self.child.try_wait() {
                return;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
impl Worker {
    fn create() -> std::io::Result<Self> {
        let mut child = Command::new(std::env::current_exe()?)
            .arg("--uia-worker")
            .arg(std::process::id().to_string())
            .creation_flags(0x08000000)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()?;
        let stdout = child.stdout.take().unwrap();
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            for l in BufReader::new(stdout).lines().map_while(Result::ok) {
                if tx.send(l).is_err() {
                    break;
                }
            }
        });
        Ok(Self {
            child,
            responses: Arc::new(Mutex::new(rx)),
        })
    }
}
impl Bridge {
    fn run(&self, req: Value) -> Reply {
        self.run_checked(req, &std::sync::atomic::AtomicBool::new(false))
    }
    fn run_checked(&self, req: Value, stop: &std::sync::atomic::AtomicBool) -> Reply {
        let (rx, worker_id) = {
            let mut guard = self.0.lock().unwrap();
            if guard.is_none() {
                *guard = Some(Worker::create().map_err(|e| e.to_string())?)
            }
            let w = guard.as_mut().unwrap();
            if Arc::strong_count(&w.responses) > 1 {
                return Err("Another request is running.".into());
            }
            if matches!(req["op"].as_str(), Some("window" | "sequence" | "launch")) {
                unsafe {
                    windows_sys::Win32::UI::WindowsAndMessaging::AllowSetForegroundWindow(
                        w.child.id(),
                    );
                }
            }
            if stop.load(std::sync::atomic::Ordering::SeqCst) {
                return Err("Cancelled".into());
            }
            let input = w.child.stdin.as_mut().unwrap();
            if writeln!(input, "{req}").is_err() {
                guard.take();
                return Err("Worker disconnected. Scan again.".into());
            }
            (w.responses.clone(), w.child.id())
        };
        let result = rx.lock().unwrap().recv_timeout(Duration::from_secs(12));
        match result {
            Ok(s) => {
                let mut v: Value =
                    serde_json::from_str(&s).map_err(|_| "Invalid engine response.")?;
                if let Some(e) = v["error"].as_str() {
                    return Err(e.to_owned());
                }
                Ok(v["data"].take())
            }
            Err(_) => {
                let mut guard = self.0.lock().unwrap();
                if guard.as_ref().is_some_and(|w| w.child.id() == worker_id) {
                    guard.take();
                }
                Err("Worker stopped or timed out. Check the target before retrying.".into())
            }
        }
    }
}
#[tauri::command]
async fn request(state: tauri::State<'_, Bridge>, req: Value) -> Reply {
    let bridge = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || bridge.run(req))
        .await
        .map_err(|e| e.to_string())?
}
#[tauri::command]
fn stop(state: tauri::State<'_, Bridge>) {
    state.0.lock().unwrap().take();
}
fn main() {
    if std::env::args().nth(1).as_deref() == Some("--codex-relay") {
        relay::client();
        return;
    }
    let mut args = std::env::args().skip(1);
    if args.next().as_deref() == Some("--uia-worker") {
        let _ = engine::worker(args.next().and_then(|s| s.parse().ok()).unwrap_or(0));
        return;
    }
    let enabled = std::env::args().nth(1).as_deref() == Some("--mcp");
    let broker = mcp::Broker::new(enabled);
    tauri::Builder::default()
        .manage(broker.clone())
        .manage(voice::Voice::default())
        .on_window_event(|window, event| {
            if matches!(event, tauri::WindowEvent::CloseRequested { .. }) {
                window.state::<voice::Voice>().cancel();
                window.state::<mcp::Broker>().revoke();
            }
        })
        .setup(move |app| {
            if enabled {
                mcp::serve(broker, app.handle().clone());
            }
            Ok(())
        })
        .manage(Bridge::default())
        .invoke_handler(tauri::generate_handler![
            request,
            stop,
            mcp::agent_status,
            mcp::grant_desktop,
            mcp::agent_share,
            mcp::agent_decide,
            mcp::agent_revoke,
            mcp::voice_queue,
            voice::audio_status,
            voice::audio_action,
            voice::voice_shortcut
        ])
        .run(tauri::generate_context!())
        .expect("Branch could not start");
}
