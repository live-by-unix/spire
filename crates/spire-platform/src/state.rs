//! Persistent snapshot of pre-Spire DNS configuration.

use serde::{Deserialize, Serialize};
use spire_core::error::SpireResult;
use std::path::Path;

/// DNS configuration of a single network interface/service.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InterfaceDns {
    /// Platform-specific interface identifier:
    /// - macOS: networksetup service name (e.g. "Wi-Fi")
    /// - Windows: interface alias/Name
    /// - Linux: interface name (e.g. "eth0") or "system"
    pub interface: String,
    /// DNS servers in order; empty means "use DHCP".
    pub servers: Vec<String>,
    /// Whether the interface uses DHCP-supplied DNS.
    pub dhcp: bool,
}

/// The saved state: everything needed to restore DNS exactly.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct DnsState {
    pub captured: bool,
    pub interfaces: Vec<InterfaceDns>,
    pub captured_at: Option<String>,
}

impl DnsState {
    pub fn load(path: &Path) -> SpireResult<Self> {
        if !path.exists() {
            return Ok(Self::default());
        }
        let text = std::fs::read_to_string(path)?;
        let state: Self = serde_json::from_str(&text)
            .map_err(|e| spire_core::SpireError::Platform(format!("bad dns state: {e}")))?;
        Ok(state)
    }

    pub fn save_captured(&self, interfaces: Vec<InterfaceDns>, path: &Path) -> SpireResult<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let state = DnsState {
            captured: true,
            interfaces,
            captured_at: Some(chrono::Utc::now().to_rfc3339()),
        };
        let json = serde_json::to_string_pretty(&state)?;
        // Write atomically.
        let tmp = path.with_extension("tmp");
        std::fs::write(&tmp, json)?;
        std::fs::rename(&tmp, path)?;
        Ok(())
    }

    /// Persist a state object that was already populated.
    pub fn save(&self, path: &Path) -> SpireResult<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let json = serde_json::to_string_pretty(self)?;
        let tmp = path.with_extension("tmp");
        std::fs::write(&tmp, json)?;
        std::fs::rename(&tmp, path)?;
        Ok(())
    }

    pub fn clear(&self, path: &Path) -> SpireResult<()> {
        let _ = std::fs::remove_file(path);
        Ok(())
    }
}
