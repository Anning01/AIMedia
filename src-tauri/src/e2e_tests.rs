#[cfg(test)]
mod e2e_tests {
    use std::sync::Arc;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    use crate::auth_gateway::{list_providers, AuthGateway, ChatMessage};
    use crate::cdp_publisher::{enqueue_publish_jobs, upsert_platform_account};
    use crate::db::Database;
    use crate::documents::{
        audit_document_compliance, build_multi_source_rewrite_messages, save_document,
    };
    use crate::feeds::{add_source, query_feed_items, refresh_all_feeds, set_item_flags};
    use crate::skills::ensure_builtin_skills;
    use crate::vault::Vault;

    /// 启动一个真实的本地异步 HTTP 桩服务器，模拟 Cat API 零信任授权、SSE 流式大模型以及多渠道 RSS 源。
    async fn spawn_mock_ecosystem_server() -> String {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let origin = format!("http://127.0.0.1:{}", addr.port());
        let origin_clone = origin.clone();

        tokio::spawn(async move {
            loop {
                let Ok((mut stream, _)) = listener.accept().await else {
                    break;
                };
                let base = origin_clone.clone();
                tokio::spawn(async move {
                    let mut buf = vec![0u8; 8192];
                    let n = stream.read(&mut buf).await.unwrap_or(0);
                    if n == 0 {
                        return;
                    }
                    let req = String::from_utf8_lossy(&buf[..n]);
                    let first_line = req.lines().next().unwrap_or("");

                    let (status, content_type, body) = if first_line.contains("/v1/auth/app-grants/init") {
                        (
                            "200 OK",
                            "application/json",
                            format!(
                                r#"{{"code":200,"data":{{"session_id":"sess_zero_trust_e2e_123456","pairing_code":"K9M-4P2","authorize_url":"{base}/api/auth/app-grants/consent?session=sess_zero_trust_e2e_123456","expires_in":180,"client_name":"万稿汇 AIMedia"}}}}"#
                            ),
                        )
                    } else if first_line.contains("/v1/auth/app-grants/consume") {
                        (
                            "200 OK",
                            "application/json",
                            r#"{"code":200,"data":{"status":"approved","api_key":"nv_ScopedZeroTrustSubKey9876543210","key_name":"AIMedia · Mac","allowed_kinds":["text","image"],"budget_limit":"50.00"}}"#.to_string(),
                        )
                    } else if first_line.contains("/v1/models") {
                        (
                            "200 OK",
                            "application/json",
                            r#"{"data":[{"id":"deepseek-v3","name":"DeepSeek V3","pricing":{"type":"text"}},{"id":"seedream-5.5","name":"Seedream 5.5","pricing":{"type":"image"}},{"id":"happywan-video","name":"Expensive Video","pricing":{"type":"video"}}]}"#.to_string(),
                        )
                    } else if first_line.contains("/v1/account") {
                        (
                            "200 OK",
                            "application/json",
                            r#"{"balance":"128.50","currency":"CNY"}"#.to_string(),
                        )
                    } else if first_line.contains("/v1/chat/completions") {
                        let sse = concat!(
                            "data: {\"choices\":[{\"delta\":{\"reasoning_content\":\"交叉比对两条快讯...\"}}]}\n\n",
                            "data: {\"choices\":[{\"delta\":{\"content\":\"{\\\"title\\\":\\\"端到端实测：多源情报驱动的微信公众号创作流\\\",\\\"subtitle\\\":\\\"零信任网关与原生排版闭环\\\",\\\"summary\\\":\\\"实测摘要\\\",\\\"blocks\\\":[{\\\"type\\\":\\\"h2\\\",\\\"text\\\":\\\"01 架构升级实录\\\"},{\\\"type\\\":\\\"p\\\",\\\"text\\\":\\\"两家技术媒体的报道在推理延迟下降 65% 这一核心指标上完全吻合。\\\"}]}\"}}]}\n\n",
                            "data: [DONE]\n\n"
                        );
                        ("200 OK", "text/event-stream", sse.to_string())
                    } else if first_line.contains("/rss-a.xml") {
                        (
                            "200 OK",
                            "application/rss+xml",
                            r#"<?xml version="1.0" encoding="UTF-8"?><rss version="2.0"><channel><item><guid>e2e-1</guid><title>新一代本地桌面创作引擎将推理延迟降低 65%</title><link>https://a.example/1</link><description>一线开发者实测内存占用下降至 30MB。</description></item></channel></rss>"#.to_string(),
                        )
                    } else if first_line.contains("/rss-b.json") {
                        (
                            "200 OK",
                            "application/json",
                            r#"{"version":"https://jsonfeed.org/version/1.1","items":[{"id":"e2e-2","title":"实测新一代本地桌面创作引擎：推理延迟大幅降低 65%","url":"https://b.example/2","content_text":"跨渠道验证其离线 SQLite FTS5 检索耗时低于 2ms。"}]}"#.to_string(),
                        )
                    } else {
                        ("404 Not Found", "text/plain", "not found".to_string())
                    };

                    let response = format!(
                        "HTTP/1.1 {status}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                        body.len()
                    );
                    let _ = stream.write_all(response.as_bytes()).await;
                    let _ = stream.shutdown().await;
                });
            }
        });

        origin
    }

    #[tokio::test]
    async fn full_pipeline_e2e_from_cat_grant_and_rss_clustering_to_rewrite_and_matrix_queue() {
        let base_origin = spawn_mock_ecosystem_server().await;
        let tmp = tempfile::tempdir().unwrap();
        let db = Arc::new(Database::in_memory(tmp.path().to_path_buf()).unwrap());
        let vault = Arc::new(Vault::ephemeral());
        let gateway = AuthGateway::new();

        ensure_builtin_skills(&db).unwrap();

        // 1. Cat API Zero-Trust Grant E2E (without launching OS browser in headless test)
        let started = gateway
            .start_cat_grant(&db, &base_origin, "E2E-Mac", false)
            .await
            .unwrap();
        assert_eq!(started.pairing_code, "K9M-4P2");
        assert!(!started.authorize_url.contains("K9M"));

        let polled = gateway
            .poll_cat_grant(&db, &vault, &started.session_id)
            .await
            .unwrap();
        assert_eq!(polled.status, "connected");
        assert_eq!(polled.balance.as_deref(), Some("128.50"));

        // Ensure video model was filtered out and raw key is NEVER exposed in ProviderView
        let providers = list_providers(&db).unwrap();
        assert_eq!(providers.len(), 1);
        let serialized_provider = serde_json::to_string(&providers[0]).unwrap();
        assert!(!serialized_provider.contains("ScopedZeroTrustSubKey"));
        assert!(providers[0].models.iter().all(|m| m.kind != "video"));

        // 2. Replace default internet RSS sources with our local mock RSS + JSON Feed and refresh
        db.with_conn(|conn| {
            conn.execute("DELETE FROM rss_sources", [])?;
            Ok(())
        })
        .unwrap();
        add_source(
            &db,
            "本地科技源A",
            &format!("{base_origin}/rss-a.xml"),
            &base_origin,
            "科技",
            "rss",
        )
        .unwrap();
        add_source(
            &db,
            "本地快讯广播B",
            &format!("{base_origin}/rss-b.json"),
            &base_origin,
            "广播",
            "broadcast",
        )
        .unwrap();

        let refresh = refresh_all_feeds(&db, None).await.unwrap();
        assert_eq!(refresh.sources_succeeded, 2);
        assert_eq!(refresh.clusters_formed, 1);

        // 3. FTS5 search & add both cross-source items to basket
        let hits = query_feed_items(&db, "all", "all", "65%", false, false, 10).unwrap();
        assert_eq!(hits.len(), 2);
        for h in &hits {
            set_item_flags(&db, &h.id, Some(true), Some(true)).unwrap();
        }

        // 4. Multi-source Skill Rewrite over live SSE stream
        let item_ids: Vec<String> = hits.iter().map(|h| h.id.clone()).collect();
        let msgs: Vec<ChatMessage> = build_multi_source_rewrite_messages(
            &db,
            &item_ids,
            "",
            "sk-wechat-deep-synthesis",
            &serde_json::json!({ "tone": "客观犀利" }),
            "",
        )
        .unwrap();

        let mut reasoning_captured = String::new();
        let reply = gateway
            .stream_or_complete_chat(&db, &vault, "rewrite", msgs, None, |_, r| {
                reasoning_captured.push_str(r);
            })
            .await
            .unwrap();
        assert!(reasoning_captured.contains("交叉比对"));

        let (title, subtitle, summary, blocks) =
            crate::cdp_publisher::parse_ai_blocks_response(&reply, "兜底标题");
        assert!(title.contains("端到端实测"));
        assert_eq!(blocks.len(), 2);

        let audit = audit_document_compliance(&title, &blocks);
        assert!(audit.human_feel_score >= 90);

        let saved_doc = save_document(
            &db,
            None,
            &title,
            &subtitle,
            "安宁",
            &summary,
            blocks,
            "t1",
            serde_json::json!({}),
            serde_json::json!({}),
            item_ids,
            "sk-wechat-deep-synthesis",
            serde_json::json!({}),
            Some("E2E 合成稿".into()),
        )
        .unwrap();

        // 5. Enqueue isolated multi-platform publishing jobs (WeChat MP + XHS + X/Twitter)
        let wx_acc = upsert_platform_account(
            &db,
            &vault,
            None,
            "wechat_mp",
            "安宁公众号",
            "",
            "cdp",
            None,
            None,
            true,
            10,
        )
        .unwrap();
        let xhs_acc = upsert_platform_account(
            &db,
            &vault,
            None,
            "xhs",
            "安宁小红书",
            "",
            "cdp",
            None,
            None,
            false,
            10,
        )
        .unwrap();
        let x_acc = upsert_platform_account(
            &db,
            &vault,
            None,
            "twitter",
            "Anning X",
            "http://127.0.0.1:7890",
            "cdp",
            None,
            None,
            false,
            10,
        )
        .unwrap();

        let jobs = enqueue_publish_jobs(
            &db,
            &saved_doc.id,
            &[wx_acc.id, xhs_acc.id, x_acc.id],
            "publish",
            &saved_doc.title,
            "<section>inline</section>",
            "plain",
            &saved_doc.summary,
            &saved_doc.author,
            &[],
            "2026-12-21T09:00:00Z",
        )
        .unwrap();
        assert_eq!(jobs.len(), 3);
        // WeChat MP enforces draft safety guard while XHS & X honor requested publish action
        assert_eq!(jobs[0].action, "draft");
        assert_eq!(jobs[1].action, "publish");
        assert_eq!(jobs[2].action, "publish");
    }
}
