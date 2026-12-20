export type PlatformId =
  | "wechat_mp"
  | "xhs"
  | "toutiao"
  | "baijiahao"
  | "zhihu"
  | "bilibili"
  | "douyin"
  | "kuaishou"
  | "channels"
  | "rednote"
  | "twitter"
  | "instagram"
  | "facebook"
  | "tiktok"
  | "youtube";

export type PlatformRegion = "cn_article" | "cn_visual" | "global";

export interface PlatformSpec {
  id: PlatformId;
  name: string;
  shortName: string;
  region: PlatformRegion;
  regionLabel: string;
  accent: string;
  loginUrl: string;
  publishUrl: string;
  supportsDraft: boolean;
  supportsDirectPublish: boolean;
  contentFormats: ("article" | "carousel" | "short_post" | "video")[];
  maxTitleLen: number;
  summary: string;
}

export const PLATFORMS: PlatformSpec[] = [
  {
    id: "wechat_mp",
    name: "微信公众号",
    shortName: "公众号",
    region: "cn_article",
    regionLabel: "国内深度图文",
    accent: "#07C160",
    loginUrl: "https://mp.weixin.qq.com/",
    publishUrl: "https://mp.weixin.qq.com/",
    supportsDraft: true,
    supportsDirectPublish: true,
    contentFormats: ["article", "carousel"],
    maxTitleLen: 64,
    summary: "支持长文 Inline-CSS 微信原生排版、小绿书贴图、官方 API 与 CDP 扫码双通道及仅草稿箱保护",
  },
  {
    id: "toutiao",
    name: "今日头条",
    shortName: "头条号",
    region: "cn_article",
    regionLabel: "国内深度图文",
    accent: "#F85959",
    loginUrl: "https://mp.toutiao.com/auth/page/login",
    publishUrl: "https://mp.toutiao.com/profile_v4/graphic/publish",
    supportsDraft: true,
    supportsDirectPublish: true,
    contentFormats: ["article", "short_post"],
    maxTitleLen: 30,
    summary: "支持头条长文章与微头条发布，自动上传正文配图与三图/单图封面",
  },
  {
    id: "baijiahao",
    name: "百家号",
    shortName: "百家号",
    region: "cn_article",
    regionLabel: "国内深度图文",
    accent: "#2932E1",
    loginUrl: "https://baijiahao.baidu.com/builder/theme/bjh/login",
    publishUrl: "https://baijiahao.baidu.com/builder/rc/edit?type=news",
    supportsDraft: true,
    supportsDirectPublish: true,
    contentFormats: ["article", "short_post"],
    maxTitleLen: 64,
    summary: "百度搜索高权重长图文渠道，支持草稿箱与正式图文投递",
  },
  {
    id: "zhihu",
    name: "知乎专栏",
    shortName: "知乎",
    region: "cn_article",
    regionLabel: "国内深度图文",
    accent: "#056DE8",
    loginUrl: "https://www.zhihu.com/signin",
    publishUrl: "https://zhuanlan.zhihu.com/write",
    supportsDraft: true,
    supportsDirectPublish: true,
    contentFormats: ["article", "short_post"],
    maxTitleLen: 100,
    summary: "深度观点、科技测评与行业拆解专栏文章及知乎想法分发",
  },
  {
    id: "bilibili",
    name: "哔哩哔哩",
    shortName: "B站",
    region: "cn_article",
    regionLabel: "国内深度图文",
    accent: "#00AEEC",
    loginUrl: "https://passport.bilibili.com/login",
    publishUrl: "https://member.bilibili.com/platform/upload/text/edit",
    supportsDraft: true,
    supportsDirectPublish: true,
    contentFormats: ["article", "short_post", "video"],
    maxTitleLen: 80,
    summary: "支持 B 站专栏图文、图文动态与视频稿件投递",
  },
  {
    id: "xhs",
    name: "小红书",
    shortName: "小红书",
    region: "cn_visual",
    regionLabel: "国内视觉/短视频",
    accent: "#FF2442",
    loginUrl: "https://creator.xiaohongshu.com/login",
    publishUrl: "https://creator.xiaohongshu.com/publish/publish?source=official",
    supportsDraft: true,
    supportsDirectPublish: true,
    contentFormats: ["carousel", "video"],
    maxTitleLen: 20,
    summary: "自动裂变 3:4 知识卡片套图 + Emoji 种草短文案与话题标签",
  },
  {
    id: "douyin",
    name: "抖音创作服务平台",
    shortName: "抖音",
    region: "cn_visual",
    regionLabel: "国内视觉/短视频",
    accent: "#FE2C55",
    loginUrl: "https://creator.douyin.com/",
    publishUrl: "https://creator.douyin.com/creator-micro/content/upload?default-tab=3",
    supportsDraft: true,
    supportsDirectPublish: true,
    contentFormats: ["carousel", "video"],
    maxTitleLen: 30,
    summary: "支持抖音图文笔记（多图轮播）与短视频定时/立即发布",
  },
  {
    id: "kuaishou",
    name: "快手创作者平台",
    shortName: "快手",
    region: "cn_visual",
    regionLabel: "国内视觉/短视频",
    accent: "#FF4906",
    loginUrl: "https://cp.kuaishou.com/profile",
    publishUrl: "https://cp.kuaishou.com/article/publish/video",
    supportsDraft: true,
    supportsDirectPublish: true,
    contentFormats: ["carousel", "video"],
    maxTitleLen: 30,
    summary: "支持快手图集与视频作品投递及独立会话保活",
  },
  {
    id: "channels",
    name: "微信视频号",
    shortName: "视频号",
    region: "cn_visual",
    regionLabel: "国内视觉/短视频",
    accent: "#FA9D3B",
    loginUrl: "https://channels.weixin.qq.com/login.html",
    publishUrl: "https://channels.weixin.qq.com/platform/post/create",
    supportsDraft: true,
    supportsDirectPublish: true,
    contentFormats: ["carousel", "video"],
    maxTitleLen: 16,
    summary: "支持微信生态视频号图文与短视频发表、POI 位置与原创声明",
  },
  {
    id: "rednote",
    name: "海外小红书 RedNote",
    shortName: "RedNote",
    region: "global",
    regionLabel: "全球海外社媒",
    accent: "#E11D48",
    loginUrl: "https://creator.xiaohongshu.com/login",
    publishUrl: "https://creator.xiaohongshu.com/publish/publish",
    supportsDraft: true,
    supportsDirectPublish: true,
    contentFormats: ["carousel", "video"],
    maxTitleLen: 20,
    summary: "双语/海外受众视觉卡片与笔记独立代理环境隔离发布",
  },
  {
    id: "twitter",
    name: "X (Twitter)",
    shortName: "X",
    region: "global",
    regionLabel: "全球海外社媒",
    accent: "#3B82F6",
    loginUrl: "https://x.com/i/flow/login",
    publishUrl: "https://x.com/compose/post",
    supportsDraft: true,
    supportsDirectPublish: true,
    contentFormats: ["short_post", "article", "carousel"],
    maxTitleLen: 280,
    summary: "支持英文/多语种推文串 Threads、X Articles 长文与四图帖分发",
  },
  {
    id: "instagram",
    name: "Instagram",
    shortName: "Instagram",
    region: "global",
    regionLabel: "全球海外社媒",
    accent: "#D946EF",
    loginUrl: "https://www.instagram.com/accounts/login/",
    publishUrl: "https://www.instagram.com/",
    supportsDraft: false,
    supportsDirectPublish: true,
    contentFormats: ["carousel", "video"],
    maxTitleLen: 120,
    summary: "支持 IG 多图滑动 Carousel 卡片与 Reels 发布",
  },
  {
    id: "facebook",
    name: "Facebook Pages",
    shortName: "Facebook",
    region: "global",
    regionLabel: "全球海外社媒",
    accent: "#1877F2",
    loginUrl: "https://www.facebook.com/login",
    publishUrl: "https://business.facebook.com/latest/composer",
    supportsDraft: true,
    supportsDirectPublish: true,
    contentFormats: ["short_post", "carousel", "article"],
    maxTitleLen: 120,
    summary: "支持公共主页与小组图文多图帖子定时与立即发布",
  },
  {
    id: "tiktok",
    name: "TikTok Studio",
    shortName: "TikTok",
    region: "global",
    regionLabel: "全球海外社媒",
    accent: "#06B6D4",
    loginUrl: "https://www.tiktok.com/login",
    publishUrl: "https://www.tiktok.com/tiktokstudio/upload",
    supportsDraft: true,
    supportsDirectPublish: true,
    contentFormats: ["carousel", "video"],
    maxTitleLen: 90,
    summary: "支持 TikTok Photo Mode 多图轮播与短视频出海矩阵发布",
  },
  {
    id: "youtube",
    name: "YouTube Studio",
    shortName: "YouTube",
    region: "global",
    regionLabel: "全球海外社媒",
    accent: "#EF4444",
    loginUrl: "https://studio.youtube.com/",
    publishUrl: "https://studio.youtube.com/",
    supportsDraft: true,
    supportsDirectPublish: true,
    contentFormats: ["short_post", "video"],
    maxTitleLen: 100,
    summary: "支持 YouTube 频道社区图文帖子与视频上传编排",
  },
];

export const PLATFORM_MAP: Record<PlatformId, PlatformSpec> = Object.fromEntries(
  PLATFORMS.map((p) => [p.id, p]),
) as Record<PlatformId, PlatformSpec>;
