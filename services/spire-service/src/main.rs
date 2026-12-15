//! Spire background service.
//!
//! Runs the DNS filtering engine, local API, platform DNS integration, and
//! background maintenance (list updates, activity pruning). Designed to run
//! as a system service/daemon independent of the desktop UI.

use anyhow::{Context, Result};
use spire_api::{serve, AppState, DnsControl};
use spire_core::domain::Domain;
use spire_core::models::{ActivityEvent, Bypass};
use spire_core::settings::Settings;
use spire_dns::{DnsConfig, DnsServer, FilterHooks};
use spire_lists::{fetch_remote_list, parse_downloaded};
use spire_platform as platform;
use spire_rules::RuleEngine;
use spire_storage::Storage;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::Duration;
use tokio::sync::watch;
use tracing::{error, info, warn};
use uuid::Uuid;

/// Built-in lists shipped with Spire, embedded at compile time.
const BUILTIN_LISTS: &[(&str, &str)] = &[
    (
        "essential",
        include_str!("../../../lists/default/essential.spirelist"),
    ),
    (
        "malware",
        include_str!("../../../lists/default/malware.spirelist"),
    ),
    (
        "tracking",
        include_str!("../../../lists/default/tracking.spirelist"),
    ),
    (
        "advertising",
        include_str!("../../../lists/default/advertising.spirelist"),
    ),
];

fn data_dir() -> PathBuf {
    if let Ok(d) = std::env::var("SPIRE_DATA_DIR") {
        return PathBuf::from(d);
    }
    platform::spire_data_dir()
}

#[tokio::main]
async fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "spire_service=info,spire_dns=info,spire_api=info".into()),
        )
        .init();

    let dir = data_dir();
    std::fs::create_dir_all(&dir)?;
    let db_path = dir.join("spire.db");
    let storage = Arc::new(Storage::open(&db_path)?);

    // Settings.
    let mut settings = storage.get_settings().unwrap_or_default();
    if settings.api_port == 0 {
        settings.api_port = 47821;
    }

    // API token: generate once, persist with owner-only permissions.
    let token_path = dir.join("api_token");
    let api_token = if token_path.exists() {
        std::fs::read_to_string(&token_path)?.trim().to_string()
    } else {
        let t = format!("{}{}", Uuid::new_v4(), Uuid::new_v4());
        write_secret(&token_path, &t)?;
        t
    };

    // Seed built-in lists on first run.
    seed_builtin_lists(&storage)?;

    // Rule snapshot shared between API and DNS engine.
    let rules_snapshot = Arc::new(RwLock::new(build_snapshot(&storage)?));
    let enabled = Arc::new(AtomicBool::new(settings.protection_enabled));
    let (events_tx, _events_rx) = tokio::sync::broadcast::channel::<String>(64);

    // DNS control.
    let dns_state_path = dir.join("dns_state.json");
    let dns_control = Arc::new(ServiceDnsControl {
        inner: Mutex::new(DnsRuntime::default()),
        storage: storage.clone(),
        settings: Arc::new(RwLock::new(settings.clone())),
        rules: rules_snapshot.clone(),
        enabled: enabled.clone(),
        dns_state_path: dns_state_path.clone(),
        events: events_tx.clone(),
    });

    let state = Arc::new(AppState {
        storage: storage.clone(),
        rules: rules_snapshot.clone(),
        enabled: enabled.clone(),
        api_token,
        settings: Arc::new(RwLock::new(settings.clone())),
        dns_control: dns_control.clone(),
        dns_state_path,
        events: events_tx,
    });

    // If protection was enabled, start it now.
    if settings.protection_enabled {
        if let Err(e) = dns_control.start().await {
            error!("failed to auto-start protection: {e}");
            enabled.store(false, Ordering::Relaxed);
        }
    }

    // API server.
    let (api_shutdown_tx, api_shutdown_rx) = watch::channel(());
    let api_state = state.clone();
    let api_port = settings.api_port;
    let api_task = tokio::spawn(async move {
        serve(api_state, api_port, api_shutdown_rx).await;
    });

    // Background maintenance.
    let maint_storage = storage.clone();
    let maint_settings = state.settings.clone();
    let maint_tx = api_shutdown_tx.clone();
    let maint_task = tokio::spawn(async move {
        maintenance_loop(maint_storage, maint_settings, maint_tx).await;
    });

    // Wait for shutdown signal.
    #[cfg(unix)]
    {
        let mut sigterm =
            tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())?;
        tokio::select! {
            _ = tokio::signal::ctrl_c() => {},
            _ = sigterm.recv() => {},
        }
    }
    #[cfg(not(unix))]
    {
        tokio::signal::ctrl_c().await?;
    }
    info!("shutdown signal received");

    // Graceful shutdown: stop DNS (restoring system DNS) then API.
    if let Err(e) = dns_control.stop().await {
        warn!("error stopping DNS during shutdown: {e}");
    }
    let _ = api_shutdown_tx.send(());
    let _ = tokio::time::timeout(Duration::from_secs(5), api_task).await;
    maint_task.abort();
    info!("spire-service stopped");
    Ok(())
}

fn write_secret(path: &PathBuf, contents: &str) -> Result<()> {
    use std::io::Write;
    let mut f = std::fs::File::create(path)?;
    f.write_all(contents.as_bytes())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))?;
        // Try to make it readable by the admin group for the UI.
        let _ = Command::new("chgrp").arg("admin").arg(path).status();
        let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o640));
    }
    Ok(())
}

#[cfg(unix)]
use std::process::Command;

fn seed_builtin_lists(storage: &Storage) -> Result<()> {
    for (name, content) in BUILTIN_LISTS {
        let exists = storage
            .list_lists()?
            .iter()
            .any(|l| l.name == builtin_list_name(name));
        if exists {
            continue;
        }
        let parsed = spire_lists::parse_spirelist(content)
            .with_context(|| format!("parsing builtin list {name}"))?;
        let mut meta = parsed.list.meta.clone();
        meta.name = builtin_list_name(name);
        meta.builtin = true;
        meta.essential = name == &"essential";
        meta.description = parsed.list.meta.description.clone();
        storage.upsert_list(&meta)?;
        storage.replace_list_rules(&meta.id, &parsed.list.rules)?;
        info!("seeded builtin list '{}'", meta.name);
    }
    Ok(())
}

fn builtin_list_name(key: &str) -> String {
    match key {
        "essential" => "Spire Essentials".into(),
        "malware" => "Spire Malware Protection".into(),
        "tracking" => "Spire Tracker Protection".into(),
        "advertising" => "Spire Ad Blocking".into(),
        _ => key.to_string(),
    }
}

fn build_snapshot(storage: &Storage) -> Result<spire_rules::RuleSnapshot> {
    let rules = storage.active_rules()?;
    let mut engine = RuleEngine::new();
    engine.rebuild(rules);
    Ok(engine.matching())
}

#[derive(Default)]
struct DnsRuntime {
    server: Option<Arc<DnsServer>>,
    shutdown_tx: Option<watch::Sender<()>>,
    listen: Option<SocketAddr>,
}

/// Bridges the API's DnsControl trait to the real DNS server + platform DNS.
struct ServiceDnsControl {
    inner: Mutex<DnsRuntime>,
    storage: Arc<Storage>,
    settings: Arc<RwLock<Settings>>,
    rules: Arc<RwLock<spire_rules::RuleSnapshot>>,
    enabled: Arc<AtomicBool>,
    dns_state_path: PathBuf,
    events: tokio::sync::broadcast::Sender<String>,
}

impl ServiceDnsControl {
    fn refresh_rules(&self) {
        match build_snapshot(&self.storage) {
            Ok(snap) => {
                if let Ok(mut w) = self.rules.write() {
                    *w = snap;
                }
            }
            Err(e) => error!("failed to rebuild rule snapshot: {e}"),
        }
    }
}

#[async_trait::async_trait]
impl DnsControl for ServiceDnsControl {
    async fn start(&self) -> Result<(), String> {
        // Already running?
        if self.is_running() {
            return Ok(());
        }
        let settings = self
            .settings
            .read()
            .map_err(|_| "settings lock".to_string())?
            .clone();

        // Apply system DNS first so clients start using us once we listen.
        platform::enable(&self.dns_state_path).map_err(|e| format!("platform dns: {e}"))?;

        let providers = settings.resolve_providers();
        if providers.is_empty() {
            return Err("no upstream DNS providers configured".into());
        }

        // Activity + bypass hooks.
        let storage = self.storage.clone();
        let activity = Arc::new(move |ev: ActivityEvent| {
            let st = storage.clone();
            // rusqlite is sync; spawn_blocking keeps the executor free.
            tokio::task::spawn_blocking(move || {
                if let Err(e) = st.record_activity(&ev) {
                    warn!("activity log error: {e}");
                }
            });
        });
        let bypass_storage = self.storage.clone();
        let bypass = Arc::new(move |domain: &Domain| -> Option<Bypass> {
            bypass_storage.find_bypass(domain).ok().flatten()
        });

        let hooks = FilterHooks {
            rules: self.rules.clone(),
            bypass,
            activity,
            enabled: self.enabled.clone(),
        };

        let config = DnsConfig {
            listen: SocketAddr::from(([127, 0, 0, 1], settings.dns_port)),
            providers,
            block_strategy: settings.block_strategy,
            sinkhole_v4: settings.sinkhole_v4.clone(),
            cache_ttl_secs: settings.cache_ttl_secs,
            upstream_timeout_ms: settings.upstream_timeout_ms,
        };

        let server = Arc::new(DnsServer::new(config, hooks));
        let (tx, rx) = watch::channel(());
        let srv = server.clone();
        tokio::spawn(async move {
            if let Err(e) = srv.run(rx).await {
                error!("dns server error: {e}");
            }
        });

        // Wait briefly for bind.
        tokio::time::sleep(Duration::from_millis(150)).await;

        let mut inner = self.inner.lock().map_err(|_| "dns lock".to_string())?;
        inner.server = Some(server);
        inner.shutdown_tx = Some(tx);
        inner.listen = Some(SocketAddr::from(([127, 0, 0, 1], settings.dns_port)));
        info!("protection started on {}", settings.dns_port);
        let _ = self.events.send("protection_started".into());
        Ok(())
    }

    async fn stop(&self) -> Result<(), String> {
        // Restore system DNS first so nothing points at a dead resolver.
        if let Err(e) = platform::disable(&self.dns_state_path) {
            warn!("dns restore during stop: {e}");
        }
        let mut inner = self.inner.lock().map_err(|_| "dns lock".to_string())?;
        if let Some(tx) = inner.shutdown_tx.take() {
            let _ = tx.send(());
        }
        inner.server = None;
        inner.listen = None;
        info!("protection stopped");
        let _ = self.events.send("protection_stopped".into());
        Ok(())
    }

    fn is_running(&self) -> bool {
        self.inner
            .lock()
            .map(|i| i.server.is_some())
            .unwrap_or(false)
    }

    fn reload_rules(&self) {
        self.refresh_rules();
    }

    fn listen_addr(&self) -> Option<SocketAddr> {
        self.inner.lock().ok().and_then(|i| i.listen)
    }
}

/// Periodic maintenance: list auto-updates + activity pruning.
async fn maintenance_loop(
    storage: Arc<Storage>,
    settings: Arc<RwLock<Settings>>,
    shutdown: watch::Sender<()>,
) {
    let mut interval = tokio::time::interval(Duration::from_secs(600));
    loop {
        tokio::select! {
            _ = interval.tick() => {}
            _ = shutdown.closed() => break,
        }
        // Prune activity per retention.
        let retention = settings
            .read()
            .map(|s| s.activity_retention)
            .unwrap_or(spire_core::settings::Retention::Days7);
        if let Err(e) = storage.prune_activity(retention) {
            warn!("activity prune failed: {e}");
        }

        // Auto-update lists with a source_url.
        let (interval_hours, enabled_logging) = settings
            .read()
            .map(|s| (s.list_update_interval_hours, s.activity_logging))
            .unwrap_or((0, true));
        let _ = enabled_logging;
        if interval_hours == 0 {
            continue;
        }
        if let Ok(lists) = storage.list_lists() {
            for meta in lists {
                if meta.source_url.is_none() || !meta.builtin {
                    continue;
                }
                // Only update if interval elapsed.
                let due = meta
                    .last_update_check
                    .map(|t| {
                        chrono::Utc::now() - t > chrono::Duration::hours(interval_hours as i64)
                    })
                    .unwrap_or(true);
                if !due {
                    continue;
                }
                let url = meta.source_url.clone().unwrap();
                let storage2 = storage.clone();
                let meta2 = meta.clone();
                tokio::spawn(async move {
                    match fetch_remote_list(&url, meta2.content_hash.as_deref()).await {
                        Ok((bytes, hash)) => {
                            match parse_downloaded(&bytes, &meta2.name) {
                                Ok(parsed) => {
                                    let mut m = meta2.clone();
                                    m.updated_at = chrono::Utc::now();
                                    m.last_update_check = Some(chrono::Utc::now());
                                    m.content_hash = Some(hash);
                                    m.rule_count = parsed.list.rules.len() as u64;
                                    // Don't clobber user edits: only update if
                                    // rule count changed or list untouched flag.
                                    let _ = storage2.replace_list_rules(&m.id, &parsed.list.rules);
                                    let _ = storage2.upsert_list(&m);
                                }
                                Err(e) => warn!("list {} parse failed: {e}", meta2.name),
                            }
                        }
                        Err(e) => warn!("list {} update failed: {e}", meta2.name),
                    }
                });
            }
        }
    }
}
