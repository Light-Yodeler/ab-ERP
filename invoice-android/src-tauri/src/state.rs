use invoice_core::cloud_client::InvoiceCloudClient;
use invoice_core::models::CloudSettingsResponse;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

const CONFIG_FILE_NAME: &str = "cloud_config.json";

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
pub struct PersistedCloudConfig {
    pub server_url: String,
    pub token: Option<String>,
}

/// Thread-safe application state for persisted cloud config, cache path, and settings cache.
pub struct AndroidAppState {
    config_dir: PathBuf,
    cache_dir: PathBuf,
    config: Mutex<PersistedCloudConfig>,
    cached_settings: Mutex<Option<CloudSettingsResponse>>,
}

impl AndroidAppState {
    /// Initializes state directories and loads any persisted `cloud_config.json`.
    pub fn new(config_dir: PathBuf, cache_dir: PathBuf) -> Result<Self, String> {
        fs::create_dir_all(&config_dir)
            .map_err(|e| format!("Gagal membuat direktori konfigurasi: {}", e))?;
        fs::create_dir_all(&cache_dir)
            .map_err(|e| format!("Gagal membuat direktori cache: {}", e))?;

        let config_path = config_dir.join(CONFIG_FILE_NAME);
        let initial_config = if config_path.exists() {
            let raw = fs::read_to_string(&config_path)
                .map_err(|e| format!("Gagal membaca konfigurasi Cloud: {}", e))?;
            if raw.trim().is_empty() {
                PersistedCloudConfig::default()
            } else {
                serde_json::from_str::<PersistedCloudConfig>(&raw)
                    .map_err(|e| format!("Format konfigurasi Cloud tidak valid: {}", e))?
            }
        } else {
            PersistedCloudConfig::default()
        };

        Ok(Self {
            config_dir,
            cache_dir,
            config: Mutex::new(initial_config),
            cached_settings: Mutex::new(None),
        })
    }

    pub fn config(&self) -> PersistedCloudConfig {
        self.config
            .lock()
            .expect("config mutex poisoned")
            .clone()
    }

    pub fn cache_dir(&self) -> &Path {
        &self.cache_dir
    }

    pub fn config_path(&self) -> PathBuf {
        self.config_dir.join(CONFIG_FILE_NAME)
    }

    /// Builds an `InvoiceCloudClient` from the persisted server URL and Bearer token.
    pub fn client(&self) -> Result<InvoiceCloudClient, String> {
        let cfg = self.config();
        if cfg.server_url.trim().is_empty() {
            return Err(
                "URL server Cloud belum dikonfigurasi. Silakan atur URL server terlebih dahulu."
                    .to_string(),
            );
        }
        InvoiceCloudClient::new(&cfg.server_url, cfg.token)
    }

    /// Validates, normalizes, and persists the Cloud Worker URL. Clears token if URL changed.
    pub fn save_server_url(&self, url: &str) -> Result<String, String> {
        let validated = InvoiceCloudClient::new(url, None)?;
        let normalized = validated.base_url().to_string();

        let url_changed = {
            let mut guard = self.config.lock().expect("config mutex poisoned");
            let changed = guard.server_url != normalized;
            guard.server_url = normalized.clone();
            if changed {
                guard.token = None;
            }
            self.persist_config_locked(&guard)?;
            changed
        };

        if url_changed {
            self.set_cached_settings(None);
        }

        Ok(normalized)
    }

    /// Persists or clears the Bearer session token in `cloud_config.json`.
    pub fn save_session_token(&self, token: Option<String>) -> Result<(), String> {
        let clean = token
            .map(|t| t.trim().to_string())
            .filter(|t| !t.is_empty());

        let mut guard = self.config.lock().expect("config mutex poisoned");
        guard.token = clean;
        self.persist_config_locked(&guard)
    }

    /// Clears the persisted session token and settings cache if the last HTTP response was `401`.
    pub fn clear_session_if_unauthorized(&self, client: &InvoiceCloudClient) {
        if client.last_http_status() == Some(401) {
            let _ = self.save_session_token(None);
            self.set_cached_settings(None);
        }
    }

    pub fn cached_settings(&self) -> Option<CloudSettingsResponse> {
        self.cached_settings
            .lock()
            .expect("cached_settings mutex poisoned")
            .clone()
    }

    pub fn set_cached_settings(&self, settings: Option<CloudSettingsResponse>) {
        let mut guard = self
            .cached_settings
            .lock()
            .expect("cached_settings mutex poisoned");
        *guard = settings;
    }

    fn persist_config_locked(&self, cfg: &PersistedCloudConfig) -> Result<(), String> {
        let json = serde_json::to_string_pretty(cfg)
            .map_err(|e| format!("Gagal menyerialisasi konfigurasi Cloud: {}", e))?;
        let target = self.config_path();
        let tmp = self.config_dir.join(format!("{}.tmp", CONFIG_FILE_NAME));
        fs::write(&tmp, json)
            .map_err(|e| format!("Gagal menulis konfigurasi Cloud: {}", e))?;
        fs::rename(&tmp, &target)
            .map_err(|e| format!("Gagal menyimpan konfigurasi Cloud: {}", e))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader, Write};
    use std::net::TcpListener;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::thread;

    static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

    struct TestTempDir {
        path: PathBuf,
    }

    impl TestTempDir {
        fn new(prefix: &str) -> Self {
            let id = TEMP_COUNTER.fetch_add(1, Ordering::SeqCst);
            let path = std::env::temp_dir().join(format!(
                "anda_invoice_state_test_{}_{}_{}",
                prefix,
                std::process::id(),
                id
            ));
            let _ = std::fs::remove_dir_all(&path);
            std::fs::create_dir_all(&path).expect("create temp dir");
            Self { path }
        }
    }

    impl Drop for TestTempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.path);
        }
    }

    #[test]
    fn test_persisted_cloud_config_round_trip_and_401_clears_token() {
        let temp = TestTempDir::new("config_roundtrip");
        let config_dir = temp.path.join("config");
        let cache_dir = temp.path.join("cache");

        // Spin up a one-shot mock HTTP server returning 401 Unauthorized.
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind mock server");
        let addr = listener.local_addr().expect("local addr");
        let server_url = format!("http://{}", addr);

        let handle = thread::spawn(move || {
            let (mut stream, _) = listener.accept().expect("accept");
            let mut reader = BufReader::new(stream.try_clone().expect("clone"));
            loop {
                let mut line = String::new();
                reader.read_line(&mut line).expect("read");
                if line.trim().is_empty() {
                    break;
                }
            }
            let body = r#"{"error":"Token tidak valid"}"#;
            let resp = format!(
                "HTTP/1.1 401 Unauthorized\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                body.len(),
                body
            );
            stream.write_all(resp.as_bytes()).expect("write");
            stream.flush().expect("flush");
        });

        {
            let state = AndroidAppState::new(config_dir.clone(), cache_dir.clone())
                .expect("init state");
            assert!(state.client().is_err(), "empty URL should fail client()");

            let normalized = state
                .save_server_url(&format!("{}/", server_url))
                .expect("save server url");
            assert_eq!(normalized, server_url);

            state
                .save_session_token(Some("secret-token-xyz".to_string()))
                .expect("save token");
        }

        // Reload from disk in a fresh AndroidAppState instance to verify persistence.
        let reloaded = AndroidAppState::new(config_dir.clone(), cache_dir.clone())
            .expect("reload state");
        assert_eq!(
            reloaded.config(),
            PersistedCloudConfig {
                server_url: server_url.clone(),
                token: Some("secret-token-xyz".to_string()),
            }
        );

        let client = reloaded.client().expect("build client from persisted config");
        let err = client.me().expect_err("401 should fail");
        assert!(!err.is_empty());
        assert_eq!(client.last_http_status(), Some(401));

        reloaded.clear_session_if_unauthorized(&client);
        assert_eq!(reloaded.config().token, None);

        // Verify token removal was persisted to cloud_config.json on disk.
        let reloaded_after_401 = AndroidAppState::new(config_dir, cache_dir)
            .expect("reload after 401");
        assert_eq!(reloaded_after_401.config().token, None);
        assert_eq!(reloaded_after_401.config().server_url, server_url);

        handle.join().expect("server thread");
    }
}
