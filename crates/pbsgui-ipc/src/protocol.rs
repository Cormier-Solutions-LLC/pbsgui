//! Messages exchanged between the GUI and the engine.
//!
//! The GUI sends one [`Request`] per connection; the engine replies with a
//! stream of [`Reply`] messages (newline-delimited JSON), ending in a terminal
//! one (see [`Reply::is_terminal`]), then closes.
//!
//! Secret handling: jobs carry no secrets. A job references saved connections
//! (a [`SqlConnection`] and/or a [`PbsServer`]) by id, and each connection's
//! secret is stored by the engine in the OS credential store.

use serde::{Deserialize, Serialize};

/// A saved Proxmox Backup Server connection (a backup destination). Managed
/// independently of jobs; the API token secret is stored separately under
/// `pbs:<id>` in the credential store.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PbsServer {
    pub id: String,
    pub name: String,
    /// Repository string, e.g. `user@pbs!token@host:8007:datastore`.
    pub repository: String,
    /// Expected server certificate SHA-256 fingerprint.
    pub fingerprint: String,
}

/// The backup type for a SQL Server source.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SqlBackupType {
    Full,
    Differential,
    Log,
}

/// What a job backs up.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum JobSource {
    /// Password-encrypted PBSGui settings, credentials and encryption keys.
    Configuration,
    /// Files and folders on disk.
    Files {
        sources: Vec<String>,
        #[serde(default)]
        excludes: Vec<String>,
        #[serde(default)]
        change_detection: bool,
    },
    /// One or more SQL Server databases via a saved connection, protected to a
    /// chosen restore outcome (see [`SqlProtection`]).
    Sql {
        connection_id: String,
        databases: Vec<String>,
        protection: SqlProtection,
    },
}

/// What a SQL job lets you restore, stated as an outcome. The engine derives the
/// backup mechanics (full vs log, copy-only or not) from this; the user never
/// picks a raw backup type.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "plan", rename_all = "snake_case")]
pub enum SqlProtection {
    /// Restore to any moment in the retained window. Takes periodic full backups
    /// plus frequent log backups (which also truncate the log). pbsgui owns the
    /// backup chain; the database must be in FULL or BULK_LOGGED recovery.
    PointInTime {
        /// Cadence for the full (chain-anchoring) backups.
        full: Schedule,
        /// Minutes between log backups.
        log_interval_minutes: u32,
    },
    /// Restore to each full backup. Takes full backups only (non-copy-only, so
    /// pbsgui owns the chain). Suitable for SIMPLE-recovery databases.
    DailyRestorePoints { schedule: Schedule },
    /// A safety copy alongside another backup tool: copy-only full backups only,
    /// which never disturb the other tool's differential/log chain. No
    /// point-in-time recovery via pbsgui.
    SecondaryCopy { schedule: Schedule },
}

/// Which point a SQL restore targets.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SqlRestorePoint {
    /// Restore a specific full snapshot (no log replay).
    Full { backup_time: i64 },
    /// Restore to a moment in time: the covering full plus the log chain up to
    /// `unix_time`.
    PointInTime { unix_time: i64 },
}

/// One full restore point: its snapshot time and size.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SqlFullPoint {
    /// Snapshot time, unix seconds.
    pub backup_time: i64,
    /// Snapshot size in bytes, if PBS reported it.
    #[serde(default)]
    pub size: Option<u64>,
}

/// The restore options available for one database of a SQL job.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SqlRestoreWindow {
    /// Full restore points, newest first.
    pub full_points: Vec<SqlFullPoint>,
    /// Earliest restorable instant for point-in-time (the oldest full), if any.
    #[serde(default)]
    pub pit_earliest: Option<i64>,
    /// Latest restorable instant for point-in-time (newest log, or newest full).
    #[serde(default)]
    pub pit_latest: Option<i64>,
    /// Number of log backups available (point-in-time jobs).
    #[serde(default)]
    pub log_count: u32,
    /// Total size of those log backups in bytes, if known.
    #[serde(default)]
    pub log_total_size: Option<u64>,
}

/// Where a job sends its backup.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum JobDestination {
    /// A saved PBS server. `backup_id` is the snapshot group; for a SQL source
    /// with several databases it is the group prefix (one group per database).
    Pbs {
        server_id: String,
        backup_id: String,
    },
    /// A local or network folder (e.g. for SQL `.bak` files).
    Folder { path: String },
}

/// When a job runs automatically.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Schedule {
    /// Only on demand.
    Manual,
    /// Every `minutes` minutes.
    Interval { minutes: u32 },
    /// Every day at the given local time.
    Daily { hour: u8, minute: u8 },
    /// Every week on `days` (0 = Sunday .. 6 = Saturday) at the given local time.
    Weekly { days: Vec<u8>, hour: u8, minute: u8 },
    /// Every month on `day` (1-31) at the given local time. A day past the end
    /// of a shorter month runs on that month's last day.
    Monthly { day: u8, hour: u8, minute: u8 },
}

/// A persisted backup job. References saved connections by id; carries no
/// secrets (those live with the SQL connection and PBS server).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Job {
    pub id: String,
    pub name: String,
    pub source: JobSource,
    pub destination: JobDestination,
    pub schedule: Schedule,
    /// Last run time, unix seconds.
    #[serde(default)]
    pub last_run: Option<i64>,
    /// Outcome of the last run ("ok" or an error message).
    #[serde(default)]
    pub last_status: Option<String>,
    /// Whether the backup is client-side encrypted (AES-256-GCM, the PBS scheme).
    /// The key is stored separately under `enc:<id>` in the credential store and
    /// never travels in this struct; restores decrypt transparently using it.
    #[serde(default)]
    pub encrypted: bool,
    /// Whether chunks are zstd-compressed before upload (only when that shrinks
    /// them, so incompressible data is never inflated). On by default, matching
    /// stock PBS; jobs predating this field deserialize as compressed.
    #[serde(default = "default_true")]
    pub compress: bool,
}
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct JobRunTiming {
    pub started: i64,
    pub duration_seconds: u64,
    pub backup_kind: String,
    pub workload_key: String,
    pub success: bool,
    pub backup_committed: bool,
    pub sizes: Option<JobRunSizes>,
    pub phases: Vec<JobPhaseTiming>,
}
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct JobRunSizes {
    pub bytes: u64,
    pub uploaded_bytes: u64,
    pub stored_bytes: u64,
    pub committed_databases: u32,
    pub destination_kind: String,
    pub partial: bool,
}
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct JobPhaseTiming {
    #[serde(default)]
    pub key: String,
    pub name: String,
    pub seconds: u64,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct JobRunRecord {
    pub finished: i64,
    pub status: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub run_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timing: Option<JobRunTiming>,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WebHostAction {
    Get,
    Save,
    Certificate,
    MachineCertificate,
    Restart,
    Test,
    Firewall,
}

/// A backup encryption key, for display and import. `key` is the raw key the
/// user copies into a password manager; `fingerprint` identifies which key a
/// backup needs (the PBS key-fingerprint scheme), so two keys can be told apart
/// without revealing either.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EncryptionKeyInfo {
    /// Base64 of the 32-byte key.
    pub key: String,
    /// Colon-grouped lowercase hex of the key fingerprint.
    pub fingerprint: String,
}

/// Transport security for the SMTP connection.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EmailSecurity {
    /// Plain connection upgraded with STARTTLS (typical on port 587).
    Starttls,
    /// Implicit TLS for the whole connection (typical on port 465).
    Tls,
    /// No transport security (for a trusted local relay only).
    None,
}

/// Email (SMTP) notification settings. The password is stored separately in the
/// credential store under `notify:smtp`, never in this struct.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EmailSettings {
    pub enabled: bool,
    pub host: String,
    pub port: u16,
    pub security: EmailSecurity,
    /// SMTP username; empty for an unauthenticated relay.
    #[serde(default)]
    pub username: String,
    /// From address (may be `Name <addr@host>`).
    pub from: String,
    /// Recipient addresses.
    #[serde(default)]
    pub to: Vec<String>,
}

/// Webhook notification settings. The URL is stored separately in the credential
/// store under `notify:webhook` (it is a capability secret). The payload is JSON
/// with a `text` summary (so a Slack incoming webhook renders it) plus structured
/// fields for generic consumers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WebhookSettings {
    pub enabled: bool,
}

/// Global notification settings. Secrets (SMTP password, webhook URL) live in the
/// credential store, not here.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NotificationSettings {
    /// Notify when a job finishes successfully (including "no changes").
    #[serde(default)]
    pub on_success: bool,
    /// Missing in legacy settings: follow the previous success trigger.
    #[serde(default)]
    pub on_warning: Option<bool>,
    /// Notify when a job fails.
    #[serde(default = "default_true")]
    pub on_failure: bool,
    /// Warn when a point-in-time backup chain stalls (no snapshot has reached its
    /// PBS group within the expected window, so the log may be growing). On by
    /// default. Detected from the shared PBS group, so it works across AG replicas
    /// without any connection between the pbsgui instances.
    #[serde(default = "default_true")]
    pub on_stall: bool,
    pub email: EmailSettings,
    pub webhook: WebhookSettings,
}

fn default_true() -> bool {
    true
}

/// A notification channel, for the Test action.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NotifyChannel {
    Email,
    Webhook,
}

/// How the Prometheus metrics exporter is served.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MetricsMode {
    /// Not exported.
    #[default]
    Off,
    /// Served over HTTP on `bind:port` at `/metrics` for Prometheus to scrape.
    Endpoint,
    /// Written to `<textfile_dir>/pbsgui.prom` for a node/windows_exporter textfile
    /// collector.
    Textfile,
}

/// Prometheus metrics exporter settings. Off by default; metrics never include
/// secrets (no repositories, tokens, keys, or server hostnames).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MetricsSettings {
    #[serde(default)]
    pub mode: MetricsMode,
    /// TCP port for `endpoint` mode.
    #[serde(default = "default_metrics_port")]
    pub port: u16,
    /// Bind address for `endpoint` mode (localhost by default).
    #[serde(default = "default_metrics_bind")]
    pub bind: String,
    /// Directory the `.prom` file is written to in `textfile` mode.
    #[serde(default)]
    pub textfile_dir: String,
}

fn default_metrics_port() -> u16 {
    9654
}

fn default_metrics_bind() -> String {
    "127.0.0.1".to_string()
}

/// Summary of a snapshot for the browse view.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PbsSnapshotRef {
    pub server_id: String,
    pub namespace: String,
    pub backup_type: String,
    pub backup_id: String,
    pub backup_time: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SnapshotInfo {
    /// Backup time, unix seconds.
    pub backup_time: i64,
    /// Total archive size in bytes, if known.
    #[serde(default)]
    pub size: Option<u64>,
}

/// A job with a run currently in progress in the engine, whether started manually
/// or by the scheduler, with its latest progress. Lets a freshly opened GUI see a
/// backup that is still running in the background.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RunningJob {
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub timing: Option<serde_json::Value>,
    #[serde(default)]
    pub phase: Option<serde_json::Value>,
    pub job_id: String,
    #[serde(default)]
    pub run_id: String,
    /// When the run started, unix seconds.
    pub started: i64,
    /// Latest progress fraction (0.0 to 1.0).
    pub fraction: f32,
    /// Latest human-readable status line (the same text a live viewer sees).
    pub message: String,
}

/// A relay agent as the proxy sees it: configured on this machine, and whether
/// it is currently connected (with the host and build it reported when it did).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RelayAgentInfo {
    /// The agent's name (as configured with `relay add-agent`).
    pub name: String,
    /// Whether a control connection from this agent is live right now.
    pub connected: bool,
    /// The host name the agent reported (only while connected).
    pub host: Option<String>,
    /// The agent's build string (only while connected).
    pub version: Option<String>,
    #[serde(default)]
    pub managed: bool,
    #[serde(default)]
    pub update_capable: bool,
    #[serde(default)]
    pub update_transfer_capable: bool,
    #[serde(default)]
    pub incompatible: bool,
    #[serde(default)]
    pub update_status: Option<String>,
}

/// A file inside a snapshot's archive.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileInfo {
    pub path: String,
    pub size: u64,
}

/// How an instance was found during discovery.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SqlDiscoverySource {
    /// Listed in the local registry (instance names hive).
    LocalRegistry,
    /// Found via the SQL Server Browser (UDP 1434).
    Browser,
    /// Found by a network host/subnet scan.
    NetworkScan,
    /// Found via an Active Directory SPN lookup.
    ActiveDirectory,
}

/// Which login types an instance accepts, from its `LoginMode`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SqlAuthMode {
    /// Windows authentication only.
    WindowsOnly,
    /// Mixed mode: Windows and SQL logins.
    Mixed,
    /// Not determined (e.g. a remote instance not yet probed).
    Unknown,
}

/// How to authenticate to a SQL Server instance for a connection.
///
/// `Integrated` carries no secret (the engine's service identity is used). The
/// others name a principal; any password is stored separately in the OS
/// credential store, never in this struct (mirrors [`Job`] secret handling).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SqlAuth {
    /// Windows integrated auth as the engine's service account.
    Integrated,
    /// Windows integrated auth as an explicit account.
    WindowsAccount { username: String },
    /// SQL Server authentication.
    SqlLogin { username: String },
    /// Azure AD / Entra token-based auth.
    AzureAd { username: String },
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SqlBackupMethod {
    #[default]
    #[serde(alias = "native")]
    Staging,
    Vdi,
}
fn is_false(value: &bool) -> bool {
    !*value
}
impl SqlBackupMethod {
    pub fn is_staging(&self) -> bool {
        matches!(self, Self::Staging)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct SqlRecoveryPolicy {
    pub retry_full_after_failure: bool,
    pub cleanup_after_full: bool,
    pub cleanup_retained: bool,
    pub cleanup_failed: bool,
    pub cleanup_cancelled: bool,
}
impl Default for SqlRecoveryPolicy {
    fn default() -> Self {
        Self {
            retry_full_after_failure: false,
            cleanup_after_full: false,
            cleanup_retained: true,
            cleanup_failed: true,
            cleanup_cancelled: true,
        }
    }
}

/// A saved SQL Server connection (managed in the SQL Servers tab). Any password
/// is stored separately under `sql:<id>` in the credential store; `Integrated`
/// auth needs none.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SqlConnection {
    #[serde(default, skip_serializing_if = "SqlBackupMethod::is_staging")]
    pub backup_method: SqlBackupMethod,
    #[serde(default, skip_serializing_if = "is_false")]
    pub fallback_to_staging: bool,
    #[serde(default)]
    pub recovery_policy: SqlRecoveryPolicy,
    /// None inherits the global SQL backup timeout; zero disables the bound.
    #[serde(default)]
    pub backup_timeout_seconds: Option<u32>,
    #[serde(default)]
    pub staging: Option<SqlStaging>,
    #[serde(default)]
    pub replicas: Vec<SqlReplica>,
    pub id: String,
    pub name: String,
    /// Connection target: "HOST" or "HOST\\INSTANCE".
    pub server: String,
    #[serde(default)]
    pub port: Option<u16>,
    pub auth: SqlAuth,
    /// Last check of the saved login found excessive backup privileges.
    #[serde(default, skip_serializing_if = "is_false")]
    pub credential_warning: bool,
    /// Explicitly accepted leaf certificate. None keeps normal PKI validation.
    #[serde(default)]
    pub trust_server_certificate: Option<SqlCertificateTrust>,
    /// Failover Cluster Instance: the instance runs on one node at a time. When
    /// set, a backup that cannot reach it locally is skipped (this node is not the
    /// active one) instead of failing.
    #[serde(default)]
    pub failover_cluster: bool,
    /// Reach this instance's VDI byte stream through the named relay agent on
    /// the SQL host (thin-agent mode: this machine is the proxy and carries the
    /// chunk/compress/encrypt work). `None` = the instance is local to this
    /// machine, use VDI directly. A supported relay can also carry the SQL
    /// session unless direct routing is selected.
    #[serde(default)]
    pub relay_agent: Option<String>,
    /// Prefer the direct route even when a relay is linked.
    #[serde(default, skip_serializing_if = "is_false")]
    pub relay_direct: bool,
    /// Try the direct route if relay startup fails, before SQL authentication.
    #[serde(default, skip_serializing_if = "is_false")]
    pub relay_fallback_direct: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SqlReplica {
    pub server: String,
    pub port: Option<u16>,
    #[serde(default)]
    pub relay_agent: Option<String>,
    #[serde(default)]
    pub trust_server_certificate: Option<SqlCertificateTrust>,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SqlStaging {
    pub sql_path: String,
    pub read_path: String,
    #[serde(default)]
    pub databases: Vec<String>,
    #[serde(default)]
    pub log_backups: bool,
    #[serde(default)]
    pub follow_primary: bool,
    #[serde(default)]
    pub writer_identities: Vec<String>,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RelayStagingChange {
    pub expected_directory: String,
    pub directory: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SqlTemporaryCredentials {
    pub auth: SqlAuth,
    #[serde(default)]
    pub password: Option<String>,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SqlProvisionPlan {
    pub connection: SqlConnection,
    #[serde(default)]
    pub repair_metadata: bool,
    /// Wizard applies to SQL Server in step two and saves the connection separately.
    #[serde(default, skip_serializing_if = "is_false")]
    pub wizard_setup: bool,
    /// Password for an existing dedicated SQL login, also used for missing replicas.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sql_password: Option<String>,
    pub login_name: String,
    #[serde(default)]
    pub windows_account: Option<String>,
    #[serde(default)]
    pub windows_password: Option<String>,
    #[serde(default)]
    pub windows_integrated: bool,
    pub databases: Vec<String>,
    pub log_backups: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub view_server_state: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SqlRelayRoute {
    pub relay_agent: String,
    #[serde(default)]
    pub fallback_direct: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SqlCertificateTrust {
    pub sha256: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CertificatePreview {
    pub server: String,
    pub port: u16,
    pub sha256: String,
    pub subject: String,
    pub issuer: String,
    pub not_before: String,
    pub not_after: String,
    pub dns_names: Vec<String>,
    pub pem: String,
}
pub type SqlCertificatePreview = CertificatePreview;

/// Guided PBS connection fields; contains no secret or repository syntax.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PbsSetup {
    pub host: String,
    pub port: u16,
    pub username: String,
    pub realm: String,
    pub token_name: String,
}

/// The detected deployment archetype of a SQL Server instance (probe result).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "topology", rename_all = "snake_case")]
pub enum SqlTopology {
    /// A single instance on local storage.
    Standalone,
    /// A Failover Cluster Instance; back up against the virtual name.
    FailoverClusterInstance {
        virtual_name: String,
        current_node: String,
    },
    /// An Always On Availability Group replica.
    AvailabilityGroup {
        group_name: String,
        /// "primary", "secondary", or "resolving".
        role: String,
        is_preferred_backup_replica: bool,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum UpdateSchedule {
    Daily {
        hour: u8,
        minute: u8,
    },
    Weekly {
        days: Vec<u8>,
        hour: u8,
        minute: u8,
    },
    Monthly {
        day: u8,
        hour: u8,
        minute: u8,
    },
    MonthlyWeekday {
        week: i8,
        weekday: u8,
        hour: u8,
        minute: u8,
    },
}
impl Default for UpdateSchedule {
    fn default() -> Self {
        Self::Daily { hour: 3, minute: 0 }
    }
}
pub const DEFAULT_UPDATE_REPOSITORY: &str = "sol1/pbsgui";
pub const EXPERIMENTAL_UPDATE_REPOSITORY: &str = "Cormier-Solutions-LLC/pbsgui";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct UpdateSettings {
    pub repository: String,
    pub enabled: bool,
    pub check_interval_minutes: u32,
    pub include_prereleases: bool,
    pub auto_download: bool,
    pub auto_install: bool,
    pub auto_install_when_idle: bool,
    pub update_relay_agents_asap: bool,
    pub schedule: UpdateSchedule,
    pub install_window_minutes: u32,
}
impl Default for UpdateSettings {
    fn default() -> Self {
        Self {
            repository: DEFAULT_UPDATE_REPOSITORY.into(),
            enabled: true,
            check_interval_minutes: 360,
            include_prereleases: true,
            auto_download: false,
            auto_install: false,
            auto_install_when_idle: false,
            update_relay_agents_asap: true,
            schedule: UpdateSchedule::default(),
            install_window_minutes: 120,
        }
    }
}

/// A database on a discovered instance (filled by the probe step).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SqlDatabase {
    pub name: String,
    /// "SIMPLE", "FULL", or "BULK_LOGGED".
    pub recovery_model: String,
    /// "ONLINE", "OFFLINE", "RESTORING", etc.
    pub state: String,
    /// Why the log is not truncating, if applicable (`log_reuse_wait_desc`).
    #[serde(default)]
    pub log_reuse_wait: Option<String>,
    /// Whether the database is in an Availability Group.
    #[serde(default)]
    pub in_availability_group: bool,
    /// Whether this replica is the preferred backup replica for the database.
    #[serde(default)]
    pub is_preferred_backup_replica: Option<bool>,
    /// A system database (master/model/msdb). Full backups only; restoring master
    /// is a special single-user procedure.
    #[serde(default)]
    pub system: bool,
}

/// The outcome of a single readiness check.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CheckStatus {
    Ok,
    Warn,
    Fail,
}

/// One readiness check for backing up an instance, with a fix hint on failure.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SqlCheck {
    pub name: String,
    pub status: CheckStatus,
    pub detail: String,
    /// How to fix it (shown when the check is not Ok).
    #[serde(default)]
    pub hint: Option<String>,
}

/// Details obtained by connecting to an instance (the probe step).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SqlProbe {
    /// `SERVERPROPERTY('ProductVersion')`.
    pub product_version: String,
    /// `SERVERPROPERTY('Edition')`.
    pub edition: String,
    pub topology: SqlTopology,
    pub databases: Vec<SqlDatabase>,
}

/// One discovered SQL Server instance.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SqlInstance {
    /// Connection target: "HOST" for the default instance or "HOST\\NAME".
    pub server: String,
    /// Instance name ("MSSQLSERVER" for the default instance).
    pub instance_name: String,
    /// The machine hosting the instance (virtual name for an FCI).
    pub host: String,
    /// TCP port, if known from the registry/Browser.
    #[serde(default)]
    pub port: Option<u16>,
    /// How the instance was found.
    pub source: SqlDiscoverySource,
    /// Service running state (local discovery only).
    #[serde(default)]
    pub running: Option<bool>,
    /// The service account the instance runs as, if known.
    #[serde(default)]
    pub service_account: Option<String>,
    /// Login types the instance accepts (from `LoginMode`).
    #[serde(default = "unknown_auth_mode")]
    pub auth_mode: SqlAuthMode,
    /// Whether the instance is flagged clustered (refined to FCI/AG by the probe).
    #[serde(default)]
    pub clustered: Option<bool>,
    /// Whether the TCP/IP protocol is enabled (from the registry). When this is
    /// `Some(false)`, a probe cannot connect until TCP/IP is enabled in SQL
    /// Server Configuration Manager and the service is restarted.
    #[serde(default)]
    pub tcp_enabled: Option<bool>,
    /// Connection result, present once the instance has been probed.
    #[serde(default)]
    pub probe: Option<SqlProbe>,
    /// If probing failed, why (so the UI can show "found but unreachable").
    #[serde(default)]
    pub probe_error: Option<String>,
}

fn unknown_auth_mode() -> SqlAuthMode {
    SqlAuthMode::Unknown
}

/// A message from the GUI to the engine.
// SaveJob carries a whole Job, so the enum's largest variant dominates its size.
/// Credentials for a network (UNC) restore destination. The engine runs as
/// LocalSystem and reaches the network as the computer account, so a share it
/// cannot access that way can be reached by supplying a user with rights. Used
/// only for the one restore; never persisted or written to disk.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DestCredentials {
    pub username: String,
    pub password: String,
}

impl std::fmt::Debug for DestCredentials {
    // Redact the password so it never lands in a debug log of a Request.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DestCredentials")
            .field("username", &self.username)
            .field("password", &"<redacted>")
            .finish()
    }
}

/// One-time Windows credentials are redacted by DestCredentials and never saved.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RemoteServiceTarget {
    /// Existing enrolled relay to upgrade using one-time Windows credentials.
    #[serde(default)]
    pub upgrade_agent: Option<String>,
    pub server: String,
    pub credentials: DestCredentials,
    pub kerberos: bool,
    pub port: u16,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RemoteServiceOptions {
    pub name: String,
    pub controller: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sql_host: Option<String>,
    pub install_directory: String,
    pub staging_directory: String,
    pub add_to_path: bool,
    pub writer_identities: Vec<String>,
}

/// Each relay keeps its own reviewed machine and installation identity.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RemoteServiceUpgrade {
    pub target: RemoteServiceTarget,
    pub options: RemoteServiceOptions,
    pub preview_token: String,
}

// These messages are sent once per connection, so the size is not a concern.
#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "request", rename_all = "snake_case")]
pub enum Request {
    GetUpdates,
    SaveUpdateSettings {
        settings: UpdateSettings,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        selected_release: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        compatibility_review: Option<String>,
    },
    ListUpdateReleases {
        repository: String,
        include_prereleases: bool,
    },
    CheckUpdates,
    DownloadUpdate,
    InstallUpdate,
    BackupConfiguration {
        password: String,
    },
    InspectConfigurationBackup {
        data: String,
        password: String,
    },
    RestoreConfiguration {
        data: String,
        password: String,
        confirmed: bool,
        #[serde(default)]
        resume_schedules: bool,
    },
    SaveConfigurationJob {
        job: Job,
        password: Option<String>,
    },
    SqlProvisionPreview {
        plan: SqlProvisionPlan,
        provision: SqlTemporaryCredentials,
    },
    SqlProvisionApply {
        plan: SqlProvisionPlan,
        provision: SqlTemporaryCredentials,
        preview_token: String,
        confirmed: bool,
    },
    ReconcileSqlPending {
        connection_id: String,
        operation: String,
        #[serde(default)]
        provision: Option<SqlTemporaryCredentials>,
        #[serde(default)]
        preview_token: Option<String>,
        #[serde(default)]
        confirmed: bool,
    },
    RepairSqlMetadata {
        connection_id: String,
        #[serde(default)]
        refresh_pending: bool,
        #[serde(default)]
        provision: Option<SqlTemporaryCredentials>,
        #[serde(default)]
        preview_token: Option<String>,
        #[serde(default)]
        confirmed: bool,
    },
    VerifySqlSetup {
        connection: SqlConnection,
        secret: Option<String>,
        databases: Vec<String>,
        log_backups: bool,
    },
    CheckSqlBackup {
        connection_id: String,
        databases: Vec<String>,
    },
    ListSqlPending,
    AuthStatus,
    AuthProvider,
    AuthEmailStart {
        username: String,
        reset_password: bool,
    },
    AuthEmailFinish {
        token: String,
        #[serde(default)]
        password: Option<String>,
    },
    AuthOpenIdStart {
        realm: String,
        redirect_url: String,
    },
    AuthOpenIdFinish {
        state: String,
        code: String,
        redirect_url: String,
    },
    AuthProxmox {
        username: String,
        password: String,
        #[serde(default)]
        challenge: Option<String>,
    },
    GetProxmoxAuth,
    PreviewProxmoxCertificate {
        endpoint: String,
    },
    TrustProxmoxCertificate {
        endpoint: String,
        sha256: String,
        confirmed: bool,
    },
    JoinProxmox {
        endpoint: String,
        sha256: String,
        password: String,
        #[serde(default)]
        challenge: Option<String>,
    },
    SetProxmoxAccess {
        username: String,
        role: crate::UserRole,
        enabled: bool,
    },
    SetProxmoxRole {
        username: String,
        role: crate::UserRole,
    },
    AuthUnlock {
        key: String,
    },
    AuthLogin {
        username: String,
        password: String,
    },
    AuthBootstrap {
        key: String,
        username: String,
        password: String,
    },
    Authenticated {
        token: String,
        #[serde(rename = "operation")]
        request: Box<Request>,
    },
    AuthWhoami,
    AuthLogout,
    ListUsers,
    SaveUser {
        username: String,
        role: crate::UserRole,
        enabled: bool,
        #[serde(default)]
        password: Option<String>,
        #[serde(default)]
        email: Option<String>,
    },
    DeleteUser {
        username: String,
    },
    ChangePassword {
        current: String,
        password: String,
    },
    /// Liveness check.
    Ping,
    /// List all saved jobs (without secrets).
    ListJobs,
    GetReports {
        days: u16,
        #[serde(default)]
        job_id: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        outcome: Option<String>,
    },
    GetStorageReport,
    GetComponentVersions,
    GetJobPauses,
    PauseJob {
        id: String,
    },
    ResumeJob {
        id: String,
    },
    GetLogging,
    SaveLogging {
        settings: serde_json::Value,
    },
    TestSyslog {
        settings: serde_json::Value,
    },
    CleanupLogs {
        #[serde(default)]
        job_id: Option<String>,
        #[serde(default)]
        purge_all: bool,
        #[serde(default)]
        confirmation: Option<String>,
    },
    ResetJobBackups {
        job_id: String,
        #[serde(default)]
        preview_token: Option<String>,
        #[serde(default)]
        confirmation: Option<String>,
    },
    GetJobHistory {
        job_id: String,
    },
    GetJobRunLog {
        job_id: String,
        #[serde(default)]
        run_id: Option<String>,
        #[serde(default)]
        after: u64,
    },
    /// Create or update a job (matched by id). Secrets live with the connections
    /// the job references, not the job.
    SaveJob {
        job: Job,
    },
    /// Delete a job.
    DeleteJob {
        id: String,
        #[serde(default)]
        confirmation: String,
        #[serde(default = "default_true")]
        remove_staged_data: bool,
    },
    /// Run a saved job now; the engine streams progress until it finishes.
    RunJob {
        id: String,
    },
    /// Cancel the in-flight run for a job, if one is running (best-effort): the
    /// PBS upload is dropped without finishing (so the partial snapshot is
    /// discarded) and a SQL VDI backup is aborted. A no-op if nothing is running.
    CancelJob {
        id: String,
    },
    CancelJobWithOptions {
        id: String,
        #[serde(default = "default_true")]
        retain_incomplete: bool,
        #[serde(default = "default_true")]
        keep_finished_staged: bool,
    },
    /// List the jobs with a run currently in progress in the engine (started
    /// manually or by the scheduler), each with its latest progress. Lets a
    /// freshly opened GUI show a backup that is still running in the background.
    ListRunning,
    ListTasks {
        #[serde(default)]
        query: crate::TaskQuery,
    },
    SqlRestoreWizard {
        context: crate::SqlRestoreContext,
        action: crate::SqlRestoreWizardAction,
    },
    RunSqlRestoreWizard {
        context: crate::SqlRestoreContext,
        preview_token: String,
    },
    /// List snapshots for a job's backup group, by date/time.
    BrowsePbsSnapshots {
        server_id: String,
    },
    BrowsePbsSnapshotFiles {
        snapshot: PbsSnapshotRef,
        #[serde(default)]
        recovery_key: Option<String>,
    },
    RestorePbsSnapshot {
        snapshot: PbsSnapshotRef,
        #[serde(default)]
        recovery_key: Option<String>,
        files: Option<Vec<String>>,
        destination: String,
        #[serde(default)]
        dest_credentials: Option<DestCredentials>,
    },
    ListStagingCleanup,
    DeleteStagingItem {
        operation: String,
        confirmation: String,
    },
    ListSnapshots {
        job_id: String,
    },
    /// List the files inside a snapshot's archive.
    ListFiles {
        job_id: String,
        backup_time: i64,
    },
    /// Restore a snapshot to `destination`. `files` is `None` for a full restore,
    /// or the selected paths for a partial restore. Streams progress.
    Restore {
        job_id: String,
        backup_time: i64,
        #[serde(default)]
        files: Option<Vec<String>>,
        destination: String,
        /// Credentials for a network (UNC) destination the service account cannot
        /// reach on its own. `None` for a local path.
        #[serde(default)]
        dest_credentials: Option<DestCredentials>,
    },
    /// Discover SQL Server instances. Local enumeration always runs; when
    /// `include_network` is set, the engine also probes the Browser, scans the
    /// given `targets` (hosts or subnets), and checks Active Directory.
    DiscoverSql {
        #[serde(default)]
        include_network: bool,
        #[serde(default)]
        targets: Vec<String>,
    },
    /// Connect to one instance and report its version, topology, and databases.
    /// `password` is required for SQL and explicit-Windows logins; `Integrated`
    /// uses the engine's service identity and needs none. When `password` is
    /// absent and `connection_id` names a saved connection, its stored password
    /// is used, so the GUI never has to hold it.
    PreviewSqlCertificate {
        #[serde(default)]
        relay_route: Option<SqlRelayRoute>,
        server: String,
        #[serde(default)]
        port: Option<u16>,
    },
    ProbeSql {
        server: String,
        #[serde(default)]
        port: Option<u16>,
        auth: SqlAuth,
        #[serde(default)]
        password: Option<String>,
        #[serde(default)]
        connection_id: Option<String>,
        #[serde(default)]
        trust_server_certificate: Option<SqlCertificateTrust>,
    },
    /// Run readiness checks against an instance (connectivity, login identity,
    /// and the sysadmin role VDI requires), returning a hint for each failure.
    /// `password` and `connection_id` work as for [`Request::ProbeSql`].
    CheckSql {
        #[serde(default)]
        relay_route: Option<SqlRelayRoute>,
        server: String,
        #[serde(default)]
        port: Option<u16>,
        auth: SqlAuth,
        #[serde(default)]
        password: Option<String>,
        #[serde(default)]
        connection_id: Option<String>,
        #[serde(default)]
        trust_server_certificate: Option<SqlCertificateTrust>,
    },
    /// List the PBS snapshots for one database of a SQL backup job, by date/time.
    ListSqlSnapshots {
        job_id: String,
        database: String,
    },
    /// Report the restore options for one database: the full restore points and,
    /// for a point-in-time job, the earliest/latest restorable instant.
    GetSqlRestoreWindow {
        job_id: String,
        database: String,
    },
    /// Restore a SQL database via VDI to `target_database` (the original name or a
    /// new one), at the given restore `point` (a full snapshot, or a moment in
    /// time replayed from a full plus its log chain). Streams progress.
    RestoreSql {
        #[serde(default)]
        restore_credentials: Option<SqlTemporaryCredentials>,
        job_id: String,
        database: String,
        target_database: String,
        point: SqlRestorePoint,
        /// Restore into a different SQL Server instance: the id of a saved SQL
        /// connection to use as the target. `None` restores into the job's own
        /// instance. A cross-instance restore relocates the files to the target's
        /// default data/log directories.
        #[serde(default)]
        target_connection_id: Option<String>,
    },
    /// Restore one or more SQL snapshots from PBS to native backup files in a
    /// folder, without touching SQL Server (the stored archive is the native
    /// backup stream). A `Full` point writes the single `.bak`; a `PointInTime`
    /// point writes the covering full `.bak` plus each `.trn` log up to the time,
    /// and a steps file describing the manual `RESTORE` replay. Streams progress.
    RestoreSqlToFile {
        job_id: String,
        database: String,
        point: SqlRestorePoint,
        /// Destination folder for the written files.
        destination: String,
        /// Credentials for a network (UNC) destination the service account cannot
        /// reach on its own. `None` for a local path.
        #[serde(default)]
        dest_credentials: Option<DestCredentials>,
    },

    /// List saved SQL Server connections (without secrets).
    ListSqlConnections,
    /// Create or update a SQL connection. `secret` (a password) is stored when
    /// present; `None` keeps any existing secret.
    SaveSqlConnection {
        connection: SqlConnection,
        #[serde(default)]
        secret: Option<String>,
    },
    /// Delete a SQL connection and its stored secret.
    DeleteSqlConnection {
        id: String,
    },

    /// List saved PBS servers (without secrets).
    ListPbsServers,
    /// Inspect TLS without transmitting credentials or HTTP.
    PreviewPbsCertificate {
        host: String,
        port: u16,
    },
    /// List destinations available to an API token after certificate acceptance.
    BrowsePbs {
        connection: PbsSetup,
        fingerprint: String,
        #[serde(default)]
        secret: Option<String>,
        #[serde(default)]
        server_id: Option<String>,
        #[serde(default)]
        datastore: Option<String>,
    },
    ParsePbsRepository {
        repository: String,
    },
    /// Create or update a PBS server. `secret` (the token secret) is stored when
    /// present; `None` keeps any existing secret.
    SavePbsServer {
        server: PbsServer,
        #[serde(default)]
        secret: Option<String>,
    },
    /// Delete a PBS server and its stored secret.
    DeletePbsServer {
        id: String,
    },
    /// Validate a PBS server: reachability, the pinned TLS fingerprint, that the
    /// token authenticates, and that it holds `Datastore.Backup` on the datastore
    /// (and namespace). `secret` is the typed token secret; `None` uses the stored
    /// one. Replies `Finished` with a pass/fail message.
    TestPbsServer {
        server: PbsServer,
        #[serde(default)]
        secret: Option<String>,
    },

    /// Generate a fresh random encryption key for a job and store it under
    /// `enc:<job_id>`. Replies with the key (for the user to copy to a password
    /// manager) and its fingerprint. Fails if a key already exists.
    GenerateEncryptionKey {
        job_id: String,
    },
    /// Import an existing base64 encryption key for a job (to reuse one key
    /// across jobs or machines), storing it under `enc:<job_id>`. Replies with
    /// the key and fingerprint.
    ImportEncryptionKey {
        job_id: String,
        key: String,
    },
    /// Reveal a job's stored encryption key (to copy it again), or report that
    /// none is stored.
    GetEncryptionKey {
        job_id: String,
    },
    /// Delete a job's stored encryption key.
    ClearEncryptionKey {
        job_id: String,
    },

    /// Get the global notification settings (without secrets; flags report which
    /// secrets are stored).
    GetIntegrations,
    SaveIntegration {
        integration: serde_json::Value,
        secret: Option<String>,
    },
    SetIntegrationEnabled {
        id: String,
        enabled: bool,
    },
    DiscoverIntegration {
        integration: serde_json::Value,
        secret: Option<String>,
    },
    TestIntegration {
        integration: serde_json::Value,
        secret: Option<String>,
        channel: String,
        confirmed: bool,
    },
    GetNotifications,
    /// Save the global notification settings. `smtp_password` / `webhook_url` are
    /// stored when present; `None` keeps the existing secret.
    SaveNotifications {
        settings: NotificationSettings,
        #[serde(default)]
        smtp_password: Option<String>,
        #[serde(default)]
        webhook_url: Option<String>,
    },
    /// Send a test notification through one channel, using the saved settings and
    /// secrets, and report the outcome.
    TestNotification {
        channel: NotifyChannel,
    },

    /// Get the Prometheus metrics exporter settings.
    GetMetrics,
    GetTlsSettings,
    GetProxySettings,
    GetEngineControl,
    WebHostSettings {
        action: WebHostAction,
        #[serde(default)]
        data: serde_json::Value,
    },
    GetCliComponent,
    PrepareCliComponent,
    InstallCliComponent,
    DownloadAndInstallUpdate,
    GetConfigurationSchedule,
    SaveConfigurationSchedule {
        job: Job,
        password: Option<String>,
        keep_last: u32,
        retention_days: u32,
    },
    RestartEngine {
        confirmed: bool,
    },
    GetSqlBackupSettings,
    SaveSqlBackupSettings {
        backup_timeout_seconds: u32,
    },
    SaveTlsSettings {
        ignore_certificate_errors: bool,
    },
    SaveProxySettings {
        proxy_url: Option<String>,
        #[serde(default)]
        bypass: String,
    },
    /// Save the metrics settings and (re)start or stop the exporter accordingly.
    SaveMetrics {
        settings: MetricsSettings,
    },

    /// List the relay agents configured on this machine (the proxy role) and
    /// whether each is currently connected. Empty when this install is not a
    /// relay proxy.
    ListRelayAgents,
    GetBackupServiceSetup,
    UpdateRelayAgent {
        name: String,
    },
    PreviewRemoteService {
        target: RemoteServiceTarget,
        options: Option<RemoteServiceOptions>,
        previous_preview: Option<String>,
    },
    InstallRemoteService {
        target: RemoteServiceTarget,
        options: RemoteServiceOptions,
        preview_token: String,
        confirmed: bool,
    },
    GetRemoteServiceInstall {
        id: String,
    },
    InstallRemoteServiceUpgrades {
        upgrades: Vec<RemoteServiceUpgrade>,
        confirmed: bool,
    },
    EnrollBackupService {
        name: String,
        controller: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        sql_host: Option<String>,
        confirmed: bool,
    },
    RemoveBackupService {
        name: String,
    },
    GetBackupServiceConfig {
        name: String,
    },
    ConfigureBackupService {
        name: String,
        writer_identities: Vec<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        staging: Option<RelayStagingChange>,
    },
}

/// A message from the engine to the GUI.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "reply", rename_all = "snake_case")]
pub enum Reply {
    ConfigurationBackup {
        view: serde_json::Value,
    },
    SqlProvisionPreview {
        view: serde_json::Value,
    },
    SqlProvisioned {
        connection: SqlConnection,
        message: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        runtime_secret: Option<String>,
    },
    PbsSnapshots {
        view: serde_json::Value,
    },
    StagingCleanup {
        view: serde_json::Value,
    },
    SqlSetupVerification {
        view: serde_json::Value,
    },
    SqlPending {
        operations: Vec<serde_json::Value>,
    },
    AuthStatus {
        initialized: bool,
    },
    ProxmoxAuth {
        view: serde_json::Value,
    },
    AuthSession {
        token: String,
        user: crate::LocalUser,
        expires_unix: u64,
    },
    AuthUser {
        user: crate::LocalUser,
    },
    Users {
        users: Vec<crate::LocalUser>,
    },
    /// Reply to [`Request::Ping`].
    Pong,
    /// Reply to [`Request::ListJobs`].
    Jobs {
        jobs: Vec<Job>,
    },
    /// Reply to [`Request::SaveJob`].
    Saved {
        id: String,
    },
    /// Reply to [`Request::DeleteJob`].
    Deleted,
    /// Reply to [`Request::ListSnapshots`].
    Snapshots {
        snapshots: Vec<SnapshotInfo>,
    },
    /// Reply to [`Request::ListFiles`].
    Files {
        files: Vec<FileInfo>,
    },
    /// Reply to [`Request::DiscoverSql`].
    SqlInstances {
        instances: Vec<SqlInstance>,
    },
    /// Reply to [`Request::ProbeSql`].
    SqlProbe {
        probe: SqlProbe,
    },
    SqlCertificatePreview {
        certificate: SqlCertificatePreview,
    },
    /// Reply to [`Request::CheckSql`].
    SqlChecks {
        checks: Vec<SqlCheck>,
    },
    /// Reply to [`Request::GetSqlRestoreWindow`].
    SqlRestoreWindow {
        window: SqlRestoreWindow,
    },
    /// Reply to [`Request::ListSqlConnections`].
    SqlConnections {
        connections: Vec<SqlConnection>,
    },
    /// Reply to [`Request::ListPbsServers`].
    PbsServers {
        servers: Vec<PbsServer>,
    },
    PbsCertificatePreview {
        certificate: CertificatePreview,
    },
    PbsBrowse {
        datastores: Vec<String>,
        namespaces: Vec<String>,
        selected_datastore: Option<String>,
        warnings: Vec<String>,
    },
    PbsRepositoryParts {
        connection: PbsSetup,
        datastore: String,
        namespace: Option<String>,
    },
    /// Reply to the encryption-key requests. `info` is `None` when the job has
    /// no stored key (a `GetEncryptionKey` miss, or after `ClearEncryptionKey`).
    EncryptionKey {
        info: Option<EncryptionKeyInfo>,
    },
    /// Reply to [`Request::GetNotifications`]. The flags report whether each
    /// secret is stored, so the UI can show "set" without revealing it.
    Integrations {
        view: serde_json::Value,
    },
    Notifications {
        settings: NotificationSettings,
        has_smtp_password: bool,
        has_webhook_url: bool,
    },
    /// Reply to [`Request::GetMetrics`] / [`Request::SaveMetrics`].
    Metrics {
        settings: MetricsSettings,
    },
    TlsSettings {
        ignore_certificate_errors: bool,
    },
    ProxySettings {
        proxy_url: Option<String>,
        bypass: String,
    },
    EngineControl {
        view: serde_json::Value,
    },
    WebHostSettings {
        view: serde_json::Value,
    },
    JobHistory {
        runs: Vec<JobRunRecord>,
    },
    JobRunLog {
        view: serde_json::Value,
    },
    JobReset {
        view: serde_json::Value,
    },
    Logging {
        view: serde_json::Value,
    },
    TaskView {
        view: serde_json::Value,
    },
    SqlRestoreWizardView {
        view: serde_json::Value,
    },
    JobPauses {
        view: serde_json::Value,
    },
    ComponentVersions {
        view: serde_json::Value,
    },
    Reports {
        view: serde_json::Value,
    },
    SqlBackupSettings {
        backup_timeout_seconds: u32,
    },
    Updates {
        view: serde_json::Value,
    },
    /// Reply to [`Request::ListRelayAgents`].
    RelayAgents {
        agents: Vec<RelayAgentInfo>,
    },
    BackupServiceManagement {
        view: serde_json::Value,
    },
    /// Reply to [`Request::ListRunning`].
    Running {
        jobs: Vec<RunningJob>,
    },
    /// A job run was accepted; progress follows.
    Accepted {
        job_id: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        run_id: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        started: Option<i64>,
    },
    /// Progress update (0.0 to 1.0) with a status line.
    Heartbeat {
        fraction: f32,
        message: String,
    },
    Progress {
        fraction: f32,
        message: String,
    },
    /// A line of log output.
    Log {
        line: String,
    },
    /// Terminal: a job run finished.
    Finished {
        success: bool,
        message: String,
    },
    /// Terminal: the request failed.
    Error {
        message: String,
    },
}

impl Reply {
    /// Whether this reply ends the stream.
    pub fn is_terminal(&self) -> bool {
        matches!(
            self,
            Reply::SqlProvisionPreview { .. }
                | Reply::TlsSettings { .. }
                | Reply::ProxySettings { .. }
                | Reply::EngineControl { .. }
                | Reply::WebHostSettings { .. }
                | Reply::JobHistory { .. }
                | Reply::JobRunLog { .. }
                | Reply::JobReset { .. }
                | Reply::Logging { .. }
                | Reply::TaskView { .. }
                | Reply::SqlRestoreWizardView { .. }
                | Reply::JobPauses { .. }
                | Reply::ComponentVersions { .. }
                | Reply::Reports { .. }
                | Reply::SqlBackupSettings { .. }
                | Reply::Updates { .. }
                | Reply::SqlProvisioned { .. }
                | Reply::SqlSetupVerification { .. }
                | Reply::PbsSnapshots { .. }
                | Reply::StagingCleanup { .. }
                | Reply::SqlPending { .. }
                | Reply::AuthStatus { .. }
                | Reply::ProxmoxAuth { .. }
                | Reply::ConfigurationBackup { .. }
                | Reply::AuthSession { .. }
                | Reply::AuthUser { .. }
                | Reply::Users { .. }
                | Reply::Pong
                | Reply::Jobs { .. }
                | Reply::Saved { .. }
                | Reply::Deleted
                | Reply::Snapshots { .. }
                | Reply::Files { .. }
                | Reply::SqlInstances { .. }
                | Reply::SqlProbe { .. }
                | Reply::SqlCertificatePreview { .. }
                | Reply::SqlChecks { .. }
                | Reply::SqlRestoreWindow { .. }
                | Reply::SqlConnections { .. }
                | Reply::PbsServers { .. }
                | Reply::PbsCertificatePreview { .. }
                | Reply::PbsBrowse { .. }
                | Reply::PbsRepositoryParts { .. }
                | Reply::EncryptionKey { .. }
                | Reply::Integrations { .. }
                | Reply::Notifications { .. }
                | Reply::Metrics { .. }
                | Reply::RelayAgents { .. }
                | Reply::BackupServiceManagement { .. }
                | Reply::Running { .. }
                | Reply::Finished { .. }
                | Reply::Error { .. }
        )
    }
}

#[cfg(test)]
mod tests {
    use super::Schedule;

    /// The GUI builds these objects by hand, so pin the wire format.
    #[test]
    fn timed_schedules_match_the_gui_json() {
        let weekly: Schedule =
            serde_json::from_str(r#"{"kind":"weekly","days":[1,2,3,4,5],"hour":22,"minute":0}"#)
                .unwrap();
        assert_eq!(
            weekly,
            Schedule::Weekly {
                days: vec![1, 2, 3, 4, 5],
                hour: 22,
                minute: 0
            }
        );
        let monthly: Schedule =
            serde_json::from_str(r#"{"kind":"monthly","day":31,"hour":2,"minute":0}"#).unwrap();
        assert_eq!(
            monthly,
            Schedule::Monthly {
                day: 31,
                hour: 2,
                minute: 0
            }
        );
    }
}
