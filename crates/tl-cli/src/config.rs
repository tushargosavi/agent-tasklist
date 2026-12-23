use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use std::fs::OpenOptions;
use std::io::Write;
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
    write_private_file(&path, &text)
        .with_context(|| format!("failed to write {}", path.display()))?;
    Ok(path)
}

/// Writes a file only the owner can access (`0600` on Unix), since the global config holds the
/// API token. Permissions are tightened before writing so existing files are never exposed.
fn write_private_file(path: &Path, text: &str) -> std::io::Result<()> {
    let mut opts = OpenOptions::new();
    opts.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    let mut file = opts.open(path)?;
    // `mode` only applies to newly created files, so fix up files that already exist.
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        file.set_permissions(std::fs::Permissions::from_mode(0o600))?;
    }
    file.write_all(text.as_bytes())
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

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    fn mode(path: &Path) -> u32 {
        std::fs::metadata(path).unwrap().permissions().mode() & 0o777
    }

    #[test]
    fn private_file_is_owner_only_when_created_or_overwritten() {
        let dir = std::env::temp_dir().join(format!("tl-config-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();

        let new = dir.join("new.toml");
        write_private_file(&new, "token = \"a\"\n").unwrap();
        assert_eq!(mode(&new), 0o600);

        let existing = dir.join("existing.toml");
        std::fs::write(&existing, "a much longer previous config body\n").unwrap();
        std::fs::set_permissions(&existing, std::fs::Permissions::from_mode(0o644)).unwrap();
        write_private_file(&existing, "token = \"b\"\n").unwrap();
        assert_eq!(mode(&existing), 0o600);
        assert_eq!(
            std::fs::read_to_string(&existing).unwrap(),
            "token = \"b\"\n"
        );

        std::fs::remove_dir_all(&dir).unwrap();
    }
}
