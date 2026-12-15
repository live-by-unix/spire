//! Application settings.

use serde::{Deserialize, Serialize};

/// Which upstream resolver transport to use.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DnsProtocol {
    /// Plain UDP/TCP DNS.
    Plain,
    /// DNS-over-HTTPS.
    Doh,
    /// DNS-over-TLS.
    Dot,
}

/// A configured upstream DNS provider.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DnsProvider {
    pub id: String,
    pub name: String,
    /// For plain DNS: "1.1.1.1". For DoH: URL. For DoT: hostname.
    pub endpoint: String,
    pub protocol: DnsProtocol,
    /// Whether IPv6 should be used for the upstream connection where possible.
    pub ipv6: bool,
    /// Provider supports DNSSEC validation upstream (informational).
    pub dnssec: bool,
}

/// Well-known upstream providers shipped with Spire.
pub fn builtin_providers() -> Vec<DnsProvider> {
    vec![
        DnsProvider {
            id: "cloudflare".into(),
            name: "Cloudflare".into(),
            endpoint: "https://cloudflare-dns.com/dns-query".into(),
            protocol: DnsProtocol::Doh,
            ipv6: true,
            dnssec: true,
        },
        DnsProvider {
            id: "cloudflare-plain".into(),
            name: "Cloudflare (plain DNS)".into(),
            endpoint: "1.1.1.1".into(),
            protocol: DnsProtocol::Plain,
            ipv6: true,
            dnssec: true,
        },
        DnsProvider {
            id: "google".into(),
            name: "Google Public DNS".into(),
            endpoint: "https://dns.google/dns-query".into(),
            protocol: DnsProtocol::Doh,
            ipv6: true,
            dnssec: true,
        },
        DnsProvider {
            id: "google-plain".into(),
            name: "Google Public DNS (plain DNS)".into(),
            endpoint: "8.8.8.8".into(),
            protocol: DnsProtocol::Plain,
            ipv6: true,
            dnssec: true,
        },
        DnsProvider {
            id: "quad9".into(),
            name: "Quad9".into(),
            endpoint: "https://dns.quad9.net/dns-query".into(),
            protocol: DnsProtocol::Doh,
            ipv6: true,
            dnssec: true,
        },
        DnsProvider {
            id: "quad9-plain".into(),
            name: "Quad9 (plain DNS)".into(),
            endpoint: "9.9.9.9".into(),
            protocol: DnsProtocol::Plain,
            ipv6: true,
            dnssec: true,
        },
        DnsProvider {
            id: "cloudflare-dot".into(),
            name: "Cloudflare (DNS-over-TLS)".into(),
            endpoint: "one.one.one.one".into(),
            protocol: DnsProtocol::Dot,
            ipv6: true,
            dnssec: true,
        },
    ]
}

/// How blocked queries are answered.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum BlockStrategy {
    /// Return NXDOMAIN — the domain does not exist.
    #[default]
    Nxdomain,
    /// Return NOERROR with zero answers (NODATA).
    Nodata,
    /// Return a configurable sinkhole IPv4 (e.g. 0.0.0.0).
    SinkholeV4,
    /// Return the sinkhole address for A/AAAA queries.
    Sinkhole,
}

/// Theme preference.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Theme {
    #[default]
    System,
    Light,
    Dark,
}

/// Activity log retention.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Retention {
    Disabled,
    Hours24,
    Days7,
    Days30,
    Days90,
}

impl Retention {
    pub fn days(self) -> Option<u32> {
        match self {
            Retention::Disabled => None,
            Retention::Hours24 => Some(1),
            Retention::Days7 => Some(7),
            Retention::Days30 => Some(30),
            Retention::Days90 => Some(90),
        }
    }
}

/// Global settings persisted in SQLite.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Settings {
    /// Master switch state (mirrors service state; service is source of truth
    /// at runtime, this is the persisted preference).
    pub protection_enabled: bool,
    /// Ordered list of upstream provider ids; first is primary.
    pub upstream_provider_ids: Vec<String>,
    /// Custom upstream providers added by the user.
    pub custom_providers: Vec<DnsProvider>,
    /// Local DNS listen port.
    pub dns_port: u16,
    /// Local API port.
    pub api_port: u16,
    /// Blocking response strategy.
    pub block_strategy: BlockStrategy,
    /// Sinkhole IPv4 address used for Sinkhole strategies.
    pub sinkhole_v4: String,
    /// DNS cache TTL cap in seconds.
    pub cache_ttl_secs: u64,
    /// Upstream query timeout in milliseconds.
    pub upstream_timeout_ms: u64,
    /// Activity logging enabled.
    pub activity_logging: bool,
    /// Activity retention.
    pub activity_retention: Retention,
    /// Theme.
    pub theme: Theme,
    /// Launch at login.
    pub launch_at_login: bool,
    /// Auto-update lists interval in hours (0 = disabled).
    pub list_update_interval_hours: u64,
    /// Desktop notifications for blocks.
    pub notify_on_block: bool,
    /// Allow the browser-extension pairing flow.
    pub browser_integration_enabled: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            protection_enabled: false,
            upstream_provider_ids: vec!["cloudflare".into()],
            custom_providers: Vec::new(),
            dns_port: 53,
            api_port: 47821,
            block_strategy: BlockStrategy::Nxdomain,
            sinkhole_v4: "0.0.0.0".into(),
            cache_ttl_secs: 300,
            upstream_timeout_ms: 4000,
            activity_logging: true,
            activity_retention: Retention::Days7,
            theme: Theme::System,
            launch_at_login: false,
            list_update_interval_hours: 24,
            notify_on_block: false,
            browser_integration_enabled: true,
        }
    }
}

impl Settings {
    /// Resolve the ordered list of providers: builtins by id plus customs.
    pub fn resolve_providers(&self) -> Vec<DnsProvider> {
        let mut all = builtin_providers();
        all.extend(self.custom_providers.iter().cloned());
        let mut out = Vec::new();
        for id in &self.upstream_provider_ids {
            if let Some(p) = all.iter().find(|p| &p.id == id) {
                out.push(p.clone());
            }
        }
        if out.is_empty() {
            // Fall back to first builtin if configuration is broken.
            if let Some(p) = all.into_iter().next() {
                out.push(p);
            }
        }
        out
    }
}
