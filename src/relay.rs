//! A local, single-use MCP transport for a Codex turn. The desktop grant
//! stays in the visible Branch process. No network listener or saved token.
use crate::mcp::Broker;
use std::{process::Command, time::Duration};
use tauri::AppHandle;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::windows::named_pipe::{ClientOptions, ServerOptions},
    sync::oneshot,
};
use uuid::Uuid;

fn name(id: &str) -> String {
    format!(r"\\.\pipe\branch-turn-{id}")
}
pub struct Turn {
    broker: Broker,
    token: String,
    _stop: oneshot::Sender<()>,
}
impl Drop for Turn {
    fn drop(&mut self) {
        self.broker.end_turn(&self.token);
    }
}
impl Turn {
    pub fn start(app: AppHandle, broker: Broker, cmd: &mut Command) -> Result<Self, String> {
        let token = Uuid::new_v4().simple().to_string();
        let key = Uuid::new_v4().simple().to_string();
        let call = token.clone();
        let b = broker.clone();
        let (stop, mut stopped) = oneshot::channel::<()>();
        let (ready, started) = std::sync::mpsc::channel();
        broker.start_turn(&token)?;
        let guard = Self {
            broker,
            token: token.clone(),
            _stop: stop,
        };
        cmd.env("BRANCH_SESSION", format!("{token}.{key}")).args([
            "-c",
            "mcp_servers.branch.env_vars=[\"BRANCH_SESSION\"]",
            "-c",
            "mcp_servers.branch.args=[\"--codex-relay\"]",
        ]);
        tauri::async_runtime::spawn(async move {
            let Ok(mut pipe) = ServerOptions::new()
                .first_pipe_instance(true)
                .reject_remote_clients(true)
                .create(name(&call))
            else {
                return;
            };
            let _ = ready.send(());
            let connection = async {
                if pipe.connect().await.is_err() {
                    return;
                }
                let mut proof = [0u8; 32];
                if pipe.read_exact(&mut proof).await.is_err() || proof != key.as_bytes() {
                    return;
                }
                crate::mcp::serve_turn(b, app, call, pipe).await;
            };
            tokio::select! {_=&mut stopped=>{},_=connection=>{}}
        });
        started
            .recv_timeout(Duration::from_secs(3))
            .map_err(|_| "Cannot open the private Codex session.")?;
        Ok(guard)
    }
}
pub fn client() {
    let Ok(raw) = std::env::var("BRANCH_SESSION") else {
        return;
    };
    let Some((id, key)) = raw.split_once('.') else {
        return;
    };
    if id.len() != 32 || key.len() != 32 || !id.bytes().all(|b| b.is_ascii_hexdigit()) {
        return;
    }
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    rt.block_on(async {
        let Ok(mut pipe) = ClientOptions::new().open(name(id)) else {
            return;
        };
        if pipe.write_all(key.as_bytes()).await.is_err() {
            return;
        }
        let (mut read, mut write) = tokio::io::split(pipe);
        let mut input = tokio::io::stdin();
        let mut output = tokio::io::stdout();
        tokio::select! {
            _=tokio::io::copy(&mut input,&mut write)=>{},
            _=tokio::io::copy(&mut read,&mut output)=>{},
        }
    });
    rt.shutdown_background();
}
