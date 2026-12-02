// 后端数据模型（前端渲染必需字段，与 reader-backend 实体对齐）

export type ReturnData<T> = {
  isSuccess: boolean
  errorMsg: string
  data: T
}

export type Book = {
  bookUrl: string
  name: string
  author: string
  kind?: string
  coverUrl?: string
  customCoverUrl?: string
  intro?: string
  customIntro?: string
  origin: string
  originName: string
  durChapterIndex: number
  durChapterTitle?: string
  totalChapterNum: number
  latestChapterTitle?: string
  latestChapterTime?: string
  group?: number
  wordCount?: string
  canUpdate?: boolean
  order?: number
  durChapterTime?: number
  useReplaceRule?: boolean
  sources?: SearchBook[]
}

export type BookChapter = {
  url: string
  title: string
  index: number
  bookUrl: string
  isVolume?: boolean
  baseUrl?: string
  variables?: Record<string, string>
  start?: number
  end?: number
}

export type SearchBook = {
  bookUrl: string
  name: string
  author: string
  origin: string
  originName?: string
  coverUrl?: string
  tocUrl?: string
  latestChapterTitle?: string
  intro?: string
  wordCount?: string
  kind?: string
  sources?: SearchBook[]
}

export type SearchBatch = {
  requestId: string
  books: SearchBook[]
}

export type SearchProgress = {
  requestId: string
  completedSources: number
  totalSources: number
}

export type SearchEnd = {
  requestId: string
  totalSources: number
  failedSources: number
  error?: string
}

export type ExploreKind = {
  title: string
  url: string
}

export type BookSource = {
  [key: string]: unknown
  bookSourceName: string
  bookSourceUrl: string
  bookSourceGroup?: string | null
  bookSourceType?: number
  enabled?: boolean
  enabledExplore?: boolean
  exploreUrl?: string | null
  searchUrl?: string | null
  customOrder?: number
  weight?: number
  lastUpdateTime?: number
  bookSourceComment?: string
  variable?: string | null
}

export type BookGroup = {
  groupId: number
  groupName: string
  order?: number
  show?: boolean
}

/** 阅读位置游标：主窗口与隐蔽窗口共用的统一坐标系 */
export type ReadingCursor = {
  bookUrl: string
  chapterIndex: number
  /** 章内进度 0-1，按正文字符 offset 计算 */
  progress: number
}

/** 统一分段结果：一段正文，start/end 为字符区间 */
export type Segment = {
  start: number
  end: number
  text: string
}

export type SourceHealthResult = {
  requestId?: string
  bookSourceUrl: string
  isAlive: boolean
  latencyMs?: number
  statusCode?: number
  error?: string
}

export type WarehouseCollectionItem = {
  id: string
  title: string
  jsonUrl: string
  timeLabel: string
}

export type WarehouseSyncOptions = {
  requestId?: string
  mode: "single" | "collection" | "customUrl"
  sourceUrl?: string
  keyword?: string
  targetCount?: number
  maxScan?: number
  timeoutSecs?: number
  verifyToc?: boolean
  useBlacklist?: boolean
}

export type WarehouseLogItem = {
  name: string
  url: string
  status: "saved" | "skipped" | "failed"
  detail: string
}

export type WarehouseSyncProgress = {
  requestId: string
  stage: "fetching_list" | "probing" | "done" | "cancelled"
  scanned: number
  maxScan: number
  saved: number
  targetCount: number
  skipped: number
  failed: number
  elapsedMs: number
  latestItem?: WarehouseLogItem
  error?: string
}

export type BookUpdateResult = {
  requestId?: string
  bookUrl: string
  name: string
  hasUpdate: boolean
  oldTotal: number
  newTotal: number
  latestChapterTitle?: string
  error?: string
}

export type ShortcutConfig = {
  boss: string
  bossAlt: string
  nextLine: string
  prevLine: string
  opacityUp: string
  opacityDown: string
}

export type ShortcutFailure = {
  action: string
  message: string
}

export type ShortcutSaveResult = {
  config: ShortcutConfig
  failures: ShortcutFailure[]
}
