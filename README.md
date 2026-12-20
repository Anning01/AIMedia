# 万稿汇 · AIMedia v2

**本地优先的多渠道资讯雷达、Skills 自由改写、微信公众号专业排版与 15 平台隔离矩阵发布工作台。**

基于 **Tauri v2 (Rust) + React 19 + TypeScript + SQLite (FTS5)** 全新净室打造。安装包仅十余兆，账号会话、SQLite 数据库与加密模型密钥 100% 保存在你自己的电脑中。

[下载最新版 Releases](https://github.com/Anning01/AIMedia/releases) · [问题反馈 Issues](https://github.com/Anning01/AIMedia/issues)

---

## 核心能力一览

### 1. 多渠道资讯与 7×24 实时广播雷达
- **全协议高速并发订阅**：Rust 原生解析 RSS 2.0 / RDF / Atom 1.0 / JSON Feed 1.1 与热榜 JSON（内置 UTF-8 / GBK / GB18030 自动编码识别），支持 **OPML 2.0 一键导入与导出**。
- **实时广播电报与热搜榜**：聚合科技/商业快讯广播与全球技术热榜，内置 Readability 净室网页全文抽取与 SQLite **FTS5 毫秒级全文搜索**。
- **同事件多源聚类攒稿**：自动将多个媒体对同一热点事件的报道聚类合并，勾选多篇即可一键送入创作台做**多源交叉融合改写**，彻底告别单篇洗稿痕迹。

### 2. 开放式 Skills 引擎（自定义工坊 + GitHub 直连下载）
- **纯声明式 `SKILL.md` 安全沙箱**：仅解析 YAML 元数据、动态变量表单 Schema、核心提示词与范文示例，永不执行外部任意脚本代码。
- **AI 个人文风克隆器**：粘贴 1–3 篇你自己的历史爆文代表作，AI 自动反推句式节奏、钩子特征与用词习惯，生成你的专属自定义改写 Skill。
- **GitHub Skills 下载与时光机回滚**：输入任意 `owner/repo` 或子目录 URL 即可一键安装社区 Skill，内置 SHA-256 指纹校验、上游更新检查与任意历史版本一键回滚。

### 3. 自由改写工作台 & 24+ 微信公众号专业排版引擎
- **可视化红绿 Diff 审批与版本时光机**：支持任意段落局部「去 AI 味」「强化钩子」「精简/扩写」，以红绿对比卡审批采纳；每次改稿自动生成不可变快照，随时一键回滚；内置广告法极限词与 AI 腔调实时体检。
- **24 套微信公众号原生 Inline-CSS 主题**：内置商务深蓝、极简墨黑、杂志文艺、朱砂国风、极客深空、华尔街研报金、Apple 发布会银等 24 套精品版式与结构化积木（章节胶囊、金句框、双列指标网格 `infoGrid`、导读徽章 `badges`、提示卡 `tip`、关注引导卡 `follow`）。
- **真机深浅色双态预览与制图工坊**：支持 iPhone 灵动岛微信日间/夜间深色模式反色可读性校验、一键无损复制富文本至公众号后台，以及 **2.35:1 公众号封面 & 小红书 3:4 知识套图**高清 PNG 渲染。

### 4. Cat API 零信任安全授权 & BYOK 自由模型网关
- **零信任五重防线**：支持 **Cat API 本机 6 位动态配对码人工双向核验 + PKCE (S256) 单次即焚传输**，签发仅限「文本与封面生图（物理禁调高价视频接口）」且支持消费封顶的专属子密钥。
- **BYOK 多供应商分任务路由**：自由混用 OpenAI Compatible、DeepSeek、Anthropic Claude、Google Gemini 与本地免密 Ollama；所有密钥由 Rust 结合系统钥匙串（macOS Keychain + AES-256-GCM）独占加密，前端 WebView 零明文接触。

### 5. 纯净 Chrome CDP 独立目录隔离 & 国内外 15 大平台矩阵分发
- **无第三方指纹浏览器依赖**：直接通过 Chrome DevTools Protocol 为每个绑定账号分配独立 `--user-data-dir` 沙箱目录、串行身份锁与可选独立 HTTP/SOCKS5 代理。
- **15 平台全覆盖**：
  - **国内深度图文（5）**：微信公众号（支持官方 AppID API 与 CDP 扫码双通道，默认开启**「仅安全推送草稿箱」**保护）、今日头条、百家号、知乎专栏、哔哩哔哩专栏/动态
  - **国内视觉与短视频（4）**：小红书、抖音创作平台、快手、微信视频号
  - **全球海外社媒（6）**：海外小红书 RedNote、X (Twitter)、Instagram、Facebook Pages、TikTok Studio、YouTube Studio
- **无人值守自动化流水线**：可视化串联「监控关键词资讯 → Skill 改写 → 微信排版 → 多账号草稿箱/定时错峰发布」。

---

## 本地开发与构建

环境要求：Node.js 22+、`pnpm` 9+、Rust 1.85+。

```bash
# 1. 安装前端依赖
pnpm install

# 2. 启动 Tauri v2 桌面端开发模式
pnpm tauri dev

# 3. 严格类型检查、前端生产构建与 Rust 全链路单测/集成测试
pnpm typecheck
pnpm build
cargo test --manifest-path src-tauri/Cargo.toml

# 4. 打包本机桌面安装包 (.dmg / .app / .msi / .exe)
pnpm tauri build
```

---

## 加入微信交流群

交流多源写作、自定义 Skills 与公众号排版经验，反馈问题与建议：

<img src="docs/wechat.png" width="320" alt="万稿汇微信交流群">

## Star History

<p align="center">
  <a href="https://www.star-history.com/#Anning01/AIMedia&Date">
    <picture>
      <source media="(prefers-color-scheme: dark)" srcset="https://api.star-history.com/svg?repos=Anning01/AIMedia&amp;type=Date&amp;theme=dark">
      <source media="(prefers-color-scheme: light)" srcset="https://api.star-history.com/svg?repos=Anning01/AIMedia&amp;type=Date">
      <img src="https://api.star-history.com/svg?repos=Anning01/AIMedia&amp;type=Date" width="920" alt="万稿汇 AIMedia GitHub Star 增长曲线">
    </picture>
  </a>
</p>

---

开源协议：[Apache-2.0](LICENSE) · 由 [@Anning01](https://github.com/Anning01) 原创与维护。
