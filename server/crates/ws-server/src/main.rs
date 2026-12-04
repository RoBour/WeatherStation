//! Az időjárás-állomás szervere.
//!
//!   ws-server            futtatás (beállítások: környezeti változók, lásd config.rs)
//!   ws-server token      új, véletlen eszköz-token kiírása
//!   ws-server --version  verzió

mod api;
mod config;

use std::path::{Path, PathBuf};
use std::time::Duration;

use tracing_subscriber::EnvFilter;
use ws_storage::Storage;

use crate::api::AppState;
use crate::config::Config;

const DB_FILE: &str = "weatherstation.db";

fn main() {
    match std::env::args().nth(1).as_deref() {
        None | Some("run") => {}
        Some("token") => {
            println!("{}", config::random_token());
            return;
        }
        Some("--version" | "-V" | "version") => {
            println!("ws-server {}", env!("CARGO_PKG_VERSION"));
            return;
        }
        Some(other) => {
            eprintln!(
                "Ismeretlen parancs: {other}\nHasználat: ws-server [run | token | --version]"
            );
            std::process::exit(2);
        }
    }

    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .with_ansi(false)
        .init();

    let cfg = match Config::from_env() {
        Ok(c) => c,
        Err(e) => {
            tracing::error!("hibás beállítás: {e}");
            std::process::exit(2);
        }
    };

    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .expect("tokio");
    if let Err(e) = runtime.block_on(run(cfg)) {
        tracing::error!("{e}");
        std::process::exit(1);
    }
}

async fn run(cfg: Config) -> Result<(), String> {
    let db_path = cfg.data_dir.join(DB_FILE);
    let storage =
        Storage::open(&db_path).map_err(|e| format!("adatbázis ({}): {e}", db_path.display()))?;

    tracing::info!(
        "ws-server {} – adatbázis: {}, magasság: {} m, időzóna: {}",
        env!("CARGO_PKG_VERSION"),
        db_path.display(),
        cfg.altitude_m,
        cfg.tz.iana_name().unwrap_or("?")
    );
    if cfg.devices.is_empty() {
        tracing::warn!(
            "Nincs beállított állomás, így minden adatküldést elutasítok. Add meg a WS_DEVICES \
             változót, például: WS_DEVICES=ws-kert-01:{}",
            config::random_token()
        );
    } else {
        let ids: Vec<&str> = cfg.devices.iter().map(|d| d.id.as_str()).collect();
        tracing::info!("állomások: {}", ids.join(", "));
    }

    let bind = cfg.bind;
    let state = AppState::new(storage, cfg);
    if state.cfg().backup_days > 0 {
        tokio::spawn(backup_loop(state.clone()));
    }

    let listener = tokio::net::TcpListener::bind(bind)
        .await
        .map_err(|e| format!("{bind}: {e}"))?;
    tracing::info!("figyelés: http://{bind}");
    axum::serve(listener, api::router(state))
        .with_graceful_shutdown(shutdown_signal())
        .await
        .map_err(|e| e.to_string())?;
    tracing::info!("leállítva");
    Ok(())
}

async fn shutdown_signal() {
    let ctrl_c = async {
        let _ = tokio::signal::ctrl_c().await;
    };
    #[cfg(unix)]
    let term = async {
        match tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
            Ok(mut s) => {
                s.recv().await;
            }
            Err(_) => std::future::pending::<()>().await,
        }
    };
    #[cfg(not(unix))]
    let term = std::future::pending::<()>();
    tokio::select! {
        _ = ctrl_c => {},
        _ = term => {},
    }
}

/// Naponta egy konzisztens adatbázis-másolat a `backups` mappába; a régieket törli.
async fn backup_loop(state: AppState) {
    let dir = state.cfg().data_dir.join("backups");
    let keep = state.cfg().backup_days as usize;
    tokio::time::sleep(Duration::from_secs(60)).await;
    loop {
        let date = jiff::Zoned::now()
            .with_time_zone(state.cfg().tz.clone())
            .date();
        let dest = dir.join(format!("weatherstation-{date}.db"));
        if !dest.exists() {
            let d = dest.clone();
            match state.db(move |s| s.backup_to(&d)).await {
                Ok(()) => tracing::info!("napi mentés: {}", dest.display()),
                Err(e) => tracing::warn!("napi mentés sikertelen: {e:?}"),
            }
            prune_backups(&dir, keep);
        }
        tokio::time::sleep(Duration::from_secs(3600)).await;
    }
}

fn prune_backups(dir: &Path, keep: usize) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let mut files: Vec<PathBuf> = entries
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.starts_with("weatherstation-") && n.ends_with(".db"))
        })
        .collect();
    files.sort(); // a dátum a névben van, így a név szerinti sorrend időrend
    if files.len() > keep {
        for old in &files[..files.len() - keep] {
            let _ = std::fs::remove_file(old);
        }
    }
}
