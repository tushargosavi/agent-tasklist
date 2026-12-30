use crate::error::AppError;
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use tokio::io::AsyncWriteExt;
use uuid::Uuid;

pub const DEFAULT_MAX_ATTACHMENT_BYTES: u64 = 25 * 1024 * 1024; // 25 MiB

#[derive(Debug, Clone)]
pub struct AttachmentStorage {
    pub root: PathBuf,
    pub max_bytes: u64,
}

pub struct StoredBlob {
    pub id: String,
    pub storage_key: String,
    pub size_bytes: u64,
    pub sha256: String,
}

impl AttachmentStorage {
    pub fn new(root: PathBuf, max_bytes: u64) -> Self {
        Self { root, max_bytes }
    }

    pub fn default_for_db(db_path: &str) -> PathBuf {
        if db_path == ":memory:" || db_path == "sqlite::memory:" {
            std::env::temp_dir().join(format!("tl-attachments-{}", Uuid::new_v4().simple()))
        } else {
            let p = Path::new(db_path);
            match p.parent() {
                Some(parent) if !parent.as_os_str().is_empty() => parent.join("attachments"),
                _ => PathBuf::from("attachments"),
            }
        }
    }

    pub fn path_for_key(&self, storage_key: &str) -> Result<PathBuf, AppError> {
        if storage_key.is_empty()
            || storage_key.contains("..")
            || storage_key.starts_with('/')
            || storage_key.starts_with('\\')
        {
            return Err(AppError::Internal("invalid attachment storage key".to_string()));
        }
        Ok(self.root.join(storage_key))
    }

    pub async fn store_from_multipart_field(
        &self,
        mut field: axum::extract::multipart::Field<'_>,
    ) -> Result<StoredBlob, AppError> {
        let id = Uuid::new_v4().simple().to_string();
        let shard = &id[..2];
        let storage_key = format!("{}/{}", shard, id);

        let shard_dir = self.root.join(shard);
        tokio::fs::create_dir_all(&shard_dir).await.map_err(|e| {
            AppError::Internal(format!("failed to create attachments directory: {}", e))
        })?;

        let tmp_path = shard_dir.join(format!(".{}.tmp", id));
        let final_path = shard_dir.join(&id);

        let mut file = tokio::fs::File::create(&tmp_path).await.map_err(|e| {
            AppError::Internal(format!("failed to create temporary attachment file: {}", e))
        })?;

        let mut hasher = Sha256::new();
        let mut total: u64 = 0;

        loop {
            let next_chunk = field.chunk().await;
            match next_chunk {
                Ok(Some(chunk)) => {
                    total = total.saturating_add(chunk.len() as u64);
                    if total > self.max_bytes {
                        drop(file);
                        let _ = tokio::fs::remove_file(&tmp_path).await;
                        return Err(AppError::PayloadTooLarge(format!(
                            "attachment exceeds maximum size of {} bytes",
                            self.max_bytes
                        )));
                    }
                    hasher.update(&chunk);
                    if let Err(e) = file.write_all(&chunk).await {
                        drop(file);
                        let _ = tokio::fs::remove_file(&tmp_path).await;
                        return Err(AppError::Internal(format!(
                            "failed to write attachment data: {}",
                            e
                        )));
                    }
                }
                Ok(None) => break,
                Err(e) => {
                    drop(file);
                    let _ = tokio::fs::remove_file(&tmp_path).await;
                    return Err(AppError::BadRequest(format!(
                        "failed to read multipart upload stream: {}",
                        e
                    )));
                }
            }
        }

        if let Err(e) = file.flush().await {
            drop(file);
            let _ = tokio::fs::remove_file(&tmp_path).await;
            return Err(AppError::Internal(format!(
                "failed to flush attachment file: {}",
                e
            )));
        }
        drop(file);

        if let Err(e) = tokio::fs::rename(&tmp_path, &final_path).await {
            let _ = tokio::fs::remove_file(&tmp_path).await;
            return Err(AppError::Internal(format!(
                "failed to finalize attachment file: {}",
                e
            )));
        }

        let sha256 = hex::encode(hasher.finalize());
        Ok(StoredBlob {
            id,
            storage_key,
            size_bytes: total,
            sha256,
        })
    }

    pub async fn read_bytes(&self, storage_key: &str) -> Result<Vec<u8>, AppError> {
        let path = self.path_for_key(storage_key)?;
        tokio::fs::read(&path).await.map_err(|e| {
            if e.kind() == std::io::ErrorKind::NotFound {
                AppError::NotFound("attachment file not found on storage".to_string())
            } else {
                AppError::Internal(format!("failed to read attachment file: {}", e))
            }
        })
    }

    pub async fn delete_key(&self, storage_key: &str) {
        if let Ok(path) = self.path_for_key(storage_key) {
            if let Err(e) = tokio::fs::remove_file(&path).await {
                if e.kind() != std::io::ErrorKind::NotFound {
                    tracing::warn!(
                        storage_key = %storage_key,
                        error = %e,
                        "failed to delete attachment blob from disk"
                    );
                }
            }
        }
    }

    pub async fn delete_keys(&self, keys: &[String]) {
        for key in keys {
            self.delete_key(key).await;
        }
    }
}
