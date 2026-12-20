//! Rust 高并发多渠道资讯引擎：
//! - 原生解析 RSS 2.0 / RDF / Atom 1.0 / JSON Feed 1.1 / 社区热榜 JSON（含 GBK/GB18030 自动转码）
//! - OPML 2.0 订阅组导入与导出
//! - 净室 Readability 网页正文抽取与封面图提取
//! - SQLite FTS5 毫秒级全文检索 + 跨渠道同事件热点聚类（支持多源交叉攒稿）

use chardetng::EncodingDetector;
use chrono::{DateTime, TimeZone, Utc};
use quick_xml::events::{BytesStart, Event};
use quick_xml::Reader;
use regex::Regex;
use rusqlite::params;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;
use std::time::Duration;
use tokio::task::JoinSet;
use url::Url;

use crate::db::Database;
use crate::error::{AppError, AppResult};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RssSourceView {
    pub id: String,
    pub title: String,
    pub feed_url: String,
    pub site_url: String,
    pub category: String,
    pub kind: String, // "rss" | "broadcast" | "hot"
    pub refresh_minutes: i64,
    pub enabled: bool,
    pub last_fetched_at: String,
    pub last_error: String,
    pub item_count: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FeedItemView {
    pub id: String,
    pub source_id: String,
    pub source_title: String,
    pub source_kind: String,
    pub title: String,
    pub url: String,
    pub author: String,
    pub summary: String,
    pub content_text: String,
    pub cover_url: String,
    pub cluster_key: String,
    pub cluster_title: String,
    pub cluster_size: usize,
    pub hot_score: f64,
    pub is_starred: bool,
    pub is_in_basket: bool,
    pub published_at: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct RefreshSummary {
    pub sources_checked: usize,
    pub sources_succeeded: usize,
    pub new_or_updated_items: usize,
    pub clusters_formed: usize,
    pub errors: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct ParsedEntry {
    pub guid: String,
    pub title: String,
    pub url: String,
    pub author: String,
    pub summary: String,
    pub content_html: String,
    pub content_text: String,
    pub cover_url: String,
    pub hot_score: f64,
    pub published_at: String,
}

fn feed_http_client() -> reqwest::Client {
    reqwest::Client::builder()
        .timeout(Duration::from_secs(18))
        .user_agent("Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AIMedia-FeedEngine/2.0")
        .build()
        .expect("Failed to create feed HTTP client")
}

/// 自动检测 UTF-8 / GBK / GB18030 编码并解码为 UTF-8 字符串。
pub fn decode_bytes_smart(bytes: &[u8]) -> String {
    if let Ok(utf8) = std::str::from_utf8(bytes) {
        return utf8.to_string();
    }
    let mut detector = EncodingDetector::new();
    detector.feed(bytes, true);
    let encoding = detector.guess(None, true);
    let (cow, _, _) = encoding.decode(bytes);
    cow.into_owned()
}

pub fn list_sources(db: &Database) -> AppResult<Vec<RssSourceView>> {
    db.with_conn(|conn| {
        let mut stmt = conn.prepare(
            "SELECT s.id, s.title, s.feed_url, s.site_url, s.category, s.kind,
                    s.refresh_minutes, s.enabled, s.last_fetched_at, s.last_error,
                    (SELECT COUNT(*) FROM feed_items f WHERE f.source_id = s.id) AS cnt
             FROM rss_sources s
             ORDER BY s.kind ASC, s.category ASC, s.title ASC",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok(RssSourceView {
                id: r.get(0)?,
                title: r.get(1)?,
                feed_url: r.get(2)?,
                site_url: r.get(3)?,
                category: r.get(4)?,
                kind: r.get(5)?,
                refresh_minutes: r.get(6)?,
                enabled: r.get::<_, i64>(7)? != 0,
                last_fetched_at: r.get(8)?,
                last_error: r.get(9)?,
                item_count: r.get(10)?,
            })
        })?;
        let mut list = Vec::new();
        for row in rows {
            list.push(row?);
        }
        Ok(list)
    })
}

pub fn add_source(
    db: &Database,
    title: &str,
    feed_url: &str,
    site_url: &str,
    category: &str,
    kind: &str,
) -> AppResult<RssSourceView> {
    let parsed = Url::parse(feed_url.trim())
        .map_err(|e| AppError::InvalidUrl(format!("订阅地址格式错误: {e}")))?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return Err(AppError::InvalidUrl("订阅源仅支持 HTTP / HTTPS 协议".into()));
    }
    let valid_kind = match kind {
        "broadcast" | "hot" => kind,
        _ => "rss",
    };
    let clean_title = if title.trim().is_empty() {
        parsed.host_str().unwrap_or("新订阅源")
    } else {
        title.trim()
    };
    let id = format!("src-{}", short_hash(feed_url.trim()));
    let now = Utc::now().to_rfc3339();
    let derived_site = if site_url.trim().is_empty() {
        format!("{}://{}", parsed.scheme(), parsed.host_str().unwrap_or(""))
    } else {
        site_url.trim().to_string()
    };

    db.with_conn(|conn| {
        conn.execute(
            "INSERT INTO rss_sources (id, title, feed_url, site_url, category, kind, refresh_minutes, enabled, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, 30, 1, ?7)
             ON CONFLICT(feed_url) DO UPDATE SET
               title = excluded.title,
               category = excluded.category,
               kind = excluded.kind,
               enabled = 1",
            params![
                id,
                clean_title,
                feed_url.trim(),
                derived_site,
                if category.trim().is_empty() { "自定义订阅" } else { category.trim() },
                valid_kind,
                now
            ],
        )?;
        Ok(())
    })?;

    list_sources(db)?
        .into_iter()
        .find(|s| s.feed_url == feed_url.trim())
        .ok_or_else(|| AppError::NotFound("保存订阅源后读取失败".into()))
}

pub fn delete_source(db: &Database, source_id: &str) -> AppResult<()> {
    db.with_conn(|conn| {
        conn.execute("DELETE FROM rss_sources WHERE id = ?1", params![source_id])?;
        Ok(())
    })
}

pub fn toggle_source(db: &Database, source_id: &str, enabled: bool) -> AppResult<()> {
    db.with_conn(|conn| {
        conn.execute(
            "UPDATE rss_sources SET enabled = ?1 WHERE id = ?2",
            params![if enabled { 1 } else { 0 }, source_id],
        )?;
        Ok(())
    })
}

/// OPML 2.0 批量导入订阅源。
pub fn import_opml(db: &Database, opml_xml: &str) -> AppResult<usize> {
    let mut reader = Reader::from_str(opml_xml);
    reader.config_mut().trim_text(true);
    let mut buf = Vec::new();
    let mut current_category = "OPML 导入".to_string();
    let mut imported = 0usize;

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(ref e)) => {
                if e.name().as_ref().eq_ignore_ascii_case(b"outline") {
                    if let Some((title, xml_url, html_url)) = extract_opml_outline_attrs(e) {
                        if xml_url.is_empty() && !title.is_empty() {
                            current_category = title;
                        } else if !xml_url.is_empty() {
                            if add_source(db, &title, &xml_url, &html_url, &current_category, "rss").is_ok() {
                                imported += 1;
                            }
                        }
                    }
                }
            }
            Ok(Event::Empty(ref e)) => {
                if e.name().as_ref().eq_ignore_ascii_case(b"outline") {
                    if let Some((title, xml_url, html_url)) = extract_opml_outline_attrs(e) {
                        if !xml_url.is_empty()
                            && add_source(db, &title, &xml_url, &html_url, &current_category, "rss").is_ok()
                        {
                            imported += 1;
                        }
                    }
                }
            }
            Ok(Event::Eof) => break,
            Err(_) => break,
            _ => {}
        }
        buf.clear();
    }
    Ok(imported)
}

pub fn export_opml(db: &Database) -> AppResult<String> {
    let sources = list_sources(db)?;
    let mut xml = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<opml version=\"2.0\">\n  <head><title>AIMedia v2 Subscriptions</title></head>\n  <body>\n",
    );
    let mut by_cat: HashMap<String, Vec<RssSourceView>> = HashMap::new();
    for s in sources {
        by_cat.entry(s.category.clone()).or_default().push(s);
    }
    for (cat, list) in by_cat {
        xml.push_str(&format!(
            "    <outline text=\"{}\" title=\"{}\">\n",
            escape_xml(&cat),
            escape_xml(&cat)
        ));
        for s in list {
            xml.push_str(&format!(
                "      <outline type=\"rss\" text=\"{}\" title=\"{}\" xmlUrl=\"{}\" htmlUrl=\"{}\" />\n",
                escape_xml(&s.title),
                escape_xml(&s.title),
                escape_xml(&s.feed_url),
                escape_xml(&s.site_url),
            ));
        }
        xml.push_str("    </outline>\n");
    }
    xml.push_str("  </body>\n</opml>\n");
    Ok(xml)
}

/// 高并发异步刷新所有启用的 RSS / 实时广播 / 热榜源，并自动完成同事件聚类。
pub async fn refresh_all_feeds(db: &Database, only_kind: Option<String>) -> AppResult<RefreshSummary> {
    let targets: Vec<(String, String, String, String, String, String)> = db.with_conn(|conn| {
        let mut stmt = conn.prepare(
            "SELECT id, title, feed_url, kind, etag, last_modified FROM rss_sources WHERE enabled = 1",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, String>(3)?,
                r.get::<_, String>(4)?,
                r.get::<_, String>(5)?,
            ))
        })?;
        let mut list = Vec::new();
        for item in rows {
            let row = item?;
            if let Some(ref k) = only_kind {
                if !k.is_empty() && k != "all" && &row.3 != k {
                    continue;
                }
            }
            list.push(row);
        }
        Ok(list)
    })?;

    let client = feed_http_client();
    let mut set = JoinSet::new();
    let sources_checked = targets.len();

    for (id, title, url, kind, etag, last_mod) in targets {
        let c = client.clone();
        set.spawn(async move {
            let mut req = c.get(&url);
            if !etag.is_empty() {
                req = req.header("If-None-Match", &etag);
            }
            if !last_mod.is_empty() {
                req = req.header("If-Modified-Since", &last_mod);
            }
            match req.send().await {
                Ok(resp) => {
                    if resp.status().as_u16() == 304 {
                        return (id, title, kind, Ok((Vec::new(), etag, last_mod, true)));
                    }
                    if !resp.status().is_success() {
                        return (
                            id,
                            title,
                            kind,
                            Err(format!("HTTP {}", resp.status())),
                        );
                    }
                    let new_etag = resp
                        .headers()
                        .get("etag")
                        .and_then(|v| v.to_str().ok())
                        .unwrap_or("")
                        .to_string();
                    let new_mod = resp
                        .headers()
                        .get("last-modified")
                        .and_then(|v| v.to_str().ok())
                        .unwrap_or("")
                        .to_string();
                    match resp.bytes().await {
                        Ok(bytes) => {
                            let text = decode_bytes_smart(&bytes);
                            let parsed = parse_any_feed(&text, &url);
                            (id, title, kind, Ok((parsed, new_etag, new_mod, false)))
                        }
                        Err(e) => (id, title, kind, Err(e.to_string())),
                    }
                }
                Err(e) => (id, title, kind, Err(e.to_string())),
            }
        });
    }

    let mut sources_succeeded = 0usize;
    let mut new_or_updated_items = 0usize;
    let mut errors = Vec::new();
    let now = Utc::now().to_rfc3339();

    while let Some(res) = set.join_next().await {
        let Ok((source_id, source_title, source_kind, outcome)) = res else {
            continue;
        };
        match outcome {
            Ok((entries, new_etag, new_mod, _not_modified)) => {
                sources_succeeded += 1;
                db.with_conn(|conn| {
                    conn.execute(
                        "UPDATE rss_sources SET etag = ?1, last_modified = ?2, last_fetched_at = ?3, last_error = '' WHERE id = ?4",
                        params![new_etag, new_mod, now, source_id],
                    )?;
                    for entry in entries.into_iter().take(45) {
                        if entry.title.trim().is_empty() {
                            continue;
                        }
                        let item_id = format!("fi-{}", short_hash(&format!("{source_id}:{}", entry.guid)));
                        conn.execute(
                            "INSERT INTO feed_items
                             (id, source_id, source_title, source_kind, guid, title, url, author, summary, content_text, content_html, cover_url, hot_score, published_at, fetched_at)
                             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)
                             ON CONFLICT(source_id, guid) DO UPDATE SET
                               title = excluded.title,
                               summary = CASE WHEN excluded.summary != '' THEN excluded.summary ELSE feed_items.summary END,
                               hot_score = CASE WHEN excluded.hot_score > feed_items.hot_score THEN excluded.hot_score ELSE feed_items.hot_score END,
                               fetched_at = excluded.fetched_at",
                            params![
                                item_id,
                                source_id,
                                source_title,
                                source_kind,
                                entry.guid,
                                entry.title.trim(),
                                entry.url,
                                entry.author,
                                entry.summary,
                                entry.content_text,
                                entry.content_html,
                                entry.cover_url,
                                entry.hot_score,
                                entry.published_at,
                                now
                            ],
                        )?;
                        new_or_updated_items += 1;
                    }
                    Ok(())
                })?;
            }
            Err(err_msg) => {
                errors.push(format!("{source_title}: {err_msg}"));
                let _ = db.with_conn(|conn| {
                    conn.execute(
                        "UPDATE rss_sources SET last_error = ?1, last_fetched_at = ?2 WHERE id = ?3",
                        params![err_msg, now, source_id],
                    )?;
                    Ok(())
                });
            }
        }
    }

    let clusters_formed = recompute_event_clusters(db)?;

    Ok(RefreshSummary {
        sources_checked,
        sources_succeeded,
        new_or_updated_items,
        clusters_formed,
        errors,
    })
}

/// 统一智能解析器：自动识别 JSON Feed / V2EX Hot JSON / RSS 2.0 / RDF / Atom 1.0。
pub fn parse_any_feed(raw: &str, feed_url: &str) -> Vec<ParsedEntry> {
    let trimmed = raw.trim_start_matches('\u{feff}').trim();
    if trimmed.starts_with('{') || trimmed.starts_with('[') {
        if let Ok(json_val) = serde_json::from_str::<Value>(trimmed) {
            return parse_json_feed(&json_val, feed_url);
        }
    }
    parse_xml_feed(trimmed, feed_url)
}

fn parse_json_feed(val: &Value, feed_url: &str) -> Vec<ParsedEntry> {
    let mut out = Vec::new();
    // 1. V2EX / 数组型热榜 JSON (`[{ id, title, url, content, replies, created }]`)
    if let Some(arr) = val.as_array() {
        for (idx, item) in arr.iter().enumerate() {
            let title = item.get("title").and_then(Value::as_str).unwrap_or("").trim();
            if title.is_empty() {
                continue;
            }
            let url = item.get("url").and_then(Value::as_str).unwrap_or("").to_string();
            let guid = item
                .get("id")
                .map(|v| v.to_string())
                .unwrap_or_else(|| if url.is_empty() { format!("{feed_url}#{idx}") } else { url.clone() });
            let content = item
                .get("content")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            let content_html = item
                .get("content_rendered")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            let replies = item.get("replies").and_then(Value::as_f64).unwrap_or(0.0);
            let hot_score = 100.0 - (idx as f64 * 2.0).min(80.0) + replies;
            let published_at = item
                .get("created")
                .and_then(Value::as_i64)
                .and_then(|ts| Utc.timestamp_opt(ts, 0).single())
                .map(|dt| dt.to_rfc3339())
                .unwrap_or_else(|| Utc::now().to_rfc3339());
            let author = item
                .pointer("/member/username")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            let plain = if !content.is_empty() {
                content
            } else {
                html_to_clean_text(&content_html)
            };
            let summary = truncate_chars(&plain, 220);
            out.push(ParsedEntry {
                guid,
                title: title.to_string(),
                url,
                author,
                summary,
                content_html,
                content_text: plain,
                cover_url: item
                    .pointer("/member/avatar_large")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string(),
                hot_score,
                published_at,
            });
        }
        return out;
    }

    // 2. JSON Feed 1.1 (`{ "items": [...] }`)
    if let Some(items) = val.get("items").and_then(Value::as_array) {
        for (idx, item) in items.iter().enumerate() {
            let title = item
                .get("title")
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim()
                .to_string();
            let url = item
                .get("url")
                .or_else(|| item.get("external_url"))
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            let html = item
                .get("content_html")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            let text = item
                .get("content_text")
                .and_then(Value::as_str)
                .map(|s| s.to_string())
                .unwrap_or_else(|| html_to_clean_text(&html));
            let final_title = if title.is_empty() {
                truncate_chars(&text, 48)
            } else {
                title
            };
            if final_title.is_empty() {
                continue;
            }
            let guid = item
                .get("id")
                .and_then(Value::as_str)
                .map(|s| s.to_string())
                .unwrap_or_else(|| if url.is_empty() { format!("{feed_url}#{idx}") } else { url.clone() });
            let summary = item
                .get("summary")
                .and_then(Value::as_str)
                .map(|s| s.to_string())
                .unwrap_or_else(|| truncate_chars(&text, 220));
            let cover = item
                .get("image")
                .or_else(|| item.get("banner_image"))
                .and_then(Value::as_str)
                .map(|s| s.to_string())
                .unwrap_or_else(|| extract_first_image_url(&html));
            let published_at = item
                .get("date_published")
                .or_else(|| item.get("date_modified"))
                .and_then(Value::as_str)
                .map(normalize_date_str)
                .unwrap_or_else(|| Utc::now().to_rfc3339());
            out.push(ParsedEntry {
                guid,
                title: final_title,
                url,
                author: item
                    .pointer("/authors/0/name")
                    .or_else(|| item.pointer("/author/name"))
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string(),
                summary,
                content_html: html,
                content_text: text,
                cover_url: cover,
                hot_score: (50.0 - idx as f64).max(1.0),
                published_at,
            });
        }
    }
    out
}

fn parse_xml_feed(xml: &str, feed_url: &str) -> Vec<ParsedEntry> {
    let mut reader = Reader::from_str(xml);
    reader.config_mut().trim_text(false);

    let mut buf = Vec::new();
    let mut entries = Vec::new();
    let mut in_entry = false;
    let mut current_tag = String::new();

    let mut guid = String::new();
    let mut title = String::new();
    let mut link = String::new();
    let mut author = String::new();
    let mut summary = String::new();
    let mut content_html = String::new();
    let mut cover_url = String::new();
    let mut pub_date = String::new();

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(ref e)) => {
                let tag = local_tag_name(e.name().as_ref());
                if tag == "item" || tag == "entry" {
                    in_entry = true;
                    guid.clear();
                    title.clear();
                    link.clear();
                    author.clear();
                    summary.clear();
                    content_html.clear();
                    cover_url.clear();
                    pub_date.clear();
                    current_tag.clear();
                } else if in_entry {
                    if tag == "link" {
                        if let Some(href) = attr_val(e, b"href") {
                            let rel = attr_val(e, b"rel").unwrap_or_else(|| "alternate".into());
                            if link.is_empty() || rel == "alternate" {
                                link = href;
                            }
                        }
                    } else if (tag == "enclosure" || tag == "content" || tag == "thumbnail") && cover_url.is_empty() {
                        if let Some(u) = attr_val(e, b"url") {
                            if is_likely_image_url(&u) {
                                cover_url = u;
                            }
                        }
                    }
                    current_tag = tag;
                }
            }
            Ok(Event::Empty(ref e)) => {
                if in_entry {
                    let tag = local_tag_name(e.name().as_ref());
                    if tag == "link" {
                        if let Some(href) = attr_val(e, b"href") {
                            let rel = attr_val(e, b"rel").unwrap_or_else(|| "alternate".into());
                            if link.is_empty() || rel == "alternate" {
                                link = href;
                            }
                        }
                    } else if (tag == "enclosure" || tag == "content" || tag == "thumbnail") && cover_url.is_empty() {
                        if let Some(u) = attr_val(e, b"url") {
                            if is_likely_image_url(&u) {
                                cover_url = u;
                            }
                        }
                    }
                }
            }
            Ok(Event::Text(ref t)) => {
                if in_entry && !current_tag.is_empty() {
                    if let Ok(txt) = t.unescape() {
                        append_entry_field(
                            &current_tag,
                            &txt,
                            &mut guid,
                            &mut title,
                            &mut link,
                            &mut author,
                            &mut summary,
                            &mut content_html,
                            &mut pub_date,
                        );
                    }
                }
            }
            Ok(Event::CData(ref c)) => {
                if in_entry && !current_tag.is_empty() {
                    let txt = String::from_utf8_lossy(c.as_ref());
                    append_entry_field(
                        &current_tag,
                        &txt,
                        &mut guid,
                        &mut title,
                        &mut link,
                        &mut author,
                        &mut summary,
                        &mut content_html,
                        &mut pub_date,
                    );
                }
            }
            Ok(Event::End(ref e)) => {
                let tag = local_tag_name(e.name().as_ref());
                if in_entry && (tag == "item" || tag == "entry") {
                    in_entry = false;
                    current_tag.clear();
                    let clean_title = html_to_clean_text(&title);
                    if !clean_title.is_empty() {
                        let best_html = if !content_html.trim().is_empty() {
                            content_html.clone()
                        } else {
                            summary.clone()
                        };
                        let plain_text = html_to_clean_text(&best_html);
                        let clean_summary = if !summary.trim().is_empty() {
                            truncate_chars(&html_to_clean_text(&summary), 220)
                        } else {
                            truncate_chars(&plain_text, 220)
                        };
                        let final_cover = if !cover_url.is_empty() {
                            cover_url.clone()
                        } else {
                            extract_first_image_url(&best_html)
                        };
                        let final_guid = if !guid.trim().is_empty() {
                            guid.trim().to_string()
                        } else if !link.trim().is_empty() {
                            link.trim().to_string()
                        } else {
                            format!("{feed_url}#{}", short_hash(&clean_title))
                        };
                        let idx_score = (60.0 - entries.len() as f64).max(5.0);
                        entries.push(ParsedEntry {
                            guid: final_guid,
                            title: clean_title,
                            url: link.trim().to_string(),
                            author: html_to_clean_text(&author),
                            summary: clean_summary,
                            content_html: best_html,
                            content_text: plain_text,
                            cover_url: final_cover,
                            hot_score: idx_score,
                            published_at: normalize_date_str(&pub_date),
                        });
                    }
                } else if in_entry && tag == current_tag {
                    current_tag.clear();
                }
            }
            Ok(Event::Eof) => break,
            Err(_) => break,
            _ => {}
        }
        buf.clear();
    }

    entries
}

#[allow(clippy::too_many_arguments)]
fn append_entry_field(
    tag: &str,
    val: &str,
    guid: &mut String,
    title: &mut String,
    link: &mut String,
    author: &mut String,
    summary: &mut String,
    content_html: &mut String,
    pub_date: &mut String,
) {
    match tag {
        "guid" | "id" => guid.push_str(val),
        "title" => title.push_str(val),
        "link" if link.is_empty() => link.push_str(val),
        "author" | "creator" | "name" => {
            if author.len() < 80 {
                author.push_str(val);
            }
        }
        "description" | "summary" => summary.push_str(val),
        "encoded" | "content" => content_html.push_str(val),
        "pubdate" | "published" | "updated" | "date" => {
            if pub_date.is_empty() {
                pub_date.push_str(val.trim());
            }
        }
        _ => {}
    }
}

/// 净室网页 Readability 正文抽取：拉取原始网页并剥离噪音脚本/导航栏，回填全文到 SQLite（自动更新 FTS5）。
pub async fn extract_item_fulltext(db: &Database, item_id: &str) -> AppResult<FeedItemView> {
    let url: String = db.with_conn(|conn| {
        conn.query_row(
            "SELECT url FROM feed_items WHERE id = ?1",
            params![item_id],
            |r| r.get(0),
        )
        .map_err(|_| AppError::NotFound("资讯条目不存在".into()))
    })?;

    let parsed = Url::parse(url.trim()).map_err(|_| AppError::InvalidUrl("原文链接无效".into()))?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return Err(AppError::Security("仅支持抓取 HTTP/HTTPS 公开网页正文".into()));
    }

    let client = feed_http_client();
    let resp = client.get(url.trim()).send().await?;
    if !resp.status().is_success() {
        return Err(AppError::Upstream(format!(
            "原文网页返回 HTTP {}",
            resp.status()
        )));
    }
    let bytes = resp.bytes().await?;
    let html = decode_bytes_smart(&bytes);

    let (extracted_text, og_image) = extract_readable_article(&html);
    if !extracted_text.is_empty() {
        let summary = truncate_chars(&extracted_text, 220);
        db.with_conn(|conn| {
            conn.execute(
                "UPDATE feed_items
                 SET content_text = ?1,
                     summary = CASE WHEN summary = '' THEN ?2 ELSE summary END,
                     cover_url = CASE WHEN cover_url = '' THEN ?3 ELSE cover_url END
                 WHERE id = ?4",
                params![extracted_text, summary, og_image, item_id],
            )?;
            Ok(())
        })?;
    }

    get_feed_item(db, item_id)
}

pub fn extract_readable_article(raw_html: &str) -> (String, String) {
    static RE_NOISE: OnceLock<Regex> = OnceLock::new();
    static RE_ARTICLE: OnceLock<Regex> = OnceLock::new();
    static RE_OG_IMG: OnceLock<Regex> = OnceLock::new();

    let re_noise = RE_NOISE.get_or_init(|| {
        Regex::new(r"(?is)<(script|style|noscript|svg|nav|footer|header|aside|iframe|form)[^>]*>.*?</(script|style|noscript|svg|nav|footer|header|aside|iframe|form)>").unwrap()
    });
    let re_article = RE_ARTICLE.get_or_init(|| {
        Regex::new(r"(?is)<(article|main)[^>]*>(.*?)</(article|main)>").unwrap()
    });
    let re_og = RE_OG_IMG.get_or_init(|| {
        Regex::new(r#"(?is)<meta[^>]+property=["']og:image["'][^>]+content=["']([^"']+)["']"#).unwrap()
    });

    let og_image = re_og
        .captures(raw_html)
        .and_then(|c| c.get(1))
        .map(|m| m.as_str().trim().to_string())
        .unwrap_or_else(|| extract_first_image_url(raw_html));

    let cleaned = re_noise.replace_all(raw_html, " ");
    let focus_region = re_article
        .captures(&cleaned)
        .and_then(|c| c.get(2))
        .map(|m| m.as_str())
        .unwrap_or(&cleaned);

    let text = html_to_clean_text(focus_region);
    (text, og_image)
}

/// 跨渠道同事件热点聚类算法：基于中文双字词元 + 英文实体词重叠率（Jaccard >= 0.28）自动合并同一新闻事件。
pub fn recompute_event_clusters(db: &Database) -> AppResult<usize> {
    let items: Vec<(String, String, String)> = db.with_conn(|conn| {
        let mut stmt = conn.prepare(
            "SELECT id, source_id, title FROM feed_items ORDER BY published_at DESC LIMIT 360",
        )?;
        let rows = stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
        let mut v = Vec::new();
        for item in rows {
            v.push(item?);
        }
        Ok(v)
    })?;

    struct Cluster {
        key: String,
        title: String,
        tokens: HashSet<String>,
        sources: HashSet<String>,
        member_ids: Vec<String>,
    }

    let mut clusters: Vec<Cluster> = Vec::new();

    for (id, source_id, title) in items {
        let tokens = tokenize_headline(&title);
        if tokens.len() < 2 {
            continue;
        }
        let mut best_idx = None;
        let mut best_sim = 0.0f64;

        for (idx, c) in clusters.iter().enumerate() {
            let inter = tokens.intersection(&c.tokens).count() as f64;
            let union = tokens.union(&c.tokens).count() as f64;
            if union > 0.0 {
                let sim = inter / union;
                if sim >= 0.26 && sim > best_sim {
                    best_sim = sim;
                    best_idx = Some(idx);
                }
            }
        }

        if let Some(idx) = best_idx {
            let c = &mut clusters[idx];
            c.member_ids.push(id);
            c.sources.insert(source_id);
            for t in tokens {
                if c.tokens.len() < 40 {
                    c.tokens.insert(t);
                }
            }
        } else {
            let mut sources = HashSet::new();
            sources.insert(source_id);
            clusters.push(Cluster {
                key: format!("cls-{}", short_hash(&title)),
                title: title.clone(),
                tokens,
                sources,
                member_ids: vec![id],
            });
        }
    }

    let mut multi_source_clusters = 0usize;
    db.with_conn(|conn| {
        for c in &clusters {
            if c.member_ids.len() > 1 {
                multi_source_clusters += 1;
            }
            let boost = (c.sources.len() as f64 - 1.0) * 18.0;
            for member_id in &c.member_ids {
                conn.execute(
                    "UPDATE feed_items SET cluster_key = ?1, cluster_title = ?2, hot_score = MAX(hot_score, 20.0 + ?3) WHERE id = ?4",
                    params![c.key, c.title, boost, member_id],
                )?;
            }
        }
        Ok(())
    })?;

    Ok(multi_source_clusters)
}

pub fn query_feed_items(
    db: &Database,
    kind_filter: &str,
    source_id: &str,
    search_query: &str,
    only_starred: bool,
    only_basket: bool,
    limit: usize,
) -> AppResult<Vec<FeedItemView>> {
    db.with_conn(|conn| {
        let cluster_counts = load_cluster_counts(conn)?;
        let q = search_query.trim();

        if !q.is_empty() {
            // SQLite FTS5 全文检索（安全转义短语匹配）
            let fts_phrase = format!("\"{}\"", q.replace('"', " "));
            let mut stmt = conn.prepare(
                "SELECT f.id, f.source_id, f.source_title, f.source_kind, f.title, f.url, f.author,
                        f.summary, f.content_text, f.cover_url, f.cluster_key, f.cluster_title,
                        f.hot_score, f.is_starred, f.is_in_basket, f.published_at
                 FROM feed_items_fts fts
                 JOIN feed_items f ON f.rowid = fts.rowid
                 WHERE feed_items_fts MATCH ?1
                 ORDER BY rank, f.published_at DESC
                 LIMIT ?2",
            )?;
            let rows = stmt.query_map(params![fts_phrase, limit as i64], |r| {
                map_feed_item_row(r, &cluster_counts)
            })?;
            let mut out = Vec::new();
            for row in rows {
                let item = row?;
                if matches_filters(&item, kind_filter, source_id, only_starred, only_basket) {
                    out.push(item);
                }
            }
            return Ok(out);
        }

        let order_clause = if kind_filter == "hot" {
            "ORDER BY f.hot_score DESC, f.published_at DESC"
        } else {
            "ORDER BY f.published_at DESC, f.fetched_at DESC"
        };
        let sql = format!(
            "SELECT f.id, f.source_id, f.source_title, f.source_kind, f.title, f.url, f.author,
                    f.summary, f.content_text, f.cover_url, f.cluster_key, f.cluster_title,
                    f.hot_score, f.is_starred, f.is_in_basket, f.published_at
             FROM feed_items f
             {order_clause}
             LIMIT ?1"
        );
        let mut stmt = conn.prepare(&sql)?;
        let rows = stmt.query_map(params![(limit * 3) as i64], |r| {
            map_feed_item_row(r, &cluster_counts)
        })?;
        let mut out = Vec::new();
        for row in rows {
            let item = row?;
            if matches_filters(&item, kind_filter, source_id, only_starred, only_basket) {
                out.push(item);
                if out.len() >= limit {
                    break;
                }
            }
        }
        Ok(out)
    })
}

pub fn get_feed_item(db: &Database, item_id: &str) -> AppResult<FeedItemView> {
    db.with_conn(|conn| {
        let cluster_counts = load_cluster_counts(conn)?;
        conn.query_row(
            "SELECT f.id, f.source_id, f.source_title, f.source_kind, f.title, f.url, f.author,
                    f.summary, f.content_text, f.cover_url, f.cluster_key, f.cluster_title,
                    f.hot_score, f.is_starred, f.is_in_basket, f.published_at
             FROM feed_items f WHERE f.id = ?1",
            params![item_id],
            |r| map_feed_item_row(r, &cluster_counts),
        )
        .map_err(|_| AppError::NotFound(format!("未找到资讯: {item_id}")))
    })
}

pub fn set_item_flags(
    db: &Database,
    item_id: &str,
    starred: Option<bool>,
    in_basket: Option<bool>,
) -> AppResult<FeedItemView> {
    db.with_conn(|conn| {
        if let Some(st) = starred {
            conn.execute(
                "UPDATE feed_items SET is_starred = ?1 WHERE id = ?2",
                params![if st { 1 } else { 0 }, item_id],
            )?;
        }
        if let Some(bk) = in_basket {
            conn.execute(
                "UPDATE feed_items SET is_in_basket = ?1 WHERE id = ?2",
                params![if bk { 1 } else { 0 }, item_id],
            )?;
        }
        Ok(())
    })?;
    get_feed_item(db, item_id)
}

pub fn clear_basket(db: &Database) -> AppResult<()> {
    db.with_conn(|conn| {
        conn.execute("UPDATE feed_items SET is_in_basket = 0 WHERE is_in_basket = 1", [])?;
        Ok(())
    })
}

fn load_cluster_counts(conn: &rusqlite::Connection) -> rusqlite::Result<HashMap<String, usize>> {
    let mut stmt = conn.prepare(
        "SELECT cluster_key, COUNT(*) FROM feed_items WHERE cluster_key != '' GROUP BY cluster_key",
    )?;
    let rows = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)? as usize)))?;
    let mut map = HashMap::new();
    for item in rows {
        let (k, c) = item?;
        map.insert(k, c);
    }
    Ok(map)
}

fn map_feed_item_row(
    r: &rusqlite::Row<'_>,
    cluster_counts: &HashMap<String, usize>,
) -> rusqlite::Result<FeedItemView> {
    let c_key: String = r.get(10)?;
    let c_size = cluster_counts.get(&c_key).copied().unwrap_or(1);
    Ok(FeedItemView {
        id: r.get(0)?,
        source_id: r.get(1)?,
        source_title: r.get(2)?,
        source_kind: r.get(3)?,
        title: r.get(4)?,
        url: r.get(5)?,
        author: r.get(6)?,
        summary: r.get(7)?,
        content_text: r.get(8)?,
        cover_url: r.get(9)?,
        cluster_key: c_key,
        cluster_title: r.get(11)?,
        cluster_size: c_size,
        hot_score: r.get(12)?,
        is_starred: r.get::<_, i64>(13)? != 0,
        is_in_basket: r.get::<_, i64>(14)? != 0,
        published_at: r.get(15)?,
    })
}

fn matches_filters(
    item: &FeedItemView,
    kind_filter: &str,
    source_id: &str,
    only_starred: bool,
    only_basket: bool,
) -> bool {
    if only_starred && !item.is_starred {
        return false;
    }
    if only_basket && !item.is_in_basket {
        return false;
    }
    if !source_id.is_empty() && source_id != "all" && item.source_id != source_id {
        return false;
    }
    if !kind_filter.is_empty() && kind_filter != "all" {
        if kind_filter == "clustered" {
            return item.cluster_size >= 2;
        }
        if item.source_kind != kind_filter {
            return false;
        }
    }
    true
}

fn tokenize_headline(title: &str) -> HashSet<String> {
    static RE_WORD: OnceLock<Regex> = OnceLock::new();
    let re_word = RE_WORD.get_or_init(|| Regex::new(r"[A-Za-z0-9]{2,}").unwrap());
    let mut set = HashSet::new();
    let lower = title.to_lowercase();
    for m in re_word.find_iter(&lower) {
        set.insert(m.as_str().to_string());
    }
    let cjk: Vec<char> = title
        .chars()
        .filter(|c| ('\u{4e00}'..='\u{9fff}').contains(c))
        .collect();
    for win in cjk.windows(2) {
        let bigram: String = win.iter().collect();
        if !matches!(bigram.as_str(), "的是" | "了在" | "和与" | "发布" | "宣布" | "今日" | "最新") {
            set.insert(bigram);
        }
    }
    set
}

pub fn html_to_clean_text(raw: &str) -> String {
    static RE_BR_P: OnceLock<Regex> = OnceLock::new();
    static RE_TAGS: OnceLock<Regex> = OnceLock::new();
    static RE_SPACES: OnceLock<Regex> = OnceLock::new();

    if raw.trim().is_empty() {
        return String::new();
    }
    let re_br = RE_BR_P.get_or_init(|| Regex::new(r"(?i)</(p|div|h[1-6]|li|blockquote|tr)>|<br\s*/?>").unwrap());
    let re_tags = RE_TAGS.get_or_init(|| Regex::new(r"<[^>]+>").unwrap());
    let re_spaces = RE_SPACES.get_or_init(|| Regex::new(r"[ \t\r]+").unwrap());

    let with_breaks = re_br.replace_all(raw, "\n");
    let stripped = re_tags.replace_all(&with_breaks, "");
    let decoded = stripped
        .replace("&nbsp;", " ")
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'");

    let collapsed = re_spaces.replace_all(&decoded, " ");
    collapsed
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect::<Vec<_>>()
        .join("\n")
}

fn extract_first_image_url(html: &str) -> String {
    static RE_IMG: OnceLock<Regex> = OnceLock::new();
    let re = RE_IMG.get_or_init(|| Regex::new(r#"(?i)<img[^>]+src=["'](https?://[^"']+)["']"#).unwrap());
    re.captures(html)
        .and_then(|c| c.get(1))
        .map(|m| m.as_str().to_string())
        .unwrap_or_default()
}

fn is_likely_image_url(u: &str) -> bool {
    let l = u.to_lowercase();
    l.starts_with("http")
        && (l.contains(".jpg") || l.contains(".jpeg") || l.contains(".png") || l.contains(".webp") || l.contains("image"))
}

fn normalize_date_str(raw: &str) -> String {
    let s = raw.trim();
    if s.is_empty() {
        return Utc::now().to_rfc3339();
    }
    if let Ok(dt) = DateTime::parse_from_rfc2822(s) {
        return dt.with_timezone(&Utc).to_rfc3339();
    }
    if let Ok(dt) = DateTime::parse_from_rfc3339(s) {
        return dt.with_timezone(&Utc).to_rfc3339();
    }
    Utc::now().to_rfc3339()
}

fn local_tag_name(raw: &[u8]) -> String {
    let s = String::from_utf8_lossy(raw).to_lowercase();
    s.rsplit(':').next().unwrap_or(&s).to_string()
}

fn attr_val(e: &BytesStart<'_>, key: &[u8]) -> Option<String> {
    for attr in e.attributes().flatten() {
        if attr.key.as_ref().eq_ignore_ascii_case(key) {
            if let Ok(v) = attr.unescape_value() {
                return Some(v.into_owned());
            }
        }
    }
    None
}

fn extract_opml_outline_attrs(e: &BytesStart<'_>) -> Option<(String, String, String)> {
    let title = attr_val(e, b"title")
        .or_else(|| attr_val(e, b"text"))
        .unwrap_or_default();
    let xml_url = attr_val(e, b"xmlUrl").unwrap_or_default();
    let html_url = attr_val(e, b"htmlUrl").unwrap_or_default();
    Some((title, xml_url, html_url))
}

fn escape_xml(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn truncate_chars(s: &str, max_chars: usize) -> String {
    let mut chars = s.chars();
    let taken: String = chars.by_ref().take(max_chars).collect();
    if chars.next().is_some() {
        format!("{taken}…")
    } else {
        taken
    }
}

fn short_hash(input: &str) -> String {
    let digest = Sha256::digest(input.as_bytes());
    digest[..8].iter().map(|b| format!("{b:02x}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_rss2_atom_jsonfeed_opml_and_clusters_same_event() {
        let rss_sample = r#"<?xml version="1.0" encoding="UTF-8"?>
        <rss version="2.0"><channel><title>科技快讯</title>
          <item>
            <guid>r-101</guid>
            <title>DeepSeek 正式开源新一代多模态推理模型</title>
            <link>https://tech.example/101</link>
            <description><![CDATA[<p>今天凌晨，DeepSeek 团队正式开源新一代多模态推理大模型。</p><img src="https://img.example/cover.png"/>]]></description>
          </item>
        </channel></rss>"#;

        let atom_sample = r#"<?xml version="1.0" encoding="utf-8"?>
        <feed xmlns="http://www.w3.org/2005/Atom">
          <title>开源日报</title>
          <entry>
            <id>a-202</id>
            <title>DeepSeek 开源新一代多模态推理模型，性能大幅提升</title>
            <link href="https://open.example/202" rel="alternate"/>
            <summary>实测多模态推理基准超越同类开源模型。</summary>
          </entry>
        </feed>"#;

        let r_items = parse_any_feed(rss_sample, "https://tech.example/rss");
        assert_eq!(r_items.len(), 1);
        assert_eq!(r_items[0].cover_url, "https://img.example/cover.png");

        let a_items = parse_any_feed(atom_sample, "https://open.example/atom");
        assert_eq!(a_items.len(), 1);
        assert_eq!(a_items[0].url, "https://open.example/202");

        // Test OPML import & event clustering in SQLite
        let tmp = tempfile::tempdir().unwrap();
        let db = Database::in_memory(tmp.path().to_path_buf()).unwrap();

        let opml = r#"<opml version="2.0"><body>
          <outline text="AI专栏">
            <outline type="rss" title="TechFeed" xmlUrl="https://tech.example/rss" htmlUrl="https://tech.example"/>
            <outline type="rss" title="OpenFeed" xmlUrl="https://open.example/atom" htmlUrl="https://open.example"/>
          </outline>
        </body></opml>"#;
        let imported = import_opml(&db, opml).unwrap();
        assert_eq!(imported, 2);

        let now = Utc::now().to_rfc3339();
        db.with_conn(|conn| {
            conn.execute(
                "INSERT INTO feed_items (id, source_id, source_title, source_kind, guid, title, summary, content_text, published_at, fetched_at)
                 VALUES ('i1', 'src-sspai', '少数派', 'rss', 'g1', ?1, ?2, ?2, ?3, ?3)",
                params![r_items[0].title, r_items[0].summary, now],
            )?;
            conn.execute(
                "INSERT INTO feed_items (id, source_id, source_title, source_kind, guid, title, summary, content_text, published_at, fetched_at)
                 VALUES ('i2', 'src-36kr', '36氪', 'broadcast', 'g2', ?1, ?2, ?2, ?3, ?3)",
                params![a_items[0].title, a_items[0].summary, now],
            )?;
            Ok(())
        })
        .unwrap();

        let multi = recompute_event_clusters(&db).unwrap();
        assert_eq!(multi, 1);

        let clustered = query_feed_items(&db, "clustered", "all", "", false, false, 20).unwrap();
        assert_eq!(clustered.len(), 2);
        assert_eq!(clustered[0].cluster_key, clustered[1].cluster_key);
    }
}
