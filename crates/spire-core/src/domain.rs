//! Domain name normalization and parsing helpers.
//!
//! All rule matching operates on normalized hostnames: lowercased,
//! trailing-dot stripped, IDNA/punycode-encoded, and NFC-normalized.

use crate::error::{SpireError, SpireResult};
use unicode_normalization::UnicodeNormalization;

/// Maximum length of a DNS hostname (RFC 1035).
pub const MAX_DOMAIN_LEN: usize = 253;
/// Maximum labels in a hostname.
pub const MAX_LABELS: usize = 127;
/// Maximum length of a single label.
pub const MAX_LABEL_LEN: usize = 63;

/// A validated, normalized domain name (no trailing dot, ASCII/punycode).
#[derive(
    Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, serde::Serialize, serde::Deserialize,
)]
#[serde(try_from = "String", into = "String")]
pub struct Domain(String);

impl Domain {
    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn into_inner(self) -> String {
        self.0
    }

    /// Returns the registered domain labels as a slice ("www.example.co.uk" -> ["example","co","uk"]).
    pub fn labels(&self) -> Vec<&str> {
        self.0.split('.').collect()
    }

    /// Returns the TLD (last label), e.g. "com" for "example.com".
    pub fn tld(&self) -> Option<&str> {
        self.0.rsplit('.').next().filter(|s| !s.is_empty())
    }

    /// The parent domain (all but the first label), if any.
    pub fn parent(&self) -> Option<Domain> {
        let idx = self.0.find('.')?;
        Domain::parse(&self.0[idx + 1..]).ok()
    }
}

impl std::fmt::Display for Domain {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl AsRef<str> for Domain {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for Domain {
    type Error = SpireError;
    fn try_from(s: String) -> Result<Self, Self::Error> {
        Domain::parse(&s)
    }
}

impl From<Domain> for String {
    fn from(d: Domain) -> String {
        d.0
    }
}

/// Normalize a raw hostname into canonical ASCII form.
///
/// Steps: trim, strip trailing dot(s), lowercase, NFC-normalize,
/// IDNA/punycode-encode each label. Returns `None` for invalid input.
pub fn normalize_domain(raw: &str) -> Option<Domain> {
    let trimmed = raw.trim().trim_end_matches('.');
    if trimmed.is_empty() || trimmed.len() > MAX_DOMAIN_LEN {
        return None;
    }
    // Reject anything with whitespace or control chars early.
    if trimmed.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return None;
    }

    let nfc: String = trimmed.nfc().collect::<String>().to_lowercase();
    if nfc.len() > MAX_DOMAIN_LEN {
        return None;
    }

    // IDNA-encode the whole domain (handles unicode -> punycode).
    let ascii = idna::domain_to_ascii(&nfc).ok()?;
    if ascii.is_empty() || ascii.len() > MAX_DOMAIN_LEN {
        return None;
    }

    let labels: Vec<&str> = ascii.split('.').collect();
    if labels.len() > MAX_LABELS
        || labels
            .iter()
            .any(|l| l.is_empty() || l.len() > MAX_LABEL_LEN)
    {
        return None;
    }
    // Each label must be a valid hostname label.
    for label in &labels {
        if !label
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        {
            return None;
        }
        if label.starts_with('-') || label.ends_with('-') {
            return None;
        }
    }
    // Last label must contain at least one letter (rejects pure-IP-ish and
    // numeric TLDs which are not valid public hostnames).
    if let Some(tld) = labels.last() {
        if !tld.chars().any(|c| c.is_ascii_alphabetic()) {
            return None;
        }
    }

    // Safety: `ascii` was produced by idna::domain_to_ascii and passed all
    // label validation above, so it is a valid Domain.
    Some(Domain(ascii))
}

impl Domain {
    /// Parse an already-expected-valid domain string; normalizes it.
    pub fn parse(raw: &str) -> SpireResult<Domain> {
        normalize_domain(raw)
            .ok_or_else(|| SpireError::InvalidInput(format!("invalid domain: {raw:?}")))
    }

    /// Returns the public suffix (eTLD boundary, e.g. "co.uk" for
    /// "example.co.uk") using the embedded Public Suffix List.
    pub fn public_suffix(&self) -> Option<String> {
        psl::suffix_str(&self.0).map(|s| s.to_string())
    }

    /// Returns the registrable domain (eTLD+1), e.g. "example.co.uk".
    /// Falls back to the hostname itself when it is already at or below
    /// the public-suffix boundary.
    pub fn registrable_domain(&self) -> Option<String> {
        psl::domain_str(&self.0)
            .map(|s| s.to_string())
            .or_else(|| Some(self.0.clone()))
    }

    /// Whether `self` is equal to or a subdomain of `ancestor`.
    pub fn is_within(&self, ancestor: &Domain) -> bool {
        self.0 == ancestor.0 || self.0.ends_with(&format!(".{}", ancestor.0))
    }
}

/// A parsed rule value: either a domain pattern or a TLD block.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum RuleValue {
    /// Exact hostname or domain-with-subdomains ("example.com", "ads.example.com").
    Domain(Domain),
    /// Wildcard pattern like "*.example.com" — `Domain` holds "example.com".
    Wildcard(Domain),
    /// TLD block like ".xyz" or "xyz" — `Domain` holds the suffix without dot.
    Tld(String),
}

impl RuleValue {
    pub fn as_rule_str(&self) -> String {
        match self {
            RuleValue::Domain(d) => d.to_string(),
            RuleValue::Wildcard(d) => format!("*.{}", d),
            RuleValue::Tld(t) => format!(".{t}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_case_and_trailing_dot() {
        let d = normalize_domain("Example.COM.").unwrap();
        assert_eq!(d.as_str(), "example.com");
    }

    #[test]
    fn handles_idn() {
        let d = normalize_domain("bücher.de").unwrap();
        assert_eq!(d.as_str(), "xn--bcher-kva.de");
    }

    #[test]
    fn rejects_invalid() {
        assert!(normalize_domain("").is_none());
        assert!(normalize_domain("-bad.com").is_none());
        assert!(normalize_domain("bad..com").is_none());
        assert!(normalize_domain("bad_domain.com!").is_none());
        assert!(normalize_domain("123.456").is_none());
    }

    #[test]
    fn public_suffix_aware() {
        let d = Domain::parse("www.example.co.uk").unwrap();
        assert_eq!(d.public_suffix().as_deref(), Some("co.uk"));
        assert_eq!(d.registrable_domain().as_deref(), Some("example.co.uk"));
    }

    #[test]
    fn is_within() {
        let sub = Domain::parse("a.b.example.com").unwrap();
        let base = Domain::parse("example.com").unwrap();
        assert!(sub.is_within(&base));
        assert!(!base.is_within(&sub));
        let other = Domain::parse("notexample.com").unwrap();
        assert!(!other.is_within(&base));
    }
}
