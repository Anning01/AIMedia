//! 声明式 `SKILL.md` 沙箱解析器、可视化 Skill Studio（含历史样文反推个人文风）
//! 与 GitHub Skills 安全下载 / SHA256 校验 / Commit 更新检测 / 历史版本一键回滚引擎。
//! 安全铁律：所有外部 Skill 仅作为声明式 Prompt / Schema / 排版预设解析，永不执行任何脚本代码。

use chrono::Utc;
use rusqlite::params;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::io::{Cursor, Read};
use std::time::Duration;
use url::Url;

use crate::auth_gateway::ChatMessage;
use crate::db::Database;
use crate::error::{AppError, AppResult};

const MAX_SKILL_MARKDOWN_BYTES: usize = 512 * 1024;
const MAX_GITHUB_ZIP_BYTES: usize = 12 * 1024 * 1024;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SkillVariable {
    pub key: String,
    pub label: String,
    pub default_value: String,
    pub placeholder: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SkillView {
    pub id: String,
    pub slug: String,
    pub name: String,
    pub category: String,
    pub description: String,
    pub version: String,
    pub source_kind: String, // "builtin" | "custom" | "github"
    pub repo_url: String,
    pub repo_subpath: String,
    pub branch: String,
    pub commit_sha: String,
    pub sha256: String,
    pub system_prompt: String,
    pub variables: Vec<SkillVariable>,
    pub examples: Vec<String>,
    pub layout_preset: Value,
    pub raw_markdown: String,
    pub enabled: bool,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SkillRevisionView {
    pub id: String,
    pub skill_id: String,
    pub version: String,
    pub commit_sha: String,
    pub sha256: String,
    pub note: String,
    pub created_at: String,
}

#[derive(Debug, Clone)]
pub struct ParsedSkillDoc {
    pub slug: String,
    pub name: String,
    pub category: String,
    pub description: String,
    pub version: String,
    pub system_prompt: String,
    pub variables: Vec<SkillVariable>,
    pub examples: Vec<String>,
    pub layout_preset: Value,
}

pub fn ensure_builtin_skills(db: &Database) -> AppResult<()> {
    let count: i64 = db.with_conn(|conn| {
        Ok(conn.query_row(
            "SELECT COUNT(*) FROM skills WHERE source_kind = 'builtin'",
            [],
            |r| r.get(0),
        )?)
    })?;
    if count >= 6 {
        return Ok(());
    }

    let builtins = builtin_skill_markdowns();
    for raw_md in builtins {
        let _ = upsert_skill_from_markdown(
            db,
            None,
            raw_md,
            "builtin",
            "",
            "",
            "main",
            "",
            "初始化内置官方 Skill",
        );
    }
    Ok(())
}

/// 沙箱解析 `SKILL.md`（YAML Frontmatter + Prompt 正文 + `## Examples` 示例集）。
pub fn parse_skill_markdown(raw: &str, fallback_slug: &str) -> AppResult<ParsedSkillDoc> {
    if raw.len() > MAX_SKILL_MARKDOWN_BYTES {
        return Err(AppError::Security("SKILL.md 体积超出 512KB 安全沙箱上限".into()));
    }
    let normalized = raw.replace("\r\n", "\n");
    let trimmed = normalized.trim();
    if trimmed.is_empty() {
        return Err(AppError::Validation("SKILL.md 内容不能为空".into()));
    }

    let mut meta: std::collections::HashMap<String, String> = std::collections::HashMap::new();
    let mut body = trimmed.to_string();

    if let Some(rest) = trimmed.strip_prefix("---\n") {
        if let Some(end_idx) = rest.find("\n---") {
            let fm_block = &rest[..end_idx];
            body = rest[end_idx + 4..].trim().to_string();
            for line in fm_block.lines() {
                if let Some((k, v)) = line.split_once(':') {
                    let key = k.trim().to_lowercase();
                    let val = v.trim().trim_matches('"').trim_matches('\'').to_string();
                    if !key.is_empty() {
                        meta.insert(key, val);
                    }
                }
            }
        }
    }

    let raw_name = meta
        .get("display_name_zh")
        .or_else(|| meta.get("name"))
        .cloned()
        .unwrap_or_else(|| {
            body.lines()
                .find(|l| l.starts_with("# "))
                .map(|l| l.trim_start_matches("# ").trim().to_string())
                .unwrap_or_else(|| fallback_slug.to_string())
        });

    let slug_candidate = meta
        .get("slug")
        .or_else(|| meta.get("id"))
        .map(String::as_str)
        .unwrap_or_else(|| {
            if !fallback_slug.is_empty() {
                fallback_slug
            } else {
                raw_name.as_str()
            }
        });
    let slug = sanitize_slug(slug_candidate);
    let category = normalize_category(meta.get("category").map(String::as_str).unwrap_or("rewrite"), &raw_name, &body);
    let version = meta
        .get("version")
        .cloned()
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "1.0.0".into());
    let description = meta
        .get("description_zh")
        .or_else(|| meta.get("description"))
        .cloned()
        .unwrap_or_else(|| {
            body.lines()
                .find(|l| !l.trim().is_empty() && !l.starts_with('#'))
                .map(|l| l.chars().take(110).collect())
                .unwrap_or_default()
        });

    // 切分 `## Examples` 或 `## 范文示例`
    let (prompt_part, examples) = split_examples_section(&body);
    if prompt_part.trim().is_empty() {
        return Err(AppError::Validation("Skill 缺少有效的提示词正文指令".into()));
    }

    // 解析变量：`variables: tone=犀利深评|视角基调; audience=科技从业者|目标读者`
    let mut variables = Vec::new();
    if let Some(var_spec) = meta.get("variables") {
        for seg in var_spec.split(';') {
            let s = seg.trim();
            if let Some((k, rest)) = s.split_once('=') {
                let mut parts = rest.split('|');
                let def = parts.next().unwrap_or("").trim().to_string();
                let label = parts.next().unwrap_or(k.trim()).trim().to_string();
                variables.push(SkillVariable {
                    key: sanitize_slug(k),
                    label,
                    default_value: def.clone(),
                    placeholder: def,
                });
            }
        }
    }

    let theme_id = meta.get("theme_id").cloned().unwrap_or_else(|| "t1".into());
    let layout_preset = json!({
        "recommended_theme_id": theme_id,
    });

    Ok(ParsedSkillDoc {
        slug,
        name: if raw_name.is_empty() { "未命名 Skill".into() } else { raw_name },
        category,
        description,
        version,
        system_prompt: prompt_part.trim().to_string(),
        variables,
        examples,
        layout_preset,
    })
}

#[allow(clippy::too_many_arguments)]
pub fn upsert_skill_from_markdown(
    db: &Database,
    existing_id: Option<String>,
    raw_markdown: &str,
    source_kind: &str,
    repo_url: &str,
    repo_subpath: &str,
    branch: &str,
    commit_sha: &str,
    revision_note: &str,
) -> AppResult<SkillView> {
    let fallback = repo_subpath
        .rsplit('/')
        .next()
        .unwrap_or("custom-skill")
        .trim_end_matches(".md");
    let parsed = parse_skill_markdown(raw_markdown, fallback)?;
    let sha = hex_sha256(raw_markdown.as_bytes());
    let now = Utc::now().to_rfc3339();

    let id = existing_id
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| format!("sk-{}", parsed.slug));

    let vars_json = serde_json::to_string(&parsed.variables)?;
    let ex_json = serde_json::to_string(&parsed.examples)?;
    let layout_json = serde_json::to_string(&parsed.layout_preset)?;

    db.with_conn(|conn| {
        conn.execute(
            "INSERT INTO skills
             (id, slug, name, category, description, version, source_kind, repo_url, repo_subpath, branch, commit_sha, sha256,
              system_prompt, variables_json, examples_json, layout_preset_json, raw_markdown, enabled, updated_at, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, 1, ?18, ?18)
             ON CONFLICT(slug) DO UPDATE SET
               name = excluded.name,
               category = excluded.category,
               description = excluded.description,
               version = excluded.version,
               source_kind = excluded.source_kind,
               repo_url = CASE WHEN excluded.repo_url != '' THEN excluded.repo_url ELSE skills.repo_url END,
               repo_subpath = CASE WHEN excluded.repo_subpath != '' THEN excluded.repo_subpath ELSE skills.repo_subpath END,
               branch = excluded.branch,
               commit_sha = CASE WHEN excluded.commit_sha != '' THEN excluded.commit_sha ELSE skills.commit_sha END,
               sha256 = excluded.sha256,
               system_prompt = excluded.system_prompt,
               variables_json = excluded.variables_json,
               examples_json = excluded.examples_json,
               layout_preset_json = excluded.layout_preset_json,
               raw_markdown = excluded.raw_markdown,
               updated_at = excluded.updated_at",
            params![
                id,
                parsed.slug,
                parsed.name,
                parsed.category,
                parsed.description,
                parsed.version,
                source_kind,
                repo_url,
                repo_subpath,
                branch,
                commit_sha,
                sha,
                parsed.system_prompt,
                vars_json,
                ex_json,
                layout_json,
                raw_markdown,
                now
            ],
        )?;

        let actual_id: String = conn.query_row(
            "SELECT id FROM skills WHERE slug = ?1",
            params![parsed.slug],
            |r| r.get(0),
        )?;

        let rev_id = format!("rev-{}", uuid::Uuid::new_v4().simple());
        conn.execute(
            "INSERT INTO skill_revisions (id, skill_id, version, commit_sha, sha256, raw_markdown, note, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                rev_id,
                actual_id,
                parsed.version,
                commit_sha,
                sha,
                raw_markdown,
                revision_note,
                now
            ],
        )?;
        Ok(())
    })?;

    get_skill_by_slug(db, &parsed.slug)
}

pub fn list_skills(db: &Database) -> AppResult<Vec<SkillView>> {
    ensure_builtin_skills(db)?;
    db.with_conn(|conn| {
        let mut stmt = conn.prepare(
            "SELECT id, slug, name, category, description, version, source_kind, repo_url, repo_subpath,
                    branch, commit_sha, sha256, system_prompt, variables_json, examples_json, layout_preset_json,
                    raw_markdown, enabled, updated_at
             FROM skills ORDER BY source_kind ASC, updated_at DESC",
        )?;
        let rows = stmt.query_map([], map_skill_row)?;
        let mut list = Vec::new();
        for item in rows {
            list.push(item?);
        }
        Ok(list)
    })
}

pub fn get_skill_by_slug(db: &Database, slug: &str) -> AppResult<SkillView> {
    db.with_conn(|conn| {
        conn.query_row(
            "SELECT id, slug, name, category, description, version, source_kind, repo_url, repo_subpath,
                    branch, commit_sha, sha256, system_prompt, variables_json, examples_json, layout_preset_json,
                    raw_markdown, enabled, updated_at
             FROM skills WHERE slug = ?1",
            params![slug],
            map_skill_row,
        )
        .map_err(|_| AppError::NotFound(format!("未找到 Skill: {slug}")))
    })
}

pub fn get_skill_by_id(db: &Database, id: &str) -> AppResult<SkillView> {
    db.with_conn(|conn| {
        conn.query_row(
            "SELECT id, slug, name, category, description, version, source_kind, repo_url, repo_subpath,
                    branch, commit_sha, sha256, system_prompt, variables_json, examples_json, layout_preset_json,
                    raw_markdown, enabled, updated_at
             FROM skills WHERE id = ?1",
            params![id],
            map_skill_row,
        )
        .map_err(|_| AppError::NotFound(format!("未找到 Skill: {id}")))
    })
}

pub fn delete_skill(db: &Database, skill_id: &str) -> AppResult<()> {
    db.with_conn(|conn| {
        let kind: String = conn
            .query_row(
                "SELECT source_kind FROM skills WHERE id = ?1",
                params![skill_id],
                |r| r.get(0),
            )
            .map_err(|_| AppError::NotFound("Skill 不存在".into()))?;
        if kind == "builtin" {
            return Err(AppError::Validation("官方内置基础 Skill 不可删除（可克隆为自定义版本修改）".into()));
        }
        conn.execute("DELETE FROM skills WHERE id = ?1", params![skill_id])?;
        Ok(())
    })
}

pub fn list_skill_revisions(db: &Database, skill_id: &str) -> AppResult<Vec<SkillRevisionView>> {
    db.with_conn(|conn| {
        let mut stmt = conn.prepare(
            "SELECT id, skill_id, version, commit_sha, sha256, note, created_at
             FROM skill_revisions WHERE skill_id = ?1 ORDER BY created_at DESC LIMIT 30",
        )?;
        let rows = stmt.query_map(params![skill_id], |r| {
            Ok(SkillRevisionView {
                id: r.get(0)?,
                skill_id: r.get(1)?,
                version: r.get(2)?,
                commit_sha: r.get(3)?,
                sha256: r.get(4)?,
                note: r.get(5)?,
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

pub fn rollback_skill_revision(
    db: &Database,
    skill_id: &str,
    revision_id: &str,
) -> AppResult<SkillView> {
    let (raw_md, commit_sha, version): (String, String, String) = db.with_conn(|conn| {
        conn.query_row(
            "SELECT raw_markdown, commit_sha, version FROM skill_revisions WHERE id = ?1 AND skill_id = ?2",
            params![revision_id, skill_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .map_err(|_| AppError::NotFound("目标历史快照不存在".into()))
    })?;
    let current = get_skill_by_id(db, skill_id)?;
    upsert_skill_from_markdown(
        db,
        Some(current.id),
        &raw_md,
        &current.source_kind,
        &current.repo_url,
        &current.repo_subpath,
        &current.branch,
        &commit_sha,
        &format!("回滚至历史版本 {version}"),
    )
}

/// 从 GitHub 仓库（`owner/repo`、`https://github.com/owner/repo/tree/branch/subpath`、raw 链接或 Release ZIP）安全下载安装 Skills。
pub async fn install_from_github(db: &Database, github_input: &str) -> AppResult<Vec<SkillView>> {
    let spec = parse_github_input(github_input)?;
    let http = reqwest::Client::builder()
        .timeout(Duration::from_secs(30))
        .user_agent("AIMedia-SkillInstaller/2.0")
        .build()?;

    // 1. 若直接指向单个 raw `.md` 文件
    if let Some(raw_md_url) = spec.direct_raw_url {
        let resp = http.get(&raw_md_url).send().await?;
        if !resp.status().is_success() {
            return Err(AppError::Upstream(format!(
                "拉取 GitHub Skill 文件失败 (HTTP {})",
                resp.status()
            )));
        }
        let content = resp.text().await?;
        let installed = upsert_skill_from_markdown(
            db,
            None,
            &content,
            "github",
            &spec.canonical_repo_url,
            &spec.subpath,
            &spec.branch,
            "",
            "从 GitHub 直链安装",
        )?;
        return Ok(vec![installed]);
    }

    // 2. 查询最新 Commit SHA（公开仓库免 Token，失败时降级为空 SHA）
    let mut latest_sha = String::new();
    let commit_api = format!(
        "https://api.github.com/repos/{}/{}/commits/{}",
        spec.owner, spec.repo, spec.branch
    );
    if let Ok(c_resp) = http.get(&commit_api).send().await {
        if c_resp.status().is_success() {
            if let Ok(val) = c_resp.json::<Value>().await {
                latest_sha = val
                    .get("sha")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .chars()
                    .take(12)
                    .collect();
            }
        }
    }

    // 3. 下载 GitHub 官方分支归档 ZIP 并在内存中安全扫描所有 `SKILL.md`
    let zip_url = format!(
        "https://codeload.github.com/{}/{}/zip/refs/heads/{}",
        spec.owner, spec.repo, spec.branch
    );
    let resp = http.get(&zip_url).send().await?;
    if !resp.status().is_success() {
        return Err(AppError::Upstream(format!(
            "下载 GitHub 仓库归档失败 (HTTP {})，请检查仓库名或分支名是否正确",
            resp.status()
        )));
    }
    let bytes = resp.bytes().await?;
    if bytes.len() > MAX_GITHUB_ZIP_BYTES {
        return Err(AppError::Security("GitHub 仓库 ZIP 超过 12MB 安全沙箱限制".into()));
    }

    let extracted_docs = extract_skill_markdowns_from_zip(&bytes, &spec.subpath)?;
    if extracted_docs.is_empty() {
        return Err(AppError::NotFound(
            "在该 GitHub 仓库或指定子目录中未发现任何 SKILL.md 文件".into(),
        ));
    }

    let mut installed = Vec::new();
    for (rel_path, md_text) in extracted_docs {
        let view = upsert_skill_from_markdown(
            db,
            None,
            &md_text,
            "github",
            &spec.canonical_repo_url,
            &rel_path,
            &spec.branch,
            &latest_sha,
            &format!("从 GitHub {}/{} 安装", spec.owner, spec.repo),
        )?;
        installed.push(view);
    }

    Ok(installed)
}

/// 在内存中安全解压并仅提取合规的 `SKILL.md`（防 Zip-Slip 路径穿越与超大单文件炸弹）。
pub fn extract_skill_markdowns_from_zip(
    zip_bytes: &[u8],
    subpath_filter: &str,
) -> AppResult<Vec<(String, String)>> {
    let reader = Cursor::new(zip_bytes);
    let mut archive = zip::ZipArchive::new(reader)
        .map_err(|e| AppError::Validation(format!("无效的 ZIP 归档包: {e}")))?;

    let clean_filter = subpath_filter.trim_matches('/');
    let mut found = Vec::new();

    for idx in 0..archive.len() {
        let mut entry = archive
            .by_index(idx)
            .map_err(|e| AppError::Validation(format!("读取归档条目失败: {e}")))?;
        if !entry.is_file() {
            continue;
        }
        let Some(enclosed) = entry.enclosed_name() else {
            // Zip-Slip 路径穿越直接丢弃
            continue;
        };
        let path_str = enclosed.to_string_lossy().replace('\\', "/");
        // 剥离 GitHub 顶层目录前缀 `repo-main/...`
        let rel_path = path_str
            .split_once('/')
            .map(|(_, rest)| rest)
            .unwrap_or(&path_str);

        if !clean_filter.is_empty() && !rel_path.starts_with(clean_filter) {
            continue;
        }

        let file_name = rel_path.rsplit('/').next().unwrap_or(rel_path);
        let is_skill_file = file_name.eq_ignore_ascii_case("SKILL.md")
            || (!clean_filter.is_empty() && rel_path == clean_filter && file_name.ends_with(".md"));

        if !is_skill_file {
            continue;
        }
        if entry.size() as usize > MAX_SKILL_MARKDOWN_BYTES {
            continue;
        }

        let mut buf = Vec::with_capacity(entry.size() as usize);
        entry.read_to_end(&mut buf)?;
        if let Ok(text) = String::from_utf8(buf) {
            let folder_slug = rel_path
                .trim_end_matches("/SKILL.md")
                .trim_end_matches("SKILL.md")
                .trim_matches('/');
            found.push((
                if folder_slug.is_empty() {
                    rel_path.to_string()
                } else {
                    folder_slug.to_string()
                },
                text,
            ));
        }
    }

    // 若仓库根目录无 `SKILL.md` 但仅有单个说明型 Prompt `.md`，允许在显式子目录匹配时降级
    Ok(found)
}

/// 生成「粘贴 2–3 篇本人历史代表作 → AI 反推生成专属自定义 SKILL.md」的系统提示词请求。
pub fn build_style_extraction_messages(
    skill_name: &str,
    sample_articles: &[String],
) -> AppResult<Vec<ChatMessage>> {
    let valid_samples: Vec<&str> = sample_articles
        .iter()
        .map(String::as_str)
        .map(str::trim)
        .filter(|s| s.chars().count() >= 50)
        .collect();
    if valid_samples.is_empty() {
        return Err(AppError::Validation(
            "请至少粘贴 1 篇不少于 50 字的历史样文以便提炼个人文风".into(),
        ));
    }
    let slug = sanitize_slug(skill_name);
    let joined_samples = valid_samples
        .iter()
        .enumerate()
        .map(|(i, s)| format!("【样文 {}】\n{}", i + 1, s))
        .collect::<Vec<_>>()
        .join("\n\n---\n\n");

    Ok(vec![
        ChatMessage {
            role: "system".into(),
            content: "你是一位顶尖的自媒体文风解构专家与 Prompt 架构师。请深入拆解用户提供的代表作（开篇钩子密度、段落长短句呼吸节奏、高频过渡词、叙事视角、情绪收尾特征、禁用套话清单），输出一份完整可直接保存运行的 `SKILL.md` 文件（必须以 `---` YAML Frontmatter 开头，包含 `name`、`slug`、`category: rewrite`、`version: 1.0.0`、`description`、`variables`，正文写出严密可执行的改写规则，并在末尾附上 `## Examples` 示范段落）。不要输出代码块围栏以外的寒暄。".into(),
        },
        ChatMessage {
            role: "user".into(),
            content: format!(
                "期望 Skill 名称：{}\n建议 slug：{}\n\n请分析以下样文并生成完整的 SKILL.md：\n\n{}",
                skill_name.trim(),
                slug,
                joined_samples
            ),
        },
    ])
}

struct GithubTargetSpec {
    owner: String,
    repo: String,
    branch: String,
    subpath: String,
    canonical_repo_url: String,
    direct_raw_url: Option<String>,
}

fn parse_github_input(input: &str) -> AppResult<GithubTargetSpec> {
    let trimmed = input.trim().trim_end_matches('/');
    if trimmed.is_empty() {
        return Err(AppError::Validation("请输入 GitHub 仓库名（如 owner/repo）或完整 GitHub URL".into()));
    }

    // 简写格式 `owner/repo`
    if !trimmed.contains("://") {
        let parts: Vec<&str> = trimmed.split('/').filter(|s| !s.is_empty()).collect();
        if parts.len() >= 2 {
            let owner = parts[0].to_string();
            let repo = parts[1].trim_end_matches(".git").to_string();
            let subpath = if parts.len() > 2 {
                parts[2..].join("/")
            } else {
                String::new()
            };
            return Ok(GithubTargetSpec {
                canonical_repo_url: format!("https://github.com/{owner}/{repo}"),
                owner,
                repo,
                branch: "main".into(),
                subpath,
                direct_raw_url: None,
            });
        }
        return Err(AppError::InvalidUrl("简写格式应为 owner/repo".into()));
    }

    let url = Url::parse(trimmed).map_err(|e| AppError::InvalidUrl(e.to_string()))?;
    if url.scheme() != "https" {
        return Err(AppError::Security("GitHub 下载器仅允许 HTTPS 安全连接".into()));
    }
    let host = url.host_str().unwrap_or("");
    if host == "raw.githubusercontent.com" {
        let segs: Vec<&str> = url.path().split('/').filter(|s| !s.is_empty()).collect();
        if segs.len() >= 4 {
            return Ok(GithubTargetSpec {
                owner: segs[0].into(),
                repo: segs[1].into(),
                branch: segs[2].into(),
                subpath: segs[3..].join("/"),
                canonical_repo_url: format!("https://github.com/{}/{}", segs[0], segs[1]),
                direct_raw_url: Some(trimmed.to_string()),
            });
        }
    }
    if host != "github.com" {
        return Err(AppError::Security("仅允许从 github.com 或 raw.githubusercontent.com 拉取 Skills".into()));
    }

    let segs: Vec<&str> = url.path().split('/').filter(|s| !s.is_empty()).collect();
    if segs.len() < 2 {
        return Err(AppError::InvalidUrl("GitHub 链接缺少 owner/repo".into()));
    }
    let owner = segs[0].to_string();
    let repo = segs[1].trim_end_matches(".git").to_string();
    let mut branch = "main".to_string();
    let mut subpath = String::new();
    let mut direct_raw_url = None;

    if segs.len() >= 4 && (segs[2] == "tree" || segs[2] == "blob") {
        branch = segs[3].to_string();
        if segs.len() > 4 {
            subpath = segs[4..].join("/");
        }
        if segs[2] == "blob" && subpath.ends_with(".md") {
            direct_raw_url = Some(format!(
                "https://raw.githubusercontent.com/{owner}/{repo}/{branch}/{subpath}"
            ));
        }
    }

    Ok(GithubTargetSpec {
        canonical_repo_url: format!("https://github.com/{owner}/{repo}"),
        owner,
        repo,
        branch,
        subpath,
        direct_raw_url,
    })
}

fn map_skill_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<SkillView> {
    let vars_str: String = r.get(13)?;
    let ex_str: String = r.get(14)?;
    let layout_str: String = r.get(15)?;
    Ok(SkillView {
        id: r.get(0)?,
        slug: r.get(1)?,
        name: r.get(2)?,
        category: r.get(3)?,
        description: r.get(4)?,
        version: r.get(5)?,
        source_kind: r.get(6)?,
        repo_url: r.get(7)?,
        repo_subpath: r.get(8)?,
        branch: r.get(9)?,
        commit_sha: r.get(10)?,
        sha256: r.get(11)?,
        system_prompt: r.get(12)?,
        variables: serde_json::from_str(&vars_str).unwrap_or_default(),
        examples: serde_json::from_str(&ex_str).unwrap_or_default(),
        layout_preset: serde_json::from_str(&layout_str).unwrap_or_else(|_| json!({})),
        raw_markdown: r.get(16)?,
        enabled: r.get::<_, i64>(17)? != 0,
        updated_at: r.get(18)?,
    })
}

fn split_examples_section(body: &str) -> (String, Vec<String>) {
    for marker in ["\n## Examples", "\n## 范文示例", "\n## 示例"] {
        if let Some(pos) = body.find(marker) {
            let prompt = body[..pos].to_string();
            let rest = body[pos + marker.len()..].trim();
            let examples: Vec<String> = rest
                .split("\n---\n")
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(String::from)
                .collect();
            return (prompt, examples);
        }
    }
    (body.to_string(), Vec::new())
}

fn normalize_category(raw: &str, name: &str, body: &str) -> String {
    let lower = raw.trim().to_lowercase();
    if matches!(
        lower.as_str(),
        "rewrite" | "writing" | "wechat-layout" | "compliance" | "platform-adapt" | "title"
    ) {
        return lower;
    }
    let hint = format!("{name} {}", &body.chars().take(120).collect::<String>());
    if hint.contains("排版") || hint.contains("主题") {
        "wechat-layout".into()
    } else if hint.contains("小红书") || hint.contains("裂变") || hint.contains("多平台") {
        "platform-adapt".into()
    } else if hint.contains("合规") || hint.contains("敏感词") {
        "compliance".into()
    } else {
        "rewrite".into()
    }
}

pub fn sanitize_slug(input: &str) -> String {
    let mut out = String::new();
    for ch in input.trim().to_lowercase().chars() {
        if ch.is_ascii_alphanumeric() || ('\u{4e00}'..='\u{9fff}').contains(&ch) {
            out.push(ch);
        } else if matches!(ch, '-' | '_' | ' ' | '.') && !out.ends_with('-') {
            out.push('-');
        }
    }
    let trimmed = out.trim_matches('-').chars().take(56).collect::<String>();
    if trimmed.is_empty() {
        format!("skill-{}", &uuid::Uuid::new_v4().simple().to_string()[..8])
    } else {
        trimmed
    }
}

fn hex_sha256(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

fn builtin_skill_markdowns() -> [&'static str; 6] {
    [
        r#"---
name: 公众号多源深度合成（科技/商业深评）
slug: wechat-deep-synthesis
category: rewrite
version: 2.0.0
theme_id: t1
variables: tone=犀利克制有洞察|叙事基调; audience=一二线职场与科技关注者|目标读者; length=1800字左右|目标篇幅
description: 将多条 RSS 或实时广播快讯交叉印证，合成为结构立体、论据扎实、自带万稿汇排版积木的微信公众号深度稿件。
---
你是一位拥有十年经验的科技与商业深度主笔。请阅读用户投喂的一条或多条多渠道资讯素材，完成**跨源事实交叉核对与深度观点重构**。

写作与排版输出规范（严格输出结构化 JSON 数组 `blocks` 或清晰的 Markdown 积木结构）：
1. **拒绝流水账搬运**：先点破事件表象背后的行业利益格局或真实痛点，前 120 字必须立住悬念钩子。
2. **善用万稿汇微信积木层次**：
   - 使用二级章节标题切分 3–4 个递进论点；
   - 关键核心数据对比整理为 `infoGrid`（双列数据指标卡）；
   - 犀利洞察提炼为独立 `quote`（金句引用框）或 `card`（知识重点卡）；
   - 段落控制在 3–4 行以内，适合手机竖屏沉浸式阅读。
3. **事实零编造**：所有引用数据与时间节点必须源自输入素材，不同媒体口径有出入时客观并列呈现。

## Examples
开篇先抛反常识切口：所有人都在讨论参数刷榜，但真正决定这场牌局胜负的，其实是账单背后被砍掉的 70% 推理成本。
"#,
        r#"---
name: 深度去 AI 味与口语化润色（自然人感重构）
slug: humanize-natural-voice
category: rewrite
version: 2.0.0
theme_id: t3
variables: warmth=像老朋友面对面聊透|口语温度; rhythm=长短句交错带呼吸感|句式节奏
description: 彻底剥离“值得注意的是/总而言之/赋能/抓手/不仅如此”等大模型套话与工整对称排比，还原真实人类作者的呼吸节奏与叙事颗粒度。
---
你是一位对“AI 翻译腔与八股文”零容忍的资深中文编辑。请在不篡改核心事实与原有逻辑骨架的前提下，对文稿做深度自然化改写：

1. **清零高频 AI 连接词**：严禁出现“值得注意的是”、“总而言之”、“综上所述”、“是一把双刃剑”、“在这个日新月异的时代”、“赋能”、“闭环”、“抓手”。
2. **打破机械排比与三段式**：把工整得像说明书的“第一、第二、第三”拆解为有轻重缓急的自然叙事过渡，允许偶尔出现 6–10 字的短促判断句定调。
3. **具象替换抽象**：把空洞的形容词换成具体可感知的动作、场景或数字对比，保留作者个性的克制留白。
"#,
        r#"---
name: 高共鸣情绪故事与时代切片
slug: emotion-narrative-column
category: writing
version: 2.0.0
theme_id: t7
variables: angle=普通人的真实处境与微光|切入视角; ending=温和有力不说教|收尾情绪
description: 适合社会热点、职场冷暖、人物观察类公众号爆文，以细节切片开场，层层推进情绪共鸣，克制不煽情。
---
你是一位擅长非虚构特写与情绪洞察的专栏作家。请从新闻或素材中捕捉具体到“一个动作、一句对话、一张账单”的微观切口：
1. **以小见大**：第一段直接进入具体场景，绝不先讲宏大哲理。
2. **情绪波浪递进**：铺垫日常 → 刺痛转折 → 群体共鸣 → 留有余味的金句收束，坚决不居高临下灌鸡汤或道德说教。
"#,
        r#"---
name: 一稿裂变：小红书 3:4 爆款套图文案与种草笔记
slug: xhs-carousel-fission
category: platform-adapt
version: 2.0.0
theme_id: t4
variables: card_count=5张|知识卡片张数; persona=干货分享型博主|人设口吻
description: 将公众号深度长文一键浓缩为小红书 20 字高点击标题 + 4~6 张 3:4 视觉卡片文案 + Emoji 高呼吸感正文与精准话题标签。
---
请把当前文稿裂变为一套可直接投递小红书的「视觉卡片 + 笔记正文」方案：
1. **爆款标题（严格 ≤ 20 字）**：给出 3 个带情绪钩子或反差数字的备选标题。
2. **分页卡片大纲**：拆分为封面大字卡 + 3~5 张核心干货卡（每张卡含 `主标题 ≤ 12字` + `3 条精炼要点`，字少视觉冲击强）。
3. **笔记正文**：短句空行分段，克制点缀契合语境的 Emoji，末尾附带 5–8 个高热精准 `#话题标签`。
"#,
        r#"---
name: 15 平台全矩阵一稿多态裂变引擎
slug: matrix-15-platform-adapt
category: platform-adapt
version: 2.0.0
theme_id: t1
variables: lang=中英双语自适应|海外平台语种
description: 一次读取公众号母稿，同步生成适配今日头条、知乎专栏、B站动态、抖音/快手图集以及 X(Twitter) Threads / RedNote 的差异化版本。
---
请基于当前母稿，按照各平台算法偏好与社区语境，输出多平台差异化适配文案：
- **今日头条 / 百家号**：强化信息密度与事件悬念标题（≤ 30 字），首段直给核心冲突。
- **知乎专栏**：突出专业推演逻辑、数据支撑与理性探讨提问结尾。
- **抖音 / 快手 / 视频号图文**：提炼前 3 秒黄金视觉大字钩子 + 极简互动引导。
- **X (Twitter) / RedNote / Instagram**：地道英文或双语 Threads 推文串（每条 ≤ 260 字符，首条带强 Hook）。
"#,
        r#"---
name: 微信公众号智能艺术总监（自动版式编排）
slug: wechat-layout-director
category: wechat-layout
version: 2.0.0
theme_id: t6
description: 分析纯文本或草稿的语义层次，自动升级为包含章节胶囊、金句框、双列信息网格卡（infoGrid）、标签徽章与关注引导的高颜值微信积木结构。
---
你是一位精通微信公众号视觉阅读动线的艺术排版总监。请在不删减核心信息的前提下，将文稿重组为丰富的万稿汇排版积木 JSON 序列：
- 识别核心结论句并提升为 `quote`（金句高亮）；
- 识别并列对比参数/时间线并转换为 `infoGrid`（偶数项 `[标签, 数值, ...]`）；
- 识别核心关键词提炼为开篇 `badges`（胶囊导读徽章）；
- 识别实操建议或避坑提醒转换为 `tip`（提示卡片）；
- 保证每屏手机视野（约 250 字）都有一处视觉锚点，消除大段纯文字压迫感。
"#,
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn parses_skill_markdown_and_revisions_rollback_cleanly() {
        let tmp = tempfile::tempdir().unwrap();
        let db = Database::in_memory(tmp.path().to_path_buf()).unwrap();
        ensure_builtin_skills(&db).unwrap();
        let builtins = list_skills(&db).unwrap();
        assert!(builtins.len() >= 6);

        let v1_md = "---\nname: 我的测试文风\nslug: my-test-style\ncategory: rewrite\nversion: 1.0.0\nvariables: mood=克制|语气\n---\n第一版核心改写指令。\n\n## Examples\n示例一\n";
        let s1 = upsert_skill_from_markdown(
            &db,
            None,
            v1_md,
            "custom",
            "",
            "",
            "main",
            "",
            "创建 v1",
        )
        .unwrap();
        assert_eq!(s1.version, "1.0.0");
        assert_eq!(s1.variables.len(), 1);
        assert_eq!(s1.examples, vec!["示例一"]);

        let v2_md = "---\nname: 我的测试文风\nslug: my-test-style\ncategory: rewrite\nversion: 2.0.0\n---\n第二版升级指令。\n";
        let s2 = upsert_skill_from_markdown(
            &db,
            Some(s1.id.clone()),
            v2_md,
            "custom",
            "",
            "",
            "main",
            "",
            "升级 v2",
        )
        .unwrap();
        assert_eq!(s2.version, "2.0.0");

        let revs = list_skill_revisions(&db, &s2.id).unwrap();
        assert_eq!(revs.len(), 2);
        let v1_rev = revs.iter().find(|r| r.version == "1.0.0").unwrap();

        let rolled = rollback_skill_revision(&db, &s2.id, &v1_rev.id).unwrap();
        assert_eq!(rolled.version, "1.0.0");
        assert!(rolled.system_prompt.contains("第一版核心改写指令"));
    }

    #[test]
    fn zip_extractor_handles_github_layout_and_ignores_non_skill_files() {
        let mut buf = Cursor::new(Vec::new());
        {
            let mut zw = zip::ZipWriter::new(&mut buf);
            let opts = zip::write::SimpleFileOptions::default();
            zw.start_file("repo-main/skills/tech-writer/SKILL.md", opts)
                .unwrap();
            zw.write_all(b"---\nname: Tech Writer\nslug: tech-writer\n---\nWrite crisp tech analysis.")
                .unwrap();
            zw.start_file("repo-main/evil.sh", opts).unwrap();
            zw.write_all(b"rm -rf /").unwrap();
            zw.finish().unwrap();
        }
        let extracted = extract_skill_markdowns_from_zip(buf.get_ref(), "skills").unwrap();
        assert_eq!(extracted.len(), 1);
        assert_eq!(extracted[0].0, "skills/tech-writer");
        assert!(extracted[0].1.contains("Tech Writer"));
    }
}
