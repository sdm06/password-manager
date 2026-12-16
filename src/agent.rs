//! Local vault agent for launchers, bar widgets, and global hotkeys.
//!
//! The agent is a Unix-socket service. It keeps the decrypted vault in memory
//! until it is locked explicitly, expires after an idle period, or the process
//! exits. Clients ask it to list entry metadata, copy one field, or generate a
//! password. The full vault is never sent in one response.
//!
//! Security properties:
//!
//! - The socket lives under `$XDG_RUNTIME_DIR/pm/` (mode `0700`) and is mode
//!   `0600`. There is no TCP or HTTP listener.
//! - Peer credentials are checked with `SO_PEERCRED`/`getpeereid`; another
//!   user cannot use the agent even if the socket permissions are lost.
//! - Failed unlocks back off exponentially. Master passwords are never logged
//!   or passed on the command line.
//! - Status requests do not extend the idle timer, so a bar polling status
//!   cannot keep the vault unlocked forever.

use crate::{
    clipboard,
    field::CopyField,
    generator::{self, GeneratorOptions},
    vault::{self, Entry, Vault},
};
use anyhow::{bail, Context, Result};
use clap::{Parser, Subcommand};
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use std::{
    fs,
    io::{self, Read, Write},
    os::unix::{
        fs::PermissionsExt,
        io::{AsRawFd, FromRawFd},
        net::{UnixListener, UnixStream},
    },
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    time::{Duration, Instant},
};
use zeroize::Zeroizing;

/// A request body larger than this is refused instead of allocated.
pub const MAX_FRAME: usize = 4 * 1024 * 1024;
/// Entries returned by one `list` response.
const MAX_ENTRIES: usize = 4096;
/// Default idle timeout before the agent forgets the master key.
pub const DEFAULT_IDLE_SECONDS: u64 = 300;
/// Seconds used by copy requests that do not choose their own timeout.
const DEFAULT_CLEAR_SECONDS: u64 = 30;

/// Public metadata for one entry. It deliberately has no password or note.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EntryMeta {
    pub id: String,
    pub name: String,
    pub username: String,
    pub email: String,
    pub url: String,
    pub kind: String,
}

impl From<&Entry> for EntryMeta {
    fn from(entry: &Entry) -> Self {
        Self {
            id: entry.id.clone(),
            name: entry.name.clone(),
            username: entry.username.clone(),
            email: entry.email.clone(),
            url: entry.url.clone(),
            kind: entry.kind.clone(),
        }
    }
}

/// Requests accepted by the agent.
#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "request", rename_all = "snake_case")]
pub enum Request {
    /// Public agent state. Never extends the idle timer.
    Status,
    /// Decrypt the vault and keep it in memory.
    Unlock { password: String },
    /// Forget the key and decrypted entries immediately.
    Lock,
    /// Entry metadata, without secrets.
    List,
    /// Copy one field to the system clipboard.
    Copy {
        id: String,
        field: CopyField,
        #[serde(default = "default_clear_seconds")]
        clear_after: u64,
    },
    /// Generate a password. With `copy`, the secret is copied and not returned.
    Generate {
        #[serde(default)]
        options: GeneratorOptions,
        #[serde(default)]
        copy: bool,
        #[serde(default = "default_clear_seconds")]
        clear_after: u64,
    },
}

fn default_clear_seconds() -> u64 {
    DEFAULT_CLEAR_SECONDS
}

/// A response. `ok` is false and `error` is set when the request failed.
#[derive(Debug, Serialize, Deserialize)]
pub struct Reply {
    pub ok: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    #[serde(flatten)]
    pub data: Map<String, Value>,
}

impl Reply {
    fn ok(value: Value) -> Self {
        let data = match value {
            Value::Object(map) => map,
            other => {
                let mut map = Map::new();
                map.insert("value".to_owned(), other);
                map
            }
        };
        Self {
            ok: true,
            error: None,
            data,
        }
    }

    fn error(message: impl Into<String>) -> Self {
        Self {
            ok: false,
            error: Some(message.into()),
            data: Map::new(),
        }
    }

    fn message(&self) -> String {
        self.error
            .clone()
            .unwrap_or_else(|| "request failed".to_owned())
    }

    /// Entry metadata from a `list` reply.
    pub fn entries(&self) -> Result<Vec<EntryMeta>> {
        if !self.ok {
            bail!("{}", self.message());
        }
        let entries = self
            .data
            .get("entries")
            .context("agent reply did not contain entries")?;
        serde_json::from_value(entries.clone()).context("agent returned invalid entry metadata")
    }
}

/// Default agent socket path.
pub fn socket_path() -> PathBuf {
    if let Some(path) = std::env::var_os("PM_AGENT_SOCKET") {
        return PathBuf::from(path);
    }
    let runtime = std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    runtime.join("pm").join("agent.sock")
}

/// Send a request to the default agent socket. Returns `None` when no agent is
/// running, so callers can fall back to their own password prompt.
pub fn try_request(request: &Request) -> Result<Option<Reply>> {
    try_request_at(&socket_path(), request)
}

/// Send a request to a specific socket.
pub fn try_request_at(socket: &Path, request: &Request) -> Result<Option<Reply>> {
    let mut stream = match UnixStream::connect(socket) {
        Ok(stream) => stream,
        Err(error)
            if matches!(
                error.kind(),
                io::ErrorKind::NotFound | io::ErrorKind::ConnectionRefused
            ) =>
        {
            return Ok(None)
        }
        Err(error) => {
            return Err(error).with_context(|| format!("cannot connect to {}", socket.display()))
        }
    };
    stream
        .set_read_timeout(Some(Duration::from_secs(10)))
        .context("cannot set agent read timeout")?;
    stream
        .set_write_timeout(Some(Duration::from_secs(10)))
        .context("cannot set agent write timeout")?;
    write_frame(&mut stream, &serde_json::to_value(request)?)?;
    let value = read_frame(&mut stream)?;
    Ok(Some(
        serde_json::from_value(value).context("agent returned an invalid reply")?,
    ))
}

/// Send a request and require a running agent.
pub fn request(request: &Request) -> Result<Reply> {
    try_request(request)?
        .context("pm-agent is not running; start it with `systemctl --user start pm-agent.socket`")
}

/// Ask the agent to lock. Returns false when no agent is running.
pub fn lock_agent() -> Result<bool> {
    match try_request(&Request::Lock)? {
        Some(reply) if reply.ok => Ok(true),
        Some(reply) => bail!("{}", reply.message()),
        None => Ok(false),
    }
}

/// Client and server entry point for the `pm-agent` binary.
pub fn run_cli() -> Result<()> {
    #[derive(Debug, Parser)]
    #[command(name = "pm-agent", version, about = "Local vault agent for pm")]
    struct Args {
        /// Path to the encrypted vault (defaults to PM_VAULT, then the platform data directory)
        #[arg(long, env = "PM_VAULT", hide_env_values = true)]
        vault: Option<PathBuf>,
        /// Seconds without a secret-bearing request before the key is forgotten
        #[arg(long, default_value_t = DEFAULT_IDLE_SECONDS)]
        idle: u64,
        /// Override the agent socket path (default: $XDG_RUNTIME_DIR/pm/agent.sock)
        #[arg(long)]
        socket: Option<PathBuf>,
        #[command(subcommand)]
        command: Option<ClientCommand>,
    }

    #[derive(Debug, Subcommand)]
    enum ClientCommand {
        /// Print the running agent's state
        Status,
        /// Ask the running agent to lock
        Lock,
    }

    let args = Args::parse();
    let socket = args.socket.unwrap_or_else(socket_path);
    match args.command {
        Some(ClientCommand::Status) => {
            let Some(reply) = try_request_at(&socket, &Request::Status)? else {
                println!("pm-agent is not running");
                std::process::exit(1);
            };
            if !reply.ok {
                bail!("{}", reply.message());
            }
            let unlocked = reply
                .data
                .get("unlocked")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let vault = reply
                .data
                .get("vault")
                .and_then(Value::as_str)
                .unwrap_or("unknown");
            println!(
                "pm-agent {} · {}",
                if unlocked { "unlocked" } else { "locked" },
                vault
            );
            Ok(())
        }
        Some(ClientCommand::Lock) => {
            let Some(reply) = try_request_at(&socket, &Request::Lock)? else {
                println!("pm-agent is not running");
                return Ok(());
            };
            if !reply.ok {
                bail!("{}", reply.message());
            }
            println!("pm-agent locked");
            Ok(())
        }
        None => {
            let vault = args
                .vault
                .map(crate::paths::expand_tilde_path)
                .unwrap_or_else(vault::default_vault_path);
            serve_at_until(
                &socket,
                vault,
                Duration::from_secs(args.idle.max(1)),
                Arc::new(AtomicBool::new(false)),
            )
        }
    }
}

/// Run the agent until the process is stopped.
pub fn serve_at(socket: &Path, vault_path: PathBuf, idle: Duration) -> Result<()> {
    serve_at_until(socket, vault_path, idle, Arc::new(AtomicBool::new(false)))
}

/// Run the agent until `shutdown` is set. Used by the test suite.
pub fn serve_at_until(
    socket: &Path,
    vault_path: PathBuf,
    idle: Duration,
    shutdown: Arc<AtomicBool>,
) -> Result<()> {
    let listener = listen(socket)?;
    listener
        .set_nonblocking(true)
        .context("cannot make the agent socket non-blocking")?;
    let mut agent = Agent::new(vault_path, idle);
    while !shutdown.load(Ordering::Relaxed) {
        agent.expire_if_idle();
        match listener.accept() {
            Ok((stream, _address)) => agent.handle_connection(stream),
            Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                std::thread::sleep(Duration::from_millis(100));
            }
            Err(error) => return Err(error).context("cannot accept an agent connection"),
        }
    }
    Ok(())
}

fn listen(path: &Path) -> Result<UnixListener> {
    if let Some(listener) = systemd_listener()? {
        return Ok(listener);
    }
    if let Some(parent) = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
    {
        fs::create_dir_all(parent)
            .with_context(|| format!("cannot create {}", parent.display()))?;
        set_mode(parent, 0o700)?;
    }
    if path.exists() {
        if UnixStream::connect(path).is_ok() {
            bail!(
                "another pm-agent is already listening at {}",
                path.display()
            );
        }
        fs::remove_file(path)
            .with_context(|| format!("cannot remove stale socket {}", path.display()))?;
    }
    let listener = UnixListener::bind(path)
        .with_context(|| format!("cannot bind agent socket {}", path.display()))?;
    set_mode(path, 0o600)?;
    Ok(listener)
}

fn set_mode(path: &Path, mode: u32) -> Result<()> {
    fs::set_permissions(path, fs::Permissions::from_mode(mode))
        .with_context(|| format!("cannot set mode {mode:04o} on {}", path.display()))
}

/// Use the socket systemd passed on fd 3 when this is a socket-activated run.
fn systemd_listener() -> Result<Option<UnixListener>> {
    #[cfg(target_os = "linux")]
    {
        let fds = std::env::var("LISTEN_FDS").ok();
        let pid = std::env::var("LISTEN_PID").ok();
        if fds.as_deref() != Some("1")
            || pid.and_then(|pid| pid.parse::<u32>().ok()) != Some(std::process::id())
        {
            return Ok(None);
        }
        // SAFETY: systemd sets LISTEN_FDS=1 and LISTEN_PID for this process and
        // passes one listening socket on fd 3. Taking ownership of that fd is
        // the documented socket-activation contract.
        Ok(Some(unsafe { UnixListener::from_raw_fd(3) }))
    }
    #[cfg(not(target_os = "linux"))]
    {
        Ok(None)
    }
}

struct Agent {
    vault_path: PathBuf,
    vault: Option<Vault>,
    key: Zeroizing<String>,
    idle: Duration,
    last_activity: Instant,
    failures: u32,
    blocked_until: Option<Instant>,
}

impl Agent {
    fn new(vault_path: PathBuf, idle: Duration) -> Self {
        Self {
            vault_path,
            vault: None,
            key: Zeroizing::new(String::new()),
            idle,
            last_activity: Instant::now(),
            failures: 0,
            blocked_until: None,
        }
    }

    fn handle_connection(&mut self, mut stream: UnixStream) {
        let _ = stream.set_read_timeout(Some(Duration::from_secs(10)));
        let _ = stream.set_write_timeout(Some(Duration::from_secs(10)));
        let reply = match self.handle_request(&mut stream) {
            Ok(reply) => reply,
            Err(error) => Reply::error(format!("{error:#}")),
        };
        if let Ok(value) = serde_json::to_value(reply) {
            let _ = write_frame(&mut stream, &value);
        }
    }

    fn handle_request(&mut self, stream: &mut UnixStream) -> Result<Reply> {
        verify_peer(stream)?;
        let value = read_frame(stream)?;
        let request: Request = serde_json::from_value(value).context("invalid request")?;
        self.expire_if_idle();
        self.dispatch(request)
    }

    fn dispatch(&mut self, request: Request) -> Result<Reply> {
        match request {
            Request::Status => {
                let remaining_idle = if self.vault.is_some() {
                    self.idle
                        .saturating_sub(self.last_activity.elapsed())
                        .as_secs()
                } else {
                    0
                };
                Ok(Reply::ok(json!({
                    "unlocked": self.vault.is_some(),
                    "vault": self.vault_path.display().to_string(),
                    "exists": self.vault_path.exists(),
                    "idle_seconds": self.idle.as_secs(),
                    "remaining_idle_seconds": remaining_idle,
                })))
            }
            Request::Unlock { password } => {
                self.check_rate_limit()?;
                let password = Zeroizing::new(password);
                match vault::load(&self.vault_path, password.as_str()) {
                    Ok(vault) => {
                        let entries = vault.entries.len();
                        self.vault = Some(vault);
                        self.key = password;
                        self.failures = 0;
                        self.blocked_until = None;
                        self.touch();
                        Ok(Reply::ok(json!({ "unlocked": true, "entries": entries })))
                    }
                    Err(error) => {
                        self.note_failure();
                        Err(error.context("could not unlock vault"))
                    }
                }
            }
            Request::Lock => {
                self.clear();
                Ok(Reply::ok(json!({ "unlocked": false })))
            }
            Request::List => {
                self.require_unlocked()?;
                self.touch();
                let entries: Vec<EntryMeta> = self
                    .vault
                    .as_ref()
                    .expect("unlocked vault")
                    .entries
                    .iter()
                    .take(MAX_ENTRIES)
                    .map(EntryMeta::from)
                    .collect();
                Ok(Reply::ok(json!({ "entries": entries })))
            }
            Request::Copy {
                id,
                field,
                clear_after,
            } => {
                self.require_unlocked()?;
                self.touch();
                let value = {
                    let entry = self
                        .vault
                        .as_ref()
                        .expect("unlocked vault")
                        .find(&id)
                        .with_context(|| format!("no entry with ID {id}"))?;
                    field.value(entry).to_owned()
                };
                if value.is_empty() {
                    bail!("entry has no {}", field.label());
                }
                clipboard::copy_text(&value)?;
                schedule_clear(&value, clear_after);
                Ok(Reply::ok(json!({
                    "copied": field.label(),
                    "clears_in": clear_after,
                })))
            }
            Request::Generate {
                options,
                copy,
                clear_after,
            } => {
                self.touch();
                let secret = generator::generate(&options)?;
                if copy {
                    clipboard::copy_text(secret.as_str())?;
                    schedule_clear(secret.as_str(), clear_after);
                    Ok(Reply::ok(json!({
                        "copied": "generated password",
                        "clears_in": clear_after,
                    })))
                } else {
                    Ok(Reply::ok(json!({ "password": secret.as_str() })))
                }
            }
        }
    }

    fn clear(&mut self) {
        self.vault = None;
        self.key = Zeroizing::new(String::new());
    }

    fn require_unlocked(&self) -> Result<()> {
        if self.vault.is_none() {
            bail!("vault is locked; unlock it first");
        }
        Ok(())
    }

    fn touch(&mut self) {
        self.last_activity = Instant::now();
    }

    fn expire_if_idle(&mut self) {
        if self.vault.is_some() && self.last_activity.elapsed() >= self.idle {
            self.clear();
        }
    }

    fn check_rate_limit(&self) -> Result<()> {
        if let Some(until) = self.blocked_until {
            if Instant::now() < until {
                let seconds = until
                    .saturating_duration_since(Instant::now())
                    .as_secs()
                    .max(1);
                bail!("too many failed unlock attempts; try again in {seconds}s");
            }
        }
        Ok(())
    }

    fn note_failure(&mut self) {
        self.failures = self.failures.saturating_add(1);
        let delay = 1u64 << (self.failures.saturating_sub(1).min(4));
        self.blocked_until = Some(Instant::now() + Duration::from_secs(delay));
    }
}

fn verify_peer(stream: &UnixStream) -> Result<()> {
    let peer = peer_uid(stream)?;
    // SAFETY: geteuid has no preconditions and does not touch memory.
    let current = unsafe { libc::geteuid() };
    if peer != current {
        bail!("agent peer credentials belong to another user");
    }
    Ok(())
}

#[cfg(any(target_os = "linux", target_os = "android"))]
fn peer_uid(stream: &UnixStream) -> Result<libc::uid_t> {
    let mut credentials: libc::ucred = unsafe { std::mem::zeroed() };
    let mut length = std::mem::size_of::<libc::ucred>() as libc::socklen_t;
    // SAFETY: getsockopt writes a ucred into the provided buffer and length.
    let result = unsafe {
        libc::getsockopt(
            stream.as_raw_fd(),
            libc::SOL_SOCKET,
            libc::SO_PEERCRED,
            (&mut credentials as *mut libc::ucred).cast(),
            &mut length,
        )
    };
    if result != 0 {
        return Err(io::Error::last_os_error()).context("cannot read peer credentials");
    }
    Ok(credentials.uid)
}

#[cfg(any(
    target_vendor = "apple",
    target_os = "freebsd",
    target_os = "dragonfly",
    target_os = "netbsd",
    target_os = "openbsd"
))]
fn peer_uid(stream: &UnixStream) -> Result<libc::uid_t> {
    let mut uid = 0;
    let mut gid = 0;
    // SAFETY: getpeereid writes a uid and gid into the two provided values.
    let result = unsafe { libc::getpeereid(stream.as_raw_fd(), &mut uid, &mut gid) };
    if result != 0 {
        return Err(io::Error::last_os_error()).context("cannot read peer credentials");
    }
    Ok(uid)
}

#[cfg(not(any(
    target_os = "linux",
    target_os = "android",
    target_vendor = "apple",
    target_os = "freebsd",
    target_os = "dragonfly",
    target_os = "netbsd",
    target_os = "openbsd"
)))]
fn peer_uid(_stream: &UnixStream) -> Result<libc::uid_t> {
    bail!("peer credential checks are not implemented on this platform")
}

fn schedule_clear(value: &str, seconds: u64) {
    if seconds == 0 {
        return;
    }
    let hash = clipboard::hash_text(value);
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(seconds));
        let _ = clipboard::clear_if_unchanged(hash);
    });
}

fn read_frame(stream: &mut UnixStream) -> Result<Value> {
    let mut header = [0u8; 4];
    stream
        .read_exact(&mut header)
        .context("cannot read the request header")?;
    let length = u32::from_be_bytes(header) as usize;
    if length == 0 || length > MAX_FRAME {
        bail!("invalid request length {length}");
    }
    let mut payload = vec![0u8; length];
    stream
        .read_exact(&mut payload)
        .context("cannot read the request body")?;
    serde_json::from_slice(&payload).context("cannot decode the request")
}

fn write_frame(stream: &mut UnixStream, value: &Value) -> Result<()> {
    let payload = serde_json::to_vec(value).context("cannot encode the reply")?;
    if payload.len() > MAX_FRAME {
        bail!("reply is too large");
    }
    let length = u32::try_from(payload.len()).context("reply is too large")?;
    stream
        .write_all(&length.to_be_bytes())
        .context("cannot write the reply header")?;
    stream
        .write_all(&payload)
        .context("cannot write the reply body")?;
    Ok(())
}
