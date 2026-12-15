//! End-to-end DNS engine tests against a mock upstream on loopback.
//!
//! No external network access is required: the "upstream" is a UDP responder
//! implemented in this file.

use std::net::SocketAddr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, RwLock};
use std::time::Duration;

use hickory_proto::op::{Message, MessageType, OpCode, Query, ResponseCode};
use hickory_proto::rr::rdata::A;
use hickory_proto::rr::{DNSClass, Name, RData, Record, RecordType};
use hickory_proto::serialize::binary::BinEncodable;
use spire_core::domain::Domain;
use spire_core::models::{Action, ActivityEvent, Bypass, Rule, RuleKind, RuleSource};
use spire_core::settings::{BlockStrategy, DnsProtocol, DnsProvider};
use spire_dns::{DnsConfig, DnsServer, FilterHooks};
use spire_rules::{RuleEngine, RuleSnapshot};
use tokio::net::UdpSocket;
use tokio::sync::watch;

const UPSTREAM_IP: &str = "93.184.216.34";

/// Mock upstream: answers A queries with a fixed address, everything else
/// with NOERROR/NODATA.
async fn start_mock_upstream() -> SocketAddr {
    let sock = UdpSocket::bind("127.0.0.1:0").await.unwrap();
    let addr = sock.local_addr().unwrap();
    tokio::spawn(async move {
        let mut buf = vec![0u8; 4096];
        loop {
            let (n, peer) = match sock.recv_from(&mut buf).await {
                Ok(v) => v,
                Err(_) => return,
            };
            let req = match Message::from_vec(&buf[..n]) {
                Ok(m) => m,
                Err(_) => continue,
            };
            let mut resp = Message::new();
            resp.set_id(req.id());
            resp.set_message_type(MessageType::Response);
            resp.set_op_code(OpCode::Query);
            resp.set_recursion_available(true);
            resp.set_response_code(ResponseCode::NoError);
            for q in req.queries() {
                resp.add_query(q.clone());
                if q.query_type() == RecordType::A {
                    let name = q.name().clone();
                    resp.add_answer(Record::from_rdata(
                        name,
                        60,
                        RData::A(A(UPSTREAM_IP.parse().unwrap())),
                    ));
                }
            }
            if let Ok(bytes) = resp.to_bytes() {
                let _ = sock.send_to(&bytes, peer).await;
            }
        }
    });
    addr
}

fn free_port() -> u16 {
    std::net::UdpSocket::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port()
}

fn block_rule(value: &str) -> Rule {
    Rule {
        id: uuid::Uuid::new_v4().to_string(),
        list_id: None,
        kind: RuleKind::Domain {
            value: value.into(),
        },
        action: Action::Block,
        enabled: true,
        priority: 0,
        created_at: chrono::Utc::now(),
        source: RuleSource::Manual,
    }
}

#[allow(dead_code)]
struct Fixture {
    port: u16,
    shutdown_tx: watch::Sender<()>,
    enabled: Arc<AtomicBool>,
    activity: Arc<RwLock<Vec<ActivityEvent>>>,
    rules_cell: Arc<RwLock<RuleSnapshot>>,
}

async fn start_server_with_rules(
    upstream: SocketAddr,
    strategy: BlockStrategy,
    rules: Vec<Rule>,
) -> Fixture {
    let mut engine = RuleEngine::new();
    engine.rebuild(rules);
    let rules_cell = Arc::new(RwLock::new(engine.matching()));
    let enabled = Arc::new(AtomicBool::new(true));
    let activity = Arc::new(RwLock::new(Vec::new()));
    let activity_c = activity.clone();
    let rules_c = rules_cell.clone();

    let hooks = FilterHooks {
        rules: rules_c,
        bypass: Arc::new(|_d: &Domain| -> Option<Bypass> { None }),
        activity: Arc::new(move |ev: ActivityEvent| {
            activity_c.write().unwrap().push(ev);
        }),
        enabled: enabled.clone(),
    };
    let provider = DnsProvider {
        id: "mock".into(),
        name: "mock".into(),
        endpoint: upstream.to_string(),
        protocol: DnsProtocol::Plain,
        ipv6: false,
        dnssec: false,
    };
    let port = free_port();
    let config = DnsConfig {
        listen: format!("127.0.0.1:{port}").parse().unwrap(),
        providers: vec![provider],
        block_strategy: strategy,
        sinkhole_v4: "0.0.0.0".into(),
        cache_ttl_secs: 60,
        upstream_timeout_ms: 2000,
    };
    let server = Arc::new(DnsServer::new(config, hooks));
    let (tx, rx) = watch::channel(());
    let srv = server.clone();
    tokio::spawn(async move {
        let _ = srv.run(rx).await;
    });
    tokio::time::sleep(Duration::from_millis(120)).await;
    Fixture {
        port,
        shutdown_tx: tx,
        enabled,
        activity,
        rules_cell,
    }
}

impl Fixture {
    async fn query(&self, name: &str, qtype: RecordType) -> Message {
        let sock = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let mut msg = Message::new();
        msg.set_id(0x1234);
        msg.set_message_type(MessageType::Query);
        msg.set_op_code(OpCode::Query);
        msg.set_recursion_desired(true);
        let mut q = Query::new();
        q.set_name(Name::from_ascii(name).unwrap());
        q.set_query_type(qtype);
        q.set_query_class(DNSClass::IN);
        msg.add_query(q);
        let bytes = msg.to_bytes().unwrap();
        sock.send_to(&bytes, format!("127.0.0.1:{}", self.port))
            .await
            .unwrap();
        let mut buf = vec![0u8; 4096];
        let (n, _) = tokio::time::timeout(Duration::from_secs(5), sock.recv_from(&mut buf))
            .await
            .expect("query timed out")
            .unwrap();
        Message::from_vec(&buf[..n]).unwrap()
    }
}

#[tokio::test]
async fn blocked_domain_returns_nxdomain_and_activity_logged() {
    let upstream = start_mock_upstream().await;
    let f = start_server_with_rules(
        upstream,
        BlockStrategy::Nxdomain,
        vec![block_rule("bad.example")],
    )
    .await;

    let resp = f.query("www.bad.example", RecordType::A).await;
    assert_eq!(resp.response_code(), ResponseCode::NXDomain);
    assert!(resp.answers().is_empty());

    let events = f.activity.read().unwrap();
    assert!(events
        .iter()
        .any(|e| e.domain == "www.bad.example" && e.action == Action::Block));
}

#[tokio::test]
async fn allowed_domain_is_forwarded_to_upstream() {
    let upstream = start_mock_upstream().await;
    let f = start_server_with_rules(
        upstream,
        BlockStrategy::Nxdomain,
        vec![block_rule("bad.example")],
    )
    .await;

    let resp = f.query("good.example", RecordType::A).await;
    assert_eq!(resp.response_code(), ResponseCode::NoError);
    assert_eq!(resp.answers().len(), 1);
    match resp.answers()[0].data() {
        RData::A(a) => assert_eq!(a.0.to_string(), UPSTREAM_IP),
        other => panic!("unexpected rdata {other:?}"),
    }
}

#[tokio::test]
async fn sinkhole_strategy_returns_address() {
    let upstream = start_mock_upstream().await;
    let f = start_server_with_rules(
        upstream,
        BlockStrategy::SinkholeV4,
        vec![block_rule("bad.example")],
    )
    .await;

    let resp = f.query("bad.example", RecordType::A).await;
    assert_eq!(resp.response_code(), ResponseCode::NoError);
    assert_eq!(resp.answers().len(), 1);
    match resp.answers()[0].data() {
        RData::A(a) => assert_eq!(a.0.to_string(), "0.0.0.0"),
        other => panic!("unexpected rdata {other:?}"),
    }

    // AAAA gets ::
    let resp6 = f.query("bad.example", RecordType::AAAA).await;
    assert_eq!(resp6.answers().len(), 1);
}

#[tokio::test]
async fn protection_disabled_forwards_blocked_domain() {
    let upstream = start_mock_upstream().await;
    let f = start_server_with_rules(
        upstream,
        BlockStrategy::Nxdomain,
        vec![block_rule("bad.example")],
    )
    .await;
    f.enabled.store(false, Ordering::Relaxed);

    let resp = f.query("bad.example", RecordType::A).await;
    assert_eq!(resp.response_code(), ResponseCode::NoError);
    assert_eq!(resp.answers().len(), 1);
}

#[tokio::test]
async fn all_upstreams_down_returns_servfail() {
    // Nothing listens on this port.
    let dead: SocketAddr = "127.0.0.1:1".parse().unwrap();
    let f = start_server_with_rules(dead, BlockStrategy::Nxdomain, vec![]).await;
    let resp = f.query("anything.example", RecordType::A).await;
    assert_eq!(resp.response_code(), ResponseCode::ServFail);
}

#[tokio::test]
async fn tcp_query_path_works() {
    let upstream = start_mock_upstream().await;
    let f = start_server_with_rules(
        upstream,
        BlockStrategy::Nxdomain,
        vec![block_rule("bad.example")],
    )
    .await;

    let mut msg = Message::new();
    msg.set_id(0x4321);
    msg.set_message_type(MessageType::Query);
    msg.set_op_code(OpCode::Query);
    msg.set_recursion_desired(true);
    let mut q = Query::new();
    q.set_name(Name::from_ascii("bad.example").unwrap());
    q.set_query_type(RecordType::A);
    q.set_query_class(DNSClass::IN);
    msg.add_query(q);
    let bytes = msg.to_bytes().unwrap();

    let mut stream = tokio::net::TcpStream::connect(format!("127.0.0.1:{}", f.port))
        .await
        .unwrap();
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let len = (bytes.len() as u16).to_be_bytes();
    stream.write_all(&len).await.unwrap();
    stream.write_all(&bytes).await.unwrap();
    let mut lb = [0u8; 2];
    stream.read_exact(&mut lb).await.unwrap();
    let rlen = u16::from_be_bytes(lb) as usize;
    let mut buf = vec![0u8; rlen];
    stream.read_exact(&mut buf).await.unwrap();
    let resp = Message::from_vec(&buf).unwrap();
    assert_eq!(resp.response_code(), ResponseCode::NXDomain);
}
