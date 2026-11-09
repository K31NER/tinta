//! Cloudflare Quick Tunnel como proceso hijo.
//!
//! `cloudflared tunnel --url http://127.0.0.1:<puerto_remoto>` imprime en stderr
//! una URL `https://<algo>.trycloudflare.com`. El proceso muere:
//! - al cerrar el túnel desde la interfaz,
//! - al salir de Tinta (Ctrl+C) porque se mata explícitamente y por `kill_on_drop`,
//! - en Windows, además, aunque Tinta termine de forma abrupta: el hijo se mete en
//!   un Job Object con `KILL_ON_JOB_CLOSE`.

use std::process::Stdio;
use std::sync::LazyLock;
use std::time::Duration;

use anyhow::{Context, Result, bail};
use regex::Regex;
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::{Child, Command};

static RE_URL: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"https://[a-z0-9-]+\.trycloudflare\.com").unwrap());

pub struct Tunnel {
    child: Child,
    pub url: String,
    #[cfg(windows)]
    _job: Option<win32job::Job>,
}

impl Tunnel {
    pub async fn start(local_port: u16) -> Result<Self> {
        if crate::deps::which("cloudflared").is_none() {
            bail!("No se encontró `cloudflared`. Instálalo con `winget install Cloudflare.cloudflared` (Windows) o `brew install cloudflared` (macOS).");
        }
        let mut cmd = Command::new("cloudflared");
        cmd.args(["tunnel", "--no-autoupdate", "--url"])
            .arg(format!("http://127.0.0.1:{local_port}"))
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .kill_on_drop(true);
        // Sin ventana de consola en Windows.
        #[cfg(windows)]
        cmd.creation_flags(crate::NO_WINDOW);
        let mut child = cmd.spawn().map_err(|e| match e.kind() {
            std::io::ErrorKind::NotFound => anyhow::anyhow!(
                "Para invitar hace falta cloudflared y no está instalado. Instálalo con:\n{}",
                crate::deps::install_hint("cloudflared")
            ),
            _ => anyhow::anyhow!("no se pudo ejecutar cloudflared: {e}"),
        })?;

        #[cfg(windows)]
        let job = windows_job(&child);

        let stderr = child.stderr.take().context("sin stderr de cloudflared")?;
        let mut lines = BufReader::new(stderr).lines();
        let mut tail = Vec::new();
        let url = tokio::time::timeout(Duration::from_secs(45), async {
            while let Ok(Some(line)) = lines.next_line().await {
                if let Some(m) = RE_URL.find(&line) {
                    return Some(m.as_str().to_string());
                }
                tail.push(line);
                if tail.len() > 20 {
                    tail.remove(0);
                }
            }
            None
        })
        .await;
        let url = match url {
            Ok(Some(u)) => u,
            other => {
                let _ = child.kill().await;
                let why = if other.is_err() { "tiempo de espera agotado" } else { "cloudflared terminó" };
                bail!("No se pudo abrir el túnel ({why}).\n{}", tail.join("\n"));
            }
        };
        // Seguir leyendo stderr para que el proceso no se bloquee con la tubería llena.
        tokio::spawn(async move {
            while let Ok(Some(line)) = lines.next_line().await {
                tracing::debug!(target: "cloudflared", "{line}");
            }
        });
        Ok(Self {
            child,
            url,
            #[cfg(windows)]
            _job: job,
        })
    }

    pub fn host(&self) -> &str {
        self.url.trim_start_matches("https://")
    }

    pub async fn stop(mut self) {
        let _ = self.child.kill().await;
    }
}

#[cfg(windows)]
fn windows_job(child: &Child) -> Option<win32job::Job> {
    let handle = child.raw_handle()? as isize;
    let job = win32job::Job::create().ok()?;
    let mut info = job.query_extended_limit_info().ok()?;
    info.limit_kill_on_job_close();
    job.set_extended_limit_info(&info).ok()?;
    job.assign_process(handle).ok()?;
    Some(job)
}
