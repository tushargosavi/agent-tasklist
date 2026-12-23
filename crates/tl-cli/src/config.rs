use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

pub const LOCAL_CONFIG_FILE: &str = ".tl.toml";
pub const DEFAULT_SERVER_URL: &str = "http://127.0.0.1:8080";

#[derive(Debug, Default, Clone, Serialize, Deserialize)]
pub struct LocalConfig {
    pub project: Option<String>,
    pub server: Option<String>,
}

#[derive(Debug, Default, Clone, Serialize, Deserialize)]
pub struct GlobalConfig {
    pub server: Option<String>,
    pub token: Option<String>,
    pub author: Option<String>,
    pub project: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ResolvedConfig {
    pub server: String,
    pub token: Option<String>,
    pub project: Option<String>,
    pub author: String,
    pub local_config_path: Option<PathBuf>,
    pub global_config_path: Option<PathBuf>,
}

pub fn global_config_path() -> Option<PathBuf> {
    dirs::config_dir().map(|d| d.join("tl").join("config.toml"))
}

pub fn find_local_config(start_dir: &Path) -> Option<PathBuf> {
    let mut cur = Some(start_dir);
    while let Some(dir) = cur {
        let candidate = dir.join(LOCAL_CONFIG_FILE);
        if candidate.is_file() {
            return Some(candidate);
        }
        cur = dir.parent();
    }
    None
}

pub fn load_global_config() -> Result<(GlobalConfig, Option<PathBuf>)> {
    let Some(path) = global_config_path() else {
        return Ok((GlobalConfig::default(), None));
    };
    if !path.is_file() {
        return Ok((GlobalConfig::default(), Some(path)));
    }
    let text = std::fs::read_to_string(&path)
        .with_context(|| format!("failed to read {}", path.display()))?;
    let cfg: GlobalConfig = toml::from_str(&text)
        .with_context(|| format!("failed to parse {}", path.display()))?;
    Ok((cfg, Some(path)))
}

pub fn save_global_config(cfg: &GlobalConfig) -> Result<PathBuf> {
    let path = global_config_path().context("could not determine config directory")?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .with_context(|| format!("failed to create {}", parent.display()))?;
    }
    let text = toml::to_string_pretty(cfg)?;
    std::fs::write(&path, text).with_context(|| format!("failed to write {}", path.display()))?;
    Ok(path)
}

pub fn write_local_config(dir: &Path, cfg: &LocalConfig) -> Result<PathBuf> {
    let path = dir.join(LOCAL_CONFIG_FILE);
    let text = toml::to_string_pretty(cfg)?;
    std::fs::write(&path, text).with_context(|| format!("failed to write {}", path.display()))?;
    Ok(path)
}

pub fn resolve_config(
    cli_server: Option<String>,
    cli_token: Option<String>,
    cli_project: Option<String>,
    cli_author: Option<String>,
) -> Result<ResolvedConfig> {
    let cwd = std::env::current_dir().context("failed to determine current directory")?;
    let local_path = find_local_config(&cwd);
    let local_cfg = if let Some(ref p) = local_path {
        let text = std::fs::read_to_string(p)
            .with_context(|| format!("failed to read {}", p.display()))?;
        toml::from_str::<LocalConfig>(&text)
            .with_context(|| format!("failed to parse {}", p.display()))?
    } else {
        LocalConfig::default()
    };

    let (global_cfg, global_path) = load_global_config()?;

    let server = cli_server
        .or(local_cfg.server)
        .or(global_cfg.server)
        .unwrap_or_else(|| DEFAULT_SERVER_URL.to_string())
        .trim_end_matches('/')
        .to_string();

    let token = cli_token.or(global_cfg.token);
    let project = cli_project.or(local_cfg.project).or(global_cfg.project);
    let author = cli_author
        .or(global_cfg.author)
        .or_else(|| std::env::var("USER").ok())
        .or_else(|| std::env::var("USERNAME").ok())
        .unwrap_or_else(|| "agent".to_string());

    Ok(ResolvedConfig {
        server,
        token,
        project,
        author,
        local_config_path: local_path,
        global_config_path: global_path,
    })
}

impl ResolvedConfig {
    pub fn require_token(&self) -> Result<&str> {
        match self.token.as_deref() {
            Some(t) if !t.trim().is_empty() => Ok(t),
            _ => bail!(
                "API token is not configured. Pass --token, set TL_API_TOKEN, or run `tl config set --token <TOKEN>`."
            ),
        }
    }

    pub fn require_project(&self) -> Result<&str> {
        match self.project.as_deref() {
            Some(p) if !p.trim().is_empty() => Ok(p),
            _ => bail!(
                "No active project. Pass -P/--project, set TL_PROJECT, or run `tl init <slug>` / `tl project use <slug>`."
            ),
        }
    }
}
