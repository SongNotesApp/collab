//! Your Weirdnet identity: a key kept in a file only you can read, and a display name.
use std::fs;
use std::io;
use std::path::Path;
use weirdnet_songnotes::{Keypair, UserId};

/// Who this app acts as.
#[derive(Clone)]
pub struct Identity {
    key: Keypair,
}

impl Identity {
    /// A new identity (not saved).
    pub fn generate() -> Self {
        Identity { key: Keypair::generate_ed25519() }
    }

    /// The identity in `path`, or a new one saved there (mode 0600 on Unix).
    pub fn load_or_create(path: &Path) -> io::Result<Self> {
        if path.exists() {
            return Self::load(path);
        }
        let id = Self::generate();
        id.save(path)?;
        Ok(id)
    }

    /// Read an identity file.
    pub fn load(path: &Path) -> io::Result<Self> {
        let bytes = fs::read(path)?;
        let key = Keypair::from_protobuf_encoding(&bytes).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e.to_string()))?;
        Ok(Identity { key })
    }

    /// Write the identity file, readable only by its owner.
    pub fn save(&self, path: &Path) -> io::Result<()> {
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir)?;
        }
        let bytes = self.key.to_protobuf_encoding().map_err(|e| io::Error::other(e.to_string()))?;
        let tmp = path.with_extension("part");
        let _ = fs::remove_file(&tmp);
        let mut opts = fs::OpenOptions::new();
        opts.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            // created readable by the owner only, so the key is never briefly open to others
            opts.mode(0o600);
        }
        std::io::Write::write_all(&mut opts.open(&tmp)?, &bytes)?;
        fs::rename(tmp, path)
    }

    /// The key.
    pub fn key(&self) -> &Keypair {
        &self.key
    }

    /// The user id others see.
    pub fn user_id(&self) -> UserId {
        UserId::of_keypair(&self.key)
    }
}
