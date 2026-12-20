//! 自由改写文稿管理、不可变「版本时光机」快照、广告法极限词/AI 腔调本地秒级合规体检
//! 以及多源资讯融合改写 / 局部段落微操 / 15 平台裂变 Prompt 编排器。

use chrono::Utc;
use rusqlite::params;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::auth_gateway::ChatMessage;
use crate::db::Database;
use crate::error::{AppError, AppResult};
use crate::feeds::get_feed_item;
use crate::skills::get_skill_by_id;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ArticleBlock {
    pub id: String,
    #[serde(rename = "type")]
    pub block_type: String, // "title" | "subtitle" | "h2" | "p" | "quote" | "card" | "list" | "infoGrid" | "badges" | "tip" | "image" | "follow" | "divider" | "cta"
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub items: Vec<String>,
    #[serde(default)]
    pub src: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DocumentView {
    pub id: String,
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
    pub status: String,
    pub updated_at: String,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DocumentVersionView {
    pub id: String,
    pub document_id: String,
    pub version_num: i64,
    pub label: String,
    pub blocks: Vec<ArticleBlock>,
    pub diff_summary: String,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct ComplianceIssue {
    pub severity: String, // "high" | "medium" | "ai_trace"
    pub category: String,
    pub term: String,
    pub suggestion: String,
    pub block_id: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct ComplianceReport {
    pub originality_score: u8,
    pub human_feel_score: u8,
    pub word_count: usize,
    pub read_minutes: usize,
    pub issues: Vec<ComplianceIssue>,
}

pub fn ensure_seed_document(db: &Database) -> AppResult<()> {
    let count: i64 =
        db.with_conn(|conn| Ok(conn.query_row("SELECT COUNT(*) FROM documents", [], |r| r.get(0))?))?;
    if count > 0 {
        return Ok(());
    }

    let starter_blocks = vec![
        ArticleBlock {
            id: "b-badges".into(),
            block_type: "badges".into(),
            text: String::new(),
            items: vec!["多源资讯雷达".into(), "Skills 自由改写".into(), "微信原生排版".into()],
            src: String::new(),
        },
        ArticleBlock {
            id: "b-sub".into(),
            block_type: "subtitle".into(),
            text: "从全网 RSS 与实时广播捕捉信号，用你专属的文风 Skill 重构观点，一键投递 15 大主流平台。".into(),
            items: vec![],
            src: String::new(),
        },
        ArticleBlock {
            id: "b-h2-1".into(),
            block_type: "h2".into(),
            text: "01 为什么单篇洗稿的时代已经彻底结束".into(),
            items: vec![],
            src: String::new(),
        },
        ArticleBlock {
            id: "b-p-1".into(),
            block_type: "p".into(),
            text: "当所有创作者都在对同一篇热搜通稿做同义词替换时，读者的审美疲劳在第三行就会触发关闭。真正有穿透力的公众号爆文，往往来自对两到三个不同信源的交叉比对：官方通报说了什么，一线从业者的账单反映了什么，海外社区的实测又印证了什么。".into(),
            items: vec![],
            src: String::new(),
        },
        ArticleBlock {
            id: "b-grid-1".into(),
            block_type: "infoGrid".into(),
            text: String::new(),
            items: vec![
                "信息源维度".into(),
                "RSS + 实时广播 + 热榜聚类".into(),
                "密钥安全等级".into(),
                "6位本机配对码 + 钥匙串零明文".into(),
                "微信排版兼容".into(),
                "24+ 主题 Inline-CSS 直出".into(),
                "分发覆盖面".into(),
                "国内外 15 大图文与视觉平台".into(),
            ],
            src: String::new(),
        },
        ArticleBlock {
            id: "b-quote-1".into(),
            block_type: "quote".into(),
            text: "工具不该替你决定观点，而该帮你省下搜集信源、反复调字距行高和逐个后台粘贴的机械时间。".into(),
            items: vec![],
            src: String::new(),
        },
        ArticleBlock {
            id: "b-h2-2".into(),
            block_type: "h2".into(),
            text: "02 在左侧勾选几条资讯，开启你的第一次多源改写".into(),
            items: vec![],
            src: String::new(),
        },
        ArticleBlock {
            id: "b-p-2".into(),
            block_type: "p".into(),
            text: "你可以随时点击任意段落呼出「局部微操」生成红绿 Diff 对比卡，满意再采纳；也可以在右侧切换 24 套万稿汇经典微信主题、开启微信夜间深色模式反色检查，或一键裂变出小红书 3:4 知识套图。".into(),
            items: vec![],
            src: String::new(),
        },
        ArticleBlock {
            id: "b-tip-1".into(),
            block_type: "tip".into(),
            text: "小贴士：公众号投递默认开启「仅安全推送草稿箱」保护，你可在公众号后台最后预览一眼再群发。".into(),
            items: vec![],
            src: String::new(),
        },
        ArticleBlock {
            id: "b-follow".into(),
            block_type: "follow".into(),
            text: "持续追踪 AI 与内容生产力前沿 · 欢迎星标关注".into(),
            items: vec![],
            src: String::new(),
        },
    ];

    let _ = save_document(
        db,
        Some("doc-welcome".into()),
        "当多源 RSS 雷达遇上 Skills 引擎：重新定义你的个人内容编辑部",
        "多渠道情报聚合 · 零信任模型网关 · 微信原生排版",
        "万稿汇编辑部",
        "一篇带你体验多源资讯攒稿、局部红绿 Diff 改稿与 24 套微信排版主题的示例文稿。",
        starter_blocks,
        "t1",
        json!({ "fontSize": 15, "lineHeight": 1.82 }),
        json!({ "variant": "magazine", "badge": "深度特稿" }),
        vec![],
        "sk-wechat-deep-synthesis",
        json!({}),
        Some("初始示例底稿".into()),
    )?;

    Ok(())
}

#[allow(clippy::too_many_arguments)]
pub fn save_document(
    db: &Database,
    id_opt: Option<String>,
    title: &str,
    subtitle: &str,
    author: &str,
    summary: &str,
    blocks: Vec<ArticleBlock>,
    theme_id: &str,
    theme_overrides: Value,
    cover_config: Value,
    source_item_ids: Vec<String>,
    active_skill_id: &str,
    platform_variants: Value,
    snapshot_label: Option<String>,
) -> AppResult<DocumentView> {
    let id = id_opt
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| format!("doc-{}", &uuid::Uuid::new_v4().simple().to_string()[..12]));
    let now = Utc::now().to_rfc3339();
    let clean_title = if title.trim().is_empty() {
        "未命名创作文稿"
    } else {
        title.trim()
    };
    let blocks_str = serde_json::to_string(&blocks)?;
    let overrides_str = serde_json::to_string(&theme_overrides)?;
    let cover_str = serde_json::to_string(&cover_config)?;
    let sources_str = serde_json::to_string(&source_item_ids)?;
    let variants_str = serde_json::to_string(&platform_variants)?;

    db.with_conn(|conn| {
        conn.execute(
            "INSERT INTO documents
             (id, title, subtitle, author, summary, blocks_json, theme_id, theme_overrides_json,
              cover_config_json, source_item_ids_json, active_skill_id, platform_variants_json, status, updated_at, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, 'draft', ?13, ?13)
             ON CONFLICT(id) DO UPDATE SET
               title = excluded.title,
               subtitle = excluded.subtitle,
               author = excluded.author,
               summary = excluded.summary,
               blocks_json = excluded.blocks_json,
               theme_id = excluded.theme_id,
               theme_overrides_json = excluded.theme_overrides_json,
               cover_config_json = excluded.cover_config_json,
               source_item_ids_json = excluded.source_item_ids_json,
               active_skill_id = excluded.active_skill_id,
               platform_variants_json = excluded.platform_variants_json,
               updated_at = excluded.updated_at",
            params![
                id,
                clean_title,
                subtitle.trim(),
                author.trim(),
                summary.trim(),
                blocks_str,
                if theme_id.is_empty() { "t1" } else { theme_id },
                overrides_str,
                cover_str,
                sources_str,
                active_skill_id,
                variants_str,
                now
            ],
        )?;

        if let Some(label) = snapshot_label {
            let next_ver: i64 = conn
                .query_row(
                    "SELECT COALESCE(MAX(version_num), 0) + 1 FROM document_versions WHERE document_id = ?1",
                    params![id],
                    |r| r.get(0),
                )
                .unwrap_or(1);
            let ver_id = format!("ver-{}", uuid::Uuid::new_v4().simple());
            let word_cnt: usize = blocks.iter().map(|b| b.text.chars().count()).sum();
            conn.execute(
                "INSERT INTO document_versions (id, document_id, version_num, label, blocks_json, diff_summary, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![
                    ver_id,
                    id,
                    next_ver,
                    label,
                    blocks_str,
                    format!("共 {} 个积木块 · {} 字", blocks.len(), word_cnt),
                    now
                ],
            )?;
        }
        Ok(())
    })?;

    get_document(db, &id)
}

pub fn list_documents(db: &Database) -> AppResult<Vec<DocumentView>> {
    ensure_seed_document(db)?;
    db.with_conn(|conn| {
        let mut stmt = conn.prepare(
            "SELECT id, title, subtitle, author, summary, blocks_json, theme_id, theme_overrides_json,
                    cover_config_json, source_item_ids_json, active_skill_id, platform_variants_json,
                    status, updated_at, created_at
             FROM documents ORDER BY updated_at DESC",
        )?;
        let rows = stmt.query_map([], map_doc_row)?;
        let mut out = Vec::new();
        for item in rows {
            out.push(item?);
        }
        Ok(out)
    })
}

pub fn get_document(db: &Database, doc_id: &str) -> AppResult<DocumentView> {
    db.with_conn(|conn| {
        conn.query_row(
            "SELECT id, title, subtitle, author, summary, blocks_json, theme_id, theme_overrides_json,
                    cover_config_json, source_item_ids_json, active_skill_id, platform_variants_json,
                    status, updated_at, created_at
             FROM documents WHERE id = ?1",
            params![doc_id],
            map_doc_row,
        )
        .map_err(|_| AppError::NotFound(format!("未找到文稿: {doc_id}")))
    })
}

pub fn delete_document(db: &Database, doc_id: &str) -> AppResult<()> {
    db.with_conn(|conn| {
        conn.execute("DELETE FROM documents WHERE id = ?1", params![doc_id])?;
        Ok(())
    })
}

pub fn list_document_versions(db: &Database, doc_id: &str) -> AppResult<Vec<DocumentVersionView>> {
    db.with_conn(|conn| {
        let mut stmt = conn.prepare(
            "SELECT id, document_id, version_num, label, blocks_json, diff_summary, created_at
             FROM document_versions WHERE document_id = ?1 ORDER BY version_num DESC LIMIT 40",
        )?;
        let rows = stmt.query_map(params![doc_id], |r| {
            let b_str: String = r.get(4)?;
            Ok(DocumentVersionView {
                id: r.get(0)?,
                document_id: r.get(1)?,
                version_num: r.get(2)?,
                label: r.get(3)?,
                blocks: serde_json::from_str(&b_str).unwrap_or_default(),
                diff_summary: r.get(5)?,
                created_at: r.get(6)?,
            })
        })?;
        let mut out = Vec::new();
        for item in rows {
            out.push(item?);
        }
        Ok(out)
    })
}

pub fn restore_document_version(
    db: &Database,
    doc_id: &str,
    version_id: &str,
) -> AppResult<DocumentView> {
    let doc = get_document(db, doc_id)?;
    let (ver_num, blocks_str): (i64, String) = db.with_conn(|conn| {
        conn.query_row(
            "SELECT version_num, blocks_json FROM document_versions WHERE id = ?1 AND document_id = ?2",
            params![version_id, doc_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .map_err(|_| AppError::NotFound("目标历史快照不存在".into()))
    })?;
    let restored_blocks: Vec<ArticleBlock> = serde_json::from_str(&blocks_str)?;
    save_document(
        db,
        Some(doc.id),
        &doc.title,
        &doc.subtitle,
        &doc.author,
        &doc.summary,
        restored_blocks,
        &doc.theme_id,
        doc.theme_overrides,
        doc.cover_config,
        doc.source_item_ids,
        &doc.active_skill_id,
        doc.platform_variants,
        Some(format!("时光机回滚至 v{ver_num}")),
    )
}

/// 组装「多源资讯 + Skill + 用户自定义补充指令 → 结构化微信积木文稿 JSON」请求消息。
pub fn build_multi_source_rewrite_messages(
    db: &Database,
    source_item_ids: &[String],
    raw_reference_text: &str,
    skill_id: &str,
    variable_values: &Value,
    custom_instruction: &str,
) -> AppResult<Vec<ChatMessage>> {
    let skill = get_skill_by_id(db, skill_id)?;
    let mut source_sections = Vec::new();

    for (idx, item_id) in source_item_ids.iter().enumerate() {
        if let Ok(item) = get_feed_item(db, item_id) {
            let body = if !item.content_text.trim().is_empty() {
                item.content_text
            } else {
                item.summary
            };
            source_sections.push(format!(
                "【信源 {} · {}】\n标题：{}\n链接：{}\n时间：{}\n正文摘要：\n{}",
                idx + 1,
                item.source_title,
                item.title,
                item.url,
                item.published_at,
                body
            ));
        }
    }

    if !raw_reference_text.trim().is_empty() {
        source_sections.push(format!(
            "【用户手动补充素材 / 原稿】\n{}",
            raw_reference_text.trim()
        ));
    }

    if source_sections.is_empty() {
        return Err(AppError::Validation(
            "请至少在资讯雷达加入 1 条选题素材，或输入主题/参考正文后再执行改写".into(),
        ));
    }

    let mut vars_desc = Vec::new();
    if let Some(obj) = variable_values.as_object() {
        for (k, v) in obj {
            if let Some(s) = v.as_str() {
                if !s.trim().is_empty() {
                    vars_desc.push(format!("- {k}: {}", s.trim()));
                }
            }
        }
    }

    let schema_contract = r#"
请严格输出一个合法的 JSON 对象（不要加多余解释文字，若带 ```json 围栏请保证内部为标准 JSON），格式如下：
{
  "title": "极具吸引力的文章主标题（28字以内）",
  "subtitle": "一句话导语副标题",
  "summary": "100字以内的公众号摘要",
  "title_candidates": ["备选爆款标题1", "备选爆款标题2", "备选爆款标题3"],
  "blocks": [
    { "type": "badges", "items": ["核心标签1", "核心标签2", "核心标签3"] },
    { "type": "subtitle", "text": "开篇导读句" },
    { "type": "h2", "text": "01 第一部分章节标题" },
    { "type": "p", "text": "正文自然段..." },
    { "type": "infoGrid", "items": ["关键指标A", "对应数值A", "关键指标B", "对应数值B"] },
    { "type": "quote", "text": "提炼的核心金句洞察" },
    { "type": "card", "text": "重点知识卡片或案例小结" },
    { "type": "list", "items": ["要点一", "要点二", "要点三"] },
    { "type": "tip", "text": "实操建议或延伸提醒" },
    { "type": "follow", "text": "引导读者点亮在看与关注的收尾语" }
  ]
}
"#;

    let mut system = format!("{}\n\n{}", skill.system_prompt, schema_contract);
    if !skill.examples.is_empty() {
        system.push_str("\n\n参考文风标杆：\n");
        system.push_str(&skill.examples.join("\n---\n"));
    }

    let mut user_content = source_sections.join("\n\n================\n\n");
    if !vars_desc.is_empty() {
        user_content.push_str("\n\n【本次创作参数设定】\n");
        user_content.push_str(&vars_desc.join("\n"));
    }
    if !custom_instruction.trim().is_empty() {
        user_content.push_str(&format!(
            "\n\n【创作者额外指令】\n{}",
            custom_instruction.trim()
        ));
    }

    Ok(vec![
        ChatMessage {
            role: "system".into(),
            content: system,
        },
        ChatMessage {
            role: "user".into(),
            content: user_content,
        },
    ])
}

/// 本地毫秒级广告法极限词、导流敏感词与 AI 八股套话体检引擎。
pub fn audit_document_compliance(title: &str, blocks: &[ArticleBlock]) -> ComplianceReport {
    let ad_law_terms: &[(&str, &str)] = &[
        ("最顶尖", "广告法绝对化极限词，建议改为“行业领先”或具体实测指标"),
        ("国家级", "资质敏感表述，非官方权威发布建议删除"),
        ("全网第一", "绝对化排名用语，易触发平台限流审核，建议改为“备受关注”"),
        ("100%有效", "绝对化承诺用语，建议改为客观概率或实测条件说明"),
        ("稳赚不赔", "金融收益承诺违规词，极易封号，必须替换"),
        ("史无前例", "夸大宣传高频词，建议替换为具体对比跨度"),
        ("终极方案", "极限词风险，建议改为“完整方案”或“进阶方案”"),
    ];

    let platform_traffic_terms: &[(&str, &str)] = &[
        ("加我微信", "跨平台私域硬导流敏感词，小红书/头条/抖音极易判违规"),
        ("扫码进群", "正文硬导流风险词，建议改用合规底部关注卡"),
        ("私信领", "诱导互动敏感词，部分平台会压低推荐权重"),
    ];

    let ai_cliches: &[(&str, &str)] = &[
        ("值得注意的是", "高频 AI 过渡套话，建议直接删去主语切入事实"),
        ("总而言之", "典型 AI 结尾八股词，建议换为具象画面或留白提问"),
        ("综上所述", "公文/AI 腔过重，建议自然收束"),
        ("是一把双刃剑", "陈旧 AI 套路比喻，建议具体拆解利弊边界"),
        ("日新月异", "空洞宏大叙事词，建议换成具体时间跨度"),
        ("赋能", "互联网黑话/AI 高频词，建议改为“帮…省下/打通/提升”"),
        ("抓手", "空泛黑话，建议替换为具体动作"),
        ("不仅如此", "机械递进连接词，密集出现会显著拉高 AIGC 检出率"),
    ];

    let mut issues = Vec::new();
    let mut ai_hits = 0usize;
    let mut high_hits = 0usize;

    let mut all_segments: Vec<(String, String)> = vec![("title".into(), title.to_string())];
    for b in blocks {
        let mut combined = b.text.clone();
        if !b.items.is_empty() {
            combined.push(' ');
            combined.push_str(&b.items.join(" "));
        }
        all_segments.push((b.id.clone(), combined));
    }

    let mut total_chars = 0usize;
    for (bid, seg) in &all_segments {
        total_chars += seg.chars().filter(|c| !c.is_whitespace()).count();

        for &(term, advice) in ad_law_terms {
            if seg.contains(term) {
                high_hits += 1;
                issues.push(ComplianceIssue {
                    severity: "high".into(),
                    category: "广告法极限词".into(),
                    term: term.into(),
                    suggestion: advice.into(),
                    block_id: bid.clone(),
                });
            }
        }
        for &(term, advice) in platform_traffic_terms {
            if seg.contains(term) {
                high_hits += 1;
                issues.push(ComplianceIssue {
                    severity: "medium".into(),
                    category: "平台导流风控".into(),
                    term: term.into(),
                    suggestion: advice.into(),
                    block_id: bid.clone(),
                });
            }
        }
        for &(term, advice) in ai_cliches {
            if seg.contains(term) {
                ai_hits += 1;
                issues.push(ComplianceIssue {
                    severity: "ai_trace".into(),
                    category: "AI 腔调痕迹".into(),
                    term: term.into(),
                    suggestion: advice.into(),
                    block_id: bid.clone(),
                });
            }
        }
    }

    let human_feel = (96isize - (ai_hits as isize * 9)).clamp(35, 98) as u8;
    let originality = (95isize - (high_hits as isize * 8) - (ai_hits as isize * 4)).clamp(45, 98) as u8;
    let read_minutes = (total_chars / 420).max(1);

    ComplianceReport {
        originality_score: originality,
        human_feel_score: human_feel,
        word_count: total_chars,
        read_minutes,
        issues,
    }
}

fn map_doc_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<DocumentView> {
    let b_str: String = r.get(5)?;
    let ov_str: String = r.get(7)?;
    let cv_str: String = r.get(8)?;
    let src_str: String = r.get(9)?;
    let var_str: String = r.get(11)?;
    Ok(DocumentView {
        id: r.get(0)?,
        title: r.get(1)?,
        subtitle: r.get(2)?,
        author: r.get(3)?,
        summary: r.get(4)?,
        blocks: serde_json::from_str(&b_str).unwrap_or_default(),
        theme_id: r.get(6)?,
        theme_overrides: serde_json::from_str(&ov_str).unwrap_or_else(|_| json!({})),
        cover_config: serde_json::from_str(&cv_str).unwrap_or_else(|_| json!({})),
        source_item_ids: serde_json::from_str(&src_str).unwrap_or_default(),
        active_skill_id: r.get(10)?,
        platform_variants: serde_json::from_str(&var_str).unwrap_or_else(|_| json!({})),
        status: r.get(12)?,
        updated_at: r.get(13)?,
        created_at: r.get(14)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn document_version_time_machine_and_compliance_auditor_work() {
        let tmp = tempfile::tempdir().unwrap();
        let db = Database::in_memory(tmp.path().to_path_buf()).unwrap();

        let b1 = vec![ArticleBlock {
            id: "p1".into(),
            block_type: "p".into(),
            text: "值得注意的是，这是全网第一的稳赚不赔方案。".into(),
            items: vec![],
            src: String::new(),
        }];

        let report = audit_document_compliance("测试标题", &b1);
        assert!(report.issues.len() >= 3);
        assert!(report.human_feel_score < 95);

        let doc = save_document(
            &db,
            None,
            "初稿标题",
            "",
            "安宁",
            "",
            b1,
            "t1",
            json!({}),
            json!({}),
            vec![],
            "",
            json!({}),
            Some("v1 初稿".into()),
        )
        .unwrap();

        let b2 = vec![ArticleBlock {
            id: "p1".into(),
            block_type: "p".into(),
            text: "经过实测对比，这套架构将响应耗时压到了 40 毫秒以内。".into(),
            items: vec![],
            src: String::new(),
        }];
        let doc_v2 = save_document(
            &db,
            Some(doc.id.clone()),
            "初稿标题",
            "",
            "安宁",
            "",
            b2,
            "t1",
            json!({}),
            json!({}),
            vec![],
            "",
            json!({}),
            Some("v2 去AI味改稿".into()),
        )
        .unwrap();
        assert!(doc_v2.blocks[0].text.contains("40 毫秒"));

        let versions = list_document_versions(&db, &doc.id).unwrap();
        assert_eq!(versions.len(), 2);
        let v1 = versions.iter().find(|v| v.version_num == 1).unwrap();

        let restored = restore_document_version(&db, &doc.id, &v1.id).unwrap();
        assert!(restored.blocks[0].text.contains("值得注意的是"));
    }
}
