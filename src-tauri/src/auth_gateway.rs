//! Cat API 零信任一键授权状态机（PKCE S256 + 本机 6 位配对码 + 单次取回加密入库）
//! 与 BYOK 多模型统一流式/生图网关（OpenAI Compatible / Cat API / Anthropic / Gemini / Ollama）。
//! 所有明文密钥仅在 Rust 进程内存瞬时解密发起 HTTPS 请求，前端 WebView 永远只见脱敏掩码。

use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use chrono::Utc;
use futures_util::StreamExt;
use rand::RngCore;
use rusqlite::params;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::process::Command;
use std::sync::Mutex;
use std::time::{Duration, Instant};
use url::Url;

use crate::db::Database;
use crate::error::{AppError, AppResult};
use crate::vault::Vault;

#[derive(Debug, Clone)]
struct PendingPkceGrant {
    base_origin: String,
    api_v1_url: String,
    code_verifier: String,
    expires_at: Instant,
}

pub struct AuthGateway {
    pending_grants: Mutex<HashMap<String, PendingPkceGrant>>,
    http: reqwest::Client,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModelDescriptor {
    pub id: String,
    pub name: String,
    pub kind: String, // "text" | "image"
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProviderView {
    pub id: String,
    pub provider_kind: String,
    pub label: String,
    pub base_url: String,
    pub key_preview: String,
    pub models: Vec<ModelDescriptor>,
    pub meta: Value,
    pub is_active: bool,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModelRouteView {
    pub task_role: String,
    pub provider_id: String,
    pub model_id: String,
    pub temperature: f64,
    pub max_tokens: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct CatGrantStartOut {
    pub session_id: String,
    pub pairing_code: String,
    pub authorize_url: String,
    pub expires_in: u64,
    pub client_name: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct CatGrantPollOut {
    pub status: String, // "pending" | "connected" | "expired"
    pub provider: Option<ProviderView>,
    pub balance: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChatMessage {
    pub role: String,
    pub content: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct LlmStreamEvent {
    pub stream_id: String,
    pub delta: String,
    pub reasoning_delta: String,
    pub done: bool,
    pub error: Option<String>,
}

impl AuthGateway {
    pub fn new() -> Self {
        let http = reqwest::Client::builder()
            .timeout(Duration::from_secs(90))
            .redirect(reqwest::redirect::Policy::none())
            .user_agent("AIMedia-Desktop/2.0 (Tauri-Rust)")
            .build()
            .expect("Failed to initialize reqwest client");
        Self {
            pending_grants: Mutex::new(HashMap::new()),
            http,
        }
    }

    /// 校验并规范化平台地址：远程域名强制 HTTPS，仅 localhost/127.0.0.1 允许 HTTP；禁止内嵌账密/参数。
    pub fn validate_origin_and_v1(raw_url: &str) -> AppResult<(String, String)> {
        let trimmed = raw_url.trim().trim_end_matches('/');
        let parsed = Url::parse(trimmed)
            .map_err(|e| AppError::InvalidUrl(format!("无效的服务地址: {e}")))?;
        if !parsed.username().is_empty() || parsed.password().is_some() {
            return Err(AppError::Security("服务地址中禁止包含用户名或密码".into()));
        }
        if parsed.query().is_some() || parsed.fragment().is_some() {
            return Err(AppError::InvalidUrl("服务基地址不应包含查询参数或锚点".into()));
        }
        let host = parsed
            .host_str()
            .ok_or_else(|| AppError::InvalidUrl("缺少有效主机名".into()))?;
        let is_loopback = matches!(host, "localhost" | "127.0.0.1" | "::1" | "[::1]");
        match parsed.scheme() {
            "https" => {}
            "http" if is_loopback => {}
            _ => {
                return Err(AppError::Security(
                    "远程模型与授权平台必须使用 HTTPS 加密连接（仅本机 localhost 允许 HTTP）".into(),
                ))
            }
        }
        let port_part = parsed
            .port()
            .map(|p| format!(":{p}"))
            .unwrap_or_default();
        let origin = format!("{}://{}{}", parsed.scheme(), host, port_part);
        let path = parsed.path().trim_end_matches('/');
        let v1_url = if path.ends_with("/v1") {
            format!("{origin}{path}")
        } else if path.is_empty() {
            format!("{origin}/v1")
        } else {
            format!("{origin}{path}")
        };
        Ok((origin, v1_url))
    }

    pub fn generate_pkce_pair() -> (String, String) {
        let mut random_bytes = [0u8; 36];
        rand::thread_rng().fill_bytes(&mut random_bytes);
        let verifier = URL_SAFE_NO_PAD.encode(random_bytes);
        let digest = Sha256::digest(verifier.as_bytes());
        let challenge = URL_SAFE_NO_PAD.encode(digest);
        (verifier, challenge)
    }

    /// 发起 Cat API 零信任一键授权：生成本机 PKCE，获取 6 位动态配对码并校验授权跳转同源性。
    pub async fn start_cat_grant(
        &self,
        db: &Database,
        base_url: &str,
        device_label: &str,
        open_browser: bool,
    ) -> AppResult<CatGrantStartOut> {
        let (origin, v1_url) = Self::validate_origin_and_v1(base_url)?;
        let (verifier, challenge) = Self::generate_pkce_pair();

        let init_endpoint = format!("{v1_url}/auth/app-grants/init");
        let resp = self
            .http
            .post(&init_endpoint)
            .json(&json!({
                "client_id": "aimedia-desktop",
                "code_challenge": challenge,
                "code_challenge_method": "S256",
                "device_label": if device_label.trim().is_empty() { "AIMedia Desktop" } else { device_label.trim() }
            }))
            .send()
            .await?;

        if !resp.status().is_success() {
            let status = resp.status();
            let text = resp.text().await.unwrap_or_default();
            return Err(AppError::Upstream(format!(
                "Cat API 授权握手失败 (HTTP {status}): {text}"
            )));
        }

        let body: Value = resp.json().await?;
        let data = body
            .get("data")
            .ok_or_else(|| AppError::Upstream("Cat API 返回缺少 data 字段".into()))?;

        let session_id = data
            .get("session_id")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_string();
        let pairing_code = data
            .get("pairing_code")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_string();
        let authorize_url = data
            .get("authorize_url")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_string();
        let expires_in = data.get("expires_in").and_then(Value::as_u64).unwrap_or(180);
        let client_name = data
            .get("client_name")
            .and_then(Value::as_str)
            .unwrap_or("万稿汇 AIMedia")
            .to_string();

        if session_id.len() < 16 || pairing_code.len() < 6 || authorize_url.is_empty() {
            return Err(AppError::Security("Cat API 返回的授权会话参数不完整".into()));
        }

        // 零信任核心校验 1：验证返回的 authorize_url 必须与配置的 Cat API 同源，且绝未在 URL 中泄露配对码！
        let parsed_auth = Url::parse(&authorize_url)
            .map_err(|_| AppError::Security("授权页 URL 非法".into()))?;
        let expected_url = Url::parse(&origin).unwrap();
        if parsed_auth.scheme() != expected_url.scheme()
            || parsed_auth.host_str() != expected_url.host_str()
            || parsed_auth.port_or_known_default() != expected_url.port_or_known_default()
        {
            return Err(AppError::Security(
                "安全拦截：服务端返回的授权页面域名与你配置的 Cat API 地址不一致，已阻断打开浏览器".into(),
            ));
        }
        let raw_code_no_dash = pairing_code.replace('-', "");
        if authorize_url.contains(&pairing_code) || authorize_url.contains(&raw_code_no_dash) {
            return Err(AppError::Security(
                "安全拦截：授权链接异常携带了配对码，违反防钓鱼规范，已中止".into(),
            ));
        }

        let now_str = Utc::now().to_rfc3339();
        db.with_conn(|conn| {
            conn.execute(
                "INSERT INTO app_settings (key, value, updated_at) VALUES ('cat_api_base_url', ?1, ?2)
                 ON CONFLICT(key) DO UPDATE SET value = excluded.value, updated_at = excluded.updated_at",
                params![origin, now_str],
            )?;
            Ok(())
        })?;

        {
            let mut guard = self.pending_grants.lock().unwrap();
            guard.retain(|_, v| v.expires_at > Instant::now());
            guard.insert(
                session_id.clone(),
                PendingPkceGrant {
                    base_origin: origin,
                    api_v1_url: v1_url,
                    code_verifier: verifier,
                    expires_at: Instant::now() + Duration::from_secs(expires_in.min(600)),
                },
            );
        }

        if open_browser {
            open_system_browser(&authorize_url)?;
        }

        Ok(CatGrantStartOut {
            session_id,
            pairing_code,
            authorize_url,
            expires_in,
            client_name,
        })
    }

    /// 轮询并单次原子取回受限子 Key：取回后立刻通过 Vault (Keychain + AES-256-GCM) 密封落盘，销毁内存 verifier。
    pub async fn poll_cat_grant(
        &self,
        db: &Database,
        vault: &Vault,
        session_id: &str,
    ) -> AppResult<CatGrantPollOut> {
        let grant = {
            let mut guard = self.pending_grants.lock().unwrap();
            guard.retain(|_, v| v.expires_at > Instant::now());
            guard.get(session_id.trim()).cloned()
        };

        let Some(grant) = grant else {
            return Ok(CatGrantPollOut {
                status: "expired".into(),
                provider: None,
                balance: None,
            });
        };

        let consume_url = format!("{}/auth/app-grants/consume", grant.api_v1_url);
        let resp = self
            .http
            .post(&consume_url)
            .json(&json!({
                "session_id": session_id.trim(),
                "code_verifier": grant.code_verifier,
            }))
            .send()
            .await?;

        if resp.status().as_u16() == 410 {
            self.pending_grants.lock().unwrap().remove(session_id.trim());
            return Ok(CatGrantPollOut {
                status: "expired".into(),
                provider: None,
                balance: None,
            });
        }
        if !resp.status().is_success() {
            let txt = resp.text().await.unwrap_or_default();
            return Err(AppError::Security(format!("授权校验拒绝: {txt}")));
        }

        let body: Value = resp.json().await?;
        let data = body.get("data").cloned().unwrap_or(Value::Null);
        let status = data
            .get("status")
            .and_then(Value::as_str)
            .unwrap_or("pending");

        if status == "pending" {
            return Ok(CatGrantPollOut {
                status: "pending".into(),
                provider: None,
                balance: None,
            });
        }
        if status != "approved" {
            self.pending_grants.lock().unwrap().remove(session_id.trim());
            return Ok(CatGrantPollOut {
                status: "expired".into(),
                provider: None,
                balance: None,
            });
        }

        // 单次取回成功：立即从内存销毁 PKCE code_verifier
        self.pending_grants.lock().unwrap().remove(session_id.trim());

        let raw_key = data
            .get("api_key")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim();
        if !raw_key.starts_with("nv_") {
            return Err(AppError::Security("服务端返回的 Cat API 密钥前缀不合法".into()));
        }

        let budget_limit = data.get("budget_limit").cloned().unwrap_or(Value::Null);
        let expires_at = data.get("expires_at").cloned().unwrap_or(Value::Null);
        let allowed_kinds = data
            .get("allowed_kinds")
            .cloned()
            .unwrap_or_else(|| json!(["text", "image"]));
        let key_name = data
            .get("key_name")
            .and_then(Value::as_str)
            .unwrap_or("Cat API 零信任子密钥");

        let (models, account_meta, balance_str) = self
            .fetch_cat_catalog_and_account(&grant.api_v1_url, raw_key)
            .await
            .unwrap_or_else(|_| (default_cat_fallback_models(), json!({}), None));

        let meta = json!({
            "grant_mode": "zero_trust_pairing",
            "key_name": key_name,
            "budget_limit": budget_limit,
            "expires_at": expires_at,
            "allowed_kinds": allowed_kinds,
            "account": account_meta,
            "origin": grant.base_origin,
        });

        let provider = save_provider_internal(
            db,
            vault,
            "cat-api-primary",
            "cat_api",
            "Cat API 官方开放平台（受限子密钥）",
            &grant.api_v1_url,
            raw_key,
            &models,
            &meta,
            true,
        )?;

        Ok(CatGrantPollOut {
            status: "connected".into(),
            provider: Some(provider),
            balance: balance_str,
        })
    }

    pub async fn fetch_cat_catalog_and_account(
        &self,
        v1_url: &str,
        api_key: &str,
    ) -> AppResult<(Vec<ModelDescriptor>, Value, Option<String>)> {
        let auth_header = format!("Bearer {}", api_key.trim());
        let models_resp = self
            .http
            .get(format!("{v1_url}/models"))
            .header("Authorization", &auth_header)
            .send()
            .await?;

        let mut models = Vec::new();
        if models_resp.status().is_success() {
            if let Ok(val) = models_resp.json::<Value>().await {
                if let Some(arr) = val.get("data").and_then(Value::as_array) {
                    for item in arr {
                        let id = item.get("id").and_then(Value::as_str).unwrap_or("").trim();
                        if id.is_empty() {
                            continue;
                        }
                        let name = item
                            .get("name")
                            .and_then(Value::as_str)
                            .unwrap_or(id)
                            .to_string();
                        let kind = if item.get("video_model_type").and_then(Value::as_str).is_some()
                            || item
                                .get("pricing")
                                .and_then(|p| p.get("type"))
                                .and_then(Value::as_str)
                                == Some("video")
                        {
                            // 跳过高价视频模型，AIMedia 仅加载文本与图片模型
                            continue;
                        } else if item.get("image_model_type").and_then(Value::as_str).is_some()
                            || item
                                .get("pricing")
                                .and_then(|p| p.get("type"))
                                .and_then(Value::as_str)
                                == Some("image")
                            || id.to_lowercase().contains("image")
                            || id.to_lowercase().contains("seedream")
                            || id.to_lowercase().contains("cogview")
                        {
                            "image"
                        } else {
                            "text"
                        };
                        models.push(ModelDescriptor {
                            id: id.to_string(),
                            name,
                            kind: kind.to_string(),
                        });
                    }
                }
            }
        }
        if models.is_empty() {
            models = default_cat_fallback_models();
        }

        let mut account_val = json!({});
        let mut balance_str = None;
        if let Ok(acc_resp) = self
            .http
            .get(format!("{v1_url}/account"))
            .header("Authorization", &auth_header)
            .send()
            .await
        {
            if acc_resp.status().is_success() {
                if let Ok(v) = acc_resp.json::<Value>().await {
                    balance_str = v
                        .get("balance")
                        .map(|b| b.to_string().trim_matches('"').to_string());
                    account_val = v;
                }
            }
        }

        Ok((models, account_val, balance_str))
    }

    /// 刷新已保存的 Cat API 或 OpenAI 兼容供应商的远程模型目录与余额（内部解密，前端零明文）。
    pub async fn sync_provider_remote(
        &self,
        db: &Database,
        vault: &Vault,
        provider_id: &str,
    ) -> AppResult<ProviderView> {
        let (kind, label, base_url, nonce, cipher, mut meta) = db.with_conn(|conn| {
            conn.query_row(
                "SELECT provider_kind, label, base_url, nonce_b64, ciphertext_b64, meta_json
                 FROM credential_vault WHERE id = ?1",
                params![provider_id],
                |r| {
                    let m_str: String = r.get(5)?;
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, String>(2)?,
                        r.get::<_, String>(3)?,
                        r.get::<_, String>(4)?,
                        serde_json::from_str::<Value>(&m_str).unwrap_or_else(|_| json!({})),
                    ))
                },
            )
            .map_err(|_| AppError::NotFound(format!("未找到供应商配置: {provider_id}")))
        })?;

        let raw_key = if kind == "ollama" {
            "ollama-local".to_string()
        } else {
            vault.open(&format!("provider:{provider_id}"), &nonce, &cipher)?
        };

        let models = if kind == "cat_api" {
            let (m, acc, _) = self.fetch_cat_catalog_and_account(&base_url, &raw_key).await?;
            if let Some(obj) = meta.as_object_mut() {
                obj.insert("account".into(), acc);
            }
            m
        } else {
            self.fetch_openai_compat_models(&base_url, &raw_key, &kind)
                .await?
        };

        let now = Utc::now().to_rfc3339();
        let models_json = serde_json::to_string(&models)?;
        let meta_json = serde_json::to_string(&meta)?;
        db.with_conn(|conn| {
            conn.execute(
                "UPDATE credential_vault SET models_json = ?1, meta_json = ?2, updated_at = ?3 WHERE id = ?4",
                params![models_json, meta_json, now, provider_id],
            )?;
            Ok(())
        })?;

        let _ = label;
        get_provider_view(db, provider_id)
    }

    async fn fetch_openai_compat_models(
        &self,
        base_url: &str,
        api_key: &str,
        kind: &str,
    ) -> AppResult<Vec<ModelDescriptor>> {
        if kind == "anthropic" {
            return Ok(vec![
                ModelDescriptor {
                    id: "claude-sonnet-4-20250514".into(),
                    name: "Claude Sonnet 4".into(),
                    kind: "text".into(),
                },
                ModelDescriptor {
                    id: "claude-3-7-sonnet-latest".into(),
                    name: "Claude 3.7 Sonnet".into(),
                    kind: "text".into(),
                },
            ]);
        }
        if kind == "gemini" {
            return Ok(vec![
                ModelDescriptor {
                    id: "gemini-2.5-pro".into(),
                    name: "Gemini 2.5 Pro".into(),
                    kind: "text".into(),
                },
                ModelDescriptor {
                    id: "gemini-2.5-flash".into(),
                    name: "Gemini 2.5 Flash".into(),
                    kind: "text".into(),
                },
            ]);
        }

        let url = format!("{}/models", base_url.trim_end_matches('/'));
        let mut req = self.http.get(&url);
        if kind != "ollama" && !api_key.is_empty() {
            req = req.header("Authorization", format!("Bearer {api_key}"));
        }
        let resp = req.send().await?;
        if !resp.status().is_success() {
            return Err(AppError::Upstream(format!(
                "读取模型列表失败 (HTTP {})",
                resp.status()
            )));
        }
        let body: Value = resp.json().await?;
        let mut list = Vec::new();
        if let Some(arr) = body.get("data").and_then(Value::as_array) {
            for item in arr {
                if let Some(id) = item.get("id").and_then(Value::as_str) {
                    let lower = id.to_lowercase();
                    let m_kind = if lower.contains("image")
                        || lower.contains("dall-e")
                        || lower.contains("flux")
                        || lower.contains("cogview")
                        || lower.contains("seedream")
                    {
                        "image"
                    } else {
                        "text"
                    };
                    list.push(ModelDescriptor {
                        id: id.to_string(),
                        name: id.to_string(),
                        kind: m_kind.to_string(),
                    });
                }
            }
        }
        Ok(list)
    }

    /// 统一执行文本对话/流式改写（支持 Cat API / OpenAI Compatible / Ollama / Anthropic / Gemini）。
    pub async fn stream_or_complete_chat<F>(
        &self,
        db: &Database,
        vault: &Vault,
        task_role: &str,
        messages: Vec<ChatMessage>,
        override_temp: Option<f64>,
        mut on_delta: F,
    ) -> AppResult<String>
    where
        F: FnMut(&str, &str),
    {
        let (provider_id, model_id, temp, max_tokens) = resolve_route(db, task_role)?;
        let (kind, base_url, nonce, cipher) = db.with_conn(|conn| {
            conn.query_row(
                "SELECT provider_kind, base_url, nonce_b64, ciphertext_b64 FROM credential_vault WHERE id = ?1",
                params![provider_id],
                |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, String>(3)?)),
            )
            .map_err(|_| AppError::Validation("所选模型供应商不存在，请先在「模型网关」配置 Cat API 或 BYOK 模型".into()))
        })?;

        let api_key = if kind == "ollama" {
            String::new()
        } else {
            vault.open(&format!("provider:{provider_id}"), &nonce, &cipher)?
        };
        let temperature = override_temp.unwrap_or(temp);

        if kind == "anthropic" {
            return self
                .call_anthropic(&base_url, &api_key, &model_id, &messages, temperature, max_tokens, &mut on_delta)
                .await;
        }
        if kind == "gemini" {
            return self
                .call_gemini(&base_url, &api_key, &model_id, &messages, temperature, &mut on_delta)
                .await;
        }

        // OpenAI Compatible & Cat API & Ollama SSE Stream
        let endpoint = format!("{}/chat/completions", base_url.trim_end_matches('/'));
        let mut req = self.http.post(&endpoint).json(&json!({
            "model": model_id,
            "messages": messages,
            "temperature": temperature,
            "max_tokens": max_tokens,
            "stream": true
        }));
        if !api_key.is_empty() {
            req = req.header("Authorization", format!("Bearer {api_key}"));
        }

        let resp = req.send().await?;
        if !resp.status().is_success() {
            let status = resp.status();
            let err_body = resp.text().await.unwrap_or_default();
            return Err(AppError::Upstream(format!(
                "模型请求返回 HTTP {status}: {err_body}"
            )));
        }

        let content_type = resp
            .headers()
            .get("content-type")
            .and_then(|v| v.to_str().ok())
            .unwrap_or("")
            .to_lowercase();

        if !content_type.contains("event-stream") {
            let val: Value = resp.json().await?;
            let text = val
                .pointer("/choices/0/message/content")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            on_delta(&text, "");
            return Ok(text);
        }

        let mut full_text = String::new();
        let mut buffer = String::new();
        let mut stream = resp.bytes_stream();

        while let Some(chunk) = stream.next().await {
            let bytes = chunk?;
            buffer.push_str(&String::from_utf8_lossy(&bytes));
            while let Some(pos) = buffer.find('\n') {
                let line = buffer[..pos].trim().to_string();
                buffer = buffer[pos + 1..].to_string();
                if let Some(payload) = line.strip_prefix("data:") {
                    let data_str = payload.trim();
                    if data_str == "[DONE]" || data_str.is_empty() {
                        continue;
                    }
                    if let Ok(val) = serde_json::from_str::<Value>(data_str) {
                        let delta = val
                            .pointer("/choices/0/delta/content")
                            .and_then(Value::as_str)
                            .unwrap_or("");
                        let reasoning = val
                            .pointer("/choices/0/delta/reasoning_content")
                            .and_then(Value::as_str)
                            .unwrap_or("");
                        if !delta.is_empty() || !reasoning.is_empty() {
                            full_text.push_str(delta);
                            on_delta(delta, reasoning);
                        }
                    }
                }
            }
        }

        Ok(full_text)
    }

    async fn call_anthropic<F>(
        &self,
        base_url: &str,
        api_key: &str,
        model: &str,
        messages: &[ChatMessage],
        temperature: f64,
        max_tokens: i64,
        on_delta: &mut F,
    ) -> AppResult<String>
    where
        F: FnMut(&str, &str),
    {
        let system_prompt: String = messages
            .iter()
            .filter(|m| m.role == "system")
            .map(|m| m.content.as_str())
            .collect::<Vec<_>>()
            .join("\n\n");
        let user_msgs: Vec<Value> = messages
            .iter()
            .filter(|m| m.role != "system")
            .map(|m| json!({ "role": if m.role == "assistant" { "assistant" } else { "user" }, "content": m.content }))
            .collect();

        let root = base_url.trim_end_matches('/').trim_end_matches("/v1");
        let resp = self
            .http
            .post(format!("{root}/v1/messages"))
            .header("x-api-key", api_key)
            .header("anthropic-version", "2023-06-01")
            .json(&json!({
                "model": model,
                "system": system_prompt,
                "messages": user_msgs,
                "temperature": temperature,
                "max_tokens": max_tokens,
            }))
            .send()
            .await?;

        if !resp.status().is_success() {
            let status = resp.status();
            let txt = resp.text().await.unwrap_or_default();
            return Err(AppError::Upstream(format!("Anthropic HTTP {status}: {txt}")));
        }
        let val: Value = resp.json().await?;
        let text = val
            .pointer("/content/0/text")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        on_delta(&text, "");
        Ok(text)
    }

    async fn call_gemini<F>(
        &self,
        base_url: &str,
        api_key: &str,
        model: &str,
        messages: &[ChatMessage],
        temperature: f64,
        on_delta: &mut F,
    ) -> AppResult<String>
    where
        F: FnMut(&str, &str),
    {
        let combined = messages
            .iter()
            .map(|m| format!("[{}]\n{}", m.role.to_uppercase(), m.content))
            .collect::<Vec<_>>()
            .join("\n\n");
        let root = base_url.trim_end_matches('/');
        let url = format!("{root}/models/{model}:generateContent");
        let resp = self
            .http
            .post(&url)
            .header("x-goog-api-key", api_key)
            .json(&json!({
                "contents": [{ "parts": [{ "text": combined }] }],
                "generationConfig": { "temperature": temperature }
            }))
            .send()
            .await?;

        if !resp.status().is_success() {
            let status = resp.status();
            let txt = resp.text().await.unwrap_or_default();
            return Err(AppError::Upstream(format!("Gemini HTTP {status}: {txt}")));
        }
        let val: Value = resp.json().await?;
        let text = val
            .pointer("/candidates/0/content/parts/0/text")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        on_delta(&text, "");
        Ok(text)
    }

    /// 调用 Cat API `/v1/images/generations` 或 OpenAI 兼容生图接口生成封面/配图。
    pub async fn generate_image(
        &self,
        db: &Database,
        vault: &Vault,
        prompt: &str,
        size: &str,
    ) -> AppResult<String> {
        let (provider_id, model_id, _, _) = resolve_route(db, "image")?;
        let (kind, base_url, nonce, cipher) = db.with_conn(|conn| {
            conn.query_row(
                "SELECT provider_kind, base_url, nonce_b64, ciphertext_b64 FROM credential_vault WHERE id = ?1",
                params![provider_id],
                |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, String>(3)?)),
            )
            .map_err(|_| AppError::Validation("尚未配置生图模型供应商".into()))
        })?;

        let api_key = if kind == "ollama" {
            String::new()
        } else {
            vault.open(&format!("provider:{provider_id}"), &nonce, &cipher)?
        };

        let endpoint = format!("{}/images/generations", base_url.trim_end_matches('/'));
        let resp = self
            .http
            .post(&endpoint)
            .header("Authorization", format!("Bearer {api_key}"))
            .json(&json!({
                "model": model_id,
                "prompt": prompt,
                "n": 1,
                "size": if size.is_empty() { "1024x1024" } else { size },
            }))
            .send()
            .await?;

        if !resp.status().is_success() {
            let status = resp.status();
            let txt = resp.text().await.unwrap_or_default();
            return Err(AppError::Upstream(format!("生图接口返回 HTTP {status}: {txt}")));
        }

        let body: Value = resp.json().await?;
        if let Some(url) = body.pointer("/data/0/url").and_then(Value::as_str) {
            return Ok(url.to_string());
        }
        if let Some(b64) = body.pointer("/data/0/b64_json").and_then(Value::as_str) {
            return Ok(format!("data:image/png;base64,{b64}"));
        }
        Err(AppError::Upstream("生图接口未返回有效图片 URL 或 Base64".into()))
    }
}

pub fn save_byok_provider(
    db: &Database,
    vault: &Vault,
    id_opt: Option<String>,
    provider_kind: &str,
    label: &str,
    base_url: &str,
    api_key: &str,
    models: Vec<ModelDescriptor>,
    set_default: bool,
) -> AppResult<ProviderView> {
    let valid_kinds = ["cat_api", "openai_compat", "anthropic", "gemini", "ollama"];
    if !valid_kinds.contains(&provider_kind) {
        return Err(AppError::Validation(format!(
            "不支持的供应商协议类型: {provider_kind}"
        )));
    }
    let (_, normalized_url) = AuthGateway::validate_origin_and_v1(base_url)?;
    let id = id_opt
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| format!("byok-{}", uuid::Uuid::new_v4().simple()));
    let secret_to_seal = if provider_kind == "ollama" && api_key.trim().is_empty() {
        "ollama_local_no_key"
    } else {
        api_key.trim()
    };
    save_provider_internal(
        db,
        vault,
        &id,
        provider_kind,
        label.trim(),
        &normalized_url,
        secret_to_seal,
        &models,
        &json!({ "grant_mode": "manual_byok" }),
        set_default,
    )
}

#[allow(clippy::too_many_arguments)]
fn save_provider_internal(
    db: &Database,
    vault: &Vault,
    id: &str,
    provider_kind: &str,
    label: &str,
    base_url: &str,
    raw_key: &str,
    models: &[ModelDescriptor],
    meta: &Value,
    assign_default_routes: bool,
) -> AppResult<ProviderView> {
    let aad = format!("provider:{id}");
    let sealed = vault.seal(&aad, raw_key)?;
    let preview = if provider_kind == "ollama" && raw_key == "ollama_local_no_key" {
        "本机免密直连".to_string()
    } else {
        sealed.preview
    };
    let now = Utc::now().to_rfc3339();
    let models_json = serde_json::to_string(models)?;
    let meta_json = serde_json::to_string(meta)?;

    db.with_conn(|conn| {
        conn.execute(
            "INSERT INTO credential_vault
             (id, provider_kind, label, base_url, nonce_b64, ciphertext_b64, key_preview, models_json, meta_json, is_active, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, 1, ?10, ?10)
             ON CONFLICT(id) DO UPDATE SET
               provider_kind = excluded.provider_kind,
               label = excluded.label,
               base_url = excluded.base_url,
               nonce_b64 = excluded.nonce_b64,
               ciphertext_b64 = excluded.ciphertext_b64,
               key_preview = excluded.key_preview,
               models_json = excluded.models_json,
               meta_json = excluded.meta_json,
               is_active = 1,
               updated_at = excluded.updated_at",
            params![
                id,
                provider_kind,
                if label.is_empty() { "自定义模型服务" } else { label },
                base_url,
                sealed.nonce_b64,
                sealed.ciphertext_b64,
                preview,
                models_json,
                meta_json,
                now
            ],
        )?;

        if assign_default_routes {
            if let Some(text_model) = models.iter().find(|m| m.kind == "text") {
                for role in ["rewrite", "summarize", "compliance"] {
                    conn.execute(
                        "INSERT INTO model_routes (task_role, provider_id, model_id, temperature, max_tokens, updated_at)
                         VALUES (?1, ?2, ?3, 0.7, 4096, ?4)
                         ON CONFLICT(task_role) DO UPDATE SET
                           provider_id = excluded.provider_id,
                           model_id = excluded.model_id,
                           updated_at = excluded.updated_at",
                        params![role, id, text_model.id, now],
                    )?;
                }
            }
            if let Some(img_model) = models.iter().find(|m| m.kind == "image") {
                conn.execute(
                    "INSERT INTO model_routes (task_role, provider_id, model_id, temperature, max_tokens, updated_at)
                     VALUES ('image', ?1, ?2, 0.7, 1024, ?3)
                     ON CONFLICT(task_role) DO UPDATE SET
                       provider_id = excluded.provider_id,
                       model_id = excluded.model_id,
                       updated_at = excluded.updated_at",
                    params![id, img_model.id, now],
                )?;
            }
        }
        Ok(())
    })?;

    get_provider_view(db, id)
}

pub fn list_providers(db: &Database) -> AppResult<Vec<ProviderView>> {
    db.with_conn(|conn| {
        let mut stmt = conn.prepare(
            "SELECT id, provider_kind, label, base_url, key_preview, models_json, meta_json, is_active, updated_at
             FROM credential_vault ORDER BY updated_at DESC",
        )?;
        let rows = stmt.query_map([], |r| {
            let models_str: String = r.get(5)?;
            let meta_str: String = r.get(6)?;
            Ok(ProviderView {
                id: r.get(0)?,
                provider_kind: r.get(1)?,
                label: r.get(2)?,
                base_url: r.get(3)?,
                key_preview: r.get(4)?,
                models: serde_json::from_str(&models_str).unwrap_or_default(),
                meta: serde_json::from_str(&meta_str).unwrap_or_else(|_| json!({})),
                is_active: r.get::<_, i64>(7)? != 0,
                updated_at: r.get(8)?,
            })
        })?;
        let mut out = Vec::new();
        for item in rows {
            out.push(item?);
        }
        Ok(out)
    })
}

pub fn get_provider_view(db: &Database, id: &str) -> AppResult<ProviderView> {
    list_providers(db)?
        .into_iter()
        .find(|p| p.id == id)
        .ok_or_else(|| AppError::NotFound(format!("未找到供应商: {id}")))
}

pub fn delete_provider(db: &Database, id: &str) -> AppResult<()> {
    db.with_conn(|conn| {
        conn.execute("DELETE FROM credential_vault WHERE id = ?1", params![id])?;
        conn.execute("DELETE FROM model_routes WHERE provider_id = ?1", params![id])?;
        Ok(())
    })
}

pub fn list_routes(db: &Database) -> AppResult<Vec<ModelRouteView>> {
    db.with_conn(|conn| {
        let mut stmt = conn.prepare(
            "SELECT task_role, provider_id, model_id, temperature, max_tokens FROM model_routes",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok(ModelRouteView {
                task_role: r.get(0)?,
                provider_id: r.get(1)?,
                model_id: r.get(2)?,
                temperature: r.get(3)?,
                max_tokens: r.get(4)?,
            })
        })?;
        let mut out = Vec::new();
        for item in rows {
            out.push(item?);
        }
        Ok(out)
    })
}

pub fn upsert_route(
    db: &Database,
    task_role: &str,
    provider_id: &str,
    model_id: &str,
    temperature: f64,
    max_tokens: i64,
) -> AppResult<Vec<ModelRouteView>> {
    let valid_roles = ["rewrite", "summarize", "image", "compliance"];
    if !valid_roles.contains(&task_role) {
        return Err(AppError::Validation(format!("未知的模型路由角色: {task_role}")));
    }
    let now = Utc::now().to_rfc3339();
    db.with_conn(|conn| {
        conn.execute(
            "INSERT INTO model_routes (task_role, provider_id, model_id, temperature, max_tokens, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT(task_role) DO UPDATE SET
               provider_id = excluded.provider_id,
               model_id = excluded.model_id,
               temperature = excluded.temperature,
               max_tokens = excluded.max_tokens,
               updated_at = excluded.updated_at",
            params![task_role, provider_id, model_id, temperature, max_tokens, now],
        )?;
        Ok(())
    })?;
    list_routes(db)
}

fn resolve_route(db: &Database, task_role: &str) -> AppResult<(String, String, f64, i64)> {
    db.with_conn(|conn| {
        if let Ok(found) = conn.query_row(
            "SELECT provider_id, model_id, temperature, max_tokens FROM model_routes WHERE task_role = ?1",
            params![task_role],
            |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, f64>(2)?, r.get::<_, i64>(3)?)),
        ) {
            return Ok(found);
        }
        // Fallback to rewrite route if specific role not configured
        conn.query_row(
            "SELECT provider_id, model_id, temperature, max_tokens FROM model_routes WHERE task_role = 'rewrite'",
            [],
            |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, f64>(2)?, r.get::<_, i64>(3)?)),
        )
        .map_err(|_| AppError::Validation("尚未配置可用的 AI 模型，请先前往「模型网关」完成 Cat API 一键授权或添加 BYOK 模型".into()))
    })
}

fn default_cat_fallback_models() -> Vec<ModelDescriptor> {
    vec![
        ModelDescriptor {
            id: "deepseek-v3".into(),
            name: "DeepSeek V3（通用写作与改写）".into(),
            kind: "text".into(),
        },
        ModelDescriptor {
            id: "seedream-5.5".into(),
            name: "Seedream 5.5（公众号封面与配图）".into(),
            kind: "image".into(),
        },
    ]
}

pub fn open_system_browser(url: &str) -> AppResult<()> {
    let parsed = Url::parse(url).map_err(|_| AppError::Security("拒绝打开非法 URL".into()))?;
    if !matches!(parsed.scheme(), "https" | "http") {
        return Err(AppError::Security("仅允许在系统浏览器打开 HTTP/HTTPS 链接".into()));
    }
    #[cfg(target_os = "macos")]
    {
        Command::new("open").arg(url).spawn()?;
    }
    #[cfg(target_os = "windows")]
    {
        Command::new("rundll32")
            .args(["url.dll,FileProtocolHandler", url])
            .spawn()?;
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        Command::new("xdg-open").arg(url).spawn()?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn origin_validation_blocks_insecure_remote_and_embedded_credentials() {
        // Remote HTTP must be blocked
        assert!(AuthGateway::validate_origin_and_v1("http://cat.example.com").is_err());
        // Embedded credentials must be blocked
        assert!(AuthGateway::validate_origin_and_v1("https://admin:pw@cat.example.com").is_err());
        // Localhost HTTP is permitted for local cat-api dev
        let (origin, v1) = AuthGateway::validate_origin_and_v1("http://127.0.0.1:9000").unwrap();
        assert_eq!(origin, "http://127.0.0.1:9000");
        assert_eq!(v1, "http://127.0.0.1:9000/v1");
    }

    #[test]
    fn byok_provider_saves_zero_plaintext_and_routes_correctly() {
        let tmp = tempfile::tempdir().unwrap();
        let db = Database::in_memory(tmp.path().to_path_buf()).unwrap();
        let vault = Vault::ephemeral();

        let view = save_byok_provider(
            &db,
            &vault,
            Some("deepseek-custom".into()),
            "openai_compat",
            "DeepSeek 官方直连",
            "https://api.deepseek.com/v1",
            "sk-secret-deepseek-9988776655",
            vec![ModelDescriptor {
                id: "deepseek-chat".into(),
                name: "DeepSeek Chat".into(),
                kind: "text".into(),
            }],
            true,
        )
        .unwrap();

        assert_eq!(view.key_preview, "sk-sec…6655");
        assert!(!serde_json::to_string(&view).unwrap().contains("998877"));

        let routes = list_routes(&db).unwrap();
        assert!(routes.iter().any(|r| r.task_role == "rewrite" && r.model_id == "deepseek-chat"));
    }
}
