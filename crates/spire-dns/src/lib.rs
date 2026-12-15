//! Spire DNS filtering engine.
//!
//! Listens for DNS queries on UDP and TCP, evaluates them against the rule
//! snapshot, answers blocked queries locally according to the configured
//! [`BlockStrategy`], and forwards permitted queries to configured upstream
//! resolvers (plain DNS, DNS-over-HTTPS, or DNS-over-TLS).
//!
//! DNSSEC note: Spire does not perform DNSSEC validation itself. When using
//! an upstream that validates (Cloudflare/Google/Quad9 with DNSSEC enabled),
//! validated answers are returned as-is. Blocked domains return synthetic
//! responses which are unsigned; clients that require DNSSEC (AD bit)
//! will see validation failures for blocked names, which is the desired
//! fail-closed behavior. See docs/DNS.md.

use chrono::Utc;
use hickory_proto::op::{Message, MessageType, OpCode, Query, ResponseCode};
use hickory_proto::rr::rdata::{A, AAAA};
use hickory_proto::rr::{RData, Record, RecordType};
use hickory_proto::serialize::binary::BinEncodable;
use spire_core::domain::{normalize_domain, Domain};
use spire_core::models::{Action, ActivityEvent, Bypass, QueryType};
use spire_core::settings::{BlockStrategy, DnsProtocol, DnsProvider};
use spire_core::SpireResult;
use spire_rules::RuleSnapshot;
use std::collections::HashMap;
use std::net::SocketAddr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, RwLock};
use std::time::{Duration, Instant};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream, UdpSocket};
use tokio::sync::watch;
use tracing::{debug, info, warn};

/// Runtime configuration for the DNS server.
#[derive(Debug, Clone)]
pub struct DnsConfig {
    /// Address to listen on (e.g. 127.0.0.1:53).
    pub listen: SocketAddr,
    /// Ordered upstream providers; first is primary.
    pub providers: Vec<DnsProvider>,
    pub block_strategy: BlockStrategy,
    pub sinkhole_v4: String,
    pub cache_ttl_secs: u64,
    pub upstream_timeout_ms: u64,
}

/// Bypass lookup callback.
pub type BypassFn = Arc<dyn Fn(&Domain) -> Option<Bypass> + Send + Sync>;

/// Hooks into the rest of the system (rules, bypasses, activity log).
#[derive(Clone)]
pub struct FilterHooks {
    pub rules: Arc<RwLock<RuleSnapshot>>,
    /// Returns true if the domain (or a parent) has an active bypass.
    pub bypass: BypassFn,
    /// Called for every query when activity logging is enabled.
    pub activity: Arc<dyn Fn(ActivityEvent) + Send + Sync>,
    /// Whether protection is currently active.
    pub enabled: Arc<AtomicBool>,
}

/// The DNS server.
pub struct DnsServer {
    config: DnsConfig,
    hooks: FilterHooks,
    cache: Arc<RwLock<HashMap<CacheKey, CacheEntry>>>,
    http: reqwest::Client,
    tls_connector: tokio_rustls::TlsConnector,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct CacheKey {
    name: String,
    qtype: u16,
    qclass: u16,
}

struct CacheEntry {
    message: Message,
    expires: Instant,
}

impl DnsServer {
    pub fn new(config: DnsConfig, hooks: FilterHooks) -> Self {
        let http = reqwest::Client::builder()
            .timeout(Duration::from_millis(config.upstream_timeout_ms.max(500)))
            .user_agent("Spire-DNS/1.0")
            .build()
            .unwrap_or_else(|_| reqwest::Client::new());

        let mut roots = rustls::RootCertStore::empty();
        roots.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
        #[allow(deprecated)]
        let provider = Arc::new(rustls::crypto::ring::default_provider());
        let tls_config = rustls::ClientConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()
            .map_err(|e| spire_core::SpireError::Dns(format!("tls config: {e}")))
            .unwrap_or_else(|_| unreachable!())
            .with_root_certificates(roots)
            .with_no_client_auth();
        let tls_connector = tokio_rustls::TlsConnector::from(Arc::new(tls_config));

        Self {
            config,
            hooks,
            cache: Arc::new(RwLock::new(HashMap::new())),
            http,
            tls_connector,
        }
    }

    /// Run the server until `shutdown` fires. Binds UDP and TCP on the
    /// configured address.
    pub async fn run(self: &Arc<Self>, shutdown: watch::Receiver<()>) -> SpireResult<()> {
        let udp = std::sync::Arc::new(
            UdpSocket::bind(self.config.listen)
                .await
                .map_err(|e| spire_core::SpireError::Dns(format!("udp bind: {e}")))?,
        );
        let tcp = TcpListener::bind(self.config.listen)
            .await
            .map_err(|e| spire_core::SpireError::Dns(format!("tcp bind: {e}")))?;
        info!("spire-dns listening on {} (udp+tcp)", self.config.listen);

        let this = Arc::clone(self);
        let mut udp_shutdown = shutdown.clone();
        let udp_task = tokio::spawn(async move {
            let mut buf = vec![0u8; 4096];
            loop {
                tokio::select! {
                    _ = udp_shutdown.changed() => break,
                    r = udp.recv_from(&mut buf) => {
                        match r {
                            Ok((n, peer)) => {
                                let data = buf[..n].to_vec();
                                let server = this.clone();
                                let udp = udp.clone();
                                tokio::spawn(async move {
                                    if let Some(resp) = server.handle(&data).await {
                                        let _ = udp.send_to(&resp, peer).await;
                                    }
                                });
                            }
                            Err(e) => warn!("udp recv error: {e}"),
                        }
                    }
                }
            }
        });

        let this2 = Arc::clone(self);
        let mut tcp_shutdown = shutdown.clone();
        let tcp_task = tokio::spawn(async move {
            loop {
                tokio::select! {
                    _ = tcp_shutdown.changed() => break,
                    r = tcp.accept() => {
                        match r {
                            Ok((stream, peer)) => {
                                let server = this2.clone();
                                tokio::spawn(async move {
                                    server.handle_tcp(stream, peer).await;
                                });
                            }
                            Err(e) => warn!("tcp accept error: {e}"),
                        }
                    }
                }
            }
        });

        let _ = tokio::join!(udp_task, tcp_task);
        info!("spire-dns shut down");
        Ok(())
    }

    async fn handle_tcp(&self, mut stream: TcpStream, peer: SocketAddr) {
        let mut len_buf = [0u8; 2];
        loop {
            match stream.read_exact(&mut len_buf).await {
                Ok(_) => {}
                Err(_) => return,
            }
            let len = u16::from_be_bytes(len_buf) as usize;
            if len == 0 || len > 65535 {
                return;
            }
            let mut buf = vec![0u8; len];
            if stream.read_exact(&mut buf).await.is_err() {
                return;
            }
            if let Some(resp) = self.handle(&buf).await {
                let out_len = (resp.len() as u16).to_be_bytes();
                if stream.write_all(&out_len).await.is_err() {
                    return;
                }
                if stream.write_all(&resp).await.is_err() {
                    return;
                }
            }
            debug!("tcp query from {peer}");
        }
    }

    /// Process one DNS message; returns the response bytes (or None to drop).
    async fn handle(&self, request: &[u8]) -> Option<Vec<u8>> {
        let req_msg = match Message::from_vec(request) {
            Ok(m) => m,
            Err(e) => {
                warn!("failed to parse DNS request: {e}");
                return None;
            }
        };
        let query = req_msg.queries().first().cloned()?;

        let qname = query.name().to_utf8();
        let qname = qname.trim_end_matches('.').to_string();
        let domain = match normalize_domain(&qname) {
            Some(d) => d,
            None => {
                // Not a valid hostname (e.g. PTR reverse, weird names):
                // forward upstream untouched.
                return self.forward(request, &req_msg).await;
            }
        };
        let qtype = query_type_of(query.query_type());

        let enabled = self.hooks.enabled.load(Ordering::Relaxed);
        let decision = if !enabled {
            spire_core::models::MatchResult {
                action: Action::Allow,
                rule: None,
                list_name: None,
                reason: "protection disabled".into(),
            }
        } else if let Some(b) = (self.hooks.bypass)(&domain) {
            self.log_activity(
                &domain,
                qtype,
                Action::Allow,
                None,
                None,
                None,
                &b.created_by,
            );
            spire_core::models::MatchResult {
                action: Action::Allow,
                rule: None,
                list_name: None,
                reason: format!("bypass active until {:?}", b.expires_at),
            }
        } else {
            let snapshot = self.hooks.rules.read().ok().map(|g| (*g).clone())?;
            let m = snapshot.evaluate(&domain);
            if m.action == Action::Block {
                self.log_blocked(&domain, qtype, &m);
            } else {
                self.log_activity(&domain, qtype, Action::Allow, None, None, None, "resolver");
            }
            m
        };

        if decision.action == Action::Block {
            let resp = self.blocked_response(&req_msg, &query, &domain);
            return Some(resp);
        }

        // Allowed: serve from cache or forward.
        if let Some(cached) = self.cache_get(&query) {
            let mut msg = cached;
            msg.set_id(req_msg.id());
            return msg.to_bytes().ok();
        }

        match self.forward(request, &req_msg).await {
            Some(resp_bytes) => {
                if let Ok(msg) = Message::from_vec(&resp_bytes) {
                    self.cache_put(&query, &msg);
                }
                Some(resp_bytes)
            }
            None => {
                // All upstreams failed: SERVFAIL.
                let mut resp = self.base_response(&req_msg, ResponseCode::ServFail);
                resp.add_query(query);
                resp.to_bytes().ok()
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn log_activity(
        &self,
        domain: &Domain,
        qtype: QueryType,
        action: Action,
        rule_id: Option<String>,
        rule_value: Option<String>,
        list_name: Option<String>,
        _source: &str,
    ) {
        (self.hooks.activity)(ActivityEvent {
            id: 0,
            domain: domain.to_string(),
            query_type: qtype,
            action,
            rule_id,
            rule_value,
            list_id: None,
            list_name,
            timestamp: Utc::now(),
        });
    }

    fn log_blocked(&self, domain: &Domain, qtype: QueryType, m: &spire_core::models::MatchResult) {
        let (rid, rval) = m
            .rule
            .as_ref()
            .map(|r| {
                let v = match &r.kind {
                    spire_core::models::RuleKind::Domain { value }
                    | spire_core::models::RuleKind::Host { value }
                    | spire_core::models::RuleKind::Wildcard { value }
                    | spire_core::models::RuleKind::Tld { value } => value.clone(),
                };
                (Some(r.id.clone()), Some(v))
            })
            .unwrap_or((None, None));
        self.log_activity(
            domain,
            qtype,
            Action::Block,
            rid,
            rval,
            m.list_name.clone(),
            "rule",
        );
    }

    fn cache_get(&self, query: &Query) -> Option<Message> {
        let key = cache_key(query);
        let cache = self.cache.read().ok()?;
        let entry = cache.get(&key)?;
        if entry.expires > Instant::now() {
            Some(entry.message.clone())
        } else {
            None
        }
    }

    fn cache_put(&self, query: &Query, msg: &Message) {
        // Only cache successful responses with answers or intentional NODATA.
        if msg.response_code() != ResponseCode::NoError {
            return;
        }
        let ttl = msg
            .answers()
            .iter()
            .map(|r| r.ttl() as u64)
            .min()
            .unwrap_or(self.config.cache_ttl_secs)
            .min(self.config.cache_ttl_secs);
        if ttl == 0 {
            return;
        }
        let mut cache = match self.cache.write() {
            Ok(c) => c,
            Err(_) => return,
        };
        // Bound cache size.
        if cache.len() > 50_000 {
            let now = Instant::now();
            cache.retain(|_, e| e.expires > now);
        }
        cache.insert(
            cache_key(query),
            CacheEntry {
                message: msg.clone(),
                expires: Instant::now() + Duration::from_secs(ttl),
            },
        );
    }

    fn blocked_response(&self, req: &Message, query: &Query, _domain: &Domain) -> Vec<u8> {
        let strategy = self.config.block_strategy;
        let qtype = query.query_type();

        let code = match strategy {
            BlockStrategy::Nxdomain => ResponseCode::NXDomain,
            BlockStrategy::Nodata | BlockStrategy::SinkholeV4 | BlockStrategy::Sinkhole => {
                ResponseCode::NoError
            }
        };

        let mut resp = self.base_response(req, code);
        resp.add_query(query.clone());

        // Sinkhole: return the configured address for address queries.
        if matches!(
            strategy,
            BlockStrategy::SinkholeV4 | BlockStrategy::Sinkhole
        ) && matches!(qtype, RecordType::A | RecordType::AAAA)
        {
            let name = query.name().clone();
            let rdata = if qtype == RecordType::A {
                self.config
                    .sinkhole_v4
                    .parse::<std::net::Ipv4Addr>()
                    .map(|ip| RData::A(A(ip)))
                    .unwrap_or_else(|_| RData::A(A(std::net::Ipv4Addr::UNSPECIFIED)))
            } else {
                RData::AAAA(AAAA(std::net::Ipv6Addr::UNSPECIFIED))
            };
            let record = Record::from_rdata(name, 60, rdata);
            resp.add_answer(record);
        }

        resp.to_bytes().unwrap_or_default()
    }

    fn base_response(&self, req: &Message, code: ResponseCode) -> Message {
        let mut resp = Message::new();
        resp.set_id(req.id());
        resp.set_message_type(MessageType::Response);
        resp.set_op_code(OpCode::Query);
        resp.set_recursion_available(true);
        resp.set_recursion_desired(req.recursion_desired());
        resp.set_checking_disabled(req.checking_disabled());
        resp.set_response_code(code);
        resp
    }

    /// Forward the raw request upstream; tries providers in order.
    async fn forward(&self, request: &[u8], _req_msg: &Message) -> Option<Vec<u8>> {
        for provider in &self.config.providers {
            let result = match provider.protocol {
                DnsProtocol::Plain => self.forward_plain(provider, request).await,
                DnsProtocol::Doh => self.forward_doh(provider, request).await,
                DnsProtocol::Dot => self.forward_dot(provider, request).await,
            };
            match result {
                Ok(bytes) => return Some(bytes),
                Err(e) => {
                    debug!("upstream {} failed: {e}", provider.name);
                    continue;
                }
            }
        }
        warn!("all upstream providers failed");
        None
    }

    async fn forward_plain(
        &self,
        provider: &DnsProvider,
        request: &[u8],
    ) -> Result<Vec<u8>, String> {
        let addr: SocketAddr = provider
            .endpoint
            .parse()
            .or_else(|_| format!("{}:53", provider.endpoint).parse())
            .map_err(|_| format!("bad endpoint {}", provider.endpoint))?;
        let timeout = Duration::from_millis(self.config.upstream_timeout_ms);

        // Try UDP first.
        let udp = tokio::time::timeout(timeout, async {
            let sock = UdpSocket::bind("0.0.0.0:0")
                .await
                .map_err(|e| e.to_string())?;
            sock.send_to(request, addr)
                .await
                .map_err(|e| e.to_string())?;
            let mut buf = vec![0u8; 4096];
            let (n, _) = sock.recv_from(&mut buf).await.map_err(|e| e.to_string())?;
            Ok::<Vec<u8>, String>(buf[..n].to_vec())
        })
        .await;

        if let Ok(Ok(bytes)) = udp {
            // If truncated, retry over TCP.
            if let Ok(msg) = Message::from_vec(&bytes) {
                if msg.truncated() {
                    return self.forward_plain_tcp(addr, request, timeout).await;
                }
            }
            return Ok(bytes);
        }
        self.forward_plain_tcp(addr, request, timeout).await
    }

    async fn forward_plain_tcp(
        &self,
        addr: SocketAddr,
        request: &[u8],
        timeout: Duration,
    ) -> Result<Vec<u8>, String> {
        tokio::time::timeout(timeout, async {
            let mut stream = TcpStream::connect(addr).await.map_err(|e| e.to_string())?;
            let len = (request.len() as u16).to_be_bytes();
            stream.write_all(&len).await.map_err(|e| e.to_string())?;
            stream.write_all(request).await.map_err(|e| e.to_string())?;
            let mut len_buf = [0u8; 2];
            stream
                .read_exact(&mut len_buf)
                .await
                .map_err(|e| e.to_string())?;
            let rlen = u16::from_be_bytes(len_buf) as usize;
            let mut buf = vec![0u8; rlen];
            stream
                .read_exact(&mut buf)
                .await
                .map_err(|e| e.to_string())?;
            Ok::<Vec<u8>, String>(buf)
        })
        .await
        .map_err(|_| "tcp timeout".to_string())?
    }

    async fn forward_doh(&self, provider: &DnsProvider, request: &[u8]) -> Result<Vec<u8>, String> {
        let resp = self
            .http
            .post(&provider.endpoint)
            .header("content-type", "application/dns-message")
            .header("accept", "application/dns-message")
            .body(request.to_vec())
            .send()
            .await
            .map_err(|e| e.to_string())?;
        if !resp.status().is_success() {
            return Err(format!("DoH HTTP {}", resp.status()));
        }
        let bytes = resp.bytes().await.map_err(|e| e.to_string())?;
        Ok(bytes.to_vec())
    }

    async fn forward_dot(&self, provider: &DnsProvider, request: &[u8]) -> Result<Vec<u8>, String> {
        // Endpoint is a hostname (e.g. one.one.one.one) or host:port.
        let (host, port) = split_host_port(&provider.endpoint, 853);
        let addr = resolve_host(&host, port)
            .await
            .ok_or_else(|| format!("cannot resolve {host}"))?;

        tokio::time::timeout(
            Duration::from_millis(self.config.upstream_timeout_ms),
            async {
                let tcp = TcpStream::connect(addr).await.map_err(|e| e.to_string())?;
                let server_name = rustls::pki_types::ServerName::try_from(host.clone())
                    .map_err(|e| e.to_string())?;
                let tls = self
                    .tls_connector
                    .connect(server_name, tcp)
                    .await
                    .map_err(|e| e.to_string())?;
                let (mut rd, mut wr) = tokio::io::split(tls);
                let len = (request.len() as u16).to_be_bytes();
                wr.write_all(&len).await.map_err(|e| e.to_string())?;
                wr.write_all(request).await.map_err(|e| e.to_string())?;
                wr.flush().await.map_err(|e| e.to_string())?;
                let mut len_buf = [0u8; 2];
                rd.read_exact(&mut len_buf)
                    .await
                    .map_err(|e| e.to_string())?;
                let rlen = u16::from_be_bytes(len_buf) as usize;
                if rlen > 65535 {
                    return Err("invalid DoT response length".into());
                }
                let mut buf = vec![0u8; rlen];
                rd.read_exact(&mut buf).await.map_err(|e| e.to_string())?;
                Ok::<Vec<u8>, String>(buf)
            },
        )
        .await
        .map_err(|_| "DoT timeout".to_string())?
    }
}

fn cache_key(query: &Query) -> CacheKey {
    CacheKey {
        name: query.name().to_utf8().to_lowercase(),
        qtype: query.query_type().into(),
        qclass: query.query_class().into(),
    }
}

fn query_type_of(rt: RecordType) -> QueryType {
    match rt {
        RecordType::A => QueryType::A,
        RecordType::AAAA => QueryType::Aaaa,
        RecordType::CNAME => QueryType::Cname,
        RecordType::MX => QueryType::Mx,
        RecordType::TXT => QueryType::Txt,
        RecordType::PTR => QueryType::Ptr,
        RecordType::SRV => QueryType::Srv,
        _ => QueryType::Other,
    }
}

fn split_host_port(endpoint: &str, default_port: u16) -> (String, u16) {
    if let Ok(sa) = endpoint.parse::<SocketAddr>() {
        return (sa.ip().to_string(), sa.port());
    }
    if let Some((h, p)) = endpoint.rsplit_once(':') {
        if let Ok(port) = p.parse::<u16>() {
            return (h.to_string(), port);
        }
    }
    (endpoint.to_string(), default_port)
}

async fn resolve_host(host: &str, port: u16) -> Option<SocketAddr> {
    // Try literal IP first.
    if let Ok(ip) = host.parse::<std::net::IpAddr>() {
        return Some(SocketAddr::new(ip, port));
    }
    let lookup = format!("{host}:{port}");
    tokio::net::lookup_host(lookup).await.ok()?.next()
}
