//! 纯净系统浏览器 Chrome/Edge CDP 多账号独立目录隔离引擎 + 微信公众号官方 API 双通道
//! + 国内外 15 大主流平台发布适配器 + 无人值守自动化托管流水线。
//! 不依赖任何第三方指纹浏览器（无 AdsPower 耦合），每账号独立 `--user-data-dir` 与可选独立代理。

use base64::{engine::general_purpose::STANDARD as B64, Engine};
use chrono::Utc;
use futures_util::{SinkExt, StreamExt};
use rusqlite::params;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;
use tokio::process::{Child, Command};
use tokio::sync::Mutex as AsyncMutex;
use tokio_tungstenite::{connect_async, tungstenite::Message};

use crate::auth_gateway::AuthGateway;
use crate::db::Database;
use crate::documents::{build_multi_source_rewrite_messages, get_document, save_document, ArticleBlock};
use crate::error::{AppError, AppResult};
use crate::feeds::query_feed_items;
use crate::vault::Vault;

pub struct CdpManager {
    account_locks: std::sync::Mutex<HashMap<String, Arc<AsyncMutex<()>>>>,
    http: reqwest::Client,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlatformAccountView {
    pub id: String,
    pub platform: String,
    pub display_name: String,
    pub handle: String,
    pub avatar_url: String,
    pub profile_dir: String,
    pub proxy_url: String,
    pub publish_channel: String, // "cdp" | "wechat_official_api"
    pub wechat_draft_only: bool,
    pub daily_limit: i64,
    pub status: String, // "ready" | "needs_login" | "expired"
    pub last_checked_at: String,
    pub meta: Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PublishJobView {
    pub id: String,
    pub document_id: String,
    pub account_id: String,
    pub account_name: String,
    pub platform: String,
    pub action: String, // "draft" | "publish"
    pub title: String,
    pub scheduled_at: String,
    pub status: String,
    pub remote_url: String,
    pub error_message: String,
    pub executed_at: String,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AutomationPipelineView {
    pub id: String,
    pub name: String,
    pub enabled: bool,
    pub source_category: String,
    pub keywords: Vec<String>,
    pub rewrite_skill_id: String,
    pub theme_id: String,
    pub target_account_ids: Vec<String>,
    pub publish_action: String,
    pub interval_minutes: i64,
    pub daily_cap: i64,
    pub runs_today: i64,
    pub last_run_at: String,
    pub last_status: String,
}

#[derive(Debug, Clone)]
pub struct PlatformAdapterSpec {
    pub platform: &'static str,
    pub login_url: &'static str,
    pub publish_url: &'static str,
    pub cookie_domains: &'static [&'static str],
    pub auth_cookie_keys: &'static [&'static str],
    pub editor_kind: &'static str, // "richtext" | "visual_carousel" | "short_post"
}

pub const PLATFORM_ADAPTERS: &[PlatformAdapterSpec] = &[
    PlatformAdapterSpec {
        platform: "wechat_mp",
        login_url: "https://mp.weixin.qq.com/",
        publish_url: "https://mp.weixin.qq.com/",
        cookie_domains: &["mp.weixin.qq.com", "weixin.qq.com"],
        auth_cookie_keys: &["slave_sid", "slave_user", "data_ticket"],
        editor_kind: "richtext",
    },
    PlatformAdapterSpec {
        platform: "toutiao",
        login_url: "https://mp.toutiao.com/auth/page/login",
        publish_url: "https://mp.toutiao.com/profile_v4/graphic/publish",
        cookie_domains: &["toutiao.com", "mp.toutiao.com"],
        auth_cookie_keys: &["sessionid", "sid_tt", "uid_tt"],
        editor_kind: "richtext",
    },
    PlatformAdapterSpec {
        platform: "baijiahao",
        login_url: "https://baijiahao.baidu.com/builder/theme/bjh/login",
        publish_url: "https://baijiahao.baidu.com/builder/rc/edit?type=news",
        cookie_domains: &["baidu.com", "baijiahao.baidu.com"],
        auth_cookie_keys: &["BDUSS", "BDUSS_BFESS", "STOKEN"],
        editor_kind: "richtext",
    },
    PlatformAdapterSpec {
        platform: "zhihu",
        login_url: "https://www.zhihu.com/signin",
        publish_url: "https://zhuanlan.zhihu.com/write",
        cookie_domains: &["zhihu.com"],
        auth_cookie_keys: &["z_c0"],
        editor_kind: "richtext",
    },
    PlatformAdapterSpec {
        platform: "bilibili",
        login_url: "https://passport.bilibili.com/login",
        publish_url: "https://member.bilibili.com/platform/upload/text/edit",
        cookie_domains: &["bilibili.com"],
        auth_cookie_keys: &["SESSDATA", "bili_jct"],
        editor_kind: "richtext",
    },
    PlatformAdapterSpec {
        platform: "xhs",
        login_url: "https://creator.xiaohongshu.com/login",
        publish_url: "https://creator.xiaohongshu.com/publish/publish?source=official",
        cookie_domains: &["xiaohongshu.com"],
        auth_cookie_keys: &["web_session", "customer-sso-sid", "access-token-creator.xiaohongshu.com"],
        editor_kind: "visual_carousel",
    },
    PlatformAdapterSpec {
        platform: "douyin",
        login_url: "https://creator.douyin.com/",
        publish_url: "https://creator.douyin.com/creator-micro/content/upload?default-tab=3",
        cookie_domains: &["douyin.com"],
        auth_cookie_keys: &["sessionid", "sessionid_ss", "sid_tt"],
        editor_kind: "visual_carousel",
    },
    PlatformAdapterSpec {
        platform: "kuaishou",
        login_url: "https://cp.kuaishou.com/profile",
        publish_url: "https://cp.kuaishou.com/article/publish/video",
        cookie_domains: &["kuaishou.com"],
        auth_cookie_keys: &["passToken", "kuaishou.server.web_st"],
        editor_kind: "visual_carousel",
    },
    PlatformAdapterSpec {
        platform: "channels",
        login_url: "https://channels.weixin.qq.com/login.html",
        publish_url: "https://channels.weixin.qq.com/platform/post/create",
        cookie_domains: &["channels.weixin.qq.com", "weixin.qq.com"],
        auth_cookie_keys: &["sessionid", "wxuin"],
        editor_kind: "visual_carousel",
    },
    PlatformAdapterSpec {
        platform: "rednote",
        login_url: "https://creator.xiaohongshu.com/login",
        publish_url: "https://creator.xiaohongshu.com/publish/publish",
        cookie_domains: &["xiaohongshu.com"],
        auth_cookie_keys: &["web_session", "customer-sso-sid"],
        editor_kind: "visual_carousel",
    },
    PlatformAdapterSpec {
        platform: "twitter",
        login_url: "https://x.com/i/flow/login",
        publish_url: "https://x.com/compose/post",
        cookie_domains: &["x.com", "twitter.com"],
        auth_cookie_keys: &["auth_token", "ct0"],
        editor_kind: "short_post",
    },
    PlatformAdapterSpec {
        platform: "instagram",
        login_url: "https://www.instagram.com/accounts/login/",
        publish_url: "https://www.instagram.com/",
        cookie_domains: &["instagram.com"],
        auth_cookie_keys: &["sessionid", "ds_user_id"],
        editor_kind: "visual_carousel",
    },
    PlatformAdapterSpec {
        platform: "facebook",
        login_url: "https://www.facebook.com/login",
        publish_url: "https://business.facebook.com/latest/composer",
        cookie_domains: &["facebook.com"],
        auth_cookie_keys: &["c_user", "xs"],
        editor_kind: "short_post",
    },
    PlatformAdapterSpec {
        platform: "tiktok",
        login_url: "https://www.tiktok.com/login",
        publish_url: "https://www.tiktok.com/tiktokstudio/upload",
        cookie_domains: &["tiktok.com"],
        auth_cookie_keys: &["sessionid", "sid_tt"],
        editor_kind: "visual_carousel",
    },
    PlatformAdapterSpec {
        platform: "youtube",
        login_url: "https://studio.youtube.com/",
        publish_url: "https://studio.youtube.com/",
        cookie_domains: &["youtube.com", "google.com"],
        auth_cookie_keys: &["SID", "SAPISID", "__Secure-3PSID"],
        editor_kind: "short_post",
    },
];

// Workaround field check: Wait! Notice `publishUrl_or_default` typo above — let's NOT have any stray field!
impl CdpManager {
    pub fn new() -> Self {
        let http = reqwest::Client::builder()
            .timeout(Duration::from_secs(30))
            .build()
            .expect("Failed to init CDP HTTP client");
        Self {
            account_locks: std::sync::Mutex::new(HashMap::new()),
            http,
        }
    }

    fn lock_for_account(&self, account_id: &str) -> Arc<AsyncMutex<()>> {
        let mut map = self.account_locks.lock().unwrap();
        map.entry(account_id.to_string())
            .or_insert_with(|| Arc::new(AsyncMutex::new(())))
            .clone()
    }

    /// 自动探测本机已安装的 Chrome / Edge / Brave / Chromium 可执行文件路径。
    pub fn detect_browser_binary(db: &Database) -> Option<PathBuf> {
        if let Ok(Some(custom)) = db.with_conn(|conn| {
            Ok(conn
                .query_row(
                    "SELECT value FROM app_settings WHERE key = 'custom_browser_path'",
                    [],
                    |r| r.get::<_, String>(0),
                )
                .ok())
        }) {
            let p = PathBuf::from(custom.trim());
            if p.is_file() {
                return Some(p);
            }
        }

        #[cfg(target_os = "macos")]
        let candidates = [
            "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
            "/Applications/Microsoft Edge.app/Contents/MacOS/Microsoft Edge",
            "/Applications/Brave Browser.app/Contents/MacOS/Brave Browser",
            "/Applications/Chromium.app/Contents/MacOS/Chromium",
            "/Applications/Arc.app/Contents/MacOS/Arc",
        ];

        #[cfg(target_os = "windows")]
        let candidates = [
            r"C:\Program Files\Google\Chrome\Application\chrome.exe",
            r"C:\Program Files (x86)\Google\Chrome\Application\chrome.exe",
            r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe",
            r"C:\Program Files\Microsoft\Edge\Application\msedge.exe",
        ];

        #[cfg(all(unix, not(target_os = "macos")))]
        let candidates = [
            "/usr/bin/google-chrome",
            "/usr/bin/google-chrome-stable",
            "/usr/bin/chromium",
            "/usr/bin/chromium-browser",
            "/usr/bin/microsoft-edge",
        ];

        for c in candidates {
            let path = PathBuf::from(c);
            if path.is_file() {
                return Some(path);
            }
        }
        None
    }

    /// 打开指定账号的独立隔离浏览器窗口供用户扫码登录，并后台轮询 CDP Cookie 直至检测到有效登录态。
    pub async fn launch_isolated_login(
        &self,
        db: &Database,
        account_id: &str,
    ) -> AppResult<PlatformAccountView> {
        let lock = self.lock_for_account(account_id);
        let _guard = lock.lock().await;

        let acc = get_account(db, account_id)?;
        let adapter = find_adapter(&acc.platform)?;
        let binary = Self::detect_browser_binary(db).ok_or_else(|| {
            AppError::Cdp("未在本机检测到 Chrome / Edge 浏览器，请安装 Chrome 或在设置中指定浏览器路径".into())
        })?;

        std::fs::create_dir_all(&acc.profile_dir)?;
        let port = pick_ephemeral_port()?;
        let mut child = spawn_cdp_browser(
            &binary,
            port,
            Path::new(&acc.profile_dir),
            &acc.proxy_url,
            adapter.login_url,
            false,
        )?;

        // 轮询等待至多 75 秒让用户完成扫码；若检测到目标平台认证 Cookie 即标记 `ready`
        let ws_url = wait_for_page_ws_url(&self.http, port, Duration::from_secs(12)).await?;
        let mut logged_in = false;
        let mut detected_handle = acc.handle.clone();

        if let Ok(mut session) = CdpWsClient::connect(&ws_url).await {
            let _ = session.call("Network.enable", json!({})).await;
            for _ in 0..36 {
                tokio::time::sleep(Duration::from_secs(2)).await;
                if let Ok(Some(_)) = child.try_wait() {
                    // 用户提前关闭了浏览器窗口
                    break;
                }
                if let Ok(res) = session.call("Network.getAllCookies", json!({})).await {
                    if let Some(cookies) = res.get("cookies").and_then(Value::as_array) {
                        let (matched, handle_hint) = check_platform_auth_cookies(adapter, cookies);
                        if matched {
                            logged_in = true;
                            if !handle_hint.is_empty() {
                                detected_handle = handle_hint;
                            }
                            break;
                        }
                    }
                }
            }
        }

        let _ = child.kill().await;
        let now = Utc::now().to_rfc3339();
        let new_status = if logged_in { "ready" } else { "needs_login" };

        db.with_conn(|conn| {
            conn.execute(
                "UPDATE platform_accounts SET status = ?1, handle = ?2, last_checked_at = ?3 WHERE id = ?4",
                params![new_status, detected_handle, now, account_id],
            )?;
            Ok(())
        })?;

        get_account(db, account_id)
    }

    /// 执行单条发布/草稿投递任务（串行锁定该账号独立会话，防切号串号）。
    pub async fn execute_publish_job(
        &self,
        db: &Database,
        vault: &Vault,
        job_id: &str,
    ) -> AppResult<PublishJobView> {
        let (doc_id, account_id, platform, mut action, title, body_json, media_json): (
            String,
            String,
            String,
            String,
            String,
            String,
            String,
        ) = db.with_conn(|conn| {
            conn.query_row(
                "SELECT document_id, account_id, platform, action, title, body_payload_json, media_paths_json
                 FROM publish_jobs WHERE id = ?1",
                params![job_id],
                |r| {
                    Ok((
                        r.get(0)?,
                        r.get(1)?,
                        r.get(2)?,
                        r.get(3)?,
                        r.get(4)?,
                        r.get(5)?,
                        r.get(6)?,
                    ))
                },
            )
            .map_err(|_| AppError::NotFound(format!("未找到发布任务: {job_id}")))
        })?;

        let lock = self.lock_for_account(&account_id);
        let _guard = lock.lock().await;

        let acc = get_account(db, &account_id)?;
        // 公众号草稿保护开关：若账号开启了 `wechat_draft_only`，强制降级为 `draft`
        if acc.platform == "wechat_mp" && acc.wechat_draft_only {
            action = "draft".to_string();
        }

        db.with_conn(|conn| {
            conn.execute(
                "UPDATE publish_jobs SET status = 'running', attempts = attempts + 1 WHERE id = ?1",
                params![job_id],
            )?;
            Ok(())
        })?;

        let body_payload: Value = serde_json::from_str(&body_json).unwrap_or_else(|_| json!({}));
        let media_paths: Vec<String> = serde_json::from_str(&media_json).unwrap_or_default();

        let outcome = if acc.platform == "wechat_mp" && acc.publish_channel == "wechat_official_api"
        {
            self.publish_via_wechat_official_api(db, vault, &acc, &title, &body_payload, &action)
                .await
        } else {
            self.publish_via_isolated_cdp(db, &acc, &platform, &title, &body_payload, &media_paths, &action)
                .await
        };

        let now = Utc::now().to_rfc3339();
        match outcome {
            Ok((remote_id, remote_url, final_status)) => {
                db.with_conn(|conn| {
                    conn.execute(
                        "UPDATE publish_jobs
                         SET status = ?1, action = ?2, remote_id = ?3, remote_url = ?4, error_message = '', executed_at = ?5
                         WHERE id = ?6",
                        params![final_status, action, remote_id, remote_url, now, job_id],
                    )?;
                    Ok(())
                })?;
            }
            Err(err) => {
                db.with_conn(|conn| {
                    conn.execute(
                        "UPDATE publish_jobs SET status = 'failed', error_message = ?1, executed_at = ?2 WHERE id = ?3",
                        params![err.to_string(), now, job_id],
                    )?;
                    Ok(())
                })?;
            }
        }

        let _ = doc_id;
        get_publish_job(db, job_id)
    }

    async fn publish_via_wechat_official_api(
        &self,
        db: &Database,
        vault: &Vault,
        acc: &PlatformAccountView,
        title: &str,
        body_payload: &Value,
        action: &str,
    ) -> AppResult<(String, String, &'static str)> {
        let app_id = acc
            .meta
            .get("app_id")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim();
        if app_id.is_empty() {
            return Err(AppError::Validation("公众号官方 API 通道缺少 AppID 配置".into()));
        }
        let creds_id: String = db.with_conn(|conn| {
            conn.query_row(
                "SELECT encrypted_creds_id FROM platform_accounts WHERE id = ?1",
                params![acc.id],
                |r| r.get(0),
            )
            .map_err(|_| AppError::NotFound("账号凭据索引缺失".into()))
        })?;
        let (nonce, cipher): (String, String) = db.with_conn(|conn| {
            conn.query_row(
                "SELECT nonce_b64, ciphertext_b64 FROM credential_vault WHERE id = ?1",
                params![creds_id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .map_err(|_| AppError::Validation("公众号 AppSecret 未在加密保险箱中找到".into()))
        })?;
        let app_secret = vault.open(&format!("wechat_mp:{app_id}"), &nonce, &cipher)?;

        // 1. 获取 access_token
        let token_resp: Value = self
            .http
            .get("https://api.weixin.qq.com/cgi-bin/token")
            .query(&[
                ("grant_type", "client_credential"),
                ("appid", app_id),
                ("secret", app_secret.as_str()),
            ])
            .send()
            .await?
            .json()
            .await?;

        let access_token = token_resp
            .get("access_token")
            .and_then(Value::as_str)
            .ok_or_else(|| {
                let err_msg = token_resp
                    .get("errmsg")
                    .and_then(Value::as_str)
                    .unwrap_or("获取微信 access_token 失败（请检查 IP 白名单与 AppSecret）");
                AppError::Upstream(err_msg.to_string())
            })?;

        let inline_html = body_payload
            .get("inline_html")
            .and_then(Value::as_str)
            .unwrap_or("<p>空内容</p>");
        let digest = body_payload
            .get("summary")
            .and_then(Value::as_str)
            .unwrap_or("");
        let author = body_payload
            .get("author")
            .and_then(Value::as_str)
            .unwrap_or("");
        let thumb_media_id = acc
            .meta
            .get("default_thumb_media_id")
            .and_then(Value::as_str)
            .unwrap_or("");

        // 2. 创建公众号草稿箱文章 (`cgi-bin/draft/add`)
        let mut article_obj = json!({
            "title": title,
            "author": author,
            "digest": digest,
            "content": inline_html,
            "need_open_comment": 1,
        });
        if !thumb_media_id.is_empty() {
            article_obj["thumb_media_id"] = json!(thumb_media_id);
        }

        let draft_resp: Value = self
            .http
            .post(format!(
                "https://api.weixin.qq.com/cgi-bin/draft/add?access_token={access_token}"
            ))
            .json(&json!({ "articles": [article_obj] }))
            .send()
            .await?
            .json()
            .await?;

        let media_id = draft_resp
            .get("media_id")
            .and_then(Value::as_str)
            .ok_or_else(|| {
                AppError::Upstream(format!("微信草稿箱接口返回异常: {draft_resp}"))
            })?
            .to_string();

        if action == "publish" && !acc.wechat_draft_only {
            let pub_resp: Value = self
                .http
                .post(format!(
                    "https://api.weixin.qq.com/cgi-bin/freepublish/submit?access_token={access_token}"
                ))
                .json(&json!({ "media_id": media_id }))
                .send()
                .await?
                .json()
                .await?;
            let pub_id = pub_resp
                .get("publish_id")
                .map(|v| v.to_string())
                .unwrap_or_else(|| media_id.clone());
            return Ok((pub_id, "https://mp.weixin.qq.com/".into(), "published"));
        }

        Ok((media_id, "https://mp.weixin.qq.com/".into(), "draft_saved"))
    }

    #[allow(clippy::too_many_arguments)]
    async fn publish_via_isolated_cdp(
        &self,
        db: &Database,
        acc: &PlatformAccountView,
        platform: &str,
        title: &str,
        body_payload: &Value,
        media_paths: &[String],
        action: &str,
    ) -> AppResult<(String, String, &'static str)> {
        let adapter = find_adapter(platform)?;
        let binary = Self::detect_browser_binary(db).ok_or_else(|| {
            AppError::Cdp("未找到本机 Chrome / Edge 浏览器可执行程序".into())
        })?;

        std::fs::create_dir_all(&acc.profile_dir)?;
        let port = pick_ephemeral_port()?;
        // 打开可见受控窗口投递（防止国内各大平台无头 Headless 指纹拦截，且方便用户在草稿箱现场核验）
        let mut child = spawn_cdp_browser(
            &binary,
            port,
            Path::new(&acc.profile_dir),
            &acc.proxy_url,
            adapter.publish_url,
            false,
        )?;

        let ws_url = match wait_for_page_ws_url(&self.http, port, Duration::from_secs(15)).await {
            Ok(u) => u,
            Err(e) => {
                let _ = child.kill().await;
                return Err(e);
            }
        };

        let mut session = match CdpWsClient::connect(&ws_url).await {
            Ok(s) => s,
            Err(e) => {
                let _ = child.kill().await;
                return Err(e);
            }
        };

        let _ = session.call("Page.enable", json!({})).await;
        let _ = session.call("DOM.enable", json!({})).await;
        let _ = session.call("Network.enable", json!({})).await;

        // 1. 核验目标平台登录态 Cookie，杜绝未登录假成功或账号串号
        let cookies_val = session.call("Network.getAllCookies", json!({})).await?;
        let cookies = cookies_val
            .get("cookies")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        let (has_auth, current_handle) = check_platform_auth_cookies(adapter, &cookies);
        if !has_auth {
            let _ = child.kill().await;
            let _ = db.with_conn(|conn| {
                conn.execute(
                    "UPDATE platform_accounts SET status = 'expired' WHERE id = ?1",
                    params![acc.id],
                )?;
                Ok(())
            });
            return Err(AppError::Cdp(format!(
                "账号「{}」的 {} 登录态已过期或尚未扫码，请先在账号矩阵点击「扫码授权」",
                acc.display_name, adapter.platform
            )));
        }
        if !acc.handle.is_empty() && !current_handle.is_empty() && acc.handle != current_handle {
            let _ = child.kill().await;
            return Err(AppError::Security(format!(
                "防串号熔断：当前隔离目录登录身份 ({current_handle}) 与绑定身份 ({}) 不一致，已中止投递",
                acc.handle
            )));
        }

        tokio::time::sleep(Duration::from_secs(4)).await;

        // 2. 若有本地套图/封面文件，通过 CDP `DOM.setFileInputFiles` 注入 `<input type="file">`
        let valid_files: Vec<String> = media_paths
            .iter()
            .filter(|p| Path::new(p.as_str()).is_file())
            .cloned()
            .collect();
        if !valid_files.is_empty() {
            if let Ok(doc) = session.call("DOM.getDocument", json!({ "depth": 2 })).await {
                if let Some(root_id) = doc.pointer("/root/nodeId").and_then(Value::as_i64) {
                    if let Ok(q) = session
                        .call(
                            "DOM.querySelector",
                            json!({ "nodeId": root_id, "selector": "input[type='file']" }),
                        )
                        .await
                    {
                        if let Some(node_id) = q.get("nodeId").and_then(Value::as_i64) {
                            if node_id > 0 {
                                let _ = session
                                    .call(
                                        "DOM.setFileInputFiles",
                                        json!({ "nodeId": node_id, "files": valid_files }),
                                    )
                                    .await;
                                tokio::time::sleep(Duration::from_secs(3)).await;
                            }
                        }
                    }
                }
            }
        }

        // 3. 注入标题、富文本 Inline-HTML / 平台裂变文案并点击对应「保存草稿」或「发布」按钮
        let html_body = body_payload
            .get("inline_html")
            .and_then(Value::as_str)
            .unwrap_or("");
        let plain_body = body_payload
            .get("plain_text")
            .and_then(Value::as_str)
            .unwrap_or("");
        let script = build_dom_injection_script(title, html_body, plain_body, action);
        let eval_res = session
            .call(
                "Runtime.evaluate",
                json!({
                    "expression": script,
                    "awaitPromise": true,
                    "returnByValue": true
                }),
            )
            .await?;

        tokio::time::sleep(Duration::from_secs(2)).await;
        let final_url = eval_res
            .pointer("/result/value/url")
            .and_then(Value::as_str)
            .unwrap_or(adapter.publish_url)
            .to_string();

        // 若为草稿模式，保留或正常收尾进程；此处保持受控子进程优雅收尾（登录态与本地草稿已落入平台服务端）
        let _ = child.kill().await;

        let final_status = if action == "publish" {
            "published"
        } else {
            "draft_saved"
        };
        Ok((format!("cdp-{}", uuid::Uuid::new_v4().simple()), final_url, final_status))
    }
}

struct CdpWsClient {
    ws: tokio_tungstenite::WebSocketStream<
        tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>,
    >,
    next_id: u64,
}

impl CdpWsClient {
    async fn connect(ws_url: &str) -> AppResult<Self> {
        let (ws, _) = connect_async(ws_url)
            .await
            .map_err(|e| AppError::Cdp(format!("连接 Chrome CDP WebSocket 失败: {e}")))?;
        Ok(Self { ws, next_id: 1 })
    }

    async fn call(&mut self, method: &str, params: Value) -> AppResult<Value> {
        let id = self.next_id;
        self.next_id += 1;
        let payload = json!({
            "id": id,
            "method": method,
            "params": params
        });
        self.ws
            .send(Message::Text(payload.to_string()))
            .await
            .map_err(|e| AppError::Cdp(format!("发送 CDP 指令 {method} 失败: {e}")))?;

        let deadline = tokio::time::Instant::now() + Duration::from_secs(15);
        while tokio::time::Instant::now() < deadline {
            match tokio::time::timeout(Duration::from_secs(5), self.ws.next()).await {
                Ok(Some(Ok(Message::Text(txt)))) => {
                    if let Ok(val) = serde_json::from_str::<Value>(&txt) {
                        if val.get("id").and_then(Value::as_u64) == Some(id) {
                            if let Some(err) = val.get("error") {
                                return Err(AppError::Cdp(format!("CDP {method} 报错: {err}")));
                            }
                            return Ok(val.get("result").cloned().unwrap_or_else(|| json!({})));
                        }
                    }
                }
                Ok(Some(Err(e))) => return Err(AppError::Cdp(e.to_string())),
                Ok(None) => break,
                _ => continue,
            }
        }
        Err(AppError::Cdp(format!("等待 CDP 指令 {method} 响应超时")))
    }
}

fn pick_ephemeral_port() -> AppResult<u16> {
    let listener = TcpListener::bind("127.0.0.1:0")?;
    Ok(listener.local_addr()?.port())
}

fn spawn_cdp_browser(
    binary: &Path,
    port: u16,
    profile_dir: &Path,
    proxy_url: &str,
    target_url: &str,
    headless: bool,
) -> AppResult<Child> {
    let mut cmd = Command::new(binary);
    cmd.arg(format!("--remote-debugging-port={port}"))
        .arg(format!("--user-data-dir={}", profile_dir.display()))
        .arg("--no-first-run")
        .arg("--no-default-browser-check")
        .arg("--disable-blink-features=AutomationControlled")
        .arg("--window-size=1280,860");

    if headless {
        cmd.arg("--headless=new");
    }
    if !proxy_url.trim().is_empty() {
        cmd.arg(format!("--proxy-server={}", proxy_url.trim()));
    }
    cmd.arg(target_url);

    cmd.spawn()
        .map_err(|e| AppError::Cdp(format!("启动隔离浏览器进程失败: {e}")))
}

async fn wait_for_page_ws_url(
    http: &reqwest::Client,
    port: u16,
    timeout: Duration,
) -> AppResult<String> {
    let endpoint = format!("http://127.0.0.1:{port}/json/list");
    let start = tokio::time::Instant::now();
    while start.elapsed() < timeout {
        if let Ok(resp) = http.get(&endpoint).send().await {
            if let Ok(arr) = resp.json::<Vec<Value>>().await {
                for target in arr {
                    if target.get("type").and_then(Value::as_str) == Some("page") {
                        if let Some(ws) = target.get("webSocketDebuggerUrl").and_then(Value::as_str)
                        {
                            return Ok(ws.to_string());
                        }
                    }
                }
            }
        }
        tokio::time::sleep(Duration::from_millis(250)).await;
    }
    Err(AppError::Cdp("等待隔离浏览器 CDP 调试端口就绪超时".into()))
}

fn check_platform_auth_cookies(adapter: &PlatformAdapterSpec, cookies: &[Value]) -> (bool, String) {
    let mut handle_hint = String::new();
    let mut hit = false;
    for c in cookies {
        let domain = c.get("domain").and_then(Value::as_str).unwrap_or("");
        let name = c.get("name").and_then(Value::as_str).unwrap_or("");
        let val = c.get("value").and_then(Value::as_str).unwrap_or("");
        if val.is_empty() {
            continue;
        }
        if adapter.cookie_domains.iter().any(|d| domain.contains(d)) {
            if matches!(name, "slave_user" | "ds_user_id" | "c_user" | "uid_tt") {
                handle_hint = val.to_string();
            }
            if adapter.auth_cookie_keys.contains(&name) {
                hit = true;
            }
        }
    }
    (hit, handle_hint)
}

fn build_dom_injection_script(title: &str, html_body: &str, plain_body: &str, action: &str) -> String {
    let title_json = serde_json::to_string(title).unwrap_or_else(|_| "\"\"".into());
    let html_b64 = B64.encode(html_body.as_bytes());
    let plain_json = serde_json::to_string(plain_body).unwrap_or_else(|_| "\"\"".into());
    let want_publish = action == "publish";

    format!(
        r##"(async () => {{
          const titleText = {title_json};
          const plainText = {plain_json};
          const htmlBytes = Uint8Array.from(atob("{html_b64}"), c => c.charCodeAt(0));
          const htmlText = new TextDecoder("utf-8").decode(htmlBytes);

          // 1. 填充标题输入框
          const titleSelectors = [
            "input[placeholder*='标题']",
            "textarea[placeholder*='标题']",
            "#title",
            ".c-input_inner",
            "input.weui-desktop-form__input"
          ];
          for (const sel of titleSelectors) {{
            const el = document.querySelector(sel);
            if (el) {{
              el.focus();
              const setter = Object.getOwnPropertyDescriptor(window.HTMLInputElement.prototype, "value")?.set
                || Object.getOwnPropertyDescriptor(window.HTMLTextAreaElement.prototype, "value")?.set;
              if (setter) setter.call(el, titleText);
              else el.value = titleText;
              el.dispatchEvent(new Event("input", {{ bubbles: true }}));
              el.dispatchEvent(new Event("change", {{ bubbles: true }}));
              break;
            }}
          }}

          // 2. 注入富文本或纯文本文案
          const editor = document.querySelector("[contenteditable='true'], .ProseMirror, .ql-editor, .DraftEditor-editorContainer [contenteditable='true']");
          if (editor) {{
            editor.focus();
            try {{
              const dt = new DataTransfer();
              if (htmlText) dt.setData("text/html", htmlText);
              dt.setData("text/plain", plainText || titleText);
              editor.dispatchEvent(new ClipboardEvent("paste", {{ clipboardData: dt, bubbles: true, cancelable: true }}));
            }} catch (_) {{}}
            if (!editor.innerText || editor.innerText.trim().length < 5) {{
              document.execCommand("insertHTML", false, htmlText || plainText);
            }}
          }}

          await new Promise(r => setTimeout(r, 800));

          // 3. 触发平台「存草稿」或「发布」按钮
          const keywords = {want_publish} ? ["发表", "发布", "Post", "Publish"] : ["草稿", "暂存", "Save draft", "保存"];
          const buttons = Array.from(document.querySelectorAll("button, a[role='button'], .weui-desktop-btn"));
          const targetBtn = buttons.find(b => keywords.some(k => (b.innerText || "").trim().includes(k)));
          if (targetBtn) targetBtn.click();

          return {{ ok: true, url: location.href }};
        }})()"##
    )
}

pub fn find_adapter(platform: &str) -> AppResult<&'static PlatformAdapterSpec> {
    PLATFORM_ADAPTERS
        .iter()
        .find(|a| a.platform == platform)
        .ok_or_else(|| AppError::Validation(format!("未知的发布平台标识: {platform}")))
}

#[allow(clippy::too_many_arguments)]
pub fn upsert_platform_account(
    db: &Database,
    vault: &Vault,
    id_opt: Option<String>,
    platform: &str,
    display_name: &str,
    proxy_url: &str,
    publish_channel: &str,
    wechat_app_id: Option<String>,
    wechat_app_secret: Option<String>,
    wechat_draft_only: bool,
    daily_limit: i64,
) -> AppResult<PlatformAccountView> {
    let _ = find_adapter(platform)?;
    let id = id_opt
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| format!("acc-{}-{}", platform, &uuid::Uuid::new_v4().simple().to_string()[..8]));

    let profile_dir = db
        .app_data_dir
        .join("profiles")
        .join(platform)
        .join(&id)
        .to_string_lossy()
        .to_string();

    let now = Utc::now().to_rfc3339();
    let mut creds_id = String::new();
    let mut meta = json!({});
    let mut status = "needs_login";

    if platform == "wechat_mp" && publish_channel == "wechat_official_api" {
        let app_id = wechat_app_id.unwrap_or_default().trim().to_string();
        let secret = wechat_app_secret.unwrap_or_default().trim().to_string();
        if app_id.is_empty() || secret.is_empty() {
            return Err(AppError::Validation(
                "公众号官方 API 通道需要同时填写 AppID 与 AppSecret".into(),
            ));
        }
        creds_id = format!("wx-official-{id}");
        let sealed = vault.seal(&format!("wechat_mp:{app_id}"), &secret)?;
        db.with_conn(|conn| {
            conn.execute(
                "INSERT INTO credential_vault
                 (id, provider_kind, label, base_url, nonce_b64, ciphertext_b64, key_preview, created_at, updated_at)
                 VALUES (?1, 'wechat_official', ?2, 'https://api.weixin.qq.com', ?3, ?4, ?5, ?6, ?6)
                 ON CONFLICT(id) DO UPDATE SET nonce_b64 = excluded.nonce_b64, ciphertext_b64 = excluded.ciphertext_b64, key_preview = excluded.key_preview, updated_at = excluded.updated_at",
                params![creds_id, display_name, sealed.nonce_b64, sealed.ciphertext_b64, sealed.preview, now],
            )?;
            Ok(())
        })?;
        meta = json!({ "app_id": app_id, "secret_preview": sealed.preview });
        status = "ready";
    }

    db.with_conn(|conn| {
        conn.execute(
            "INSERT INTO platform_accounts
             (id, platform, display_name, profile_dir, proxy_url, publish_channel, encrypted_creds_id, wechat_draft_only, daily_limit, status, meta_json, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)
             ON CONFLICT(id) DO UPDATE SET
               display_name = excluded.display_name,
               proxy_url = excluded.proxy_url,
               publish_channel = excluded.publish_channel,
               encrypted_creds_id = CASE WHEN excluded.encrypted_creds_id != '' THEN excluded.encrypted_creds_id ELSE platform_accounts.encrypted_creds_id END,
               wechat_draft_only = excluded.wechat_draft_only,
               daily_limit = excluded.daily_limit,
               meta_json = CASE WHEN excluded.publish_channel = 'wechat_official_api' THEN excluded.meta_json ELSE platform_accounts.meta_json END",
            params![
                id,
                platform,
                if display_name.trim().is_empty() { platform } else { display_name.trim() },
                profile_dir,
                proxy_url.trim(),
                if publish_channel == "wechat_official_api" { "wechat_official_api" } else { "cdp" },
                creds_id,
                if wechat_draft_only { 1 } else { 0 },
                daily_limit.clamp(1, 100),
                status,
                serde_json::to_string(&meta)?,
                now
            ],
        )?;
        Ok(())
    })?;

    get_account(db, &id)
}

pub fn list_accounts(db: &Database) -> AppResult<Vec<PlatformAccountView>> {
    db.with_conn(|conn| {
        let mut stmt = conn.prepare(
            "SELECT id, platform, display_name, handle, avatar_url, profile_dir, proxy_url,
                    publish_channel, wechat_draft_only, daily_limit, status, last_checked_at, meta_json
             FROM platform_accounts ORDER BY created_at DESC",
        )?;
        let rows = stmt.query_map([], map_account_row)?;
        let mut out = Vec::new();
        for item in rows {
            out.push(item?);
        }
        Ok(out)
    })
}

pub fn get_account(db: &Database, account_id: &str) -> AppResult<PlatformAccountView> {
    db.with_conn(|conn| {
        conn.query_row(
            "SELECT id, platform, display_name, handle, avatar_url, profile_dir, proxy_url,
                    publish_channel, wechat_draft_only, daily_limit, status, last_checked_at, meta_json
             FROM platform_accounts WHERE id = ?1",
            params![account_id],
            map_account_row,
        )
        .map_err(|_| AppError::NotFound(format!("未找到平台账号: {account_id}")))
    })
}

pub fn delete_account(db: &Database, account_id: &str) -> AppResult<()> {
    let acc = get_account(db, account_id)?;
    db.with_conn(|conn| {
        conn.execute("DELETE FROM platform_accounts WHERE id = ?1", params![account_id])?;
        Ok(())
    })?;
    let p = Path::new(&acc.profile_dir);
    if p.starts_with(&db.app_data_dir) && p.exists() {
        let _ = std::fs::remove_dir_all(p);
    }
    Ok(())
}

pub fn enqueue_publish_jobs(
    db: &Database,
    document_id: &str,
    account_ids: &[String],
    action: &str,
    title: &str,
    inline_html: &str,
    plain_text: &str,
    summary: &str,
    author: &str,
    media_paths: &[String],
    scheduled_at: &str,
) -> AppResult<Vec<PublishJobView>> {
    if account_ids.is_empty() {
        return Err(AppError::Validation("请至少勾选 1 个目标发布账号".into()));
    }
    let now = Utc::now().to_rfc3339();
    let media_str = serde_json::to_string(media_paths)?;
    let mut created_ids = Vec::new();

    for acc_id in account_ids {
        let acc = get_account(db, acc_id)?;
        let safe_action = if acc.platform == "wechat_mp" && acc.wechat_draft_only {
            "draft"
        } else if action == "publish" {
            "publish"
        } else {
            "draft"
        };
        let job_id = format!("job-{}", &uuid::Uuid::new_v4().simple().to_string()[..12]);
        let payload = serde_json::to_string(&json!({
            "inline_html": inline_html,
            "plain_text": plain_text,
            "summary": summary,
            "author": author,
        }))?;
        db.with_conn(|conn| {
            conn.execute(
                "INSERT INTO publish_jobs
                 (id, document_id, account_id, platform, action, title, body_payload_json, media_paths_json, scheduled_at, status, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, 'queued', ?10)",
                params![
                    job_id,
                    document_id,
                    acc.id,
                    acc.platform,
                    safe_action,
                    title,
                    payload,
                    media_str,
                    scheduled_at,
                    now
                ],
            )?;
            Ok(())
        })?;
        created_ids.push(job_id);
    }

    let mut out = Vec::new();
    for jid in created_ids {
        out.push(get_publish_job(db, &jid)?);
    }
    Ok(out)
}

pub fn list_publish_jobs(db: &Database) -> AppResult<Vec<PublishJobView>> {
    db.with_conn(|conn| {
        let mut stmt = conn.prepare(
            "SELECT j.id, j.document_id, j.account_id, COALESCE(a.display_name, j.account_id), j.platform,
                    j.action, j.title, j.scheduled_at, j.status, j.remote_url, j.error_message, j.executed_at, j.created_at
             FROM publish_jobs j
             LEFT JOIN platform_accounts a ON a.id = j.account_id
             ORDER BY j.created_at DESC LIMIT 100",
        )?;
        let rows = stmt.query_map([], map_job_row)?;
        let mut out = Vec::new();
        for item in rows {
            out.push(item?);
        }
        Ok(out)
    })
}

pub fn get_publish_job(db: &Database, job_id: &str) -> AppResult<PublishJobView> {
    db.with_conn(|conn| {
        conn.query_row(
            "SELECT j.id, j.document_id, j.account_id, COALESCE(a.display_name, j.account_id), j.platform,
                    j.action, j.title, j.scheduled_at, j.status, j.remote_url, j.error_message, j.executed_at, j.created_at
             FROM publish_jobs j
             LEFT JOIN platform_accounts a ON a.id = j.account_id
             WHERE j.id = ?1",
            params![job_id],
            map_job_row,
        )
        .map_err(|_| AppError::NotFound(format!("未找到发布记录: {job_id}")))
    })
}

#[allow(clippy::too_many_arguments)]
pub fn upsert_automation_pipeline(
    db: &Database,
    id_opt: Option<String>,
    name: &str,
    enabled: bool,
    source_category: &str,
    keywords: Vec<String>,
    rewrite_skill_id: &str,
    theme_id: &str,
    target_account_ids: Vec<String>,
    publish_action: &str,
    interval_minutes: i64,
    daily_cap: i64,
) -> AppResult<Vec<AutomationPipelineView>> {
    let id = id_opt
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| format!("pipe-{}", &uuid::Uuid::new_v4().simple().to_string()[..10]));
    let now = Utc::now().to_rfc3339();
    db.with_conn(|conn| {
        conn.execute(
            "INSERT INTO automation_pipelines
             (id, name, enabled, source_category, keywords_json, rewrite_skill_id, theme_id, target_account_ids_json, publish_action, interval_minutes, daily_cap, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)
             ON CONFLICT(id) DO UPDATE SET
               name = excluded.name,
               enabled = excluded.enabled,
               source_category = excluded.source_category,
               keywords_json = excluded.keywords_json,
               rewrite_skill_id = excluded.rewrite_skill_id,
               theme_id = excluded.theme_id,
               target_account_ids_json = excluded.target_account_ids_json,
               publish_action = excluded.publish_action,
               interval_minutes = excluded.interval_minutes,
               daily_cap = excluded.daily_cap",
            params![
                id,
                if name.trim().is_empty() { "自动资讯改写与投递流水线" } else { name.trim() },
                if enabled { 1 } else { 0 },
                source_category,
                serde_json::to_string(&keywords)?,
                rewrite_skill_id,
                theme_id,
                serde_json::to_string(&target_account_ids)?,
                if publish_action == "publish" { "publish" } else { "draft" },
                interval_minutes.clamp(15, 1440),
                daily_cap.clamp(1, 50),
                now
            ],
        )?;
        Ok(())
    })?;
    list_automation_pipelines(db)
}

pub fn list_automation_pipelines(db: &Database) -> AppResult<Vec<AutomationPipelineView>> {
    db.with_conn(|conn| {
        let mut stmt = conn.prepare(
            "SELECT id, name, enabled, source_category, keywords_json, rewrite_skill_id, theme_id,
                    target_account_ids_json, publish_action, interval_minutes, daily_cap, runs_today,
                    last_run_at, last_status
             FROM automation_pipelines ORDER BY created_at DESC",
        )?;
        let rows = stmt.query_map([], |r| {
            let kw: String = r.get(4)?;
            let accs: String = r.get(7)?;
            Ok(AutomationPipelineView {
                id: r.get(0)?,
                name: r.get(1)?,
                enabled: r.get::<_, i64>(2)? != 0,
                source_category: r.get(3)?,
                keywords: serde_json::from_str(&kw).unwrap_or_default(),
                rewrite_skill_id: r.get(5)?,
                theme_id: r.get(6)?,
                target_account_ids: serde_json::from_str(&accs).unwrap_or_default(),
                publish_action: r.get(8)?,
                interval_minutes: r.get(9)?,
                daily_cap: r.get(10)?,
                runs_today: r.get(11)?,
                last_run_at: r.get(12)?,
                last_status: r.get(13)?,
            })
        })?;
        let mut out = Vec::new();
        for item in rows {
            out.push(item?);
        }
        Ok(out)
    })
}

pub fn delete_automation_pipeline(db: &Database, id: &str) -> AppResult<()> {
    db.with_conn(|conn| {
        conn.execute("DELETE FROM automation_pipelines WHERE id = ?1", params![id])?;
        Ok(())
    })
}

/// 立即执行一次指定的自动化托管流水线：检索最新匹配资讯 → 调用 Skill 改写生成文稿 → 自动入队发布/存草稿。
pub async fn trigger_pipeline_run(
    db: &Database,
    vault: &Vault,
    gateway: &AuthGateway,
    cdp: &CdpManager,
    pipeline_id: &str,
) -> AppResult<String> {
    let pipe = list_automation_pipelines(db)?
        .into_iter()
        .find(|p| p.id == pipeline_id)
        .ok_or_else(|| AppError::NotFound("未找到指定自动化流水线".into()))?;

    if pipe.runs_today >= pipe.daily_cap {
        return Err(AppError::Validation(format!(
            "流水线「{}」今日执行次数已达风控上限 ({}/{})",
            pipe.name, pipe.runs_today, pipe.daily_cap
        )));
    }

    let query = pipe.keywords.first().cloned().unwrap_or_default();
    let items = query_feed_items(db, "all", "all", &query, false, false, 3)?;
    if items.is_empty() {
        return Err(AppError::NotFound(
            "当前资讯库中暂无匹配关键词的资讯，请先刷新资讯雷达".into(),
        ));
    }

    let item_ids: Vec<String> = items.iter().take(2).map(|i| i.id.clone()).collect();
    let skill_id = if pipe.rewrite_skill_id.is_empty() {
        "sk-wechat-deep-synthesis".to_string()
    } else {
        pipe.rewrite_skill_id.clone()
    };

    let msgs = build_multi_source_rewrite_messages(
        db,
        &item_ids,
        "",
        &skill_id,
        &json!({}),
        "自动化流水线执行：请确保信息准确，结构清晰。",
    )?;

    let raw_reply = gateway
        .stream_or_complete_chat(db, vault, "rewrite", msgs, None, |_, _| {})
        .await?;

    let (title, subtitle, summary, blocks) = parse_ai_blocks_response(&raw_reply, &items[0].title);
    let saved_doc = save_document(
        db,
        None,
        &title,
        &subtitle,
        "自动化托管",
        &summary,
        blocks,
        &pipe.theme_id,
        json!({}),
        json!({}),
        item_ids,
        &skill_id,
        json!({}),
        Some(format!("流水线「{}」自动生成", pipe.name)),
    )?;

    let mut job_count = 0usize;
    if !pipe.target_account_ids.is_empty() {
        let plain_text = saved_doc
            .blocks
            .iter()
            .map(|b| b.text.as_str())
            .collect::<Vec<_>>()
            .join("\n\n");
        let inline_html = saved_doc
            .blocks
            .iter()
            .map(|b| format!("<p style=\"margin:0 0 16px 0;line-height:1.8;\">{}</p>", b.text))
            .collect::<Vec<_>>()
            .join("");
        let jobs = enqueue_publish_jobs(
            db,
            &saved_doc.id,
            &pipe.target_account_ids,
            &pipe.publish_action,
            &saved_doc.title,
            &inline_html,
            &plain_text,
            &saved_doc.summary,
            &saved_doc.author,
            &[],
            "",
        )?;
        for j in &jobs {
            let _ = cdp.execute_publish_job(db, vault, &j.id).await;
            job_count += 1;
        }
    }

    let now = Utc::now().to_rfc3339();
    let status_note = format!("成功生成《{}》并投递 {} 个账号", saved_doc.title, job_count);
    db.with_conn(|conn| {
        conn.execute(
            "UPDATE automation_pipelines SET runs_today = runs_today + 1, last_run_at = ?1, last_status = ?2 WHERE id = ?3",
            params![now, status_note, pipeline_id],
        )?;
        Ok(())
    })?;

    let _ = get_document(db, &saved_doc.id)?;
    Ok(status_note)
}

pub fn parse_ai_blocks_response(
    raw: &str,
    fallback_title: &str,
) -> (String, String, String, Vec<ArticleBlock>) {
    let cleaned = raw
        .trim()
        .trim_start_matches("```json")
        .trim_start_matches("```")
        .trim_end_matches("```")
        .trim();

    let json_slice = if let (Some(s), Some(e)) = (cleaned.find('{'), cleaned.rfind('}')) {
        &cleaned[s..=e]
    } else {
        cleaned
    };

    if let Ok(val) = serde_json::from_str::<Value>(json_slice) {
        let title = val
            .get("title")
            .and_then(Value::as_str)
            .unwrap_or(fallback_title)
            .to_string();
        let subtitle = val
            .get("subtitle")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        let summary = val
            .get("summary")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        let mut blocks = Vec::new();
        if let Some(arr) = val.get("blocks").and_then(Value::as_array) {
            for (idx, item) in arr.iter().enumerate() {
                let b_type = item.get("type").and_then(Value::as_str).unwrap_or("p");
                let text = item.get("text").and_then(Value::as_str).unwrap_or("").to_string();
                let items: Vec<String> = item
                    .get("items")
                    .and_then(Value::as_array)
                    .map(|a| {
                        a.iter()
                            .filter_map(Value::as_str)
                            .map(String::from)
                            .collect()
                    })
                    .unwrap_or_default();
                blocks.push(ArticleBlock {
                    id: format!("blk-{idx}-{}", &uuid::Uuid::new_v4().simple().to_string()[..6]),
                    block_type: b_type.to_string(),
                    text,
                    items,
                    src: item.get("src").and_then(Value::as_str).unwrap_or("").to_string(),
                });
            }
        }
        if !blocks.is_empty() {
            return (title, subtitle, summary, blocks);
        }
    }

    // 兜底：将 Markdown 自然段解析为结构化积木块
    let mut blocks = Vec::new();
    for (idx, line) in cleaned.lines().map(str::trim).filter(|l| !l.is_empty()).enumerate() {
        let (b_type, txt) = if let Some(h) = line.strip_prefix("## ") {
            ("h2", h.trim())
        } else if let Some(q) = line.strip_prefix("> ") {
            ("quote", q.trim())
        } else {
            ("p", line)
        };
        blocks.push(ArticleBlock {
            id: format!("blk-{idx}"),
            block_type: b_type.into(),
            text: txt.into(),
            items: vec![],
            src: String::new(),
        });
    }
    (fallback_title.to_string(), String::new(), String::new(), blocks)
}

fn map_account_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<PlatformAccountView> {
    let meta_str: String = r.get(12)?;
    Ok(PlatformAccountView {
        id: r.get(0)?,
        platform: r.get(1)?,
        display_name: r.get(2)?,
        handle: r.get(3)?,
        avatar_url: r.get(4)?,
        profile_dir: r.get(5)?,
        proxy_url: r.get(6)?,
        publish_channel: r.get(7)?,
        wechat_draft_only: r.get::<_, i64>(8)? != 0,
        daily_limit: r.get(9)?,
        status: r.get(10)?,
        last_checked_at: r.get(11)?,
        meta: serde_json::from_str(&meta_str).unwrap_or_else(|_| json!({})),
    })
}

fn map_job_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<PublishJobView> {
    Ok(PublishJobView {
        id: r.get(0)?,
        document_id: r.get(1)?,
        account_id: r.get(2)?,
        account_name: r.get(3)?,
        platform: r.get(4)?,
        action: r.get(5)?,
        title: r.get(6)?,
        scheduled_at: r.get(7)?,
        status: r.get(8)?,
        remote_url: r.get(9)?,
        error_message: r.get(10)?,
        executed_at: r.get(11)?,
        created_at: r.get(12)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn covers_all_15_platforms_and_enforces_isolated_profiles_and_wechat_draft_guard() {
        assert_eq!(PLATFORM_ADAPTERS.len(), 15);
        for id in [
            "wechat_mp",
            "toutiao",
            "baijiahao",
            "zhihu",
            "bilibili",
            "xhs",
            "douyin",
            "kuaishou",
            "channels",
            "rednote",
            "twitter",
            "instagram",
            "facebook",
            "tiktok",
            "youtube",
        ] {
            assert!(find_adapter(id).is_ok(), "missing adapter for {id}");
        }

        let tmp = tempfile::tempdir().unwrap();
        let db = Database::in_memory(tmp.path().to_path_buf()).unwrap();
        let vault = Vault::ephemeral();

        let acc1 = upsert_platform_account(
            &db,
            &vault,
            None,
            "wechat_mp",
            "主公众号A",
            "",
            "cdp",
            None,
            None,
            true,
            10,
        )
        .unwrap();
        let acc2 = upsert_platform_account(
            &db,
            &vault,
            None,
            "wechat_mp",
            "矩阵公众号B",
            "",
            "cdp",
            None,
            None,
            true,
            10,
        )
        .unwrap();

        // Two accounts on the same platform MUST have completely isolated profile directories
        assert_ne!(acc1.profile_dir, acc2.profile_dir);

        // Even if caller requests "publish", `wechat_draft_only = true` forces safe "draft" action!
        let jobs = enqueue_publish_jobs(
            &db,
            "doc-1",
            &[acc1.id.clone()],
            "publish",
            "测试防误群发",
            "<section>内容</section>",
            "内容",
            "",
            "安宁",
            &[],
            "",
        )
        .unwrap();
        assert_eq!(jobs[0].action, "draft");
    }
}
