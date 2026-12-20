pub mod auth_gateway;
pub mod cdp_publisher;
pub mod db;
pub mod documents;
#[cfg(test)]
mod e2e_tests;
pub mod error;
pub mod feeds;
pub mod skills;
pub mod vault;

use base64::{engine::general_purpose::STANDARD as B64, Engine};
use rusqlite::params;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::sync::Arc;
use tauri::{AppHandle, Emitter, Manager, State};

use crate::auth_gateway::{
    delete_provider, list_providers, list_routes, open_system_browser, save_byok_provider,
    upsert_route, AuthGateway, CatGrantPollOut, CatGrantStartOut, ChatMessage, LlmStreamEvent,
    ModelDescriptor, ModelRouteView, ProviderView,
};
use crate::cdp_publisher::{
    delete_account, delete_automation_pipeline, enqueue_publish_jobs, list_accounts,
    list_automation_pipelines, list_publish_jobs, parse_ai_blocks_response, trigger_pipeline_run,
    upsert_automation_pipeline, upsert_platform_account, AutomationPipelineView, CdpManager,
    PlatformAccountView, PublishJobView,
};
use crate::db::Database;
use crate::documents::{
    audit_document_compliance, build_multi_source_rewrite_messages, delete_document, get_document,
    list_document_versions, list_documents, restore_document_version, save_document, ArticleBlock,
    ComplianceReport, DocumentVersionView, DocumentView,
};
use crate::error::{AppError, AppResult};
use crate::feeds::{
    add_source, clear_basket, delete_source, export_opml, extract_item_fulltext, import_opml,
    list_sources, query_feed_items, refresh_all_feeds, set_item_flags, toggle_source, FeedItemView,
    RefreshSummary, RssSourceView,
};
use crate::skills::{
    build_style_extraction_messages, delete_skill, ensure_builtin_skills, install_from_github,
    list_skill_revisions, list_skills, rollback_skill_revision, upsert_skill_from_markdown,
    SkillRevisionView, SkillView,
};
use crate::vault::Vault;

pub struct AppState {
    pub db: Arc<Database>,
    pub vault: Arc<Vault>,
    pub gateway: Arc<AuthGateway>,
    pub cdp: Arc<CdpManager>,
}

#[derive(Debug, Serialize)]
pub struct BootstrapOut {
    pub cat_api_base_url: String,
    pub detected_browser: Option<String>,
    pub providers: Vec<ProviderView>,
    pub routes: Vec<ModelRouteView>,
    pub sources: Vec<RssSourceView>,
    pub skills: Vec<SkillView>,
    pub documents: Vec<DocumentView>,
    pub accounts: Vec<PlatformAccountView>,
}

#[tauri::command]
fn cmd_bootstrap(state: State<'_, AppState>) -> AppResult<BootstrapOut> {
    ensure_builtin_skills(&state.db)?;
    let cat_api_base_url: String = state.db.with_conn(|conn| {
        Ok(conn
            .query_row(
                "SELECT value FROM app_settings WHERE key = 'cat_api_base_url'",
                [],
                |r| r.get(0),
            )
            .unwrap_or_else(|_| "http://127.0.0.1:9000".into()))
    })?;
    let detected_browser = CdpManager::detect_browser_binary(&state.db)
        .map(|p| p.to_string_lossy().to_string());

    Ok(BootstrapOut {
        cat_api_base_url,
        detected_browser,
        providers: list_providers(&state.db)?,
        routes: list_routes(&state.db)?,
        sources: list_sources(&state.db)?,
        skills: list_skills(&state.db)?,
        documents: list_documents(&state.db)?,
        accounts: list_accounts(&state.db)?,
    })
}

// ==================== 1. Cat API 零信任授权 & BYOK 模型网关 ====================

#[tauri::command]
async fn cmd_start_cat_grant(
    state: State<'_, AppState>,
    base_url: String,
    device_label: String,
) -> AppResult<CatGrantStartOut> {
    state
        .gateway
        .start_cat_grant(&state.db, &base_url, &device_label, true)
        .await
}

#[tauri::command]
async fn cmd_poll_cat_grant(
    state: State<'_, AppState>,
    session_id: String,
) -> AppResult<CatGrantPollOut> {
    state
        .gateway
        .poll_cat_grant(&state.db, &state.vault, &session_id)
        .await
}

#[derive(Debug, Deserialize)]
pub struct SaveByokIn {
    pub id: Option<String>,
    pub provider_kind: String,
    pub label: String,
    pub base_url: String,
    pub api_key: String,
    pub models: Vec<ModelDescriptor>,
    pub set_default: bool,
}

#[tauri::command]
fn cmd_save_byok_provider(
    state: State<'_, AppState>,
    input: SaveByokIn,
) -> AppResult<ProviderView> {
    save_byok_provider(
        &state.db,
        &state.vault,
        input.id,
        &input.provider_kind,
        &input.label,
        &input.base_url,
        &input.api_key,
        input.models,
        input.set_default,
    )
}

#[tauri::command]
async fn cmd_sync_provider_remote(
    state: State<'_, AppState>,
    provider_id: String,
) -> AppResult<ProviderView> {
    state
        .gateway
        .sync_provider_remote(&state.db, &state.vault, &provider_id)
        .await
}

#[tauri::command]
fn cmd_delete_provider(state: State<'_, AppState>, provider_id: String) -> AppResult<()> {
    delete_provider(&state.db, &provider_id)
}

#[tauri::command]
fn cmd_list_providers_and_routes(
    state: State<'_, AppState>,
) -> AppResult<(Vec<ProviderView>, Vec<ModelRouteView>)> {
    Ok((list_providers(&state.db)?, list_routes(&state.db)?))
}

#[tauri::command]
fn cmd_upsert_model_route(
    state: State<'_, AppState>,
    task_role: String,
    provider_id: String,
    model_id: String,
    temperature: f64,
    max_tokens: i64,
) -> AppResult<Vec<ModelRouteView>> {
    upsert_route(
        &state.db,
        &task_role,
        &provider_id,
        &model_id,
        temperature,
        max_tokens,
    )
}

#[tauri::command]
async fn cmd_generate_image(
    state: State<'_, AppState>,
    prompt: String,
    size: String,
) -> AppResult<String> {
    state
        .gateway
        .generate_image(&state.db, &state.vault, &prompt, &size)
        .await
}

#[tauri::command]
fn cmd_open_external_url(url: String) -> AppResult<()> {
    open_system_browser(&url)
}

// ==================== 2. RSS / 广播 / 热榜资讯雷达 ====================

#[tauri::command]
fn cmd_list_feed_sources(state: State<'_, AppState>) -> AppResult<Vec<RssSourceView>> {
    list_sources(&state.db)
}

#[tauri::command]
fn cmd_add_feed_source(
    state: State<'_, AppState>,
    title: String,
    feed_url: String,
    site_url: String,
    category: String,
    kind: String,
) -> AppResult<RssSourceView> {
    add_source(&state.db, &title, &feed_url, &site_url, &category, &kind)
}

#[tauri::command]
fn cmd_delete_feed_source(state: State<'_, AppState>, source_id: String) -> AppResult<()> {
    delete_source(&state.db, &source_id)
}

#[tauri::command]
fn cmd_toggle_feed_source(
    state: State<'_, AppState>,
    source_id: String,
    enabled: bool,
) -> AppResult<()> {
    toggle_source(&state.db, &source_id, enabled)
}

#[tauri::command]
fn cmd_import_opml(state: State<'_, AppState>, opml_xml: String) -> AppResult<usize> {
    import_opml(&state.db, &opml_xml)
}

#[tauri::command]
fn cmd_export_opml(state: State<'_, AppState>) -> AppResult<String> {
    export_opml(&state.db)
}

#[tauri::command]
async fn cmd_refresh_feeds(
    state: State<'_, AppState>,
    only_kind: Option<String>,
) -> AppResult<RefreshSummary> {
    refresh_all_feeds(&state.db, only_kind).await
}

#[tauri::command]
fn cmd_query_feed_items(
    state: State<'_, AppState>,
    kind_filter: String,
    source_id: String,
    search_query: String,
    only_starred: bool,
    only_basket: bool,
    limit: usize,
) -> AppResult<Vec<FeedItemView>> {
    query_feed_items(
        &state.db,
        &kind_filter,
        &source_id,
        &search_query,
        only_starred,
        only_basket,
        limit.clamp(1, 200),
    )
}

#[tauri::command]
async fn cmd_extract_item_fulltext(
    state: State<'_, AppState>,
    item_id: String,
) -> AppResult<FeedItemView> {
    extract_item_fulltext(&state.db, &item_id).await
}

#[tauri::command]
fn cmd_set_item_flags(
    state: State<'_, AppState>,
    item_id: String,
    starred: Option<bool>,
    in_basket: Option<bool>,
) -> AppResult<FeedItemView> {
    set_item_flags(&state.db, &item_id, starred, in_basket)
}

#[tauri::command]
fn cmd_clear_basket(state: State<'_, AppState>) -> AppResult<()> {
    clear_basket(&state.db)
}

// ==================== 3. 开放式 Skills 引擎（自定义 + GitHub 下载） ====================

#[tauri::command]
fn cmd_list_skills(state: State<'_, AppState>) -> AppResult<Vec<SkillView>> {
    list_skills(&state.db)
}

#[tauri::command]
fn cmd_save_custom_skill(
    state: State<'_, AppState>,
    existing_id: Option<String>,
    raw_markdown: String,
    note: String,
) -> AppResult<SkillView> {
    upsert_skill_from_markdown(
        &state.db,
        existing_id,
        &raw_markdown,
        "custom",
        "",
        "",
        "main",
        "",
        if note.trim().is_empty() {
            "手动保存自定义 Skill"
        } else {
            note.trim()
        },
    )
}

#[tauri::command]
fn cmd_delete_skill(state: State<'_, AppState>, skill_id: String) -> AppResult<()> {
    delete_skill(&state.db, &skill_id)
}

#[tauri::command]
async fn cmd_install_github_skill(
    state: State<'_, AppState>,
    github_input: String,
) -> AppResult<Vec<SkillView>> {
    install_from_github(&state.db, &github_input).await
}

#[tauri::command]
fn cmd_list_skill_revisions(
    state: State<'_, AppState>,
    skill_id: String,
) -> AppResult<Vec<SkillRevisionView>> {
    list_skill_revisions(&state.db, &skill_id)
}

#[tauri::command]
fn cmd_rollback_skill_revision(
    state: State<'_, AppState>,
    skill_id: String,
    revision_id: String,
) -> AppResult<SkillView> {
    rollback_skill_revision(&state.db, &skill_id, &revision_id)
}

#[tauri::command]
async fn cmd_extract_style_skill(
    state: State<'_, AppState>,
    skill_name: String,
    sample_articles: Vec<String>,
) -> AppResult<SkillView> {
    let msgs = build_style_extraction_messages(&skill_name, &sample_articles)?;
    let reply = state
        .gateway
        .stream_or_complete_chat(&state.db, &state.vault, "rewrite", msgs, Some(0.5), |_, _| {})
        .await?;
    let cleaned = reply
        .trim()
        .trim_start_matches("```markdown")
        .trim_start_matches("```md")
        .trim_start_matches("```")
        .trim_end_matches("```")
        .trim();
    upsert_skill_from_markdown(
        &state.db,
        None,
        cleaned,
        "custom",
        "",
        "",
        "main",
        "",
        "由历史代表作自动提炼文风生成",
    )
}

// ==================== 4. 自由改写工作台、红绿 Diff 微操、版本时光机 & 合规体检 ====================

#[tauri::command]
fn cmd_list_documents(state: State<'_, AppState>) -> AppResult<Vec<DocumentView>> {
    list_documents(&state.db)
}

#[tauri::command]
fn cmd_get_document(state: State<'_, AppState>, doc_id: String) -> AppResult<DocumentView> {
    get_document(&state.db, &doc_id)
}

#[derive(Debug, Deserialize)]
pub struct SaveDocIn {
    pub id: Option<String>,
    pub title: String,
    pub subtitle: String,
    pub author: String,
    pub summary: String,
    pub blocks: Vec<ArticleBlock>,
    pub theme_id: String,
    pub theme_overrides: Value,
    pub cover_config: Value,
    pub source_item_ids: Vec<String>,
    pub active_skill_id: String,
    pub platform_variants: Value,
    pub snapshot_label: Option<String>,
}

#[tauri::command]
fn cmd_save_document(state: State<'_, AppState>, input: SaveDocIn) -> AppResult<DocumentView> {
    save_document(
        &state.db,
        input.id,
        &input.title,
        &input.subtitle,
        &input.author,
        &input.summary,
        input.blocks,
        &input.theme_id,
        input.theme_overrides,
        input.cover_config,
        input.source_item_ids,
        &input.active_skill_id,
        input.platform_variants,
        input.snapshot_label,
    )
}

#[tauri::command]
fn cmd_delete_document(state: State<'_, AppState>, doc_id: String) -> AppResult<()> {
    delete_document(&state.db, &doc_id)
}

#[tauri::command]
fn cmd_list_document_versions(
    state: State<'_, AppState>,
    doc_id: String,
) -> AppResult<Vec<DocumentVersionView>> {
    list_document_versions(&state.db, &doc_id)
}

#[tauri::command]
fn cmd_restore_document_version(
    state: State<'_, AppState>,
    doc_id: String,
    version_id: String,
) -> AppResult<DocumentView> {
    restore_document_version(&state.db, &doc_id, &version_id)
}

#[tauri::command]
fn cmd_audit_compliance(title: String, blocks: Vec<ArticleBlock>) -> AppResult<ComplianceReport> {
    Ok(audit_document_compliance(&title, &blocks))
}

#[derive(Debug, Deserialize)]
pub struct MultiSourceRewriteIn {
    pub stream_id: String,
    pub document_id: Option<String>,
    pub source_item_ids: Vec<String>,
    pub raw_reference_text: String,
    pub skill_id: String,
    pub variable_values: Value,
    pub custom_instruction: String,
    pub theme_id: String,
}

#[derive(Debug, Serialize)]
pub struct RewriteResultOut {
    pub document: DocumentView,
    pub title_candidates: Vec<String>,
    pub raw_output: String,
}

#[tauri::command]
async fn cmd_run_multi_source_rewrite(
    app: AppHandle,
    state: State<'_, AppState>,
    input: MultiSourceRewriteIn,
) -> AppResult<RewriteResultOut> {
    let msgs = build_multi_source_rewrite_messages(
        &state.db,
        &input.source_item_ids,
        &input.raw_reference_text,
        &input.skill_id,
        &input.variable_values,
        &input.custom_instruction,
    )?;

    let stream_id = input.stream_id.clone();
    let app_emitter = app.clone();
    let reply = state
        .gateway
        .stream_or_complete_chat(
            &state.db,
            &state.vault,
            "rewrite",
            msgs,
            None,
            |delta, reasoning| {
                let _ = app_emitter.emit(
                    "llm-stream-chunk",
                    LlmStreamEvent {
                        stream_id: stream_id.clone(),
                        delta: delta.to_string(),
                        reasoning_delta: reasoning.to_string(),
                        done: false,
                        error: None,
                    },
                );
            },
        )
        .await?;

    let _ = app.emit(
        "llm-stream-chunk",
        LlmStreamEvent {
            stream_id: input.stream_id,
            delta: String::new(),
            reasoning_delta: String::new(),
            done: true,
            error: None,
        },
    );

    let (title, subtitle, summary, blocks) = parse_ai_blocks_response(&reply, "新生成深度稿件");
    let mut title_candidates = Vec::new();
    if let (Some(s), Some(e)) = (reply.find('{'), reply.rfind('}')) {
        if let Ok(val) = serde_json::from_str::<Value>(&reply[s..=e]) {
            if let Some(arr) = val.get("title_candidates").and_then(Value::as_array) {
                for t in arr {
                    if let Some(ts) = t.as_str() {
                        title_candidates.push(ts.to_string());
                    }
                }
            }
        }
    }

    let doc = save_document(
        &state.db,
        input.document_id,
        &title,
        &subtitle,
        "万稿汇创作者",
        &summary,
        blocks,
        &input.theme_id,
        json!({ "fontSize": 15, "lineHeight": 1.82 }),
        json!({}),
        input.source_item_ids,
        &input.skill_id,
        json!({}),
        Some("AI 多源融合改写生成".into()),
    )?;

    Ok(RewriteResultOut {
        document: doc,
        title_candidates,
        raw_output: reply,
    })
}

#[derive(Debug, Serialize)]
pub struct BlockDiffProposal {
    pub block_id: String,
    pub original_text: String,
    pub proposed_text: String,
    pub rationale: String,
}

#[tauri::command]
async fn cmd_propose_block_rewrite(
    state: State<'_, AppState>,
    block_id: String,
    original_text: String,
    mode: String, // "humanize" | "hook" | "concise" | "expand" | custom instruction
) -> AppResult<BlockDiffProposal> {
    let directive = match mode.as_str() {
        "humanize" => "彻底去除 AI 八股腔与连接套话（如值得注意的是/总而言之/赋能），改写为自然有呼吸感、有人类叙事温度的中文表达，保留全部事实信息。",
        "hook" => "增强这一段的冲突张力与悬念钩子，让读者第一眼就被抓住继续往下读。",
        "concise" => "删繁就简，砍掉水词与重复修饰，把信息密度提高 40%。",
        "expand" => "补充具象场景细节、逻辑推演层次或对比维度，使论述更饱满有力。",
        other => other,
    };

    let msgs = vec![
        ChatMessage {
            role: "system".into(),
            content: "你是资深中文主编。请按指令改写给定段落，并严格输出 JSON：{\"proposed_text\": \"改后正文\", \"rationale\": \"一句话说明改稿亮点\"}。不要输出多余解释。".into(),
        },
        ChatMessage {
            role: "user".into(),
            content: format!("改写要求：{directive}\n\n原段落：\n{original_text}"),
        },
    ];

    let reply = state
        .gateway
        .stream_or_complete_chat(&state.db, &state.vault, "rewrite", msgs, Some(0.65), |_, _| {})
        .await?;

    let mut proposed = reply.trim().to_string();
    let mut rationale = "已完成局部润色重构".to_string();
    if let (Some(s), Some(e)) = (reply.find('{'), reply.rfind('}')) {
        if let Ok(val) = serde_json::from_str::<Value>(&reply[s..=e]) {
            if let Some(p) = val.get("proposed_text").and_then(Value::as_str) {
                proposed = p.trim().to_string();
            }
            if let Some(r) = val.get("rationale").and_then(Value::as_str) {
                rationale = r.trim().to_string();
            }
        }
    }

    Ok(BlockDiffProposal {
        block_id,
        original_text,
        proposed_text: proposed,
        rationale,
    })
}

#[tauri::command]
async fn cmd_fission_platform_variants(
    state: State<'_, AppState>,
    doc_id: String,
) -> AppResult<Value> {
    let doc = get_document(&state.db, &doc_id)?;
    let full_text = doc
        .blocks
        .iter()
        .map(|b| {
            if !b.items.is_empty() {
                format!("{}\n{}", b.text, b.items.join(" · "))
            } else {
                b.text.clone()
            }
        })
        .collect::<Vec<_>>()
        .join("\n\n");

    let msgs = vec![
        ChatMessage {
            role: "system".into(),
            content: r#"你是全平台矩阵内容裂变总监。请将母稿裂变为适配各大平台的专属文案，严格输出标准 JSON：
{
  "xhs": {
    "title": "小红书20字内高点击标题",
    "caption": "带Emoji短句分行的种草正文 + #话题标签",
    "cards": [
      { "heading": "封面大字钩子", "points": ["副标题亮点"] },
      { "heading": "核心洞察 01", "points": ["精炼要点A", "精炼要点B"] },
      { "heading": "核心洞察 02", "points": ["精炼要点C", "精炼要点D"] },
      { "heading": "行动清单 03", "points": ["立马可做的动作1", "动作2"] }
    ]
  },
  "toutiao": { "title": "头条30字悬念标题", "body": "高信息密度微头条/头条正文" },
  "zhihu": { "title": "知乎深度提问式专栏标题", "body": "理性结构化分析引言与核心论点" },
  "douyin": { "title": "前3秒黄金视觉钩子标题", "body": "抖音/快手/视频号图集短文案 + #热门话题" },
  "twitter": { "title": "X / Global Thread Hook", "body": "1/ Crisp bilingual or English X Thread summarizing the core insight..." }
}"#
            .into(),
        },
        ChatMessage {
            role: "user".into(),
            content: format!("母稿标题：{}\n\n母稿正文：\n{}", doc.title, full_text),
        },
    ];

    let reply = state
        .gateway
        .stream_or_complete_chat(&state.db, &state.vault, "rewrite", msgs, Some(0.6), |_, _| {})
        .await?;

    let variants = if let (Some(s), Some(e)) = (reply.find('{'), reply.rfind('}')) {
        serde_json::from_str::<Value>(&reply[s..=e]).unwrap_or_else(|_| json!({ "raw": reply }))
    } else {
        json!({ "raw": reply })
    };

    let updated = save_document(
        &state.db,
        Some(doc.id),
        &doc.title,
        &doc.subtitle,
        &doc.author,
        &doc.summary,
        doc.blocks,
        &doc.theme_id,
        doc.theme_overrides,
        doc.cover_config,
        doc.source_item_ids,
        &doc.active_skill_id,
        variants.clone(),
        None,
    )?;

    Ok(updated.platform_variants)
}

/// 将前端渲染出的封面或小红书 3:4 套图 PNG DataURL 落盘到本机媒体目录，返回本地绝对路径供 CDP 上传。
#[tauri::command]
fn cmd_save_rendered_png(
    state: State<'_, AppState>,
    file_stem: String,
    data_url: String,
) -> AppResult<String> {
    let b64_part = data_url
        .split_once(";base64,")
        .map(|(_, b)| b)
        .unwrap_or(&data_url);
    let bytes = B64
        .decode(b64_part.trim())
        .map_err(|_| AppError::Validation("PNG Base64 解码失败".into()))?;
    let dir = state.db.app_data_dir.join("rendered_media");
    std::fs::create_dir_all(&dir)?;
    let safe_stem: String = file_stem
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
        .take(40)
        .collect();
    let filename = format!(
        "{}-{}.png",
        if safe_stem.is_empty() { "card" } else { &safe_stem },
        &uuid::Uuid::new_v4().simple().to_string()[..8]
    );
    let full_path = dir.join(filename);
    std::fs::write(&full_path, bytes)?;
    Ok(full_path.to_string_lossy().to_string())
}

// ==================== 5. 纯净 Chrome CDP 账号隔离矩阵 & 15 平台投递 & 自动化流水线 ====================

#[derive(Debug, Deserialize)]
pub struct UpsertAccountIn {
    pub id: Option<String>,
    pub platform: String,
    pub display_name: String,
    pub proxy_url: String,
    pub publish_channel: String,
    pub wechat_app_id: Option<String>,
    pub wechat_app_secret: Option<String>,
    pub wechat_draft_only: bool,
    pub daily_limit: i64,
}

#[tauri::command]
fn cmd_upsert_platform_account(
    state: State<'_, AppState>,
    input: UpsertAccountIn,
) -> AppResult<PlatformAccountView> {
    upsert_platform_account(
        &state.db,
        &state.vault,
        input.id,
        &input.platform,
        &input.display_name,
        &input.proxy_url,
        &input.publish_channel,
        input.wechat_app_id,
        input.wechat_app_secret,
        input.wechat_draft_only,
        input.daily_limit,
    )
}

#[tauri::command]
fn cmd_list_platform_accounts(state: State<'_, AppState>) -> AppResult<Vec<PlatformAccountView>> {
    list_accounts(&state.db)
}

#[tauri::command]
fn cmd_delete_platform_account(state: State<'_, AppState>, account_id: String) -> AppResult<()> {
    delete_account(&state.db, &account_id)
}

#[tauri::command]
async fn cmd_launch_account_login(
    state: State<'_, AppState>,
    account_id: String,
) -> AppResult<PlatformAccountView> {
    state.cdp.launch_isolated_login(&state.db, &account_id).await
}

#[tauri::command]
fn cmd_set_custom_browser_path(state: State<'_, AppState>, path: String) -> AppResult<Option<String>> {
    let now = chrono::Utc::now().to_rfc3339();
    state.db.with_conn(|conn| {
        conn.execute(
            "INSERT INTO app_settings (key, value, updated_at) VALUES ('custom_browser_path', ?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value, updated_at = excluded.updated_at",
            params![path.trim(), now],
        )?;
        Ok(())
    })?;
    Ok(CdpManager::detect_browser_binary(&state.db).map(|p| p.to_string_lossy().to_string()))
}

#[derive(Debug, Deserialize)]
pub struct EnqueuePublishIn {
    pub document_id: String,
    pub account_ids: Vec<String>,
    pub action: String,
    pub title: String,
    pub inline_html: String,
    pub plain_text: String,
    pub summary: String,
    pub author: String,
    pub media_paths: Vec<String>,
    pub scheduled_at: String,
    pub execute_immediately: bool,
}

#[tauri::command]
async fn cmd_enqueue_and_publish(
    state: State<'_, AppState>,
    input: EnqueuePublishIn,
) -> AppResult<Vec<PublishJobView>> {
    let jobs = enqueue_publish_jobs(
        &state.db,
        &input.document_id,
        &input.account_ids,
        &input.action,
        &input.title,
        &input.inline_html,
        &input.plain_text,
        &input.summary,
        &input.author,
        &input.media_paths,
        &input.scheduled_at,
    )?;

    if input.execute_immediately && input.scheduled_at.trim().is_empty() {
        let mut results = Vec::new();
        for job in jobs {
            let res = state
                .cdp
                .execute_publish_job(&state.db, &state.vault, &job.id)
                .await?;
            results.push(res);
        }
        return Ok(results);
    }

    Ok(jobs)
}

#[tauri::command]
fn cmd_list_publish_jobs(state: State<'_, AppState>) -> AppResult<Vec<PublishJobView>> {
    list_publish_jobs(&state.db)
}

#[tauri::command]
async fn cmd_retry_publish_job(
    state: State<'_, AppState>,
    job_id: String,
) -> AppResult<PublishJobView> {
    state
        .cdp
        .execute_publish_job(&state.db, &state.vault, &job_id)
        .await
}

#[derive(Debug, Deserialize)]
pub struct UpsertPipelineIn {
    pub id: Option<String>,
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
}

#[tauri::command]
fn cmd_upsert_automation_pipeline(
    state: State<'_, AppState>,
    input: UpsertPipelineIn,
) -> AppResult<Vec<AutomationPipelineView>> {
    upsert_automation_pipeline(
        &state.db,
        input.id,
        &input.name,
        input.enabled,
        &input.source_category,
        input.keywords,
        &input.rewrite_skill_id,
        &input.theme_id,
        input.target_account_ids,
        &input.publish_action,
        input.interval_minutes,
        input.daily_cap,
    )
}

#[tauri::command]
fn cmd_list_automation_pipelines(
    state: State<'_, AppState>,
) -> AppResult<Vec<AutomationPipelineView>> {
    list_automation_pipelines(&state.db)
}

#[tauri::command]
fn cmd_delete_automation_pipeline(state: State<'_, AppState>, id: String) -> AppResult<()> {
    delete_automation_pipeline(&state.db, &id)
}

#[tauri::command]
async fn cmd_trigger_pipeline_now(
    state: State<'_, AppState>,
    pipeline_id: String,
) -> AppResult<String> {
    trigger_pipeline_run(
        &state.db,
        &state.vault,
        &state.gateway,
        &state.cdp,
        &pipeline_id,
    )
    .await
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let app_data_dir = app
                .path()
                .app_data_dir()
                .map_err(|e| std::io::Error::other(e.to_string()))?;
            let db = Arc::new(Database::open(&app_data_dir)?);
            let vault = Arc::new(Vault::load_or_init(&app_data_dir, true)?);
            let gateway = Arc::new(AuthGateway::new());
            let cdp = Arc::new(CdpManager::new());

            ensure_builtin_skills(&db)?;

            // 启动后台定时排期发布巡检器（每 30 秒检查一次到点的定时 `publish_jobs`）
            let bg_db = db.clone();
            let bg_vault = vault.clone();
            let bg_cdp = cdp.clone();
            tauri::async_runtime::spawn(async move {
                loop {
                    tokio::time::sleep(std::time::Duration::from_secs(30)).await;
                    let now = chrono::Utc::now().to_rfc3339();
                    let due_ids: Vec<String> = bg_db
                        .with_conn(|conn| {
                            let mut stmt = conn.prepare(
                                "SELECT id FROM publish_jobs
                                 WHERE status = 'queued' AND scheduled_at != '' AND scheduled_at <= ?1
                                 LIMIT 5",
                            )?;
                            let rows = stmt.query_map(params![now], |r| r.get(0))?;
                            let mut v = Vec::new();
                            for id in rows.flatten() {
                                v.push(id);
                            }
                            Ok(v)
                        })
                        .unwrap_or_default();

                    for jid in due_ids {
                        let _ = bg_cdp.execute_publish_job(&bg_db, &bg_vault, &jid).await;
                    }
                }
            });

            app.manage(AppState {
                db,
                vault,
                gateway,
                cdp,
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            cmd_bootstrap,
            cmd_start_cat_grant,
            cmd_poll_cat_grant,
            cmd_save_byok_provider,
            cmd_sync_provider_remote,
            cmd_delete_provider,
            cmd_list_providers_and_routes,
            cmd_upsert_model_route,
            cmd_generate_image,
            cmd_open_external_url,
            cmd_list_feed_sources,
            cmd_add_feed_source,
            cmd_delete_feed_source,
            cmd_toggle_feed_source,
            cmd_import_opml,
            cmd_export_opml,
            cmd_refresh_feeds,
            cmd_query_feed_items,
            cmd_extract_item_fulltext,
            cmd_set_item_flags,
            cmd_clear_basket,
            cmd_list_skills,
            cmd_save_custom_skill,
            cmd_delete_skill,
            cmd_install_github_skill,
            cmd_list_skill_revisions,
            cmd_rollback_skill_revision,
            cmd_extract_style_skill,
            cmd_list_documents,
            cmd_get_document,
            cmd_save_document,
            cmd_delete_document,
            cmd_list_document_versions,
            cmd_restore_document_version,
            cmd_audit_compliance,
            cmd_run_multi_source_rewrite,
            cmd_propose_block_rewrite,
            cmd_fission_platform_variants,
            cmd_save_rendered_png,
            cmd_upsert_platform_account,
            cmd_list_platform_accounts,
            cmd_delete_platform_account,
            cmd_launch_account_login,
            cmd_set_custom_browser_path,
            cmd_enqueue_and_publish,
            cmd_list_publish_jobs,
            cmd_retry_publish_job,
            cmd_upsert_automation_pipeline,
            cmd_list_automation_pipelines,
            cmd_delete_automation_pipeline,
            cmd_trigger_pipeline_now,
        ])
        .run(tauri::generate_context!())
        .expect("error while running AIMedia Tauri v2 application");
}
