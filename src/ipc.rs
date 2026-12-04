//! Local Unix socket where the daemon streams its state as JSON lines
//! (`$XDG_RUNTIME_DIR/splitkb-status.sock`). Used by `waybar` and `once`.

use std::path::PathBuf;

use anyhow::{Context, Result};
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader},
    net::{UnixListener, UnixStream},
    sync::watch,
};

use crate::state::KeyboardState;

pub fn socket_path() -> PathBuf {
    let dir = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
    dir.join("splitkb-status.sock")
}

/// Binds the socket; fails if another daemon already serves it.
pub async fn bind() -> Result<UnixListener> {
    let path = socket_path();
    if UnixStream::connect(&path).await.is_ok() {
        anyhow::bail!("another splitkb-status daemon is already running ({})", path.display());
    }
    let _ = std::fs::remove_file(&path);
    let listener = UnixListener::bind(&path).with_context(|| format!("binding {}", path.display()))?;
    log::info!("serving state on {}", path.display());
    Ok(listener)
}

/// Serves the state to every client: current value on connect, then each change.
pub async fn serve(listener: UnixListener, state: watch::Receiver<KeyboardState>) -> Result<()> {
    loop {
        let (mut sock, _) = listener.accept().await?;
        let mut rx = state.clone();
        tokio::spawn(async move {
            loop {
                let line = {
                    let s = rx.borrow_and_update();
                    serde_json::to_string(&*s).unwrap_or_default() + "\n"
                };
                if sock.write_all(line.as_bytes()).await.is_err() || rx.changed().await.is_err() {
                    break;
                }
            }
        });
    }
}

pub fn cleanup() {
    let _ = std::fs::remove_file(socket_path());
}

/// Connects to the daemon; yields each state update.
pub struct Client {
    lines: tokio::io::Lines<BufReader<UnixStream>>,
}

impl Client {
    pub async fn connect() -> Result<Self> {
        let sock = UnixStream::connect(socket_path()).await.context("daemon not running")?;
        Ok(Self { lines: BufReader::new(sock).lines() })
    }

    /// `None` when the daemon went away.
    pub async fn next(&mut self) -> Option<KeyboardState> {
        loop {
            let line = self.lines.next_line().await.ok()??;
            match serde_json::from_str(&line) {
                Ok(s) => return Some(s),
                Err(e) => log::warn!("bad state from daemon: {e}"),
            }
        }
    }
}
