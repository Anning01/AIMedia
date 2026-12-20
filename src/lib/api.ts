import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type { ArticleBlockItem, TypographyOverrides } from "./wechatInlineCompiler";

export interface ModelDescriptor {
  id: string;
  name: string;
  kind: "text" | "image" | string;
}

export interface ProviderView {
  id: string;
  provider_kind: string;
  label: string;
  base_url: string;
  key_preview: string;
  models: ModelDescriptor[];
  meta: Record<string, unknown>;
  is_active: boolean;
  updated_at: string;
}

export interface ModelRouteView {
  task_role: "rewrite" | "summarize" | "image" | "compliance" | string;
  provider_id: string;
  model_id: string;
  temperature: number;
  max_tokens: number;
}

export interface CatGrantStartOut {
  session_id: string;
  pairing_code: string;
  authorize_url: string;
  expires_in: number;
  client_name: string;
}

export interface CatGrantPollOut {
  status: "pending" | "connected" | "expired" | string;
  provider: ProviderView | null;
  balance: string | null;
}

export interface RssSourceView {
  id: string;
  title: string;
  feed_url: string;
  site_url: string;
  category: string;
  kind: "rss" | "broadcast" | "hot" | string;
  refresh_minutes: number;
  enabled: boolean;
  last_fetched_at: string;
  last_error: string;
  item_count: number;
}

export interface FeedItemView {
  id: string;
  source_id: string;
  source_title: string;
  source_kind: string;
  title: string;
  url: string;
  author: string;
  summary: string;
  content_text: string;
  cover_url: string;
  cluster_key: string;
  cluster_title: string;
  cluster_size: number;
  hot_score: number;
  is_starred: boolean;
  is_in_basket: boolean;
  published_at: string;
}

export interface RefreshSummary {
  sources_checked: number;
  sources_succeeded: number;
  new_or_updated_items: number;
  clusters_formed: number;
  errors: string[];
}

export interface SkillVariable {
  key: string;
  label: string;
  default_value: string;
  placeholder: string;
}

export interface SkillView {
  id: string;
  slug: string;
  name: string;
  category: string;
  description: string;
  version: string;
  source_kind: "builtin" | "custom" | "github" | string;
  repo_url: string;
  repo_subpath: string;
  branch: string;
  commit_sha: string;
  sha256: string;
  system_prompt: string;
  variables: SkillVariable[];
  examples: string[];
  layout_preset: { recommended_theme_id?: string };
  raw_markdown: string;
  enabled: boolean;
  updated_at: string;
}

export interface SkillRevisionView {
  id: string;
  skill_id: string;
  version: string;
  commit_sha: string;
  sha256: string;
  note: string;
  created_at: string;
}

export interface PlatformVariants {
  xhs?: {
    title?: string;
    caption?: string;
    cards?: { heading: string; points: string[] }[];
  };
  toutiao?: { title?: string; body?: string };
  zhihu?: { title?: string; body?: string };
  douyin?: { title?: string; body?: string };
  twitter?: { title?: string; body?: string };
  [key: string]: unknown;
}

export interface DocumentView {
  id: string;
  title: string;
  subtitle: string;
  author: string;
  summary: string;
  blocks: ArticleBlockItem[];
  theme_id: string;
  theme_overrides: TypographyOverrides;
  cover_config: Record<string, unknown>;
  source_item_ids: string[];
  active_skill_id: string;
  platform_variants: PlatformVariants;
  status: string;
  updated_at: string;
  created_at: string;
}

export interface DocumentVersionView {
  id: string;
  document_id: string;
  version_num: number;
  label: string;
  blocks: ArticleBlockItem[];
  diff_summary: string;
  created_at: string;
}

export interface ComplianceIssue {
  severity: "high" | "medium" | "ai_trace" | string;
  category: string;
  term: string;
  suggestion: string;
  block_id: string;
}

export interface ComplianceReport {
  originality_score: number;
  human_feel_score: number;
  word_count: number;
  read_minutes: number;
  issues: ComplianceIssue[];
}

export interface BlockDiffProposal {
  block_id: string;
  original_text: string;
  proposed_text: string;
  rationale: string;
}

export interface PlatformAccountView {
  id: string;
  platform: string;
  display_name: string;
  handle: string;
  avatar_url: string;
  profile_dir: string;
  proxy_url: string;
  publish_channel: "cdp" | "wechat_official_api" | string;
  wechat_draft_only: boolean;
  daily_limit: number;
  status: "ready" | "needs_login" | "expired" | string;
  last_checked_at: string;
  meta: Record<string, unknown>;
}

export interface PublishJobView {
  id: string;
  document_id: string;
  account_id: string;
  account_name: string;
  platform: string;
  action: "draft" | "publish" | string;
  title: string;
  scheduled_at: string;
  status: string;
  remote_url: string;
  error_message: string;
  executed_at: string;
  created_at: string;
}

export interface AutomationPipelineView {
  id: string;
  name: string;
  enabled: boolean;
  source_category: string;
  keywords: string[];
  rewrite_skill_id: string;
  theme_id: string;
  target_account_ids: string[];
  publish_action: "draft" | "publish" | string;
  interval_minutes: number;
  daily_cap: number;
  runs_today: number;
  last_run_at: string;
  last_status: string;
}

export interface BootstrapOut {
  cat_api_base_url: string;
  detected_browser: string | null;
  providers: ProviderView[];
  routes: ModelRouteView[];
  sources: RssSourceView[];
  skills: SkillView[];
  documents: DocumentView[];
  accounts: PlatformAccountView[];
}

export interface LlmStreamEvent {
  stream_id: string;
  delta: string;
  reasoning_delta: string;
  done: boolean;
  error: string | null;
}

export function isTauriRuntime(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

export function unwrapError(err: unknown): string {
  if (!err) return "未知错误";
  if (typeof err === "string") return err;
  if (typeof err === "object") {
    const maybe = err as { message?: string; error?: string };
    if (maybe.message) return maybe.message;
    if (maybe.error) return maybe.error;
  }
  return String(err);
}

export const api = {
  bootstrap: () => invoke<BootstrapOut>("cmd_bootstrap"),

  // 1. Auth & Models
  startCatGrant: (baseUrl: string, deviceLabel: string) =>
    invoke<CatGrantStartOut>("cmd_start_cat_grant", { baseUrl, deviceLabel }),
  pollCatGrant: (sessionId: string) =>
    invoke<CatGrantPollOut>("cmd_poll_cat_grant", { sessionId }),
  saveByokProvider: (input: {
    id?: string;
    provider_kind: string;
    label: string;
    base_url: string;
    api_key: string;
    models: ModelDescriptor[];
    set_default: boolean;
  }) => invoke<ProviderView>("cmd_save_byok_provider", { input }),
  syncProviderRemote: (providerId: string) =>
    invoke<ProviderView>("cmd_sync_provider_remote", { providerId }),
  deleteProvider: (providerId: string) =>
    invoke<void>("cmd_delete_provider", { providerId }),
  listProvidersAndRoutes: () =>
    invoke<[ProviderView[], ModelRouteView[]]>("cmd_list_providers_and_routes"),
  upsertModelRoute: (
    taskRole: string,
    providerId: string,
    modelId: string,
    temperature: number,
    maxTokens: number,
  ) =>
    invoke<ModelRouteView[]>("cmd_upsert_model_route", {
      taskRole,
      providerId,
      modelId,
      temperature,
      maxTokens,
    }),
  generateImage: (prompt: string, size = "1024x1024") =>
    invoke<String>("cmd_generate_image", { prompt, size }) as Promise<string>,
  openExternalUrl: (url: string) => invoke<void>("cmd_open_external_url", { url }),

  // 2. Feeds & Broadcast Radar
  listFeedSources: () => invoke<RssSourceView[]>("cmd_list_feed_sources"),
  addFeedSource: (
    title: string,
    feedUrl: string,
    siteUrl: string,
    category: string,
    kind: string,
  ) =>
    invoke<RssSourceView>("cmd_add_feed_source", {
      title,
      feedUrl,
      siteUrl,
      category,
      kind,
    }),
  deleteFeedSource: (sourceId: string) =>
    invoke<void>("cmd_delete_feed_source", { sourceId }),
  toggleFeedSource: (sourceId: string, enabled: boolean) =>
    invoke<void>("cmd_toggle_feed_source", { sourceId, enabled }),
  importOpml: (opmlXml: string) => invoke<number>("cmd_import_opml", { opmlXml }),
  exportOpml: () => invoke<string>("cmd_export_opml"),
  refreshFeeds: (onlyKind?: string) =>
    invoke<RefreshSummary>("cmd_refresh_feeds", { onlyKind: onlyKind ?? null }),
  queryFeedItems: (params: {
    kindFilter: string;
    sourceId: string;
    searchQuery: string;
    onlyStarred: boolean;
    onlyBasket: boolean;
    limit?: number;
  }) =>
    invoke<FeedItemView[]>("cmd_query_feed_items", {
      kindFilter: params.kindFilter,
      sourceId: params.sourceId,
      searchQuery: params.searchQuery,
      onlyStarred: params.onlyStarred,
      onlyBasket: params.onlyBasket,
      limit: params.limit ?? 80,
    }),
  extractItemFulltext: (itemId: string) =>
    invoke<FeedItemView>("cmd_extract_item_fulltext", { itemId }),
  setItemFlags: (itemId: string, starred?: boolean, inBasket?: boolean) =>
    invoke<FeedItemView>("cmd_set_item_flags", {
      itemId,
      starred: starred ?? null,
      inBasket: inBasket ?? null,
    }),
  clearBasket: () => invoke<void>("cmd_clear_basket"),

  // 3. Skills & GitHub Downloader
  listSkills: () => invoke<SkillView[]>("cmd_list_skills"),
  saveCustomSkill: (existingId: string | null, rawMarkdown: string, note: string) =>
    invoke<SkillView>("cmd_save_custom_skill", {
      existingId,
      rawMarkdown,
      note,
    }),
  deleteSkill: (skillId: string) => invoke<void>("cmd_delete_skill", { skillId }),
  installGithubSkill: (githubInput: string) =>
    invoke<SkillView[]>("cmd_install_github_skill", { githubInput }),
  listSkillRevisions: (skillId: string) =>
    invoke<SkillRevisionView[]>("cmd_list_skill_revisions", { skillId }),
  rollbackSkillRevision: (skillId: string, revisionId: string) =>
    invoke<SkillView>("cmd_rollback_skill_revision", { skillId, revisionId }),
  extractStyleSkill: (skillName: string, sampleArticles: string[]) =>
    invoke<SkillView>("cmd_extract_style_skill", { skillName, sampleArticles }),

  // 4. Documents, Diff Rewrite, Fission & Compliance
  listDocuments: () => invoke<DocumentView[]>("cmd_list_documents"),
  getDocument: (docId: string) => invoke<DocumentView>("cmd_get_document", { docId }),
  saveDocument: (input: {
    id?: string;
    title: string;
    subtitle: string;
    author: string;
    summary: string;
    blocks: ArticleBlockItem[];
    theme_id: string;
    theme_overrides: TypographyOverrides;
    cover_config: Record<string, unknown>;
    source_item_ids: string[];
    active_skill_id: string;
    platform_variants: PlatformVariants;
    snapshot_label?: string;
  }) => invoke<DocumentView>("cmd_save_document", { input }),
  deleteDocument: (docId: string) => invoke<void>("cmd_delete_document", { docId }),
  listDocumentVersions: (docId: string) =>
    invoke<DocumentVersionView[]>("cmd_list_document_versions", { docId }),
  restoreDocumentVersion: (docId: string, versionId: string) =>
    invoke<DocumentView>("cmd_restore_document_version", { docId, versionId }),
  auditCompliance: (title: string, blocks: ArticleBlockItem[]) =>
    invoke<ComplianceReport>("cmd_audit_compliance", { title, blocks }),
  runMultiSourceRewrite: (input: {
    stream_id: string;
    document_id?: string;
    source_item_ids: string[];
    raw_reference_text: string;
    skill_id: string;
    variable_values: Record<string, string>;
    custom_instruction: string;
    theme_id: string;
  }) =>
    invoke<{
      document: DocumentView;
      title_candidates: string[];
      raw_output: string;
    }>("cmd_run_multi_source_rewrite", { input }),
  proposeBlockRewrite: (blockId: string, originalText: string, mode: string) =>
    invoke<BlockDiffProposal>("cmd_propose_block_rewrite", {
      blockId,
      originalText,
      mode,
    }),
  fissionPlatformVariants: (docId: string) =>
    invoke<PlatformVariants>("cmd_fission_platform_variants", { docId }),
  saveRenderedPng: (fileStem: string, dataUrl: string) =>
    invoke<string>("cmd_save_rendered_png", { fileStem, dataUrl }),

  // 5. Chrome CDP Matrix & Automation
  upsertPlatformAccount: (input: {
    id?: string;
    platform: string;
    display_name: string;
    proxy_url: string;
    publish_channel: string;
    wechat_app_id?: string;
    wechat_app_secret?: string;
    wechat_draft_only: boolean;
    daily_limit: number;
  }) => invoke<PlatformAccountView>("cmd_upsert_platform_account", { input }),
  listPlatformAccounts: () =>
    invoke<PlatformAccountView[]>("cmd_list_platform_accounts"),
  deletePlatformAccount: (accountId: string) =>
    invoke<void>("cmd_delete_platform_account", { accountId }),
  launchAccountLogin: (accountId: string) =>
    invoke<PlatformAccountView>("cmd_launch_account_login", { accountId }),
  setCustomBrowserPath: (path: string) =>
    invoke<string | null>("cmd_set_custom_browser_path", { path }),
  enqueueAndPublish: (input: {
    document_id: string;
    account_ids: string[];
    action: "draft" | "publish";
    title: string;
    inline_html: string;
    plain_text: string;
    summary: string;
    author: string;
    media_paths: string[];
    scheduled_at: string;
    execute_immediately: boolean;
  }) => invoke<PublishJobView[]>("cmd_enqueue_and_publish", { input }),
  listPublishJobs: () => invoke<PublishJobView[]>("cmd_list_publish_jobs"),
  retryPublishJob: (jobId: string) =>
    invoke<PublishJobView>("cmd_retry_publish_job", { jobId }),

  upsertAutomationPipeline: (input: {
    id?: string;
    name: string;
    enabled: boolean;
    source_category: string;
    keywords: string[];
    rewrite_skill_id: string;
    theme_id: string;
    target_account_ids: string[];
    publish_action: string;
    interval_minutes: number;
    daily_cap: number;
  }) => invoke<AutomationPipelineView[]>("cmd_upsert_automation_pipeline", { input }),
  listAutomationPipelines: () =>
    invoke<AutomationPipelineView[]>("cmd_list_automation_pipelines"),
  deleteAutomationPipeline: (id: string) =>
    invoke<void>("cmd_delete_automation_pipeline", { id }),
  triggerPipelineNow: (pipelineId: string) =>
    invoke<string>("cmd_trigger_pipeline_now", { pipelineId }),

  listenLlmStream: (handler: (ev: LlmStreamEvent) => void): Promise<UnlistenFn> => {
    if (!isTauriRuntime()) return Promise.resolve(() => {});
    return listen<LlmStreamEvent>("llm-stream-chunk", (e) => handler(e.payload));
  },
};
