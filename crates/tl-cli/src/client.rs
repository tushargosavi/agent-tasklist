use anyhow::{anyhow, Context, Result};
use reqwest::header::{HeaderMap, HeaderValue, AUTHORIZATION};
use reqwest::{Client, Response};
use serde::de::DeserializeOwned;
use serde::Serialize;
use std::collections::BTreeMap;
use tl_core::*;

pub struct ApiClient {
    base_url: String,
    http: Client,
}

impl ApiClient {
    pub fn new(base_url: &str, token: &str) -> Result<Self> {
        let mut headers = HeaderMap::new();
        let auth_val = HeaderValue::from_str(&format!("Bearer {}", token))
            .context("API token contains invalid HTTP header characters")?;
        headers.insert(AUTHORIZATION, auth_val);

        let http = Client::builder()
            .default_headers(headers)
            .build()
            .context("failed to initialize HTTP client")?;

        Ok(Self {
            base_url: base_url.trim_end_matches('/').to_string(),
            http,
        })
    }

    fn url(&self, path: &str) -> String {
        format!("{}/api/v1{}", self.base_url, path)
    }

    async fn decode<T: DeserializeOwned>(resp: Response) -> Result<T> {
        let status = resp.status();
        let text = resp.text().await.context("failed to read response body")?;
        if status.is_success() {
            serde_json::from_str(&text)
                .with_context(|| format!("failed to parse JSON response: {}", text))
        } else {
            if let Ok(env) = serde_json::from_str::<ApiErrorEnvelope>(&text) {
                Err(anyhow!(
                    "[{} {}] {}",
                    status.as_u16(),
                    env.error.code,
                    env.error.message
                ))
            } else {
                Err(anyhow!("[{}] {}", status.as_u16(), text))
            }
        }
    }

    async fn check_empty(resp: Response) -> Result<()> {
        let status = resp.status();
        if status.is_success() {
            return Ok(());
        }
        let text = resp.text().await.unwrap_or_default();
        if let Ok(env) = serde_json::from_str::<ApiErrorEnvelope>(&text) {
            Err(anyhow!(
                "[{} {}] {}",
                status.as_u16(),
                env.error.code,
                env.error.message
            ))
        } else {
            Err(anyhow!("[{}] {}", status.as_u16(), text))
        }
    }

    pub async fn create_project(&self, req: &CreateProjectRequest) -> Result<Project> {
        let resp = self
            .http
            .post(self.url("/projects"))
            .json(req)
            .send()
            .await
            .context("failed to reach tl-server")?;
        Self::decode(resp).await
    }

    pub async fn list_projects(&self) -> Result<Vec<Project>> {
        let resp = self
            .http
            .get(self.url("/projects"))
            .send()
            .await
            .context("failed to reach tl-server")?;
        Self::decode(resp).await
    }

    pub async fn delete_project(&self, slug: &str) -> Result<()> {
        let resp = self
            .http
            .delete(self.url(&format!("/projects/{}", slug)))
            .send()
            .await
            .context("failed to reach tl-server")?;
        Self::check_empty(resp).await
    }

    pub async fn create_issue(
        &self,
        project: &str,
        req: &CreateIssueRequest,
    ) -> Result<IssueDetail> {
        let resp = self
            .http
            .post(self.url(&format!("/projects/{}/issues", project)))
            .json(req)
            .send()
            .await
            .context("failed to reach tl-server")?;
        Self::decode(resp).await
    }

    pub async fn list_issues(
        &self,
        project: &str,
        query: &ListIssuesQuery,
    ) -> Result<Vec<Issue>> {
        let resp = self
            .http
            .get(self.url(&format!("/projects/{}/issues", project)))
            .query(query)
            .send()
            .await
            .context("failed to reach tl-server")?;
        Self::decode(resp).await
    }

    pub async fn ready_issues(
        &self,
        project: &str,
        query: &ReadyIssuesQuery,
    ) -> Result<Vec<Issue>> {
        let resp = self
            .http
            .get(self.url(&format!("/projects/{}/issues/ready", project)))
            .query(query)
            .send()
            .await
            .context("failed to reach tl-server")?;
        Self::decode(resp).await
    }

    pub async fn project_graph(&self, project: &str) -> Result<ProjectGraph> {
        let resp = self
            .http
            .get(self.url(&format!("/projects/{}/graph", project)))
            .send()
            .await
            .context("failed to reach tl-server")?;
        Self::decode(resp).await
    }

    pub async fn get_issue(&self, id: &str) -> Result<IssueDetail> {
        let resp = self
            .http
            .get(self.url(&format!("/issues/{}", id)))
            .send()
            .await
            .context("failed to reach tl-server")?;
        Self::decode(resp).await
    }

    pub async fn update_issue(
        &self,
        id: &str,
        req: &UpdateIssueRequest,
    ) -> Result<IssueDetail> {
        let resp = self
            .http
            .patch(self.url(&format!("/issues/{}", id)))
            .json(req)
            .send()
            .await
            .context("failed to reach tl-server")?;
        Self::decode(resp).await
    }

    pub async fn delete_issue(&self, id: &str) -> Result<()> {
        let resp = self
            .http
            .delete(self.url(&format!("/issues/{}", id)))
            .send()
            .await
            .context("failed to reach tl-server")?;
        Self::check_empty(resp).await
    }

    pub async fn claim_issue(
        &self,
        id: &str,
        assignee: &str,
        ttl_seconds: Option<u64>,
    ) -> Result<IssueDetail> {
        let resp = self
            .http
            .post(self.url(&format!("/issues/{}/claim", id)))
            .json(&ClaimIssueRequest {
                assignee: assignee.to_string(),
                ttl_seconds,
            })
            .send()
            .await
            .context("failed to reach tl-server")?;
        Self::decode(resp).await
    }

    pub async fn heartbeat_claim(
        &self,
        id: &str,
        assignee: &str,
        ttl_seconds: Option<u64>,
    ) -> Result<IssueDetail> {
        let resp = self
            .http
            .post(self.url(&format!("/issues/{}/heartbeat", id)))
            .json(&HeartbeatRequest {
                assignee: assignee.to_string(),
                ttl_seconds,
            })
            .send()
            .await
            .context("failed to reach tl-server")?;
        Self::decode(resp).await
    }

    pub async fn unclaim_issue(&self, id: &str, reopen: bool) -> Result<IssueDetail> {
        let resp = self
            .http
            .post(self.url(&format!("/issues/{}/unclaim", id)))
            .json(&UnclaimIssueRequest {
                reopen: Some(reopen),
            })
            .send()
            .await
            .context("failed to reach tl-server")?;
        Self::decode(resp).await
    }

    pub async fn add_relation(&self, id: &str, req: &RelationRequest) -> Result<IssueDetail> {
        let resp = self
            .http
            .post(self.url(&format!("/issues/{}/relations", id)))
            .json(req)
            .send()
            .await
            .context("failed to reach tl-server")?;
        Self::decode(resp).await
    }

    pub async fn remove_relation(&self, id: &str, req: &RelationRequest) -> Result<IssueDetail> {
        let resp = self
            .http
            .delete(self.url(&format!("/issues/{}/relations", id)))
            .json(req)
            .send()
            .await
            .context("failed to reach tl-server")?;
        Self::decode(resp).await
    }

    pub async fn add_log(&self, id: &str, req: &AddLogRequest) -> Result<SessionLog> {
        let resp = self
            .http
            .post(self.url(&format!("/issues/{}/logs", id)))
            .json(req)
            .send()
            .await
            .context("failed to reach tl-server")?;
        Self::decode(resp).await
    }

    pub async fn add_commit(&self, id: &str, req: &AddCommitRequest) -> Result<CommitRef> {
        let resp = self
            .http
            .post(self.url(&format!("/issues/{}/commits", id)))
            .json(req)
            .send()
            .await
            .context("failed to reach tl-server")?;
        Self::decode(resp).await
    }

    pub async fn add_session(&self, id: &str, req: &AddSessionRequest) -> Result<IssueSession> {
        let resp = self
            .http
            .post(self.url(&format!("/issues/{}/sessions", id)))
            .json(req)
            .send()
            .await
            .context("failed to reach tl-server")?;
        Self::decode(resp).await
    }

    pub async fn set_metadata(
        &self,
        id: &str,
        entries: BTreeMap<String, String>,
    ) -> Result<IssueDetail> {
        let resp = self
            .http
            .put(self.url(&format!("/issues/{}/meta", id)))
            .json(&SetMetadataRequest { entries })
            .send()
            .await
            .context("failed to reach tl-server")?;
        Self::decode(resp).await
    }

    pub async fn delete_metadata(&self, id: &str, key: &str) -> Result<IssueDetail> {
        let resp = self
            .http
            .delete(self.url(&format!("/issues/{}/meta/{}", id, key)))
            .send()
            .await
            .context("failed to reach tl-server")?;
        Self::decode(resp).await
    }

    pub async fn upload_attachment(
        &self,
        issue_id: &str,
        file_path: &std::path::Path,
        filename_override: Option<&str>,
        uploaded_by: &str,
    ) -> Result<IssueAttachment> {
        let bytes = tokio::fs::read(file_path)
            .await
            .with_context(|| format!("failed to read file {}", file_path.display()))?;
        let file_name = filename_override
            .map(|s| s.to_string())
            .or_else(|| {
                file_path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .map(|s| s.to_string())
            })
            .unwrap_or_else(|| "attachment.bin".to_string());

        let part = reqwest::multipart::Part::bytes(bytes).file_name(file_name.clone());
        let mut form = reqwest::multipart::Form::new()
            .text("uploaded_by", uploaded_by.to_string())
            .part("file", part);
        if let Some(name) = filename_override {
            form = form.text("filename", name.to_string());
        }

        let resp = self
            .http
            .post(self.url(&format!("/issues/{}/attachments", issue_id)))
            .multipart(form)
            .send()
            .await
            .context("failed to reach tl-server")?;
        Self::decode(resp).await
    }

    pub async fn list_attachments(&self, issue_id: &str) -> Result<Vec<IssueAttachment>> {
        let resp = self
            .http
            .get(self.url(&format!("/issues/{}/attachments", issue_id)))
            .send()
            .await
            .context("failed to reach tl-server")?;
        Self::decode(resp).await
    }

    pub async fn download_attachment(
        &self,
        issue_id: &str,
        attachment_id: &str,
    ) -> Result<(Vec<u8>, Option<String>)> {
        let resp = self
            .http
            .get(self.url(&format!(
                "/issues/{}/attachments/{}",
                issue_id, attachment_id
            )))
            .send()
            .await
            .context("failed to reach tl-server")?;

        if !resp.status().is_success() {
            Self::check_empty(resp).await?;
            unreachable!();
        }

        let filename = resp
            .headers()
            .get(reqwest::header::CONTENT_DISPOSITION)
            .and_then(|v| v.to_str().ok())
            .and_then(|cd| {
                cd.split(';').find_map(|part| {
                    let trimmed = part.trim();
                    trimmed
                        .strip_prefix("filename=")
                        .map(|val| val.trim_matches('"').to_string())
                })
            });

        let bytes = resp
            .bytes()
            .await
            .context("failed to read attachment response body")?
            .to_vec();
        Ok((bytes, filename))
    }

    pub async fn delete_attachment(&self, issue_id: &str, attachment_id: &str) -> Result<()> {
        let resp = self
            .http
            .delete(self.url(&format!(
                "/issues/{}/attachments/{}",
                issue_id, attachment_id
            )))
            .send()
            .await
            .context("failed to reach tl-server")?;
        Self::check_empty(resp).await
    }

    pub async fn create_token(&self, req: &CreateTokenRequest) -> Result<CreateTokenResponse> {
        let resp = self
            .http
            .post(self.url("/tokens"))
            .json(req)
            .send()
            .await
            .context("failed to reach tl-server")?;
        Self::decode(resp).await
    }

    pub async fn list_tokens(&self) -> Result<Vec<ApiTokenInfo>> {
        let resp = self
            .http
            .get(self.url("/tokens"))
            .send()
            .await
            .context("failed to reach tl-server")?;
        Self::decode(resp).await
    }

    pub async fn revoke_token(&self, id_or_name: &str) -> Result<()> {
        let resp = self
            .http
            .delete(self.url(&format!("/tokens/{}", id_or_name)))
            .send()
            .await
            .context("failed to reach tl-server")?;
        Self::check_empty(resp).await
    }

    pub async fn create_webhook(&self, req: &CreateWebhookRequest) -> Result<WebhookInfo> {
        let resp = self
            .http
            .post(self.url("/webhooks"))
            .json(req)
            .send()
            .await
            .context("failed to reach tl-server")?;
        Self::decode(resp).await
    }

    pub async fn list_webhooks(&self) -> Result<Vec<WebhookInfo>> {
        let resp = self
            .http
            .get(self.url("/webhooks"))
            .send()
            .await
            .context("failed to reach tl-server")?;
        Self::decode(resp).await
    }

    pub async fn delete_webhook(&self, id: &str) -> Result<()> {
        let resp = self
            .http
            .delete(self.url(&format!("/webhooks/{}", id)))
            .send()
            .await
            .context("failed to reach tl-server")?;
        Self::check_empty(resp).await
    }

    pub async fn watch_events(
        &self,
        project: Option<&str>,
        json: bool,
    ) -> Result<()> {
        let mut req = self
            .http
            .get(self.url("/events"))
            .header("Accept", "text/event-stream");
        if let Some(p) = project {
            req = req.query(&[("project", p)]);
        }

        let mut resp = req.send().await.context("failed to reach tl-server")?;
        if !resp.status().is_success() {
            Self::check_empty(resp).await?;
            return Ok(());
        }

        let mut buf = String::new();
        while let Some(chunk) = resp.chunk().await.context("SSE stream interrupted")? {
            let text = String::from_utf8_lossy(&chunk);
            buf.push_str(&text);
            while let Some(pos) = buf.find("\n\n") {
                let frame = buf[..pos].to_string();
                buf.drain(..pos + 2);
                for line in frame.lines() {
                    if let Some(data) = line.strip_prefix("data:") {
                        let data = data.trim();
                        if data.is_empty() {
                            continue;
                        }
                        if json {
                            println!("{}", data);
                        } else if let Ok(ev) = serde_json::from_str::<TaskEvent>(data) {
                            println!(
                                "[{}] {} {} — {}",
                                ev.timestamp.format("%H:%M:%S"),
                                ev.event_type,
                                ev.issue_id.as_deref().unwrap_or("-"),
                                ev.summary
                            );
                        } else {
                            println!("{}", data);
                        }
                    }
                }
            }
        }
        Ok(())
    }
}

pub fn print_json<T: Serialize>(value: &T) -> Result<()> {
    println!("{}", serde_json::to_string_pretty(value)?);
    Ok(())
}
