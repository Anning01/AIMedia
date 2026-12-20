//! 本地优先 SQLite 数据层（WAL 模式 + Foreign Keys + FTS5 全文检索索引）。
//! 统一持久化：加密凭据库、模型任务路由、RSS/广播订阅源、聚类资讯与 FTS5 索引、
//! 声明式 Skills 与版本历史、文稿与版本时光机快照、15 平台隔离账号与自动化发布队列。

use chrono::Utc;
use rusqlite::{params, Connection};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use crate::error::AppResult;

pub struct Database {
    conn: Mutex<Connection>,
    pub app_data_dir: PathBuf,
}

impl Database {
    pub fn open(app_data_dir: &Path) -> AppResult<Self> {
        std::fs::create_dir_all(app_data_dir)?;
        let db_path = app_data_dir.join("aimedia_v2.db");
        let conn = Connection::open(db_path)?;
        Self::configure_and_migrate(conn, app_data_dir.to_path_buf())
    }

    pub fn in_memory(temp_dir: PathBuf) -> AppResult<Self> {
        std::fs::create_dir_all(&temp_dir)?;
        let conn = Connection::open_in_memory()?;
        Self::configure_and_migrate(conn, temp_dir)
    }

    pub fn with_conn<T, F>(&self, f: F) -> AppResult<T>
    where
        F: FnOnce(&Connection) -> AppResult<T>,
    {
        let guard = self
            .conn
            .lock()
            .expect("SQLite mutex poisoned in AIMedia Database");
        f(&guard)
    }

    pub fn with_conn_mut<T, F>(&self, f: F) -> AppResult<T>
    where
        F: FnOnce(&mut Connection) -> AppResult<T>,
    {
        let mut guard = self
            .conn
            .lock()
            .expect("SQLite mutex poisoned in AIMedia Database");
        f(&mut guard)
    }

    fn configure_and_migrate(conn: Connection, app_data_dir: PathBuf) -> AppResult<Self> {
        conn.execute_batch(
            "
            PRAGMA journal_mode = WAL;
            PRAGMA synchronous = NORMAL;
            PRAGMA foreign_keys = ON;
            PRAGMA busy_timeout = 5000;

            CREATE TABLE IF NOT EXISTS app_settings (
                key TEXT PRIMARY KEY,
                value TEXT NOT NULL,
                updated_at TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS credential_vault (
                id TEXT PRIMARY KEY,
                provider_kind TEXT NOT NULL, -- 'cat_api' | 'openai_compat' | 'anthropic' | 'gemini' | 'ollama' | 'wechat_official'
                label TEXT NOT NULL,
                base_url TEXT NOT NULL,
                nonce_b64 TEXT NOT NULL,
                ciphertext_b64 TEXT NOT NULL,
                key_preview TEXT NOT NULL,
                models_json TEXT NOT NULL DEFAULT '[]',
                meta_json TEXT NOT NULL DEFAULT '{}',
                is_active INTEGER NOT NULL DEFAULT 1,
                created_at TEXT NOT NULL,
                updated_at TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS model_routes (
                task_role TEXT PRIMARY KEY, -- 'rewrite' | 'summarize' | 'image' | 'compliance'
                provider_id TEXT NOT NULL,
                model_id TEXT NOT NULL,
                temperature REAL NOT NULL DEFAULT 0.7,
                max_tokens INTEGER NOT NULL DEFAULT 4096,
                updated_at TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS rss_sources (
                id TEXT PRIMARY KEY,
                title TEXT NOT NULL,
                feed_url TEXT NOT NULL UNIQUE,
                site_url TEXT NOT NULL DEFAULT '',
                category TEXT NOT NULL DEFAULT '科技前沿',
                kind TEXT NOT NULL DEFAULT 'rss', -- 'rss' | 'broadcast' | 'hot'
                refresh_minutes INTEGER NOT NULL DEFAULT 30,
                enabled INTEGER NOT NULL DEFAULT 1,
                etag TEXT NOT NULL DEFAULT '',
                last_modified TEXT NOT NULL DEFAULT '',
                last_fetched_at TEXT NOT NULL DEFAULT '',
                last_error TEXT NOT NULL DEFAULT '',
                created_at TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS feed_items (
                id TEXT PRIMARY KEY,
                source_id TEXT NOT NULL REFERENCES rss_sources(id) ON DELETE CASCADE,
                source_title TEXT NOT NULL DEFAULT '',
                source_kind TEXT NOT NULL DEFAULT 'rss',
                guid TEXT NOT NULL,
                title TEXT NOT NULL,
                url TEXT NOT NULL DEFAULT '',
                author TEXT NOT NULL DEFAULT '',
                summary TEXT NOT NULL DEFAULT '',
                content_text TEXT NOT NULL DEFAULT '',
                content_html TEXT NOT NULL DEFAULT '',
                cover_url TEXT NOT NULL DEFAULT '',
                tags_json TEXT NOT NULL DEFAULT '[]',
                cluster_key TEXT NOT NULL DEFAULT '',
                cluster_title TEXT NOT NULL DEFAULT '',
                hot_score REAL NOT NULL DEFAULT 0.0,
                is_starred INTEGER NOT NULL DEFAULT 0,
                is_in_basket INTEGER NOT NULL DEFAULT 0,
                published_at TEXT NOT NULL,
                fetched_at TEXT NOT NULL,
                UNIQUE(source_id, guid)
            );

            CREATE INDEX IF NOT EXISTS idx_feed_items_published ON feed_items(published_at DESC);
            CREATE INDEX IF NOT EXISTS idx_feed_items_cluster ON feed_items(cluster_key);
            CREATE INDEX IF NOT EXISTS idx_feed_items_basket ON feed_items(is_in_basket);

            CREATE VIRTUAL TABLE IF NOT EXISTS feed_items_fts USING fts5(
                title,
                summary,
                content_text,
                cluster_title,
                content='feed_items',
                content_rowid='rowid',
                tokenize='unicode61'
            );

            CREATE TRIGGER IF NOT EXISTS trg_feed_items_ai AFTER INSERT ON feed_items BEGIN
                INSERT INTO feed_items_fts(rowid, title, summary, content_text, cluster_title)
                VALUES (new.rowid, new.title, new.summary, new.content_text, new.cluster_title);
            END;

            CREATE TRIGGER IF NOT EXISTS trg_feed_items_ad AFTER DELETE ON feed_items BEGIN
                INSERT INTO feed_items_fts(feed_items_fts, rowid, title, summary, content_text, cluster_title)
                VALUES ('delete', old.rowid, old.title, old.summary, old.content_text, old.cluster_title);
            END;

            CREATE TRIGGER IF NOT EXISTS trg_feed_items_au AFTER UPDATE ON feed_items BEGIN
                INSERT INTO feed_items_fts(feed_items_fts, rowid, title, summary, content_text, cluster_title)
                VALUES ('delete', old.rowid, old.title, old.summary, old.content_text, old.cluster_title);
                INSERT INTO feed_items_fts(rowid, title, summary, content_text, cluster_title)
                VALUES (new.rowid, new.title, new.summary, new.content_text, new.cluster_title);
            END;

            CREATE TABLE IF NOT EXISTS skills (
                id TEXT PRIMARY KEY,
                slug TEXT NOT NULL UNIQUE,
                name TEXT NOT NULL,
                category TEXT NOT NULL, -- 'rewrite' | 'writing' | 'wechat-layout' | 'compliance' | 'platform-adapt' | 'title'
                description TEXT NOT NULL DEFAULT '',
                version TEXT NOT NULL DEFAULT '1.0.0',
                source_kind TEXT NOT NULL DEFAULT 'custom', -- 'builtin' | 'custom' | 'github'
                repo_url TEXT NOT NULL DEFAULT '',
                repo_subpath TEXT NOT NULL DEFAULT '',
                branch TEXT NOT NULL DEFAULT 'main',
                commit_sha TEXT NOT NULL DEFAULT '',
                sha256 TEXT NOT NULL DEFAULT '',
                system_prompt TEXT NOT NULL,
                variables_json TEXT NOT NULL DEFAULT '[]',
                examples_json TEXT NOT NULL DEFAULT '[]',
                layout_preset_json TEXT NOT NULL DEFAULT '{}',
                raw_markdown TEXT NOT NULL,
                enabled INTEGER NOT NULL DEFAULT 1,
                updated_at TEXT NOT NULL,
                created_at TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS skill_revisions (
                id TEXT PRIMARY KEY,
                skill_id TEXT NOT NULL REFERENCES skills(id) ON DELETE CASCADE,
                version TEXT NOT NULL,
                commit_sha TEXT NOT NULL DEFAULT '',
                sha256 TEXT NOT NULL DEFAULT '',
                raw_markdown TEXT NOT NULL,
                note TEXT NOT NULL DEFAULT '',
                created_at TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS documents (
                id TEXT PRIMARY KEY,
                title TEXT NOT NULL,
                subtitle TEXT NOT NULL DEFAULT '',
                author TEXT NOT NULL DEFAULT '',
                summary TEXT NOT NULL DEFAULT '',
                blocks_json TEXT NOT NULL,
                theme_id TEXT NOT NULL DEFAULT 't1',
                theme_overrides_json TEXT NOT NULL DEFAULT '{}',
                cover_config_json TEXT NOT NULL DEFAULT '{}',
                source_item_ids_json TEXT NOT NULL DEFAULT '[]',
                active_skill_id TEXT NOT NULL DEFAULT '',
                platform_variants_json TEXT NOT NULL DEFAULT '{}',
                status TEXT NOT NULL DEFAULT 'draft',
                updated_at TEXT NOT NULL,
                created_at TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS document_versions (
                id TEXT PRIMARY KEY,
                document_id TEXT NOT NULL REFERENCES documents(id) ON DELETE CASCADE,
                version_num INTEGER NOT NULL,
                label TEXT NOT NULL,
                blocks_json TEXT NOT NULL,
                diff_summary TEXT NOT NULL DEFAULT '',
                created_at TEXT NOT NULL
            );

            CREATE INDEX IF NOT EXISTS idx_doc_versions_doc ON document_versions(document_id, version_num DESC);

            CREATE TABLE IF NOT EXISTS platform_accounts (
                id TEXT PRIMARY KEY,
                platform TEXT NOT NULL,
                display_name TEXT NOT NULL,
                handle TEXT NOT NULL DEFAULT '',
                avatar_url TEXT NOT NULL DEFAULT '',
                profile_dir TEXT NOT NULL,
                proxy_url TEXT NOT NULL DEFAULT '',
                publish_channel TEXT NOT NULL DEFAULT 'cdp', -- 'cdp' | 'wechat_official_api'
                encrypted_creds_id TEXT NOT NULL DEFAULT '',
                wechat_draft_only INTEGER NOT NULL DEFAULT 1,
                daily_limit INTEGER NOT NULL DEFAULT 10,
                status TEXT NOT NULL DEFAULT 'needs_login', -- 'ready' | 'needs_login' | 'expired' | 'busy'
                last_checked_at TEXT NOT NULL DEFAULT '',
                meta_json TEXT NOT NULL DEFAULT '{}',
                created_at TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS publish_jobs (
                id TEXT PRIMARY KEY,
                document_id TEXT NOT NULL,
                account_id TEXT NOT NULL REFERENCES platform_accounts(id) ON DELETE CASCADE,
                platform TEXT NOT NULL,
                action TEXT NOT NULL DEFAULT 'draft', -- 'draft' | 'publish'
                title TEXT NOT NULL,
                body_payload_json TEXT NOT NULL,
                media_paths_json TEXT NOT NULL DEFAULT '[]',
                scheduled_at TEXT NOT NULL DEFAULT '',
                status TEXT NOT NULL DEFAULT 'queued', -- 'queued' | 'running' | 'draft_saved' | 'published' | 'failed' | 'cancelled'
                remote_url TEXT NOT NULL DEFAULT '',
                remote_id TEXT NOT NULL DEFAULT '',
                error_message TEXT NOT NULL DEFAULT '',
                attempts INTEGER NOT NULL DEFAULT 0,
                executed_at TEXT NOT NULL DEFAULT '',
                created_at TEXT NOT NULL
            );

            CREATE INDEX IF NOT EXISTS idx_publish_jobs_status ON publish_jobs(status, scheduled_at);

            CREATE TABLE IF NOT EXISTS automation_pipelines (
                id TEXT PRIMARY KEY,
                name TEXT NOT NULL,
                enabled INTEGER NOT NULL DEFAULT 0,
                source_category TEXT NOT NULL DEFAULT '全部',
                keywords_json TEXT NOT NULL DEFAULT '[]',
                rewrite_skill_id TEXT NOT NULL DEFAULT '',
                theme_id TEXT NOT NULL DEFAULT 't1',
                target_account_ids_json TEXT NOT NULL DEFAULT '[]',
                publish_action TEXT NOT NULL DEFAULT 'draft',
                interval_minutes INTEGER NOT NULL DEFAULT 120,
                daily_cap INTEGER NOT NULL DEFAULT 5,
                runs_today INTEGER NOT NULL DEFAULT 0,
                last_run_at TEXT NOT NULL DEFAULT '',
                last_status TEXT NOT NULL DEFAULT '待启动',
                created_at TEXT NOT NULL
            );
            ",
        )?;

        let db = Self {
            conn: Mutex::new(conn),
            app_data_dir,
        };
        db.seed_defaults()?;
        Ok(db)
    }

    fn seed_defaults(&self) -> AppResult<()> {
        let now = Utc::now().to_rfc3339();
        self.with_conn(|conn| {
            let source_count: i64 =
                conn.query_row("SELECT COUNT(*) FROM rss_sources", [], |r| r.get(0))?;
            if source_count == 0 {
                let curated_sources = [
                    (
                        "src-sspai",
                        "少数派 sspai",
                        "https://sspai.com/feed",
                        "https://sspai.com",
                        "科技与效率",
                        "rss",
                        30,
                    ),
                    (
                        "src-ruanyifeng",
                        "阮一峰的网络日志",
                        "https://www.ruanyifeng.com/blog/atom.xml",
                        "https://www.ruanyifeng.com/blog/",
                        "科技与效率",
                        "rss",
                        60,
                    ),
                    (
                        "src-36kr",
                        "36氪快讯与深度",
                        "https://36kr.com/feed",
                        "https://36kr.com",
                        "商业财经",
                        "broadcast",
                        15,
                    ),
                    (
                        "src-solidot",
                        "奇客 Solidot 科技广播",
                        "https://www.solidot.org/index.rss",
                        "https://www.solidot.org",
                        "实时广播",
                        "broadcast",
                        20,
                    ),
                    (
                        "src-hn",
                        "Hacker News 全球热榜",
                        "https://hnrss.org/frontpage?points=100",
                        "https://news.ycombinator.com",
                        "AI 与开源",
                        "hot",
                        20,
                    ),
                    (
                        "src-openai",
                        "OpenAI 官方动态",
                        "https://openai.com/news/rss.xml",
                        "https://openai.com/news",
                        "AI 与开源",
                        "rss",
                        60,
                    ),
                    (
                        "src-v2ex-hot",
                        "V2EX 社区实时热议 JSON Feed",
                        "https://www.v2ex.com/api/topics/hot.json",
                        "https://www.v2ex.com",
                        "全网热榜",
                        "hot",
                        15,
                    ),
                    (
                        "src-ithome",
                        "IT之家实时科技快讯",
                        "https://www.ithome.com/rss/",
                        "https://www.ithome.com",
                        "实时广播",
                        "broadcast",
                        15,
                    ),
                ];

                for (id, title, feed_url, site_url, category, kind, mins) in curated_sources {
                    conn.execute(
                        "INSERT OR IGNORE INTO rss_sources
                         (id, title, feed_url, site_url, category, kind, refresh_minutes, enabled, created_at)
                         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 1, ?8)",
                        params![id, title, feed_url, site_url, category, kind, mins, now],
                    )?;
                }
            }

            conn.execute(
                "INSERT OR IGNORE INTO app_settings (key, value, updated_at) VALUES ('cat_api_base_url', 'http://127.0.0.1:9000', ?1)",
                params![now],
            )?;

            Ok(())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sqlite_schema_and_fts5_search_work() {
        let tmp = tempfile::tempdir().unwrap();
        let db = Database::in_memory(tmp.path().to_path_buf()).unwrap();
        db.with_conn(|conn| {
            let count: i64 =
                conn.query_row("SELECT COUNT(*) FROM rss_sources", [], |r| r.get(0))?;
            assert!(count >= 8);

            conn.execute(
                "INSERT INTO feed_items
                 (id, source_id, source_title, guid, title, summary, content_text, cluster_key, cluster_title, published_at, fetched_at)
                 VALUES ('item-1', 'src-sspai', '少数派', 'g-1', 'Tauri v2 桌面端架构深度评测', '对比 Electron 内存降低 85%', 'Rust 与系统 WebView 结合带来极佳流体动画体验', 'c-tauri', 'Tauri v2 桌面架构', '2026-12-20T10:00:00Z', '2026-12-20T10:01:00Z')",
                [],
            )?;

            let hit_title: String = conn.query_row(
                "SELECT f.title FROM feed_items_fts fts
                 JOIN feed_items f ON f.rowid = fts.rowid
                 WHERE feed_items_fts MATCH 'Tauri'",
                [],
                |r| r.get(0),
            )?;
            assert_eq!(hit_title, "Tauri v2 桌面端架构深度评测");
            Ok(())
        })
        .unwrap();
    }
}
