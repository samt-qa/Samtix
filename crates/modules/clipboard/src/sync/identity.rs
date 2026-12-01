//! This PC's sync identity (a static X25519 key pair) and its paired PCs.
//!
//! Stored in `<config>/clipboard_sync.bin`, encrypted with DPAPI for the
//! current Windows user. The settings app writes it (pairing, unpairing);
//! the runner only reads it and picks up changes by modification time.

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::SystemTime;

use samtix_clipboard_core::persist::{hex, unhex};
use samtix_clipboard_core::proto::{self, Fingerprint, NOISE_SYNC};
use samtix_platform::clipboard_tool::secret;
use serde::{Deserialize, Serialize};

use super::SyncError;

pub const FILE: &str = "clipboard_sync.bin";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Peer {
    pub name: String,
    /// Hex of the peer's static public key.
    pub public_key: String,
    /// Unix milliseconds.
    #[serde(default)]
    pub paired_at: u64,
}

impl Peer {
    pub fn key(&self) -> Vec<u8> {
        unhex(&self.public_key).unwrap_or_default()
    }

    pub fn fingerprint(&self) -> Fingerprint {
        proto::fingerprint(&self.key())
    }

    /// Short id shown in the settings and used to unpair.
    pub fn id(&self) -> String {
        hex(&self.fingerprint())
    }
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Identity {
    private_key: String,
    public_key: String,
    #[serde(default)]
    pub peers: Vec<Peer>,
}

impl std::fmt::Debug for Identity {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Identity")
            .field("public_key", &self.public_key)
            .field("peers", &self.peers)
            .finish_non_exhaustive()
    }
}

impl Identity {
    /// A fresh key pair from the OS random generator.
    pub fn generate() -> Result<Self, SyncError> {
        let params = NOISE_SYNC.parse().map_err(SyncError::noise)?;
        let kp = snow::Builder::new(params)
            .generate_keypair()
            .map_err(SyncError::noise)?;
        Ok(Self {
            private_key: hex(&kp.private),
            public_key: hex(&kp.public),
            peers: Vec::new(),
        })
    }

    pub fn private_key(&self) -> Vec<u8> {
        unhex(&self.private_key).unwrap_or_default()
    }

    pub fn public_key(&self) -> Vec<u8> {
        unhex(&self.public_key).unwrap_or_default()
    }

    pub fn fingerprint(&self) -> Fingerprint {
        proto::fingerprint(&self.public_key())
    }

    pub fn peer_by_key(&self, key: &[u8]) -> Option<&Peer> {
        self.peers.iter().find(|p| p.key() == key)
    }

    pub fn peer_by_fingerprint(&self, fp: &Fingerprint) -> Option<&Peer> {
        self.peers.iter().find(|p| &p.fingerprint() == fp)
    }

    /// Add or rename a peer.
    pub fn add_peer(&mut self, name: &str, key: &[u8], now: u64) {
        self.peers.retain(|p| p.key() != key);
        self.peers.push(Peer {
            name: name.chars().take(64).collect(),
            public_key: hex(key),
            paired_at: now,
        });
    }

    pub fn remove_peer(&mut self, id: &str) -> bool {
        let before = self.peers.len();
        self.peers.retain(|p| p.id() != id);
        self.peers.len() != before
    }

    // ----- file -------------------------------------------------------------

    pub fn path(dir: &Path) -> PathBuf {
        dir.join(FILE)
    }

    /// Read the identity; `Ok(None)` if there is none yet.
    pub fn load(dir: &Path) -> Result<Option<Self>, SyncError> {
        let bytes = match std::fs::read(Self::path(dir)) {
            Ok(b) => b,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e.into()),
        };
        let plain = secret::unprotect(&bytes).map_err(|e| SyncError::Storage(e.to_string()))?;
        let id: Self =
            serde_json::from_slice(&plain).map_err(|e| SyncError::Storage(e.to_string()))?;
        if id.private_key().len() != 32 || id.public_key().len() != 32 {
            return Err(SyncError::Storage("damaged key file".into()));
        }
        Ok(Some(id))
    }

    /// Read the identity, creating it on first use. Two processes creating
    /// it at once end up with the same one (the second reads the first's).
    pub fn load_or_create(dir: &Path) -> Result<Self, SyncError> {
        if let Some(id) = Self::load(dir)? {
            return Ok(id);
        }
        let id = Self::generate()?;
        let bytes = id.encrypted()?;
        std::fs::create_dir_all(dir)?;
        let created = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(Self::path(dir));
        match created {
            Ok(mut f) => {
                use std::io::Write;
                f.write_all(&bytes)?;
                f.sync_all()?;
                Ok(id)
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                Self::load(dir)?.ok_or_else(|| SyncError::Storage("key file vanished".into()))
            }
            Err(e) => Err(e.into()),
        }
    }

    fn encrypted(&self) -> Result<Vec<u8>, SyncError> {
        let json = serde_json::to_vec(self).map_err(|e| SyncError::Storage(e.to_string()))?;
        secret::protect(&json).map_err(|e| SyncError::Storage(e.to_string()))
    }

    /// Replace the file (written beside it, then renamed).
    pub fn save(&self, dir: &Path) -> Result<(), SyncError> {
        let bytes = self.encrypted()?;
        std::fs::create_dir_all(dir)?;
        let tmp = dir.join(format!("{FILE}.tmp"));
        std::fs::write(&tmp, bytes)?;
        std::fs::rename(&tmp, Self::path(dir))?;
        Ok(())
    }
}

/// Source of the current identity for the sync threads.
pub trait Keys: Send + Sync {
    fn identity(&self) -> Option<Identity>;
}

/// An identity fixed in memory (tests, the pairing host).
#[derive(Debug)]
pub struct FixedKeys(pub Mutex<Identity>);

impl Keys for FixedKeys {
    fn identity(&self) -> Option<Identity> {
        self.0.lock().ok().map(|g| g.clone())
    }
}

/// The identity file, re-read whenever it changes on disk (pairing happens
/// in the settings app while the runner is syncing).
#[derive(Debug)]
pub struct FileKeys {
    dir: PathBuf,
    cache: Mutex<(Option<SystemTime>, Option<Identity>)>,
}

impl FileKeys {
    pub fn new(dir: &Path) -> Self {
        Self {
            dir: dir.to_owned(),
            cache: Mutex::new((None, None)),
        }
    }
}

impl Keys for FileKeys {
    fn identity(&self) -> Option<Identity> {
        let mtime = std::fs::metadata(Identity::path(&self.dir))
            .and_then(|m| m.modified())
            .ok();
        let mut cache = self.cache.lock().ok()?;
        if mtime.is_none() {
            *cache = (None, None);
            return None;
        }
        if cache.0 != mtime || cache.1.is_none() {
            match Identity::load(&self.dir) {
                Ok(id) => *cache = (mtime, id),
                Err(e) => {
                    tracing::warn!("clipboard sync: cannot read keys: {e}");
                    *cache = (mtime, None);
                }
            }
        }
        cache.1.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn peers() {
        let mut me = Identity::generate().expect("keys");
        let other = Identity::generate().expect("keys");
        assert_eq!(me.private_key().len(), 32);
        assert_ne!(me.public_key(), other.public_key());
        me.add_peer("Laptop", &other.public_key(), 1);
        me.add_peer("Laptop renamed", &other.public_key(), 2);
        assert_eq!(me.peers.len(), 1);
        let p = me.peer_by_key(&other.public_key()).expect("peer");
        assert_eq!(p.name, "Laptop renamed");
        assert!(me.peer_by_fingerprint(&other.fingerprint()).is_some());
        assert!(
            !format!("{me:?}").contains(&me.private_key),
            "no secret in logs"
        );
        let id = p.id();
        assert!(me.remove_peer(&id));
        assert!(me.peers.is_empty());
    }

    #[cfg(windows)]
    #[test]
    fn file_round_trip() {
        let dir = tempfile::tempdir().expect("tmp");
        assert!(Identity::load(dir.path()).expect("load").is_none());
        let a = Identity::load_or_create(dir.path()).expect("create");
        let b = Identity::load_or_create(dir.path()).expect("reuse");
        assert_eq!(a, b);
        let raw = std::fs::read(Identity::path(dir.path())).expect("read");
        assert!(
            !raw.windows(8).any(|w| w == &a.private_key.as_bytes()[..8]),
            "encrypted"
        );
        let keys = FileKeys::new(dir.path());
        assert_eq!(keys.identity(), Some(a.clone()));
        let mut c = a.clone();
        c.add_peer("Desk", &[7u8; 32], 5);
        std::thread::sleep(std::time::Duration::from_millis(20));
        c.save(dir.path()).expect("save");
        assert_eq!(keys.identity().map(|i| i.peers.len()), Some(1));
    }
}
