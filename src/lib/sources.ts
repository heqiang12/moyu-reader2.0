import type { BookSource } from "../api/types";

/** 未分组书源在聚合列表中的固定名称 */
export const UNGROUPED_SOURCE_GROUP = "未分组";

export const matchesSourceQuery = (source: BookSource, query: string): boolean => {
  const keyword = query.trim().toLowerCase();
  return !keyword || [source.bookSourceName, source.bookSourceGroup, source.bookSourceUrl]
    .some((value) => value?.toLowerCase().includes(keyword));
};

/** 书源是否提供分类发现入口：必须有 exploreUrl，且没有被显式关闭探索 */
export const hasExploreEntry = (source: BookSource): boolean => {
  if (source.enabledExplore === false) return false;
  const explore = typeof source.exploreUrl === "string" ? source.exploreUrl.trim() : "";
  return explore.length > 0;
};

/** Legado 的 bookSourceGroup 支持逗号（含中文逗号）分隔多个分组 */
export const splitSourceGroupNames = (group?: string | null): string[] =>
  String(group ?? "")
    .split(/[,，]/)
    .map((name) => name.trim())
    .filter(Boolean);

export type SourceGroupSection = {
  name: string;
  sources: BookSource[];
};

const compareSources = (a: BookSource, b: BookSource) =>
  (b.weight ?? 0) - (a.weight ?? 0) ||
  (a.bookSourceName || "").localeCompare(b.bookSourceName || "", "zh-Hans-CN");

/** 按分组聚合书源；同一本书可属于多个分组，未分组的固定排在最后 */
export const groupExploreSources = (sources: BookSource[]): SourceGroupSection[] => {
  const buckets = new Map<string, BookSource[]>();
  for (const source of sources) {
    const names = Array.from(new Set(splitSourceGroupNames(source.bookSourceGroup)));
    for (const name of names.length > 0 ? names : [UNGROUPED_SOURCE_GROUP]) {
      const list = buckets.get(name);
      if (list) list.push(source);
      else buckets.set(name, [source]);
    }
  }
  return Array.from(buckets, ([name, list]) => ({
    name,
    sources: [...list].sort(compareSources),
  })).sort((a, b) => {
    if (a.name === UNGROUPED_SOURCE_GROUP) return 1;
    if (b.name === UNGROUPED_SOURCE_GROUP) return -1;
    return a.name.localeCompare(b.name, "zh-Hans-CN");
  });
};

/** 收集所有已使用的分组名（去重、排序），供筛选与编辑提示使用 */
export const collectSourceGroupNames = (sources: BookSource[]): string[] => {
  const names = new Set<string>();
  for (const source of sources) {
    for (const name of splitSourceGroupNames(source.bookSourceGroup)) {
      names.add(name);
    }
  }
  return Array.from(names).sort((a, b) => a.localeCompare(b, "zh-Hans-CN"));
};
