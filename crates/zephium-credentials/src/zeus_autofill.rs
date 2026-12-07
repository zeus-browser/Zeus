//! OS-protected site logins and fixed contact details for Zeus profiles.
//!
//! Profile identifiers use the case-insensitive spelling of native ULIDs.

use std::fmt;
use std::net::{Ipv4Addr, Ipv6Addr};
use std::time::{SystemTime, UNIX_EPOCH};

use zeroize::Zeroizing;

use crate::VaultError;

const MAX_BLOB: usize = 2560;
const MAX_FIELD: usize = 1024;

/// Login metadata suitable for listing in Settings.
pub struct SavedLoginSummary {
    /// Stable entry identifier.
    pub id: String,
    /// Canonical HTTP(S) origin.
    pub origin: String,
    /// Account name, which may contain personal information.
    pub username: String,
    /// Time of the last write, in milliseconds since the Unix epoch.
    pub updated_epoch_ms: u64,
}

/// A saved login and its password, for an explicitly authorized caller.
pub struct SavedLoginSecret {
    /// Stable entry identifier.
    pub id: String,
    /// Canonical HTTP(S) origin.
    pub origin: String,
    /// Account name.
    pub username: String,
    /// Password held in zeroizing memory.
    pub password: Zeroizing<String>,
    /// Time of the last write, in milliseconds since the Unix epoch.
    pub updated_epoch_ms: u64,
}

/// The fixed quick-fill contact for a profile.
pub struct QuickFillContact {
    /// Trimmed email address, up to 254 characters.
    pub email: String,
    /// Trimmed phone number, up to 32 characters.
    pub phone: String,
    /// Time of the last write, in milliseconds since the Unix epoch.
    pub updated_epoch_ms: u64,
}

macro_rules! private_debug {
    ($($record:ident),+) => {$(
        impl fmt::Debug for $record {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.debug_struct(stringify!($record))
                    .field("updated_epoch_ms", &self.updated_epoch_ms)
                    .finish_non_exhaustive()
            }
        }
    )+};
}

private_debug!(SavedLoginSummary, SavedLoginSecret, QuickFillContact);

/// Extracts the origin from an explicit HTTP(S) URL with a canonicalizable
/// ASCII host (including punycode), IPv4 address, or bracketed IPv6 address.
/// Rejects userinfo and ambiguous legacy IP syntax.
pub fn normalize_origin(raw: &str) -> Result<String, VaultError> {
    let invalid = VaultError::Invalid;
    if raw.contains(|ch: char| ch.is_ascii_control() || ch == '\\') {
        return Err(invalid);
    }
    let (scheme, rest) = raw.split_once("://").ok_or(invalid)?;
    let scheme = scheme.to_ascii_lowercase();
    let default_port = match scheme.as_str() {
        "http" => 80,
        "https" => 443,
        _ => return Err(invalid),
    };
    let authority = rest.split(['/', '?', '#']).next().ok_or(invalid)?;
    let (host, port) = if let Some(ip) = authority.strip_prefix('[') {
        let (ip, suffix) = ip.split_once(']').ok_or(invalid)?;
        let ip = ip.parse::<Ipv6Addr>().map_err(|_| invalid)?;
        let port = if suffix.is_empty() {
            None
        } else {
            Some(suffix.strip_prefix(':').ok_or(invalid)?)
        };
        let host = if ip.to_ipv4_mapped().is_some() {
            // Browser URL serializers render mapped IPv6 addresses in hex.
            let segments = ip.segments();
            format!("[::ffff:{:x}:{:x}]", segments[6], segments[7])
        } else {
            format!("[{ip}]")
        };
        (host, port)
    } else {
        let (host, port) = authority
            .split_once(':')
            .map_or((authority, None), |(host, port)| (host, Some(port)));
        (normalize_host(host)?, port)
    };
    match port {
        None | Some("") => Ok(format!("{scheme}://{host}")),
        Some(port) if port.bytes().all(|byte| byte.is_ascii_digit()) => {
            let port = port.parse::<u16>().map_err(|_| invalid)?;
            if port == default_port {
                Ok(format!("{scheme}://{host}"))
            } else {
                Ok(format!("{scheme}://{host}:{port}"))
            }
        }
        _ => Err(invalid),
    }
}

fn normalize_host(host: &str) -> Result<String, VaultError> {
    let host = host.to_ascii_lowercase();
    let domain = host.strip_suffix('.').unwrap_or(&host);
    if let Ok(ip) = domain.parse::<Ipv4Addr>() {
        return Ok(ip.to_string());
    }
    let last = domain.rsplit('.').next().unwrap_or_default();
    if domain.len() > 253
        || last.bytes().all(|byte| byte.is_ascii_digit())
        || last
            .strip_prefix("0x")
            .is_some_and(|hex| hex.bytes().all(|byte| byte.is_ascii_hexdigit()))
        || domain.split('.').any(|label| {
            label.is_empty()
                || label.len() > 63
                || !label
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
        })
    {
        return Err(VaultError::Invalid);
    }
    Ok(host)
}

trait VaultBackend {
    fn read(&self, target: &str) -> Result<Zeroizing<Vec<u8>>, VaultError>;
    fn write(&self, target: &str, bytes: &[u8]) -> Result<(), VaultError>;
    fn delete(&self, target: &str) -> Result<(), VaultError>;
    fn targets(&self, prefix: &str) -> Result<Vec<String>, VaultError>;
    fn track(&self, _prefix: &str, _target: &str, _add: bool) -> Result<(), VaultError> {
        Ok(())
    }
}

struct OsVault;

impl VaultBackend for OsVault {
    fn read(&self, target: &str) -> Result<Zeroizing<Vec<u8>>, VaultError> {
        crate::read(target)
    }

    fn write(&self, target: &str, bytes: &[u8]) -> Result<(), VaultError> {
        crate::write(target, bytes)
    }

    fn delete(&self, target: &str) -> Result<(), VaultError> {
        crate::delete(target)
    }

    #[cfg(windows)]
    fn targets(&self, prefix: &str) -> Result<Vec<String>, VaultError> {
        crate::list(prefix)
    }

    #[cfg(target_os = "macos")]
    fn targets(&self, prefix: &str) -> Result<Vec<String>, VaultError> {
        let Some(index) = optional(self.read(&format!("{prefix}index")))? else {
            return Ok(Vec::new());
        };
        let ids = std::str::from_utf8(&index).map_err(|_| VaultError::Invalid)?;
        ids.lines()
            .map(|id| {
                validate_id(id)?;
                Ok(format!("{prefix}{id}"))
            })
            .collect()
    }

    #[cfg(target_os = "macos")]
    fn track(&self, prefix: &str, target: &str, add: bool) -> Result<(), VaultError> {
        let mut entries = self.targets(prefix)?;
        if add {
            if entries.iter().any(|entry| entry == target) {
                return Ok(());
            }
            entries.push(target.to_owned());
        } else {
            let count = entries.len();
            entries.retain(|entry| entry != target);
            if entries.len() == count {
                return Ok(());
            }
        }
        let index = format!("{prefix}index");
        if entries.is_empty() {
            return self.delete(&index);
        }
        let ids = entries
            .iter()
            .map(|entry| &entry[prefix.len()..])
            .collect::<Vec<_>>();
        let ids = ids.join("\n");
        if ids.len() > MAX_BLOB {
            return Err(VaultError::Capacity);
        }
        self.write(&index, ids.as_bytes())
    }
}

fn optional<T>(result: Result<T, VaultError>) -> Result<Option<T>, VaultError> {
    match result {
        Ok(value) => Ok(Some(value)),
        Err(VaultError::Missing) => Ok(None),
        Err(error) => Err(error),
    }
}

fn validate_profile(profile: &str) -> Result<(), VaultError> {
    if profile.is_empty()
        || profile.len() > 64
        || !profile
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
    {
        return Err(VaultError::Invalid);
    }
    Ok(())
}

fn validate_id(id: &str) -> Result<(), VaultError> {
    if id.len() != 32
        || !id
            .bytes()
            .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
    {
        return Err(VaultError::Invalid);
    }
    Ok(())
}

fn entry_id(origin: &str, username: &str) -> String {
    // FNV-1a-128 with a separator excluded from normalized origins. Check the
    // stored tuple before replacing a record, so collisions fail closed.
    let hash = origin
        .bytes()
        .chain([0])
        .chain(username.bytes())
        .fold(0x6c62272e07bb014262b821756295c58du128, |hash, byte| {
            (hash ^ u128::from(byte)).wrapping_mul(0x0000000001000000000000000000013b)
        });
    format!("{hash:032x}")
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |duration| {
            duration.as_millis().try_into().unwrap_or(u64::MAX)
        })
}

// Version byte, little-endian timestamp and first-field byte length,
// followed by two UTF-8 fields. Length framing allows arbitrary text.
fn encode(first: &str, second: &str, timestamp: u64) -> Zeroizing<Vec<u8>> {
    let mut bytes = Zeroizing::new(Vec::with_capacity(11 + first.len() + second.len()));
    bytes.push(1);
    bytes.extend_from_slice(&timestamp.to_le_bytes());
    bytes.extend_from_slice(&(first.len() as u16).to_le_bytes());
    bytes.extend_from_slice(first.as_bytes());
    bytes.extend_from_slice(second.as_bytes());
    bytes
}

fn decode(bytes: &[u8]) -> Result<(&str, &str, u64), VaultError> {
    let [1, t0, t1, t2, t3, t4, t5, t6, t7, l0, l1, rest @ ..] = bytes else {
        return Err(VaultError::Invalid);
    };
    let timestamp = u64::from_le_bytes([*t0, *t1, *t2, *t3, *t4, *t5, *t6, *t7]);
    let length = usize::from(u16::from_le_bytes([*l0, *l1]));
    let (first, second) = rest.split_at_checked(length).ok_or(VaultError::Invalid)?;
    let utf8 = |_: std::str::Utf8Error| VaultError::Invalid;
    Ok((
        std::str::from_utf8(first).map_err(utf8)?,
        std::str::from_utf8(second).map_err(utf8)?,
        timestamp,
    ))
}

struct Vault<'a, B> {
    backend: &'a B,
    profile: &'a str,
}

impl<'a, B: VaultBackend> Vault<'a, B> {
    fn new(backend: &'a B, profile: &'a str) -> Result<Self, VaultError> {
        validate_profile(profile)?;
        Ok(Self { backend, profile })
    }

    fn metadata_prefix(&self) -> String {
        format!("app.zephium.zeus.login-meta.{}.", self.profile)
    }

    fn login_target(&self, id: &str) -> String {
        format!("app.zephium.zeus.login.{}.{id}", self.profile)
    }

    fn contact_target(&self) -> String {
        format!("app.zephium.zeus.contact.{}", self.profile)
    }

    fn save_login(
        &self,
        origin: &str,
        username: &str,
        password: &str,
        timestamp: u64,
    ) -> Result<SavedLoginSummary, VaultError> {
        let origin = normalize_origin(origin)?;
        if username.len() > MAX_FIELD || password.is_empty() || password.len() > MAX_BLOB {
            return Err(VaultError::Invalid);
        }
        let id = entry_id(&origin, username);
        let prefix = self.metadata_prefix();
        let target = format!("{prefix}{id}");
        let previous = optional(self.backend.read(&target))?;
        if let Some(previous) = &previous {
            let (saved_origin, saved_user, _) = decode(previous)?;
            if (saved_origin, saved_user) != (&origin, username) {
                return Err(VaultError::Invalid);
            }
        }
        self.backend.track(&prefix, &target, true)?;
        let metadata = encode(&origin, username, timestamp);
        self.backend.write(&target, &metadata)?;
        if let Err(error) = self
            .backend
            .write(&self.login_target(&id), password.as_bytes())
        {
            if let Some(previous) = previous {
                self.backend.write(&target, &previous)?;
            } else {
                self.backend.delete(&target)?;
                self.backend.track(&prefix, &target, false)?;
            }
            return Err(error);
        }
        Ok(SavedLoginSummary {
            id,
            origin,
            username: username.to_owned(),
            updated_epoch_ms: timestamp,
        })
    }

    fn list_logins(&self) -> Result<Vec<SavedLoginSummary>, VaultError> {
        let prefix = self.metadata_prefix();
        let mut entries = Vec::new();
        for target in self.backend.targets(&prefix)? {
            let id = target.strip_prefix(&prefix).ok_or(VaultError::Invalid)?;
            validate_id(id)?;
            let Some(blob) = optional(self.backend.read(&target))? else {
                continue;
            };
            let (origin, username, updated_epoch_ms) = decode(&blob)?;
            if normalize_origin(origin)?.as_str() != origin || entry_id(origin, username) != id {
                return Err(VaultError::Invalid);
            }
            entries.push(SavedLoginSummary {
                id: id.to_owned(),
                origin: origin.to_owned(),
                username: username.to_owned(),
                updated_epoch_ms,
            });
        }
        entries.sort_unstable_by(|a, b| (&a.origin, &a.username).cmp(&(&b.origin, &b.username)));
        Ok(entries)
    }

    fn get_logins_for_origin(&self, origin: &str) -> Result<Vec<SavedLoginSecret>, VaultError> {
        let origin = normalize_origin(origin)?;
        self.list_logins()?
            .into_iter()
            .filter(|entry| entry.origin == origin)
            .map(|entry| {
                let blob = self.backend.read(&self.login_target(&entry.id))?;
                let password = std::str::from_utf8(&blob).map_err(|_| VaultError::Invalid)?;
                Ok(SavedLoginSecret {
                    id: entry.id,
                    origin: entry.origin,
                    username: entry.username,
                    password: Zeroizing::new(password.to_owned()),
                    updated_epoch_ms: entry.updated_epoch_ms,
                })
            })
            .collect()
    }

    fn delete_login(&self, id: &str) -> Result<(), VaultError> {
        validate_id(id)?;
        let prefix = self.metadata_prefix();
        let target = format!("{prefix}{id}");
        self.backend.delete(&self.login_target(id))?;
        self.backend.delete(&target)?;
        self.backend.track(&prefix, &target, false)
    }

    fn clear_profile_logins(&self) -> Result<usize, VaultError> {
        let prefix = self.metadata_prefix();
        let targets = self.backend.targets(&prefix)?;
        for target in &targets {
            self.delete_login(target.strip_prefix(&prefix).ok_or(VaultError::Invalid)?)?;
        }
        Ok(targets.len())
    }

    fn get_contact(&self) -> Result<Option<QuickFillContact>, VaultError> {
        optional(self.backend.read(&self.contact_target()))?
            .map(|blob| {
                let (email, phone, timestamp) = decode(&blob)?;
                contact(email, phone, timestamp)
            })
            .transpose()
    }

    fn save_contact(
        &self,
        email: &str,
        phone: &str,
        timestamp: u64,
    ) -> Result<QuickFillContact, VaultError> {
        let contact = contact(email, phone, timestamp)?;
        let blob = encode(&contact.email, &contact.phone, timestamp);
        self.backend.write(&self.contact_target(), &blob)?;
        Ok(contact)
    }

    fn clear_contact(&self) -> Result<(), VaultError> {
        self.backend.delete(&self.contact_target())
    }
}

fn contact(email: &str, phone: &str, timestamp: u64) -> Result<QuickFillContact, VaultError> {
    let email = email.trim();
    let phone = phone.trim();
    if email.chars().count() > 254 || phone.chars().count() > 32 {
        return Err(VaultError::Invalid);
    }
    Ok(QuickFillContact {
        email: email.to_owned(),
        phone: phone.to_owned(),
        updated_epoch_ms: timestamp,
    })
}

// Native ProfileId values are ULIDs, whose spelling is case-insensitive.
fn with_os_vault<T>(
    profile: &str,
    operation: impl FnOnce(Vault<'_, OsVault>) -> Result<T, VaultError>,
) -> Result<T, VaultError> {
    validate_profile(profile)?;
    let profile = profile.to_ascii_uppercase();
    let _turn = crate::turn()?;
    operation(Vault::new(&OsVault, &profile)?)
}

/// Saves or replaces the login for this profile, canonical origin and account.
pub fn save_login(
    profile_id: &str,
    origin: &str,
    username: &str,
    password: &str,
) -> Result<SavedLoginSummary, VaultError> {
    with_os_vault(profile_id, |vault| {
        vault.save_login(origin, username, password, now_ms())
    })
}

/// Lists login metadata by origin and username without reading passwords.
pub fn list_logins(profile_id: &str) -> Result<Vec<SavedLoginSummary>, VaultError> {
    with_os_vault(profile_id, |vault| vault.list_logins())
}

/// Reads passwords for an exact normalized origin. Call only after explicit
/// authorization for autofill or user-requested copy in the selected profile.
pub fn get_logins_for_origin(
    profile_id: &str,
    origin: &str,
) -> Result<Vec<SavedLoginSecret>, VaultError> {
    with_os_vault(profile_id, |vault| vault.get_logins_for_origin(origin))
}

/// Deletes the selected login. Deleting a missing entry succeeds.
pub fn delete_login(profile_id: &str, entry_id: &str) -> Result<(), VaultError> {
    with_os_vault(profile_id, |vault| vault.delete_login(entry_id))
}

/// Deletes all login records for this profile and returns the number processed.
pub fn clear_profile_logins(profile_id: &str) -> Result<usize, VaultError> {
    with_os_vault(profile_id, |vault| vault.clear_profile_logins())
}

/// Reads the fixed quick-fill contact for this profile, if present.
pub fn get_contact(profile_id: &str) -> Result<Option<QuickFillContact>, VaultError> {
    with_os_vault(profile_id, |vault| vault.get_contact())
}

/// Trims and stores the fixed quick-fill contact for this profile.
pub fn save_contact(
    profile_id: &str,
    email: &str,
    phone: &str,
) -> Result<QuickFillContact, VaultError> {
    with_os_vault(profile_id, |vault| {
        vault.save_contact(email, phone, now_ms())
    })
}

/// Deletes the fixed quick-fill contact. Deleting a missing contact succeeds.
pub fn clear_contact(profile_id: &str) -> Result<(), VaultError> {
    with_os_vault(profile_id, |vault| vault.clear_contact())
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::collections::BTreeMap;

    use super::*;

    #[derive(Default)]
    struct Memory {
        records: RefCell<BTreeMap<String, Vec<u8>>>,
        password_reads: Cell<usize>,
        reject_password_write: Cell<bool>,
    }

    impl VaultBackend for Memory {
        fn read(&self, target: &str) -> Result<Zeroizing<Vec<u8>>, VaultError> {
            if target.starts_with("app.zephium.zeus.login.") {
                self.password_reads.set(self.password_reads.get() + 1);
            }
            self.records
                .borrow()
                .get(target)
                .cloned()
                .map(Zeroizing::new)
                .ok_or(VaultError::Missing)
        }

        fn write(&self, target: &str, bytes: &[u8]) -> Result<(), VaultError> {
            if self.reject_password_write.get() && target.starts_with("app.zephium.zeus.login.") {
                return Err(VaultError::Inaccessible);
            }
            self.records
                .borrow_mut()
                .insert(target.to_owned(), bytes.to_vec());
            Ok(())
        }

        fn delete(&self, target: &str) -> Result<(), VaultError> {
            self.records.borrow_mut().remove(target);
            Ok(())
        }

        fn targets(&self, prefix: &str) -> Result<Vec<String>, VaultError> {
            Ok(self
                .records
                .borrow()
                .keys()
                .filter(|target| target.starts_with(prefix))
                .cloned()
                .collect())
        }
    }

    #[test]
    fn normalizes_only_unambiguous_http_origins() {
        for (raw, expected) in [
            ("HTTPS://Example.COM:443/login?a=1", "https://example.com"),
            ("http://Example.COM:8080/#x", "http://example.com:8080"),
            ("http://[0:0::1]:80", "http://[::1]"),
            ("http://[::ffff:192.0.2.1]", "http://[::ffff:c000:201]"),
        ] {
            assert_eq!(normalize_origin(raw).unwrap(), expected);
        }
        for raw in [
            "",
            "javascript:alert(1)",
            "file:///tmp",
            "data:text/plain,hello",
            "chrome://settings",
            "zeus://settings",
            "https://@example.com",
            "https://user:pass@example.com",
            "https:///example.com",
            "https://example.com\\@evil.example",
            "http://0x7f.1",
            "http://example.com:65536",
        ] {
            assert_eq!(normalize_origin(raw), Err(VaultError::Invalid), "{raw}");
        }
    }

    #[test]
    fn login_lifecycle_keeps_passwords_origin_and_profile_bound() {
        let memory = Memory::default();
        let first = Vault::new(&memory, "first").unwrap();
        let second = Vault::new(&memory, "second").unwrap();
        let origin = "https://example.com";
        let saved = first
            .save_login(origin, "user@example.com", "old-password", 1)
            .unwrap();
        let updated = first
            .save_login(
                "HTTPS://EXAMPLE.COM:443/login",
                "user@example.com",
                "new-password",
                2,
            )
            .unwrap();
        assert_eq!(saved.id, updated.id);
        first
            .save_login(origin, "alice", "other-password", 3)
            .unwrap();
        first
            .save_login("https://another.example", "alice", "separate-password", 4)
            .unwrap();
        let list = first.list_logins().unwrap();
        let pairs: Vec<_> = list
            .iter()
            .map(|entry| (entry.origin.as_str(), entry.username.as_str()))
            .collect();
        assert_eq!(
            pairs,
            [
                ("https://another.example", "alice"),
                (origin, "alice"),
                (origin, "user@example.com")
            ]
        );
        assert!(second.get_logins_for_origin(origin).unwrap().is_empty());
        for other in [
            "http://example.com",
            "https://example.com:444",
            "https://sub.example.com",
        ] {
            assert!(first.get_logins_for_origin(other).unwrap().is_empty());
        }
        assert_eq!(memory.password_reads.get(), 0);
        let secrets = first.get_logins_for_origin(origin).unwrap();
        assert_eq!(memory.password_reads.get(), 2);
        assert_eq!(secrets[1].password.as_str(), "new-password");
        assert_eq!(secrets[1].updated_epoch_ms, 2);
        for debug in [format!("{list:?}"), format!("{secrets:?}")] {
            assert!(!debug.contains("password"));
            assert!(!debug.contains("user@example.com"));
        }
        second
            .save_login(origin, "user@example.com", "profile-password", 5)
            .unwrap();
        first.delete_login(&saved.id).unwrap();
        assert_eq!(first.get_logins_for_origin(origin).unwrap().len(), 1);
        assert_eq!(first.clear_profile_logins().unwrap(), 2);
        assert!(first.list_logins().unwrap().is_empty());
        assert_eq!(second.get_logins_for_origin(origin).unwrap().len(), 1);
    }

    #[test]
    fn a_failed_password_write_restores_metadata() {
        let memory = Memory::default();
        let vault = Vault::new(&memory, "first").unwrap();
        let origin = "https://example.com";
        vault.save_login(origin, "alice", "original", 1).unwrap();
        memory.reject_password_write.set(true);
        for user in ["alice", "bob"] {
            assert_eq!(
                vault
                    .save_login(origin, user, "replacement", 2)
                    .unwrap_err(),
                VaultError::Inaccessible
            );
        }
        let entries = vault.get_logins_for_origin(origin).unwrap();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].updated_epoch_ms, 1);
        assert_eq!(entries[0].password.as_str(), "original");
    }

    #[test]
    fn contact_lifecycle_trims_checks_bounds_and_isolates_profiles() {
        let memory = Memory::default();
        let first = Vault::new(&memory, "first").unwrap();
        let second = Vault::new(&memory, "second").unwrap();
        first
            .save_contact("  user@example.com ", " +81 1234 5678 ", 1)
            .unwrap();
        assert!(second.get_contact().unwrap().is_none());
        let saved = first.get_contact().unwrap().unwrap();
        assert_eq!(saved.email, "user@example.com");
        assert_eq!(saved.phone, "+81 1234 5678");
        assert_eq!(saved.updated_epoch_ms, 1);
        let debug = format!("{saved:?}");
        assert!(!debug.contains(&saved.email));
        assert!(!debug.contains(&saved.phone));
        for (email, phone) in [
            ("é".repeat(255), String::new()),
            (String::new(), "1".repeat(33)),
        ] {
            assert_eq!(
                first.save_contact(&email, &phone, 2).unwrap_err(),
                VaultError::Invalid
            );
        }
        first
            .save_contact(&"é".repeat(254), &"1".repeat(32), 2)
            .unwrap();
        second.save_contact("another@example.com", "", 3).unwrap();
        first.clear_contact().unwrap();
        assert!(first.get_contact().unwrap().is_none());
        assert_eq!(
            second.get_contact().unwrap().unwrap().email,
            "another@example.com"
        );
    }
}
