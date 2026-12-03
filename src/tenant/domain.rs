//! The domains that identify tenants, as stored in the central `domains` table.

use laravel::db;
use serde::{Deserialize, Serialize};

use crate::error::TenancyError;

/// A domain that identifies a tenant: a full hostname such as `acme.com`, or a bare subdomain
/// label such as `acme` (matched as `acme.<central domain>`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, db::FromRow)]
pub struct Domain {
    /// The domain's row ID.
    pub id: i64,
    /// The hostname or subdomain label, lowercase.
    pub domain: String,
    /// The tenant the domain belongs to.
    pub tenant_id: String,
}

impl Domain {
    /// Whether this is a bare subdomain label, such as `acme`, rather than a full hostname.
    #[must_use]
    pub fn is_subdomain(&self) -> bool {
        !self.domain.contains('.')
    }
}

/// Normalize a domain for storage and lookup: trimmed, lowercase, without a port or trailing dot.
#[must_use]
pub fn normalize_domain(domain: &str) -> String {
    crate::support::strip_port(domain.trim())
        .trim_end_matches('.')
        .to_ascii_lowercase()
}

/// Check a (normalized) domain or subdomain label before storing it.
///
/// # Errors
///
/// Returns [`TenancyError::InvalidDomain`] unless every label is 1-63 ASCII letters, digits, `-`
/// or `_`, and the whole is at most 253 characters.
pub fn validate_domain(domain: &str) -> Result<(), TenancyError> {
    let valid = !domain.is_empty()
        && domain.len() <= 253
        && domain.split('.').all(|label| {
            !label.is_empty()
                && label.len() <= 63
                && label
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_')
        });
    if valid {
        Ok(())
    } else {
        Err(TenancyError::InvalidDomain(domain.to_owned()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn domains_are_normalized() {
        assert_eq!(normalize_domain(" Acme.COM:8080 "), "acme.com");
        assert_eq!(normalize_domain("acme.com."), "acme.com");
    }

    #[test]
    fn domains_are_validated() {
        assert!(validate_domain("acme.com").is_ok());
        assert!(validate_domain("acme").is_ok());
        assert!(validate_domain("a-b.example.co.uk").is_ok());
        for bad in ["", "acme..com", "acme com", "acme.com/x", "a;b"] {
            assert!(validate_domain(bad).is_err(), "{bad} should be invalid");
        }
    }
}
