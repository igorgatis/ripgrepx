//! The daemon transport, abstracted so the same protocol runs over the best local IPC per platform.
//!
//! - **Unix** (`mac`/`linux`): an AF_UNIX socket — byte-for-byte the original implementation, so
//!   behavior and performance on those platforms are unchanged.
//! - **Windows**: a loopback TCP connection whose port the daemon publishes in the state dir (Rust's
//!   `std` has no Windows `UnixStream`). `set_nodelay` keeps small-request latency low.
//!   Any local user can reach a loopback port, so the daemon publishes a random token beside the port
//!   and drops a connection that does not send it first.
//!
//! The `tcp-transport` feature forces the TCP path on any platform, so the Windows transport can be
//! exercised and tested on Unix.

use std::io;
use std::path::Path;

use anyhow::Result;

#[cfg(all(unix, not(feature = "tcp-transport")))]
mod imp {
    use std::io::{self, ErrorKind};
    use std::os::unix::net::{UnixListener, UnixStream};
    use std::path::{Path, PathBuf};

    use anyhow::Result;

    use crate::paths;

    pub type Listener = UnixListener;
    pub type Stream = UnixStream;

    fn endpoint(root: &Path) -> PathBuf {
        paths::state_dir(root).join("daemon.sock")
    }

    /// Connect to the daemon, spawning nothing. `Ok(None)` means no live daemon owns this root.
    pub fn connect(root: &Path) -> io::Result<Option<Stream>> {
        match UnixStream::connect(endpoint(root)) {
            Ok(s) => Ok(Some(s)),
            Err(e)
                if e.kind() == ErrorKind::NotFound || e.kind() == ErrorKind::ConnectionRefused =>
            {
                Ok(None)
            }
            Err(e) => Err(e),
        }
    }

    /// Bind the per-root endpoint, taking ownership. `Ok(None)` means a live daemon already owns it;
    /// a stale socket (no listener) is removed and rebound.
    pub fn bind(root: &Path) -> Result<Option<Listener>> {
        let sock = endpoint(root);
        match UnixListener::bind(&sock) {
            Ok(l) => Ok(Some(l)),
            Err(e) if e.kind() == ErrorKind::AddrInUse => {
                if UnixStream::connect(&sock).is_ok() {
                    Ok(None)
                } else {
                    std::fs::remove_file(&sock).ok();
                    Ok(Some(UnixListener::bind(&sock)?))
                }
            }
            Err(e) => Err(e.into()),
        }
    }

    pub fn accept(listener: &Listener) -> io::Result<Stream> {
        listener.accept().map(|(s, _)| s)
    }

    pub fn verify(_: &mut Stream) -> io::Result<()> {
        Ok(())
    }

    pub fn cleanup(root: &Path) {
        let _ = std::fs::remove_file(endpoint(root));
    }
}

#[cfg(any(windows, feature = "tcp-transport"))]
mod imp {
    use std::collections::hash_map::RandomState;
    use std::hash::{BuildHasher, Hasher};
    use std::io::{self, ErrorKind, Read, Write};
    use std::net::{Ipv4Addr, TcpListener, TcpStream};
    use std::path::{Path, PathBuf};
    use std::sync::OnceLock;
    use std::time::Duration;

    use anyhow::Result;

    use crate::paths;

    pub type Listener = TcpListener;
    pub type Stream = TcpStream;

    fn port_file(root: &Path) -> PathBuf {
        paths::state_dir(root).join("daemon.port")
    }

    const TOKEN_LEN: usize = 32;
    static TOKEN: OnceLock<String> = OnceLock::new();

    /// Loopback TCP lets any local user connect, so a client proves it can read the port file (in
    /// the owner's per-user state dir) by sending the token published there before any request.
    fn new_token() -> String {
        let half = || {
            let mut h = RandomState::new().build_hasher();
            h.write_u128(
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap_or_default()
                    .as_nanos(),
            );
            h.write_u32(std::process::id());
            h.finish()
        };
        format!("{:016x}{:016x}", half(), half())
    }

    fn read_endpoint(root: &Path) -> Option<(u16, String)> {
        let text = std::fs::read_to_string(port_file(root)).ok()?;
        let (port, token) = text.trim().split_once(' ')?;
        (token.len() == TOKEN_LEN).then(|| Some((port.parse().ok()?, token.to_string())))?
    }

    fn same(a: &[u8], b: &[u8]) -> bool {
        a.len() == b.len() && a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
    }

    /// Connect to the daemon, spawning nothing. `Ok(None)` means no live daemon owns this root (no
    /// port published, or nothing listening on it).
    pub fn connect(root: &Path) -> io::Result<Option<Stream>> {
        let Some((port, token)) = read_endpoint(root) else {
            return Ok(None);
        };
        match TcpStream::connect((Ipv4Addr::LOCALHOST, port)) {
            Ok(mut s) => {
                s.set_nodelay(true).ok();
                s.write_all(token.as_bytes())?;
                Ok(Some(s))
            }
            Err(e) if e.kind() == ErrorKind::ConnectionRefused => Ok(None),
            Err(e) => Err(e),
        }
    }

    /// Bind a loopback port and publish it. `Ok(None)` means a live daemon already answers for this
    /// root. (Loopback-only, so it does not trip the Windows firewall prompt.)
    pub fn bind(root: &Path) -> Result<Option<Listener>> {
        if connect(root)?.is_some() {
            return Ok(None);
        }
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
        let port = listener.local_addr()?.port();
        let dir = paths::state_dir(root);
        std::fs::create_dir_all(&dir)?;
        let token = TOKEN.get_or_init(new_token);
        // Publish the port atomically so a connecting client never reads a half-written file.
        let tmp = dir.join(format!("daemon.port.{}", std::process::id()));
        write_private(&tmp, format!("{port} {token}").as_bytes())?;
        std::fs::rename(&tmp, port_file(root))?;
        Ok(Some(listener))
    }

    #[cfg(unix)]
    fn write_private(path: &Path, bytes: &[u8]) -> io::Result<()> {
        use std::os::unix::fs::OpenOptionsExt;
        let mut f = std::fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(0o600)
            .open(path)?;
        f.write_all(bytes)
    }

    #[cfg(not(unix))]
    fn write_private(path: &Path, bytes: &[u8]) -> io::Result<()> {
        std::fs::write(path, bytes)
    }

    pub fn accept(listener: &Listener) -> io::Result<Stream> {
        let (s, _) = listener.accept()?;
        s.set_nodelay(true).ok();
        Ok(s)
    }

    /// Check the token a client sends first; a connection without it is dropped before any request.
    pub fn verify(s: &mut Stream) -> io::Result<()> {
        let token = TOKEN
            .get()
            .ok_or_else(|| io::Error::other("no daemon token"))?;
        s.set_read_timeout(Some(Duration::from_secs(2)))?;
        let mut got = [0u8; TOKEN_LEN];
        s.read_exact(&mut got)?;
        if !same(&got, token.as_bytes()) {
            return Err(io::Error::new(
                ErrorKind::PermissionDenied,
                "bad daemon token",
            ));
        }
        s.set_read_timeout(None)
    }

    pub fn cleanup(root: &Path) {
        let _ = std::fs::remove_file(port_file(root));
    }
}

pub use imp::{Listener, Stream};

/// Connect to the daemon for `root` without spawning one; `Ok(None)` if none is live.
pub fn connect(root: &Path) -> io::Result<Option<Stream>> {
    imp::connect(root)
}

/// Take ownership of `root`'s endpoint; `Ok(None)` if a live daemon already owns it.
pub fn bind(root: &Path) -> Result<Option<Listener>> {
    imp::bind(root)
}

/// Block until one client connects, returning its stream.
pub fn accept(listener: &Listener) -> io::Result<Stream> {
    imp::accept(listener)
}

/// Check that a freshly accepted client may talk to this daemon (a token on the TCP transport).
pub fn verify(stream: &mut Stream) -> io::Result<()> {
    imp::verify(stream)
}

/// Remove the endpoint's on-disk artifact (socket file / published port) on shutdown.
pub fn cleanup(root: &Path) {
    imp::cleanup(root)
}

#[cfg(all(test, any(windows, feature = "tcp-transport")))]
mod tests {
    use std::io::Write;
    use std::net::{Ipv4Addr, TcpStream};

    #[test]
    fn tcp_daemon_accepts_only_clients_with_the_published_token() {
        let root = tempfile::tempdir().unwrap();
        let listener = super::bind(root.path())
            .unwrap()
            .expect("no daemon owns a fresh root");

        let _client = super::connect(root.path())
            .unwrap()
            .expect("port published");
        let mut conn = super::accept(&listener).unwrap();
        assert!(super::verify(&mut conn).is_ok());

        let port = listener.local_addr().unwrap().port();
        let mut intruder = TcpStream::connect((Ipv4Addr::LOCALHOST, port)).unwrap();
        intruder.write_all(&[b'0'; 32]).unwrap();
        let mut conn = super::accept(&listener).unwrap();
        assert!(super::verify(&mut conn).is_err());

        super::cleanup(root.path());
        let _ = std::fs::remove_dir_all(crate::paths::state_dir(root.path()));
    }
}
