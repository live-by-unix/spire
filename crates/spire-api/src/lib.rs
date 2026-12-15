//! Local HTTP API for Spire.
//!
//! Bound to 127.0.0.1 only. Every request except `/v1/health` and
//! `/v1/pair` requires `Authorization: Bearer <token>` where the token is
//! generated at service start and stored in the Spire data directory with
//! owner-only permissions. Browser extensions authenticate with a separate
//! extension token issued via the pairing flow.

use axum::extract::{Path, Query, State};
use axum::http::{header, StatusCode};
use axum::response::{IntoResponse, Json, Response};
use axum::routing::{delete, get, post};
use axum::Router;
use serde::{Deserialize, Serialize};
use spire_core::domain::Domain;
use spire_core::models::*;
use spire_core::settings::{DnsProvider, Settings};
use spire_lists::{
    detect_format, export_spirelist, fetch_remote_list, merge_rules, parse_downloaded,
    parse_spirelist, rules_from_inputs, ListFormat,
};
use spire_storage::Storage;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, RwLock};
use tokio::sync::watch;

/// Shared application state.
pub struct AppState {
    pub storage: Arc<Storage>,
    /// Current rule snapshot used by the DNS engine.
    pub rules: Arc<RwLock<spire_rules::RuleSnapshot>>,
    /// Protection on/off flag shared with DNS engine.
    pub enabled: Arc<AtomicBool>,
    /// API bearer token (UI).
    pub api_token: String,
    /// Optional extension token hash (SHA-256) — extensions auth with raw token.
    pub settings: Arc<RwLock<Settings>>,
    /// DNS server control: when protection toggles, service starts/stops DNS.
    pub dns_control: Arc<dyn DnsControl + Send + Sync>,
    /// Path to dns_state.json for platform DNS restore.
    pub dns_state_path: PathBuf,
    /// Notifier for UI events (e.g. protection changed).
    pub events: tokio::sync::broadcast::Sender<String>,
}

/// Abstraction over starting/stopping the DNS engine so the API can toggle
/// protection without knowing service internals.
#[async_trait::async_trait]
pub trait DnsControl: Send + Sync {
    /// Start DNS listener + apply system DNS.
    async fn start(&self) -> Result<(), String>;
    /// Stop DNS listener + restore system DNS.
    async fn stop(&self) -> Result<(), String>;
    fn is_running(&self) -> bool;
    /// Reload rule snapshot into the engine.
    fn reload_rules(&self);
    /// Current DNS listen address if running.
    fn listen_addr(&self) -> Option<SocketAddr>;
}

pub fn router(state: Arc<AppState>) -> Router {
    Router::new()
        .route("/v1/health", get(health))
        .route("/v1/pair", post(pair))
        .route("/v1/pair/code", post(create_pair_code))
        .route("/v1/status", get(status))
        .route("/v1/protection", get(get_protection).post(set_protection))
        .route("/v1/settings", get(get_settings).put(put_settings))
        .route("/v1/lists", get(list_lists).post(create_list))
        .route(
            "/v1/lists/{id}",
            get(get_list).put(update_list).delete(delete_list),
        )
        .route("/v1/lists/{id}/enable", post(enable_list))
        .route("/v1/lists/{id}/disable", post(disable_list))
        .route("/v1/lists/{id}/export", get(export_list))
        .route(
            "/v1/lists/{id}/rules",
            get(list_rules).post(add_rule_to_list),
        )
        .route("/v1/lists/{id}/update", post(update_list_remote))
        .route("/v1/rules", get(list_all_rules).post(create_manual_rule))
        .route("/v1/rules/{id}", delete(delete_rule).put(update_rule))
        .route("/v1/rules/{id}/enable", post(enable_rule))
        .route("/v1/rules/{id}/disable", post(disable_rule))
        .route("/v1/activity", get(list_activity).delete(clear_activity))
        .route("/v1/stats", get(stats))
        .route("/v1/bypasses", get(list_bypasses).post(create_bypass))
        .route("/v1/bypasses/{id}", delete(remove_bypass))
        .route("/v1/check", get(check_domain)) // extension lookup
        .route("/v1/blockinfo", get(block_info)) // extension block details
        .route("/v1/providers", get(list_providers))
        .route("/v1/import/preview", post(import_preview))
        .route("/v1/import", post(import_apply))
        .route("/v1/import/url", post(import_url))
        .route("/v1/export/{id}", get(export_list_standalone))
        .layer(axum::middleware::from_fn_with_state(
            state.clone(),
            auth_middleware,
        ))
        .with_state(state)
}

/// Start the HTTP server on 127.0.0.1:port.
pub async fn serve(state: Arc<AppState>, port: u16, mut shutdown: watch::Receiver<()>) {
    let addr = SocketAddr::from(([127, 0, 0, 1], port));
    let listener = match tokio::net::TcpListener::bind(addr).await {
        Ok(l) => l,
        Err(e) => {
            tracing::error!("api bind failed on {addr}: {e}");
            return;
        }
    };
    tracing::info!("spire-api listening on http://{addr}");
    let app = router(state);
    axum::serve(listener, app)
        .with_graceful_shutdown(async move {
            let _ = shutdown.changed().await;
        })
        .await
        .ok();
}

// ---------- auth ----------

async fn auth_middleware(
    State(state): State<Arc<AppState>>,
    req: axum::extract::Request,
    next: axum::middleware::Next,
) -> Response {
    let path = req.uri().path().to_string();
    // Public endpoints (pairing itself is unauthenticated by design; the
    // code is single-use and short-lived).
    if path == "/v1/health" || path == "/v1/pair" {
        return next.run(req).await;
    }
    let headers = req.headers().clone();
    let auth = headers
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    let token = auth.strip_prefix("Bearer ").unwrap_or("");
    let ok = (!token.is_empty() && token == state.api_token)
        || state
            .storage
            .extension_token_hash()
            .ok()
            .flatten()
            .map(|h| sha256_hex(token) == h)
            .unwrap_or(false);
    if !ok {
        return (StatusCode::UNAUTHORIZED, "unauthorized").into_response();
    }
    next.run(req).await
}

fn sha256_hex(data: &str) -> String {
    use sha2::{Digest, Sha256};
    let mut h = Sha256::new();
    h.update(data.as_bytes());
    hex::encode(h.finalize())
}

// ---------- handlers ----------

type ApiResult<T> = Result<Json<T>, (StatusCode, String)>;

fn err<E: std::fmt::Display>(e: E) -> (StatusCode, String) {
    (StatusCode::INTERNAL_SERVER_ERROR, e.to_string())
}

async fn health() -> &'static str {
    "ok"
}

#[derive(Deserialize)]
struct PairRequest {
    code: String,
}

#[derive(Serialize)]
struct PairResponse {
    token: String,
}

async fn pair(
    State(state): State<Arc<AppState>>,
    Json(req): Json<PairRequest>,
) -> ApiResult<PairResponse> {
    // Generate a random extension token.
    let token = uuid::Uuid::new_v4().to_string() + &uuid::Uuid::new_v4().to_string();
    let ok = state
        .storage
        .redeem_pairing_code(&req.code, &token)
        .map_err(err)?;
    if !ok {
        return Err((StatusCode::FORBIDDEN, "invalid or expired code".into()));
    }
    Ok(Json(PairResponse { token }))
}

#[derive(Serialize)]
struct PairCodeResponse {
    code: String,
    expires_in_secs: u64,
}

/// UI-authenticated endpoint: generate a short-lived pairing code for
/// browser extensions.
async fn create_pair_code(State(state): State<Arc<AppState>>) -> ApiResult<PairCodeResponse> {
    let code = state.storage.create_pairing_code(300).map_err(err)?;
    Ok(Json(PairCodeResponse {
        code,
        expires_in_secs: 300,
    }))
}

#[derive(Serialize)]
struct StatusResponse {
    protection_enabled: bool,
    dns_running: bool,
    dns_listen: Option<String>,
    version: String,
    lists: usize,
    rules: usize,
}

async fn status(State(state): State<Arc<AppState>>) -> ApiResult<StatusResponse> {
    let lists = state.storage.list_lists().map_err(err)?;
    let rules = state.storage.active_rules().map_err(err)?;
    Ok(Json(StatusResponse {
        protection_enabled: state.enabled.load(Ordering::Relaxed),
        dns_running: state.dns_control.is_running(),
        dns_listen: state.dns_control.listen_addr().map(|a| a.to_string()),
        version: env!("CARGO_PKG_VERSION").into(),
        lists: lists.len(),
        rules: rules.len(),
    }))
}

#[derive(Serialize)]
struct ProtectionResponse {
    enabled: bool,
}

async fn get_protection(State(state): State<Arc<AppState>>) -> ApiResult<ProtectionResponse> {
    Ok(Json(ProtectionResponse {
        enabled: state.enabled.load(Ordering::Relaxed),
    }))
}

#[derive(Deserialize)]
struct SetProtectionRequest {
    enabled: bool,
}

async fn set_protection(
    State(state): State<Arc<AppState>>,
    Json(req): Json<SetProtectionRequest>,
) -> ApiResult<ProtectionResponse> {
    if req.enabled {
        state.dns_control.start().await.map_err(|e| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                format!("failed to start protection: {e}"),
            )
        })?;
        state.enabled.store(true, Ordering::Relaxed);
        // Persist preference.
        if let Ok(mut s) = state.settings.write() {
            s.protection_enabled = true;
            let _ = state.storage.set_settings(&s);
        }
    } else {
        state.dns_control.stop().await.map_err(|e| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                format!("failed to stop protection: {e}"),
            )
        })?;
        state.enabled.store(false, Ordering::Relaxed);
        if let Ok(mut s) = state.settings.write() {
            s.protection_enabled = false;
            let _ = state.storage.set_settings(&s);
        }
    }
    let _ = state.events.send("protection_changed".into());
    Ok(Json(ProtectionResponse {
        enabled: req.enabled,
    }))
}

async fn get_settings(State(state): State<Arc<AppState>>) -> ApiResult<Settings> {
    let s = state.settings.read().map_err(|_| err("lock"))?.clone();
    Ok(Json(s))
}

async fn put_settings(
    State(state): State<Arc<AppState>>,
    Json(new): Json<Settings>,
) -> ApiResult<Settings> {
    // Sanitize: don't allow disabling essential protections accidentally.
    let mut s = new;
    if s.dns_port == 0 {
        s.dns_port = 53;
    }
    if s.api_port == 0 {
        s.api_port = 47821;
    }
    *state.settings.write().map_err(|_| err("lock"))? = s.clone();
    state.storage.set_settings(&s).map_err(err)?;
    state.dns_control.reload_rules();
    Ok(Json(s))
}

// ----- lists -----

async fn list_lists(State(state): State<Arc<AppState>>) -> ApiResult<Vec<ListMeta>> {
    let lists = state.storage.list_lists().map_err(err)?;
    Ok(Json(lists))
}

#[derive(Deserialize)]
struct CreateListRequest {
    name: String,
    #[serde(default)]
    description: String,
    #[serde(default)]
    rules: Vec<RuleInput>,
}

async fn create_list(
    State(state): State<Arc<AppState>>,
    Json(req): Json<CreateListRequest>,
) -> ApiResult<ListMeta> {
    if req.name.trim().is_empty() {
        return Err((StatusCode::BAD_REQUEST, "name required".into()));
    }
    let id = uuid::Uuid::new_v4().to_string();
    let now = chrono::Utc::now();
    let rules = rules_from_inputs(&req.rules, &id, &req.name)
        .map_err(|e| (StatusCode::BAD_REQUEST, e.to_string()))?;
    let meta = ListMeta {
        id: id.clone(),
        name: req.name,
        description: req.description,
        author: String::new(),
        version: "1.0.0".into(),
        homepage: None,
        license: None,
        source_url: None,
        builtin: false,
        essential: false,
        enabled: true,
        rule_count: rules.len() as u64,
        created_at: now,
        updated_at: now,
        last_update_check: None,
        content_hash: None,
    };
    state.storage.upsert_list(&meta).map_err(err)?;
    state.storage.replace_list_rules(&id, &rules).map_err(err)?;
    state.dns_control.reload_rules();
    Ok(Json(meta))
}

async fn get_list(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
) -> ApiResult<ProtectionList> {
    let meta = state
        .storage
        .get_list(&id)
        .map_err(err)?
        .ok_or((StatusCode::NOT_FOUND, "list not found".to_string()))?;
    let rules = state.storage.list_rules(Some(&id)).map_err(err)?;
    Ok(Json(ProtectionList { meta, rules }))
}

#[derive(Deserialize)]
struct UpdateListRequest {
    name: Option<String>,
    description: Option<String>,
    enabled: Option<bool>,
}

async fn update_list(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
    Json(req): Json<UpdateListRequest>,
) -> ApiResult<ListMeta> {
    let mut meta = state
        .storage
        .get_list(&id)
        .map_err(err)?
        .ok_or((StatusCode::NOT_FOUND, "list not found".to_string()))?;
    if let Some(n) = req.name {
        if n.trim().is_empty() {
            return Err((StatusCode::BAD_REQUEST, "name cannot be empty".into()));
        }
        meta.name = n;
    }
    if let Some(d) = req.description {
        meta.description = d;
    }
    if let Some(e) = req.enabled {
        meta.enabled = e;
    }
    meta.updated_at = chrono::Utc::now();
    state.storage.upsert_list(&meta).map_err(err)?;
    state.dns_control.reload_rules();
    Ok(Json(meta))
}

async fn delete_list(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
) -> Result<StatusCode, (StatusCode, String)> {
    let meta = state
        .storage
        .get_list(&id)
        .map_err(err)?
        .ok_or((StatusCode::NOT_FOUND, "list not found".to_string()))?;
    if meta.essential {
        return Err((
            StatusCode::FORBIDDEN,
            "essential lists cannot be deleted (disable instead)".into(),
        ));
    }
    state.storage.delete_list(&id).map_err(err)?;
    state.dns_control.reload_rules();
    Ok(StatusCode::NO_CONTENT)
}

async fn enable_list(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
) -> ApiResult<ListMeta> {
    state.storage.set_list_enabled(&id, true).map_err(err)?;
    state.dns_control.reload_rules();
    let meta = state
        .storage
        .get_list(&id)
        .map_err(err)?
        .ok_or((StatusCode::NOT_FOUND, "list not found".to_string()))?;
    Ok(Json(meta))
}

async fn disable_list(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
) -> ApiResult<ListMeta> {
    state.storage.set_list_enabled(&id, false).map_err(err)?;
    state.dns_control.reload_rules();
    let meta = state
        .storage
        .get_list(&id)
        .map_err(err)?
        .ok_or((StatusCode::NOT_FOUND, "list not found".to_string()))?;
    Ok(Json(meta))
}

async fn export_list(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
) -> Result<Response, (StatusCode, String)> {
    let meta = state
        .storage
        .get_list(&id)
        .map_err(err)?
        .ok_or((StatusCode::NOT_FOUND, "list not found".to_string()))?;
    let rules = state.storage.list_rules(Some(&id)).map_err(err)?;
    let list = ProtectionList { meta, rules };
    let text = export_spirelist(&list).map_err(err)?;
    Ok((
        [(header::CONTENT_TYPE, "application/json")],
        [(
            header::CONTENT_DISPOSITION,
            format!(
                "attachment; filename=\"{}.spirelist\"",
                sanitize_filename(&list.meta.name)
            ),
        )],
        text,
    )
        .into_response())
}

fn sanitize_filename(s: &str) -> String {
    s.chars()
        .map(|c| {
            if c.is_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect()
}

async fn list_rules(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
) -> ApiResult<Vec<Rule>> {
    let rules = state.storage.list_rules(Some(&id)).map_err(err)?;
    Ok(Json(rules))
}

#[derive(Deserialize)]
struct AddRuleRequest {
    #[serde(rename = "type")]
    kind: String,
    value: String,
    action: Action,
}

async fn add_rule_to_list(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
    Json(req): Json<AddRuleRequest>,
) -> ApiResult<Rule> {
    let meta = state
        .storage
        .get_list(&id)
        .map_err(err)?
        .ok_or((StatusCode::NOT_FOUND, "list not found".to_string()))?;
    let inputs = vec![RuleInput {
        kind: req.kind,
        value: req.value,
        action: req.action,
    }];
    let mut rules = rules_from_inputs(&inputs, &id, &meta.name)
        .map_err(|e| (StatusCode::BAD_REQUEST, e.to_string()))?;
    let rule = rules.remove(0);
    state.storage.add_rule(&rule).map_err(err)?;
    state.dns_control.reload_rules();
    Ok(Json(rule))
}

async fn update_list_remote(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
) -> ApiResult<ListMeta> {
    let meta = state
        .storage
        .get_list(&id)
        .map_err(err)?
        .ok_or((StatusCode::NOT_FOUND, "list not found".to_string()))?;
    let url = meta.source_url.clone().ok_or((
        StatusCode::BAD_REQUEST,
        "list has no source URL".to_string(),
    ))?;
    let (bytes, hash) = fetch_remote_list(&url, meta.content_hash.as_deref())
        .await
        .map_err(|e| (StatusCode::BAD_GATEWAY, e.to_string()))?;
    let parsed = parse_downloaded(&bytes, &meta.name)
        .map_err(|e| (StatusCode::BAD_REQUEST, e.to_string()))?;
    // Re-home parsed rules under the existing list id and fix provenance.
    let mut rules = parsed.list.rules;
    let rule_count = rules.len();
    for r in &mut rules {
        r.list_id = Some(id.clone());
        r.source = RuleSource::List {
            list_id: id.clone(),
            list_name: meta.name.clone(),
        };
    }
    // Preserve user metadata; only replace rules for remote lists.
    state.storage.replace_list_rules(&id, &rules).map_err(err)?;
    let mut updated = meta.clone();
    updated.updated_at = chrono::Utc::now();
    updated.last_update_check = Some(chrono::Utc::now());
    updated.content_hash = Some(hash);
    updated.rule_count = rule_count as u64;
    state.storage.upsert_list(&updated).map_err(err)?;
    state.dns_control.reload_rules();
    Ok(Json(updated))
}

// ----- rules -----

async fn list_all_rules(State(state): State<Arc<AppState>>) -> ApiResult<Vec<Rule>> {
    let rules = state.storage.list_rules(None).map_err(err)?;
    Ok(Json(rules))
}

async fn create_manual_rule(
    State(state): State<Arc<AppState>>,
    Json(req): Json<AddRuleRequest>,
) -> ApiResult<Rule> {
    // Manual rules live in an implicit "manual" list (list_id NULL).
    let inputs = vec![RuleInput {
        kind: req.kind,
        value: req.value,
        action: req.action,
    }];
    // rules_from_inputs requires list_id; create with a sentinel then clear.
    let mut rules = rules_from_inputs(&inputs, "", "Manual")
        .map_err(|e| (StatusCode::BAD_REQUEST, e.to_string()))?;
    let mut rule = rules.remove(0);
    rule.list_id = None;
    rule.source = RuleSource::Manual;
    state.storage.add_rule(&rule).map_err(err)?;
    state.dns_control.reload_rules();
    Ok(Json(rule))
}

async fn update_rule(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
    Json(req): Json<AddRuleRequest>,
) -> ApiResult<Rule> {
    let mut rule = state
        .storage
        .get_rule(&id)
        .map_err(err)?
        .ok_or((StatusCode::NOT_FOUND, "rule not found".to_string()))?;
    let inputs = vec![RuleInput {
        kind: req.kind,
        value: req.value,
        action: req.action,
    }];
    let list_id = rule.list_id.clone().unwrap_or_default();
    let mut parsed = rules_from_inputs(&inputs, &list_id, "")
        .map_err(|e| (StatusCode::BAD_REQUEST, e.to_string()))?;
    let new = parsed.remove(0);
    rule.kind = new.kind;
    rule.action = new.action;
    state.storage.delete_rule(&id).map_err(err)?;
    state.storage.add_rule(&rule).map_err(err)?;
    state.dns_control.reload_rules();
    Ok(Json(rule))
}

async fn delete_rule(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
) -> Result<StatusCode, (StatusCode, String)> {
    state.storage.delete_rule(&id).map_err(err)?;
    state.dns_control.reload_rules();
    Ok(StatusCode::NO_CONTENT)
}

async fn enable_rule(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
) -> ApiResult<Rule> {
    state.storage.set_rule_enabled(&id, true).map_err(err)?;
    state.dns_control.reload_rules();
    let r = state
        .storage
        .get_rule(&id)
        .map_err(err)?
        .ok_or((StatusCode::NOT_FOUND, "rule not found".to_string()))?;
    Ok(Json(r))
}

async fn disable_rule(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
) -> ApiResult<Rule> {
    state.storage.set_rule_enabled(&id, false).map_err(err)?;
    state.dns_control.reload_rules();
    let r = state
        .storage
        .get_rule(&id)
        .map_err(err)?
        .ok_or((StatusCode::NOT_FOUND, "rule not found".to_string()))?;
    Ok(Json(r))
}

// ----- activity / stats -----

#[derive(Deserialize)]
struct ActivityQuery {
    limit: Option<u32>,
    offset: Option<u32>,
    action: Option<String>,
    search: Option<String>,
}

async fn list_activity(
    State(state): State<Arc<AppState>>,
    Query(q): Query<ActivityQuery>,
) -> ApiResult<Vec<ActivityEvent>> {
    let action = match q.action.as_deref() {
        Some("block") => Some(Action::Block),
        Some("allow") => Some(Action::Allow),
        _ => None,
    };
    let events = state
        .storage
        .list_activity(
            q.limit.unwrap_or(200),
            q.offset.unwrap_or(0),
            action,
            q.search.as_deref(),
        )
        .map_err(err)?;
    Ok(Json(events))
}

async fn clear_activity(
    State(state): State<Arc<AppState>>,
) -> Result<StatusCode, (StatusCode, String)> {
    state.storage.clear_activity().map_err(err)?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
struct StatsQuery {
    hours: Option<u32>,
}

async fn stats(
    State(state): State<Arc<AppState>>,
    Query(q): Query<StatsQuery>,
) -> ApiResult<Stats> {
    let hours = q.hours.unwrap_or(24).clamp(1, 24 * 90);
    let since = chrono::Utc::now() - chrono::Duration::hours(hours as i64);
    let s = state.storage.stats(since).map_err(err)?;
    Ok(Json(s))
}

// ----- bypasses -----

async fn list_bypasses(State(state): State<Arc<AppState>>) -> ApiResult<Vec<Bypass>> {
    let b = state.storage.list_bypasses().map_err(err)?;
    Ok(Json(b))
}

#[derive(Deserialize)]
struct CreateBypassRequest {
    domain: String,
    /// TTL in seconds; null/absent = persistent.
    ttl_secs: Option<u64>,
}

async fn create_bypass(
    State(state): State<Arc<AppState>>,
    Json(req): Json<CreateBypassRequest>,
) -> ApiResult<Bypass> {
    let domain =
        Domain::parse(&req.domain).map_err(|e| (StatusCode::BAD_REQUEST, e.to_string()))?;
    let b = state
        .storage
        .add_bypass(&domain, req.ttl_secs, "user")
        .map_err(err)?;
    state.dns_control.reload_rules();
    Ok(Json(b))
}

async fn remove_bypass(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
) -> Result<StatusCode, (StatusCode, String)> {
    state.storage.remove_bypass(&id).map_err(err)?;
    state.dns_control.reload_rules();
    Ok(StatusCode::NO_CONTENT)
}

// ----- extension endpoints -----

#[derive(Deserialize)]
struct CheckQuery {
    host: String,
}

#[derive(Serialize)]
struct CheckResponse {
    blocked: bool,
    reason: Option<String>,
    rule: Option<String>,
    list: Option<String>,
}

/// Lightweight check used by the extension before navigating.
async fn check_domain(
    State(state): State<Arc<AppState>>,
    Query(q): Query<CheckQuery>,
) -> ApiResult<CheckResponse> {
    let domain = Domain::parse(&q.host)
        .map_err(|_| (StatusCode::BAD_REQUEST, "invalid host".to_string()))?;
    if !state.enabled.load(Ordering::Relaxed) {
        return Ok(Json(CheckResponse {
            blocked: false,
            reason: None,
            rule: None,
            list: None,
        }));
    }
    if state.storage.find_bypass(&domain).map_err(err)?.is_some() {
        return Ok(Json(CheckResponse {
            blocked: false,
            reason: Some("bypass active".into()),
            rule: None,
            list: None,
        }));
    }
    let snapshot = state
        .rules
        .read()
        .map_err(|_| err("lock"))
        .map(|g| (*g).clone())?;
    let m = snapshot.evaluate(&domain);
    Ok(Json(CheckResponse {
        blocked: m.action == Action::Block,
        reason: Some(m.reason),
        rule: m.rule.map(|r| match r.kind {
            RuleKind::Domain { value }
            | RuleKind::Host { value }
            | RuleKind::Wildcard { value }
            | RuleKind::Tld { value } => value,
        }),
        list: m.list_name,
    }))
}

#[derive(Serialize)]
struct BlockInfoResponse {
    domain: String,
    blocked: bool,
    reason: Option<String>,
    rule_value: Option<String>,
    rule_kind: Option<String>,
    list_name: Option<String>,
    timestamp: String,
}

async fn block_info(
    State(state): State<Arc<AppState>>,
    Query(q): Query<CheckQuery>,
) -> ApiResult<BlockInfoResponse> {
    let domain = Domain::parse(&q.host)
        .map_err(|_| (StatusCode::BAD_REQUEST, "invalid host".to_string()))?;
    if !state.enabled.load(Ordering::Relaxed) {
        return Ok(Json(BlockInfoResponse {
            domain: domain.to_string(),
            blocked: false,
            reason: None,
            rule_value: None,
            rule_kind: None,
            list_name: None,
            timestamp: chrono::Utc::now().to_rfc3339(),
        }));
    }
    if state.storage.find_bypass(&domain).map_err(err)?.is_some() {
        return Ok(Json(BlockInfoResponse {
            domain: domain.to_string(),
            blocked: false,
            reason: Some("bypass active".into()),
            rule_value: None,
            rule_kind: None,
            list_name: None,
            timestamp: chrono::Utc::now().to_rfc3339(),
        }));
    }
    let snapshot = state
        .rules
        .read()
        .map_err(|_| err("lock"))
        .map(|g| (*g).clone())?;
    let m = snapshot.evaluate(&domain);
    let (rv, rk) = m
        .rule
        .as_ref()
        .map(|r| {
            let (v, k) = match &r.kind {
                RuleKind::Domain { value } => (value.clone(), "domain"),
                RuleKind::Host { value } => (value.clone(), "host"),
                RuleKind::Wildcard { value } => (value.clone(), "wildcard"),
                RuleKind::Tld { value } => (value.clone(), "tld"),
            };
            (Some(v), Some(k.to_string()))
        })
        .unwrap_or((None, None));
    Ok(Json(BlockInfoResponse {
        domain: domain.to_string(),
        blocked: m.action == Action::Block,
        reason: Some(m.reason),
        rule_value: rv,
        rule_kind: rk,
        list_name: m.list_name,
        timestamp: chrono::Utc::now().to_rfc3339(),
    }))
}

// ----- providers -----

async fn list_providers(State(state): State<Arc<AppState>>) -> ApiResult<Vec<DnsProvider>> {
    let s = state.settings.read().map_err(|_| err("lock"))?.clone();
    let mut providers = spire_core::settings::builtin_providers();
    providers.extend(s.custom_providers.clone());
    Ok(Json(providers))
}

// ----- import/export -----

#[derive(Deserialize)]
struct ImportPreviewRequest {
    /// Raw file content (UTF-8) — used for .spirelist and hosts files.
    content: String,
    /// Optional filename hint for format detection.
    #[serde(default)]
    filename: Option<String>,
}

#[derive(Serialize)]
struct ImportPreviewResponse {
    name: String,
    description: String,
    rule_count: usize,
    errors: Vec<String>,
    duplicates_skipped: usize,
    sample_rules: Vec<String>,
}

async fn import_preview(Json(req): Json<ImportPreviewRequest>) -> ApiResult<ImportPreviewResponse> {
    let parsed = if req
        .filename
        .as_deref()
        .map(|f| f.ends_with(".hosts") || f.ends_with("hosts"))
        .unwrap_or(false)
    {
        let (domains, errors) = spire_lists::parse_hosts_file(&req.content);
        if domains.is_empty() {
            return Err((StatusCode::BAD_REQUEST, "no valid domains found".into()));
        }
        let name = req
            .filename
            .as_deref()
            .and_then(|f| f.rsplit('/').next())
            .unwrap_or("Imported hosts")
            .to_string();
        let id = uuid::Uuid::new_v4().to_string();
        let rules = spire_lists::hosts_rules(&domains, &id, &name);
        let sample = rules
            .iter()
            .take(10)
            .map(|r| match &r.kind {
                RuleKind::Domain { value } => format!("block {value}"),
                _ => String::new(),
            })
            .collect();
        return Ok(Json(ImportPreviewResponse {
            name,
            description: "Imported from hosts file".into(),
            rule_count: rules.len(),
            errors,
            duplicates_skipped: 0,
            sample_rules: sample,
        }));
    } else {
        parse_spirelist(&req.content).map_err(|e| (StatusCode::BAD_REQUEST, e.to_string()))?
    };

    let sample = parsed
        .list
        .rules
        .iter()
        .take(10)
        .map(|r| {
            let v = match &r.kind {
                RuleKind::Domain { value }
                | RuleKind::Host { value }
                | RuleKind::Wildcard { value }
                | RuleKind::Tld { value } => value.clone(),
            };
            format!("{:?} {}", r.action, v)
        })
        .collect();

    Ok(Json(ImportPreviewResponse {
        name: parsed.list.meta.name,
        description: parsed.list.meta.description,
        rule_count: parsed.list.rules.len(),
        errors: parsed.errors,
        duplicates_skipped: parsed.duplicates_skipped,
        sample_rules: sample,
    }))
}

#[derive(Deserialize)]
struct ImportApplyRequest {
    content: String,
    #[serde(default)]
    filename: Option<String>,
    /// "new" | "merge" | "replace"
    mode: String,
    /// Required for merge/replace.
    target_list_id: Option<String>,
}

#[derive(Serialize)]
struct ImportApplyResponse {
    list_id: String,
    name: String,
    added: usize,
    duplicates: usize,
    errors: Vec<String>,
}

async fn import_apply(
    State(state): State<Arc<AppState>>,
    Json(req): Json<ImportApplyRequest>,
) -> ApiResult<ImportApplyResponse> {
    if req.content.len() > spire_lists::MAX_IMPORT_BYTES {
        return Err((StatusCode::PAYLOAD_TOO_LARGE, "file too large".into()));
    }
    let fallback_name = req
        .filename
        .as_deref()
        .and_then(|f| f.rsplit(['/', '\\']).next())
        .filter(|s| !s.is_empty())
        .unwrap_or("Imported hosts");
    let parsed = match detect_format(req.content.as_bytes()) {
        ListFormat::Hosts => parse_downloaded(req.content.as_bytes(), fallback_name)
            .map_err(|e| (StatusCode::BAD_REQUEST, e.to_string()))?,
        ListFormat::SpireList => {
            parse_spirelist(&req.content).map_err(|e| (StatusCode::BAD_REQUEST, e.to_string()))?
        }
    };

    match req.mode.as_str() {
        "new" => {
            let meta = parsed.list.meta.clone();
            state.storage.upsert_list(&meta).map_err(err)?;
            state
                .storage
                .replace_list_rules(&meta.id, &parsed.list.rules)
                .map_err(err)?;
            state.dns_control.reload_rules();
            Ok(Json(ImportApplyResponse {
                list_id: meta.id,
                name: meta.name,
                added: parsed.list.rules.len(),
                duplicates: parsed.duplicates_skipped,
                errors: parsed.errors,
            }))
        }
        "merge" | "replace" => {
            let target_id = req.target_list_id.ok_or((
                StatusCode::BAD_REQUEST,
                "target_list_id required for merge/replace".to_string(),
            ))?;
            let existing_meta = state
                .storage
                .get_list(&target_id)
                .map_err(err)?
                .ok_or((StatusCode::NOT_FOUND, "target list not found".to_string()))?;
            let existing_rules = state.storage.list_rules(Some(&target_id)).map_err(err)?;

            let final_rules = if req.mode == "replace" {
                // Replace: incoming rules become the list's rules.
                let mut rules = parsed.list.rules.clone();
                for r in &mut rules {
                    r.list_id = Some(target_id.clone());
                    r.source = RuleSource::List {
                        list_id: target_id.clone(),
                        list_name: existing_meta.name.clone(),
                    };
                }
                rules
            } else {
                // Merge: dedupe against existing.
                let mut incoming = parsed.list.rules.clone();
                for r in &mut incoming {
                    r.list_id = Some(target_id.clone());
                }
                let (merged, added, _dupes) = merge_rules(&existing_rules, &incoming);
                let _ = added;
                merged
            };
            state
                .storage
                .replace_list_rules(&target_id, &final_rules)
                .map_err(err)?;
            let mut meta = existing_meta.clone();
            meta.updated_at = chrono::Utc::now();
            meta.rule_count = final_rules.len() as u64;
            state.storage.upsert_list(&meta).map_err(err)?;
            state.dns_control.reload_rules();
            Ok(Json(ImportApplyResponse {
                list_id: target_id,
                name: meta.name,
                added: final_rules.len(),
                duplicates: parsed.duplicates_skipped,
                errors: parsed.errors,
            }))
        }
        other => Err((
            StatusCode::BAD_REQUEST,
            format!("unknown mode '{other}' (expected new|merge|replace)"),
        )),
    }
}

#[derive(Deserialize)]
struct ImportUrlRequest {
    url: String,
    mode: String,
    target_list_id: Option<String>,
}

async fn import_url(
    State(state): State<Arc<AppState>>,
    Json(req): Json<ImportUrlRequest>,
) -> ApiResult<ImportApplyResponse> {
    // Reuse import_apply by fetching first.
    let (bytes, _hash) = fetch_remote_list(&req.url, None)
        .await
        .map_err(|e| (StatusCode::BAD_GATEWAY, e.to_string()))?;
    let text = String::from_utf8(bytes).map_err(|_| {
        (
            StatusCode::BAD_REQUEST,
            "remote content is not UTF-8".to_string(),
        )
    })?;
    let inner = ImportApplyRequest {
        content: text,
        filename: Some(req.url.clone()),
        mode: req.mode,
        target_list_id: req.target_list_id,
    };
    import_apply(State(state), Json(inner)).await
}

async fn export_list_standalone(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
) -> Result<Response, (StatusCode, String)> {
    export_list(State(state), Path(id)).await
}
