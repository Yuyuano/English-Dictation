/** Statistics page: overview cards, 7-day activity, sortable per-word table. */
import { useVirtualizer } from "@tanstack/react-virtual";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";

import { ConfirmDialog } from "../components/ConfirmDialog";
import { Icon } from "../components/Icon";
import { EmptyState, InlineMessage, Kbd, ProgressBar } from "../components/primitives";
import { describeError } from "../lib/errors";
import { formatPercent, selectWeakWords } from "../lib/format";
import { ipc } from "../lib/ipc";
import type { StatsOverview, WordStat } from "../lib/types";
import { notify, useAppStore } from "../store/app";
import "./StatsPage.css";

const ROW_HEIGHT = 32;
const WEAK_LIMIT = 20;

type SortMode = "weak" | "most" | "alpha";

const SORT_LABELS: Record<SortMode, string> = {
  weak: "薄弱优先",
  most: "练习最多",
  alpha: "单词 A-Z",
};


function sortWords(words: WordStat[], mode: SortMode): WordStat[] {
  const copy = words.slice();
  switch (mode) {
    case "most":
      return copy.sort((a, b) => b.total - a.total || a.rate - b.rate);
    case "alpha":
      return copy.sort((a, b) => a.word.localeCompare(b.word, "en"));
    default:
      return copy.sort((a, b) => a.rate - b.rate || b.total - a.total);
  }
}

function StatCard({
  label,
  value,
  hint,
  children,
}: {
  label: string;
  value: string;
  hint?: string;
  children?: React.ReactNode;
}) {
  return (
    <div className="stats-card card">
      <span className="stats-card__label">{label}</span>
      <span className="stats-card__value t-num">{value}</span>
      {hint ? <span className="stats-card__hint t-num">{hint}</span> : null}
      {children}
    </div>
  );
}

export default function StatsPage() {
  const libraries = useAppStore((state) => state.libraries);
  const activeLibrary = useAppStore((state) => state.activeLibrary);
  const setActiveLibrary = useAppStore((state) => state.setActiveLibrary);
  const setView = useAppStore((state) => state.setView);

  const [overview, setOverview] = useState<StatsOverview | null>(null);
  const [loading, setLoading] = useState(false);
  const [loadError, setLoadError] = useState<string | null>(null);
  const [sortMode, setSortMode] = useState<SortMode>("weak");
  const [search, setSearch] = useState("");
  const [resetOpen, setResetOpen] = useState(false);
  const [reloadKey, setReloadKey] = useState(0);
  const searchRef = useRef<HTMLInputElement>(null);
  const scrollRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (!activeLibrary) {
      setOverview(null);
      return;
    }
    let cancelled = false;
    setLoading(true);
    setLoadError(null);
    void ipc
      .getStats(activeLibrary)
      .then((data) => {
        if (!cancelled) setOverview(data);
      })
      .catch((error: unknown) => {
        if (cancelled) return;
        setLoadError(describeError(error));
      })
      .finally(() => {
        if (!cancelled) setLoading(false);
      });
    return () => {
      cancelled = true;
    };
  }, [activeLibrary, reloadKey]);

  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === "f") {
        event.preventDefault();
        searchRef.current?.focus();
        searchRef.current?.select();
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, []);

  const filtered = useMemo(() => {
    const rows = overview?.words ?? [];
    const query = search.trim().toLowerCase();
    const visible = query
      ? rows.filter(
          (row) =>
            row.word.toLowerCase().includes(query) || row.meaning.toLowerCase().includes(query),
        )
      : rows;
    return sortWords(visible, sortMode);
  }, [overview?.words, search, sortMode]);

  const virtualizer = useVirtualizer({
    count: filtered.length,
    getScrollElement: () => scrollRef.current,
    estimateSize: () => ROW_HEIGHT,
    overscan: 14,
  });

  const weakWords = useMemo(
    () => selectWeakWords(overview?.words ?? [], 0.6, WEAK_LIMIT),
    [overview?.words],
  );

  const startWeakPractice = useCallback(async () => {
    if (!activeLibrary || weakWords.length === 0) return;
    try {
      await ipc.startDictation(activeLibrary, weakWords.map((row) => row.word));
      setView("dictation");
    } catch (error) {
      notify("error", describeError(error));
    }
  }, [activeLibrary, setView, weakWords]);

  const resetStats = useCallback(async () => {
    if (!activeLibrary) return;
    setResetOpen(false);
    try {
      const removed = await ipc.resetStats(activeLibrary);
      notify("info", `已清除「${activeLibrary}」的 ${removed} 条单词统计`);
      setReloadKey((value) => value + 1);
    } catch (error) {
      notify("error", describeError(error));
    }
  }, [activeLibrary]);

  if (libraries.length === 0) {
    return (
      <div className="page stats-page">
        <div className="page__body stats-page__center">
          <EmptyState
            icon="chart"
            title="还没有词库"
            description="先导入或新建一个词库，完成一轮听写后这里会显示逐词正确率。"
            actions={
              <button type="button" className="btn btn--primary" onClick={() => setView("library")}>
                去词库
              </button>
            }
          />
        </div>
      </div>
    );
  }

  const total = overview?.totalAttempts ?? 0;
  const accuracy = overview?.accuracy ?? 0;
  const days = overview?.last7 ?? [];
  const maxDay = Math.max(1, ...days.map((day) => day.total));

  return (
    <div className="page stats-page">
      <header className="page__header">
        <div className="page__heading">
          <div className="page__eyebrow">学习报告 · 统计</div>
          <h1 className="page__title">统计</h1>
        </div>
        <div className="page__actions">
          <label className="sr-only" htmlFor="stats-library">
            选择词库
          </label>
          <select
            id="stats-library"
            className="select"
            value={activeLibrary ?? ""}
            onChange={(event) => setActiveLibrary(event.target.value)}
          >
            {libraries.map((library) => (
              <option key={library.name} value={library.name}>
                {library.name}
              </option>
            ))}
          </select>
          <button
            type="button"
            className="btn btn--icon"
            aria-label="刷新统计"
            title="刷新"
            onClick={() => setReloadKey((value) => value + 1)}
          >
            <Icon name="replay" />
          </button>
        </div>
      </header>

      <div className="page__body">
        {loadError ? (
          <InlineMessage tone="error" icon="error">
            {loadError}
          </InlineMessage>
        ) : null}

        <div className="stats-cards">
          <StatCard label="总练习次数" value={String(total)} hint={`今日 ${overview?.todayTotal ?? 0} 次`} />
          <StatCard
            label="正确率"
            value={total > 0 ? formatPercent(accuracy) : "—"}
            hint={`答对 ${overview?.correctAttempts ?? 0} 次`}
          >
            <div className="stats-card__bar">
              <ProgressBar value={accuracy} ariaLabel="总体正确率" />
            </div>
          </StatCard>
          <StatCard
            label="已练习单词"
            value={
              overview
                ? `${overview.practicedWords}`
                : "—"
            }
            hint={overview ? `词库共 ${overview.libraryWords} 词` : undefined}
          />
          <StatCard
            label="今日练习"
            value={String(overview?.todayTotal ?? 0)}
            hint={`今日答对 ${overview?.todayCorrect ?? 0} 次`}
          />
        </div>

        <section className="stats-activity panel" aria-label="近 7 天练习量">
          <div className="stats-activity__head">
            <span className="section-label">近 7 天</span>
            <span className="t-caption t-num">
              {days.reduce((sum, day) => sum + day.total, 0)} 次练习
            </span>
          </div>
          <div className="stats-activity__bars">
            {days.map((day, index) => {
              const height = day.total === 0 ? 2 : Math.max(4, Math.round((day.total / maxDay) * 40));
              const isToday = index === days.length - 1;
              return (
                <div className="stats-activity__col" key={day.date}>
                  <div
                    className="stats-activity__bar"
                    style={{ height: `${height}px` }}
                    data-empty={day.total === 0}
                    data-today={isToday}
                    title={`${day.date} · ${day.total} 次练习 · 答对 ${day.correct} 次`}
                  />
                  <span className="stats-activity__label t-num">
                    {isToday ? "今天" : day.date.slice(5)}
                  </span>
                </div>
              );
            })}
          </div>
        </section>

        <section className="stats-table panel" aria-label="逐词正确率">
          <div className="stats-table__toolbar">
            <div className="search">
              <Icon name="search" />
              <input
                ref={searchRef}
                className="search__input"
                type="search"
                value={search}
                placeholder="搜索单词或释义"
                aria-label="搜索单词或释义"
                onChange={(event) => setSearch(event.target.value)}
              />
              {search ? (
                <button
                  type="button"
                  className="search__clear"
                  aria-label="清空搜索"
                  onClick={() => {
                    setSearch("");
                    searchRef.current?.focus();
                  }}
                >
                  <Icon name="dismiss" size={14} />
                </button>
              ) : (
                <span className="search__kbd">
                  <Kbd keys={["Ctrl", "F"]} />
                </span>
              )}
            </div>
            <label className="sr-only" htmlFor="stats-sort">
              排序方式
            </label>
            <select
              id="stats-sort"
              className="select"
              value={sortMode}
              onChange={(event) => setSortMode(event.target.value as SortMode)}
            >
              {(Object.keys(SORT_LABELS) as SortMode[]).map((mode) => (
                <option key={mode} value={mode}>
                  {SORT_LABELS[mode]}
                </option>
              ))}
            </select>
            <span className="toolbar__count t-num">
              {filtered.length === (overview?.words.length ?? 0)
                ? `${filtered.length} 个单词`
                : `${filtered.length} / ${overview?.words.length ?? 0}`}
            </span>
          </div>

          {loading ? (
            <div className="stats-table__message">
              <InlineMessage tone="muted">正在载入统计…</InlineMessage>
            </div>
          ) : !overview || overview.words.length === 0 ? (
            <EmptyState
              icon="chart"
              title="这个词库还没有练习记录"
              description="完成一轮听写后，每个单词的正确率会显示在这里；正确率低的词会排在前面。"
              actions={
                <button
                  type="button"
                  className="btn btn--secondary"
                  onClick={() => setView("library")}
                >
                  去练习
                </button>
              }
            />
          ) : filtered.length === 0 ? (
            <EmptyState
              icon="search"
              title="没有匹配的单词"
              description="换个关键词试试。"
              actions={
                <button
                  type="button"
                  className="btn btn--ghost"
                  onClick={() => {
                    setSearch("");
                    searchRef.current?.focus();
                  }}
                >
                  清空搜索
                </button>
              }
            />
          ) : (
            <>
              <div className="stats-table__header" role="row">
                <span className="stats-table__cell stats-table__cell--word">单词</span>
                <span className="stats-table__cell">释义</span>
                <span className="stats-table__cell stats-table__cell--num">次数</span>
                <span className="stats-table__cell stats-table__cell--num">正确率</span>
                <span className="stats-table__cell stats-table__cell--bar" aria-hidden="true" />
                <span className="stats-table__cell stats-table__cell--flag" aria-hidden="true" />
              </div>
              <div ref={scrollRef} className="stats-table__scroll scroll-y">
                <div
                  className="stats-table__virtual"
                  style={{ height: `${virtualizer.getTotalSize()}px` }}
                >
                  {virtualizer.getVirtualItems().map((item) => {
                    const row = filtered[item.index];
                    if (!row) return null;
                    return (
                      <div
                        key={`${row.word}-${item.index}`}
                        className="stats-table__row"
                        style={{
                          height: `${item.size}px`,
                          transform: `translateY(${item.start}px)`,
                        }}
                      >
                        <span className="stats-table__cell stats-table__cell--word" title={row.word}>
                          {row.word}
                        </span>
                        <span className="stats-table__cell t-truncate" title={row.meaning || undefined}>
                          {row.meaning || "—"}
                        </span>
                        <span className="stats-table__cell stats-table__cell--num t-num">
                          {row.total}
                        </span>
                        <span className="stats-table__cell stats-table__cell--num t-num">
                          {formatPercent(row.rate)}
                        </span>
                        <span className="stats-table__cell stats-table__cell--bar">
                          <span className="stats-table__bar">
                            <span
                              className="stats-table__bar-fill"
                              style={{ width: `${Math.round(row.rate * 100)}%` }}
                            />
                          </span>
                        </span>
                        <span className="stats-table__cell stats-table__cell--flag">
                          {row.rate < 0.5 ? (
                            <span className="stats-table__weak">
                              <span className="status-dot" data-tone="danger" aria-hidden="true" />
                              薄弱
                            </span>
                          ) : null}
                        </span>
                      </div>
                    );
                  })}
                </div>
              </div>
            </>
          )}

          <div className="stats-table__footer">
            <span className="t-caption t-tertiary">
              正确率按「答对次数 / 练习次数」计算，只统计首次作答。
            </span>
            <div className="toolbar__spacer" />
            <button
              type="button"
              className="btn btn--danger btn--sm"
              disabled={!overview || overview.words.length === 0}
              onClick={() => setResetOpen(true)}
            >
              重置统计
            </button>
            <button
              type="button"
              className="btn btn--primary btn--wide"
              disabled={weakWords.length === 0}
              onClick={() => void startWeakPractice()}
            >
              <Icon name="target" />
              薄弱词重练（{weakWords.length}）
            </button>
          </div>
        </section>
      </div>

      <ConfirmDialog
        open={resetOpen}
        title={`清除「${activeLibrary ?? ""}」的统计？`}
        body="会删除该词库下所有单词的练习次数与正确率记录，词库本身不受影响。此操作不可撤销。"
        confirmLabel="清除统计"
        danger
        onConfirm={() => void resetStats()}
        onCancel={() => setResetOpen(false)}
      />
    </div>
  );
}