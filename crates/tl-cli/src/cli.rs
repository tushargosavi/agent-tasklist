use clap::{Args, Parser, Subcommand};
use tl_core::{IssueState, IssueType, TokenScope};

#[derive(Debug, Parser)]
#[command(
    name = "tl",
    version,
    about = "Tasklist CLI for AI-assisted development",
    propagate_version = true
)]
pub struct Cli {
    /// Server base URL (overrides TL_SERVER_URL and config)
    #[arg(long, global = true, env = "TL_SERVER_URL")]
    pub server: Option<String>,

    /// API Bearer token (overrides TL_API_TOKEN and config)
    #[arg(long, global = true, env = "TL_API_TOKEN")]
    pub token: Option<String>,

    /// Target project slug (overrides TL_PROJECT and .tl.toml)
    #[arg(short = 'P', long, global = true, env = "TL_PROJECT")]
    pub project: Option<String>,

    /// Default author / agent identity (overrides TL_AUTHOR and config)
    #[arg(long, global = true, env = "TL_AUTHOR")]
    pub author: Option<String>,

    /// Emit machine-readable JSON output
    #[arg(long, global = true)]
    pub json: bool,

    #[command(subcommand)]
    pub command: Commands,
}

#[derive(Debug, Subcommand)]
pub enum Commands {
    /// Create a project on the server and write .tl.toml in the current directory
    Init {
        /// Project slug (lowercase alphanumeric, '-' or '_')
        slug: String,
        /// Display name (defaults to slug)
        #[arg(long)]
        name: Option<String>,
        /// Issue ID prefix (e.g. 'tl' -> tl-1)
        #[arg(long)]
        prefix: Option<String>,
        /// Project description
        #[arg(short = 'd', long)]
        desc: Option<String>,
    },

    /// Manage projects
    Project {
        #[command(subcommand)]
        action: ProjectAction,
    },

    /// Create a new issue
    #[command(aliases = ["new", "add"])]
    Create(CreateArgs),

    /// Show full details of an issue (relations, logs, commits)
    Show { id: String },

    /// List issues in the project
    #[command(alias = "ls")]
    List(ListArgs),

    /// Show next actionable, unblocked, unassigned issues sorted by priority
    Ready(ReadyArgs),

    /// Atomically claim an issue and move it to 'processing'
    Claim {
        id: String,
        /// Assignee identity (defaults to configured author / $USER)
        #[arg(long = "as")]
        assignee: Option<String>,
        /// Optional claim lease TTL in seconds (auto-unclaims if expired)
        #[arg(long)]
        ttl: Option<u64>,
    },

    /// Extend an active claim lease on an issue
    Heartbeat {
        id: String,
        /// Assignee identity (defaults to configured author / $USER)
        #[arg(long = "as")]
        assignee: Option<String>,
        /// Lease extension duration in seconds (default: 600)
        #[arg(long)]
        ttl: Option<u64>,
    },

    /// Release claim on an issue and move back to 'open'
    #[command(aliases = ["release", "remove-claim"])]
    Unclaim {
        id: String,
        /// Keep current state instead of moving back to 'open'
        #[arg(long)]
        keep_state: bool,
    },

    /// Change an issue's state (open | processing | review | blocked | deferred | done | closed | cancelled)
    State { id: String, state: IssueState },

    /// Mark an issue as 'deferred'
    Defer { id: String },

    /// Mark an issue as 'cancelled'
    Cancel { id: String },

    /// Mark an issue as 'done'
    Done { id: String },

    /// Mark an issue as 'closed'
    Close { id: String },

    /// Reopen an issue (sets state to 'open')
    Reopen { id: String },

    /// Update fields on an existing issue
    #[command(alias = "edit")]
    Update(UpdateArgs),

    /// Delete an issue
    #[command(alias = "rm")]
    Delete { id: String },

    /// Add a relation from an issue to another issue
    Link(LinkArgs),

    /// Remove a relation from an issue
    Unlink(LinkArgs),

    /// Append a session log entry to an issue
    Log { id: String, message: String },

    /// Link a git commit (auto-detects current HEAD & branch if omitted)
    Commit {
        id: String,
        /// Commit SHA (defaults to current git HEAD)
        sha: Option<String>,
        /// Branch name (defaults to current git branch)
        #[arg(short = 'b', long)]
        branch: Option<String>,
        /// Commit message (defaults to git commit subject)
        #[arg(short = 'm', long)]
        message: Option<String>,
    },

    /// Record an agent session run (machine name, session ID, and optional summary)
    Session(SessionArgs),

    /// Attach or clear a pull request on an issue
    Pr(PrArgs),

    /// Manage custom key=value metadata on an issue
    Meta {
        #[command(subcommand)]
        action: MetaAction,
    },

    /// Manage file attachments on an issue (upload, list, download, delete)
    #[command(alias = "attachment")]
    Attach {
        #[command(subcommand)]
        action: AttachAction,
    },

    /// Show epic/parent hierarchy and dependency tree for the project or an issue
    Tree {
        /// Optional root issue ID (shows whole project tree if omitted)
        id: Option<String>,
    },

    /// Stream live issue events from the server via SSE
    Watch {
        /// Stream events across all projects instead of only the active project
        #[arg(long)]
        all_projects: bool,
    },

    /// Manage scoped API tokens (requires admin token)
    Token {
        #[command(subcommand)]
        action: TokenAction,
    },

    /// Manage outbound webhooks
    Webhook {
        #[command(subcommand)]
        action: WebhookAction,
    },

    /// Export project issues (JSON or Markdown)
    Export {
        /// Output format: json (default) or markdown (md)
        #[arg(short = 'f', long, default_value = "json")]
        format: String,
        /// Write output to a file instead of stdout
        #[arg(short = 'o', long)]
        output: Option<std::path::PathBuf>,
    },

    /// Import issues into the active project from a JSON, Markdown, or br-beads JSONL file
    Import {
        /// Path to JSON, Markdown, or br-beads JSONL file
        file: std::path::PathBuf,
        /// Input format: json, markdown (md), or br-beads (beads, br, jsonl) — auto-detected from extension if omitted
        #[arg(short = 'f', long)]
        format: Option<String>,
    },

    /// Launch an interactive terminal UI (TUI) dashboard for browsing issues
    Tui,

    /// Print a ready-to-paste AGENTS.md snippet for AI agents using `tl`
    #[command(aliases = ["agents", "agent-prompt", "onboard"])]
    Prompt,

    /// Configure global defaults (~/.config/tl/config.toml)
    Config {
        #[command(subcommand)]
        action: ConfigAction,
    },
}

#[derive(Debug, Subcommand)]
pub enum ProjectAction {
    /// List all projects
    #[command(alias = "ls")]
    List,
    /// Create a project without modifying .tl.toml
    Create {
        slug: String,
        #[arg(long)]
        name: Option<String>,
        #[arg(long)]
        prefix: Option<String>,
        #[arg(short = 'd', long)]
        desc: Option<String>,
    },
    /// Set active project in .tl.toml in the current directory
    Use { slug: String },
    /// Delete a project and all its issues
    Delete { slug: String },
}

#[derive(Debug, Subcommand)]
pub enum ConfigAction {
    /// Show resolved configuration
    Show,
    /// Set global server URL, token, or author
    Set {
        #[arg(long)]
        server: Option<String>,
        #[arg(long)]
        token: Option<String>,
        #[arg(long)]
        author: Option<String>,
    },
}

#[derive(Debug, Args)]
pub struct CreateArgs {
    /// Issue title
    pub title: String,

    /// Optional explicit issue ID (auto-generated if omitted)
    #[arg(long)]
    pub id: Option<String>,

    /// Issue type (task, bug, feature, epic, chore, docs, question, or custom)
    #[arg(short = 't', long = "type")]
    pub issue_type: Option<IssueType>,

    /// Priority (0 = Critical .. 5 = Backlog, default 2)
    #[arg(short = 'p', long)]
    pub priority: Option<u8>,

    /// Initial state (default: open)
    #[arg(short = 's', long)]
    pub state: Option<IssueState>,

    /// Detailed description
    #[arg(short = 'd', long)]
    pub desc: Option<String>,

    /// Assignee
    #[arg(short = 'a', long)]
    pub assignee: Option<String>,

    /// Creator identity (defaults to configured author)
    #[arg(long = "created-by")]
    pub created_by: Option<String>,

    /// External reference URL or identifier (e.g. upstream PR or ticket)
    #[arg(long = "external-ref")]
    pub external_ref: Option<String>,

    /// Source repository name
    #[arg(long = "source-repo")]
    pub source_repo: Option<String>,

    /// Session ID that discovered/created this issue (or set TL_SESSION_ID)
    #[arg(long = "discovered-from-session", env = "TL_SESSION_ID")]
    pub discovered_from_session: Option<String>,

    /// Pull request ID (e.g. '42' or '#42')
    #[arg(long = "pr")]
    pub pr_id: Option<String>,

    /// Pull request URL
    #[arg(long = "pr-url")]
    pub pr_url: Option<String>,

    /// Tags (repeatable)
    #[arg(long = "tag")]
    pub tags: Vec<String>,

    /// Custom metadata key=value pairs (repeatable)
    #[arg(long = "meta")]
    pub meta: Vec<String>,

    /// Parent issue ID
    #[arg(long)]
    pub parent: Option<String>,

    /// Blocker issue IDs (repeatable)
    #[arg(long = "blocked-by")]
    pub blocked_by: Vec<String>,

    /// Issue IDs this issue was discovered from (repeatable)
    #[arg(long = "discovered-from")]
    pub discovered_from: Vec<String>,
}

#[derive(Debug, Args)]
pub struct ListArgs {
    /// Filter by state
    #[arg(short = 's', long)]
    pub state: Option<IssueState>,

    /// Include done, closed, and cancelled issues
    #[arg(long)]
    pub all: bool,

    /// Filter by issue type
    #[arg(short = 't', long = "type")]
    pub issue_type: Option<IssueType>,

    /// Filter by exact priority or range (e.g. '1' or '0..2')
    #[arg(short = 'p', long)]
    pub priority: Option<String>,

    /// Filter by assignee
    #[arg(short = 'a', long)]
    pub assignee: Option<String>,

    /// Show only issues assigned to the configured author
    #[arg(long)]
    pub mine: bool,

    /// Show only unassigned issues
    #[arg(long)]
    pub unassigned: bool,

    /// Filter by creator
    #[arg(long = "created-by")]
    pub created_by: Option<String>,

    /// Filter by source repository
    #[arg(long = "source-repo")]
    pub source_repo: Option<String>,

    /// Filter by session ID that discovered/created the issue
    #[arg(long = "discovered-from-session")]
    pub discovered_from_session: Option<String>,

    /// Filter by tag
    #[arg(long)]
    pub tag: Option<String>,

    /// Filter by PR ID
    #[arg(long = "pr")]
    pub pr_id: Option<String>,

    /// Filter by session ID
    #[arg(long = "session")]
    pub session_id: Option<String>,

    /// Filter by machine name
    #[arg(long = "machine")]
    pub machine_name: Option<String>,

    /// Filter by custom metadata (`key=value` or `key`, repeatable)
    #[arg(long = "meta")]
    pub meta: Vec<String>,

    /// Substring search in title and description
    #[arg(short = 'q', long)]
    pub query: Option<String>,

    /// Maximum number of results
    #[arg(short = 'n', long)]
    pub limit: Option<u32>,
}

#[derive(Debug, Args)]
pub struct ReadyArgs {
    /// Maximum number of ready issues to show
    #[arg(short = 'n', long, default_value_t = 5)]
    pub limit: u32,

    /// Filter by issue type
    #[arg(short = 't', long = "type")]
    pub issue_type: Option<IssueType>,

    /// Filter by tag
    #[arg(long)]
    pub tag: Option<String>,

    /// Filter by custom metadata (`key=value` or `key`, repeatable)
    #[arg(long = "meta")]
    pub meta: Vec<String>,
}

#[derive(Debug, Args)]
pub struct UpdateArgs {
    pub id: String,

    #[arg(long)]
    pub title: Option<String>,

    #[arg(short = 'd', long)]
    pub desc: Option<String>,

    #[arg(short = 't', long = "type")]
    pub issue_type: Option<IssueType>,

    #[arg(short = 's', long)]
    pub state: Option<IssueState>,

    #[arg(short = 'p', long)]
    pub priority: Option<u8>,

    #[arg(short = 'a', long)]
    pub assignee: Option<String>,

    /// Clear the assignee
    #[arg(long)]
    pub clear_assignee: bool,

    /// Set creator identity
    #[arg(long = "created-by")]
    pub created_by: Option<String>,

    /// Set external reference URL or identifier
    #[arg(long = "external-ref")]
    pub external_ref: Option<String>,

    /// Set source repository name
    #[arg(long = "source-repo")]
    pub source_repo: Option<String>,

    /// Set session ID that discovered/created this issue
    #[arg(long = "discovered-from-session")]
    pub discovered_from_session: Option<String>,

    /// Set PR ID
    #[arg(long = "pr")]
    pub pr_id: Option<String>,

    /// Set PR URL
    #[arg(long = "pr-url")]
    pub pr_url: Option<String>,

    /// Clear PR ID and PR URL
    #[arg(long)]
    pub clear_pr: bool,

    /// Add tag(s)
    #[arg(long = "add-tag")]
    pub add_tags: Vec<String>,

    /// Remove tag(s)
    #[arg(long = "rm-tag")]
    pub remove_tags: Vec<String>,

    /// Set custom metadata key=value pair(s) (repeatable)
    #[arg(long = "set-meta")]
    pub set_meta: Vec<String>,

    /// Remove custom metadata key(s) (repeatable)
    #[arg(long = "rm-meta")]
    pub remove_meta: Vec<String>,
}

#[derive(Debug, Args)]
pub struct LinkArgs {
    pub id: String,

    #[arg(long)]
    pub parent: Option<String>,

    #[arg(long = "blocked-by")]
    pub blocked_by: Option<String>,

    #[arg(long = "relates")]
    pub relates_to: Option<String>,

    #[arg(long)]
    pub duplicates: Option<String>,

    #[arg(long = "discovered-from")]
    pub discovered_from: Option<String>,
}

#[derive(Debug, Args)]
pub struct SessionArgs {
    /// Issue ID
    pub id: String,

    /// Session identifier (or set TL_SESSION_ID)
    #[arg(long = "session-id", env = "TL_SESSION_ID")]
    pub session_id: String,

    /// Machine hostname (auto-detected if omitted)
    #[arg(long = "machine", env = "TL_MACHINE")]
    pub machine: Option<String>,

    /// Session summary text
    #[arg(short = 'm', long = "summary")]
    pub summary: Option<String>,

    /// Read session summary from a file
    #[arg(long = "summary-file")]
    pub summary_file: Option<std::path::PathBuf>,
}

#[derive(Debug, Args)]
pub struct PrArgs {
    /// Issue ID
    pub id: String,

    /// PR identifier (e.g. '42' or '#42')
    pub pr_id: Option<String>,

    /// Pull request URL
    #[arg(long)]
    pub url: Option<String>,

    /// Clear PR ID and URL from the issue
    #[arg(long)]
    pub clear: bool,
}

#[derive(Debug, Subcommand)]
pub enum MetaAction {
    /// Set one or more key=value metadata pairs on an issue
    Set {
        /// Issue ID
        id: String,
        /// One or more key=value pairs
        #[arg(required = true)]
        pairs: Vec<String>,
    },
    /// Remove one or more metadata keys from an issue
    #[command(alias = "delete")]
    Rm {
        /// Issue ID
        id: String,
        /// One or more metadata keys to remove
        #[arg(required = true)]
        keys: Vec<String>,
    },
    /// List metadata key=value pairs on an issue
    #[command(alias = "ls")]
    List {
        /// Issue ID
        id: String,
    },
}

#[derive(Debug, Subcommand)]
pub enum AttachAction {
    /// Upload one or more files and attach them to an issue
    #[command(aliases = ["upload", "put"])]
    Add {
        /// Issue ID
        id: String,
        /// One or more local file paths to attach
        #[arg(required = true)]
        files: Vec<std::path::PathBuf>,
        /// Optional override filename (only valid when uploading a single file)
        #[arg(long)]
        name: Option<String>,
    },
    /// List file attachments on an issue
    #[command(alias = "ls")]
    List {
        /// Issue ID
        id: String,
    },
    /// Download an attachment from an issue
    #[command(alias = "get")]
    Download {
        /// Issue ID
        id: String,
        /// Attachment ID
        attachment_id: String,
        /// Output file path (defaults to the attachment's filename in current directory)
        #[arg(short = 'o', long)]
        output: Option<std::path::PathBuf>,
    },
    /// Delete an attachment from an issue
    #[command(alias = "rm")]
    Delete {
        /// Issue ID
        id: String,
        /// Attachment ID
        attachment_id: String,
    },
}

#[derive(Debug, Subcommand)]
pub enum TokenAction {
    /// Create a new scoped API token (plaintext shown once)
    Create {
        /// Unique token name
        name: String,
        /// Scope: read, write (default), or admin
        #[arg(long, default_value = "write")]
        scope: TokenScope,
        /// Optional agent identity associated with this token
        #[arg(long)]
        agent: Option<String>,
    },
    /// List all API tokens
    #[command(alias = "ls")]
    List,
    /// Revoke an API token by ID or name
    #[command(aliases = ["rm", "delete"])]
    Revoke {
        /// Token ID or name
        id: String,
    },
}

#[derive(Debug, Subcommand)]
pub enum WebhookAction {
    /// Register a new outbound webhook URL
    #[command(alias = "create")]
    Add {
        /// Target HTTP/HTTPS URL
        url: String,
        /// Event types to subscribe to (repeatable; defaults to '*' for all)
        #[arg(long = "event")]
        events: Vec<String>,
        /// Optional shared secret sent in X-Tasklist-Secret header
        #[arg(long)]
        secret: Option<String>,
    },
    /// List registered outbound webhooks
    #[command(alias = "ls")]
    List,
    /// Remove an outbound webhook by ID
    #[command(alias = "delete")]
    Rm {
        /// Webhook ID
        id: String,
    },
}
