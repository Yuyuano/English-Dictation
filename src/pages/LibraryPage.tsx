/** Library page: library switcher column + virtualized word list with selection. */
import { useVirtualizer } from "@tanstack/react-virtual";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";

import { ConfirmDialog } from "../components/ConfirmDialog";
import { Icon } from "../components/Icon";
import { EmptyState, InlineMessage, Kbd } from "../components/primitives";
import { describeError } from "../lib/errors";
import { pickExportPath, pickImportFile } from "../lib/files";
import { ipc } from "../lib/ipc";
import { isTauri } from "../lib/runtime";
import type { LibraryDetail, Word } from "../lib/types";
import { notify, useAppStore } from "../store/app";
import { LibraryEditorDialog } from "./LibraryEditorDialog";
import "./LibraryPage.css";

const ROW_HEIGHT = 32;

function wordKey(word: Word): string {
  return word.word.toLowerCase();
}

function formatDate(value: number | null): string {
  if (!value) return "";
  try {
    return new Date(value).toLocaleDateString("zh-CN", { month: "2-digit", day: "2-digit" });
  } catch {
    return "";
  }
}

function WordRow({
  word,
  selected,
  onToggle,
  onPlay,
}: {
  word: Word;
  selected: boolean;
  onToggle: () => void;
  onPlay: () => void;
}) {
  return (
    <div
      className="list-row library-word"
      data-selected={selected}
      onClick={onToggle}
      role="presentation"
    >
      <label className="checkbox" onClick={(event) => event.stopPropagation()}>
        <input
          type="checkbox"
          checked={selected}
          onChange={onToggle}
          aria-label={`选择单词 ${word.word}`}
        />
        <span className="checkbox__box" aria-hidden="true">
          <Icon name="checkmark" size={12} />
        </span>
      </label>
      <span className="list-row__word library-word__term" title={word.word}>
        {word.word}
      </span>
      <span className="list-row__meaning" title={word.meaning || undefined}>
        {word.meaning || "—"}
      </span>
      <div className="list-row__actions">
        <button
          type="button"
          className="btn btn--icon"
          aria-label={`播放 ${word.word} 的发音`}
          title="播放发音"
          onClick={(event) => {
            event.stopPropagation();
            onPlay();
          }}
        >
          <Icon name="speaker" />
        </button>
      </div>
    </div>
  );
}

export default function LibraryPage() {
  const libraries = useAppStore((state) => state.libraries);
  const activeLibrary = useAppStore((state) => state.activeLibrary);
  const setActiveLibrary = useAppStore((state) => state.setActiveLibrary);
  const refreshLibraries = useAppStore((state) => state.refreshLibraries);
  const [detail, setDetail] = useState<LibraryDetail | null>(null);
  const [loading, setLoading] = useState(false);
  const [loadError, setLoadError] = useState<string | null>(null);
  const [search, setSearch] = useState("");
  const [selected, setSelected] = useState<Set<string>>(new Set());
  const [editor, setEditor] = useState<{ open: boolean; mode: "create" | "edit" }>({
    open: false,
    mode: "create",
  });
  const [confirmDelete, setConfirmDelete] = useState(false);
  const [reloadKey, setReloadKey] = useState(0);
  const searchRef = useRef<HTMLInputElement>(null);
  const scrollRef = useRef<HTMLDivElement>(null);

  const activeSummary = useMemo(
    () => libraries.find((library) => library.name === activeLibrary) ?? null,
    [libraries, activeLibrary],
  );

  // Pick the first library when nothing is selected yet.
  useEffect(() => {
    if (!activeLibrary && libraries[0]) {
      setActiveLibrary(libraries[0].name);
    }
  }, [activeLibrary, libraries, setActiveLibrary]);

  // Load the active library (also after create/edit via reloadKey).
  useEffect(() => {
    if (!activeLibrary) {
      setDetail(null);
      return;
    }
    let cancelled = false;
    setLoading(true);
    setLoadError(null);
    void ipc
      .loadLibrary(activeLibrary)
      .then((loaded) => {
        if (cancelled) return;
        setDetail(loaded);
        setSelected(new Set());
      })
      .catch((error: unknown) => {
        if (cancelled) return;
        setDetail(null);
        setLoadError(describeError(error));
      })
      .finally(() => {
        if (!cancelled) setLoading(false);
      });
    return () => {
      cancelled = true;
    };
  }, [activeLibrary, reloadKey]);

  // Ctrl+F focuses the filter box.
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

  const words = detail?.words ?? [];
  const filtered = useMemo(() => {
    const query = search.trim().toLowerCase();
    if (!query) return words;
    return words.filter(
      (word) => word.word.toLowerCase().includes(query) || word.meaning.toLowerCase().includes(query),
    );
  }, [words, search]);

  const virtualizer = useVirtualizer({
    count: filtered.length,
    getScrollElement: () => scrollRef.current,
    estimateSize: () => ROW_HEIGHT,
    overscan: 16,
  });

  const toggleWord = useCallback((key: string) => {
    setSelected((previous) => {
      const next = new Set(previous);
      if (next.has(key)) next.delete(key);
      else next.add(key);
      return next;
    });
  }, []);

  const selectVisible = () => {
    setSelected((previous) => {
      const next = new Set(previous);
      filtered.forEach((word) => next.add(wordKey(word)));
      return next;
    });
  };

  const playWord = (word: string) => {
    void ipc.speakWord(word, 1).catch((error: unknown) => {
      notify("error", describeError(error));
    });
  };

  const handleImport = async () => {
    const path = await pickImportFile();
    if (!path) {
      if (!isTauri) notify("info", "浏览器预览不支持文件导入，请在桌面应用中使用");
      return;
    }
    try {
      const summary = await ipc.importLibrary(path);
      notify("success", `已导入词库「${summary.name}」`);
      await refreshLibraries();
      setActiveLibrary(summary.name);
    } catch (error) {
      notify("error", describeError(error));
    }
  };

  const handleExport = async () => {
    if (!activeLibrary) return;
    const path = await pickExportPath(activeLibrary);
    if (!path) {
      if (!isTauri) notify("info", "浏览器预览不支持文件导出，请在桌面应用中使用");
      return;
    }
    try {
      await ipc.exportLibrary(activeLibrary, path);
      notify("success", `已导出到 ${path}`);
    } catch (error) {
      notify("error", describeError(error));
    }
  };

  const handleDelete = async () => {
    if (!activeLibrary) return;
    try {
      await ipc.deleteLibrary(activeLibrary);
      notify("success", `已删除词库「${activeLibrary}」`);
      setConfirmDelete(false);
      await refreshLibraries();
      setReloadKey((value) => value + 1);
    } catch (error) {
      notify("error", describeError(error));
      setConfirmDelete(false);
    }
  };

  const startDictation = async (selectedWords: string[] | null) => {
    if (!activeLibrary) return;
    try {
      await ipc.startDictation(activeLibrary, selectedWords);
      useAppStore.getState().setView("dictation");
    } catch (error) {
      notify("error", describeError(error));
    }
  };

  const selectedWords = words.filter((word) => selected.has(wordKey(word)));
  const hasLibrary = Boolean(activeLibrary);

  return (
    <div className="page library-page">
      <header className="page__header">
        <div className="page__heading">
          <div className="page__eyebrow">工作台 · 词库</div>
          <h1 className="page__title">
            词库
            {activeSummary ? (
              <span className="badge" data-tone="accent">
                {activeSummary.wordCount} 词
              </span>
            ) : null}
          </h1>
        </div>
        <div className="page__actions">
          <button type="button" className="btn btn--secondary" onClick={() => void handleImport()}>
            <Icon name="upload" />
            导入
          </button>
          <button
            type="button"
            className="btn btn--secondary"
            onClick={() => setEditor({ open: true, mode: "create" })}
          >
            <Icon name="add" />
            新建
          </button>
          {hasLibrary ? (
            <>
              <span className="toolbar-divider" aria-hidden="true" />
              <button
                type="button"
                className="btn btn--icon"
                aria-label="编辑当前词库"
                title="编辑词库"
                onClick={() => setEditor({ open: true, mode: "edit" })}
              >
                <Icon name="edit" />
              </button>
              <button
                type="button"
                className="btn btn--icon"
                aria-label="导出当前词库"
                title="导出 JSON"
                onClick={() => void handleExport()}
              >
                <Icon name="download" />
              </button>
              <button
                type="button"
                className="btn btn--icon btn--danger-icon"
                aria-label="删除当前词库"
                title="删除词库"
                onClick={() => setConfirmDelete(true)}
              >
                <Icon name="delete" />
              </button>
            </>
          ) : null}
        </div>
      </header>

      <div className="page__body">
        {libraries.length === 0 ? (
          <div className="panel library-layout library-layout--empty">
            <EmptyState
              icon="library"
              title="还没有词库"
              description="导入一个 JSON 词库，或手动新建一个开始练习。支持旧版 English Dictation 的词库格式。"
              actions={
                <>
                  <button
                    type="button"
                    className="btn btn--secondary"
                    onClick={() => void handleImport()}
                  >
                    <Icon name="upload" />
                    导入 JSON 词库
                  </button>
                  <button
                    type="button"
                    className="btn btn--primary"
                    onClick={() => setEditor({ open: true, mode: "create" })}
                  >
                    <Icon name="add" />
                    新建词库
                  </button>
                </>
              }
            />
          </div>
        ) : (
          <div className="panel library-layout">
            <aside className="library-list" aria-label="词库列表">
              <div className="library-list__header">
                <span className="section-label">全部词库</span>
                <span className="t-caption t-num">{libraries.length}</span>
              </div>
              <div className="library-list__scroll scroll-y">
                {libraries.map((library) => {
                  const active = library.name === activeLibrary;
                  return (
                    <button
                      key={library.name}
                      type="button"
                      className="library-row"
                      aria-current={active ? "true" : undefined}
                      onClick={() => {
                        setActiveLibrary(library.name);
                        setSearch("");
                      }}
                    >
                      <span className="library-row__mark" aria-hidden="true">
                        {library.name.slice(0, 1)}
                      </span>
                      <span className="library-row__text">
                        <span className="library-row__name t-truncate">{library.name}</span>
                        <span className="library-row__meta">
                          <span className="t-num">{library.wordCount} 个单词</span>
                          {library.updatedAtMs ? (
                            <span className="t-num"> · {formatDate(library.updatedAtMs)}</span>
                          ) : null}
                        </span>
                      </span>
                    </button>
                  );
                })}
              </div>
              <div className="library-list__footer">
                <button
                  type="button"
                  className="btn btn--ghost btn--sm"
                  onClick={() => void handleImport()}
                >
                  <Icon name="upload" />
                  导入词库
                </button>
                <button
                  type="button"
                  className="btn btn--ghost btn--sm"
                  onClick={() => setEditor({ open: true, mode: "create" })}
                >
                  <Icon name="add" />
                  新建
                </button>
              </div>
            </aside>

            <section className="library-words" aria-label="单词列表">
              <div className="library-words__toolbar">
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
                <span className="toolbar__count t-num">
                  {filtered.length === words.length
                    ? `${words.length} 个单词`
                    : `${filtered.length} / ${words.length}`}
                </span>
                <button type="button" className="btn btn--ghost btn--sm" onClick={selectVisible}>
                  全选可见
                </button>
                <button
                  type="button"
                  className="btn btn--ghost btn--sm"
                  onClick={() => setSelected(new Set())}
                  disabled={selected.size === 0}
                >
                  清空
                </button>
              </div>

              {loading ? (
                <div className="library-words__message">
                  <InlineMessage tone="muted">正在载入词库…</InlineMessage>
                </div>
              ) : loadError ? (
                <div className="library-words__message">
                  <InlineMessage tone="error" icon="error">
                    {loadError}
                  </InlineMessage>
                  <button
                    type="button"
                    className="btn btn--secondary btn--sm"
                    onClick={() => setReloadKey((value) => value + 1)}
                  >
                    重试
                  </button>
                </div>
              ) : words.length === 0 ? (
                <EmptyState
                  icon="edit"
                  title="这个词库还没有单词"
                  description="点击「编辑」把单词和释义录进来，或直接导入一个 JSON 词库。"
                  actions={
                    <button
                      type="button"
                      className="btn btn--secondary"
                      onClick={() => setEditor({ open: true, mode: "edit" })}
                    >
                      <Icon name="edit" />
                      编辑词库
                    </button>
                  }
                />
              ) : filtered.length === 0 ? (
                <EmptyState
                  icon="search"
                  title="没有匹配的单词"
                  description="换个关键词试试，或清空搜索条件。"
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
                <div ref={scrollRef} className="library-words__scroll scroll-y">
                  <div
                    className="library-words__virtual"
                    style={{ height: `${virtualizer.getTotalSize()}px` }}
                  >
                    {virtualizer.getVirtualItems().map((item) => {
                      const word = filtered[item.index];
                      if (!word) return null;
                      const key = wordKey(word);
                      return (
                        <div
                          key={item.key}
                          className="library-words__virtual-row"
                          style={{
                            height: `${item.size}px`,
                            transform: `translateY(${item.start}px)`,
                          }}
                        >
                          <WordRow
                            word={word}
                            selected={selected.has(key)}
                            onToggle={() => toggleWord(key)}
                            onPlay={() => playWord(word.word)}
                          />
                        </div>
                      );
                    })}
                  </div>
                </div>
              )}

              <div className="library-words__footer">
                <span className="t-caption">
                  已选 <span className="t-dense-strong t-num">{selected.size}</span> /{" "}
                  <span className="t-num">{words.length}</span>
                </span>
                <span className="t-caption t-tertiary">
                  听写规则：每词只计首次作答，答错不扣分
                </span>
                <div className="toolbar__spacer" />
                <button
                  type="button"
                  className="btn btn--secondary"
                  disabled={words.length === 0}
                  onClick={() => void startDictation(null)}
                >
                  全部 {words.length} 词
                </button>
                <button
                  type="button"
                  className="btn btn--primary btn--wide"
                  disabled={selectedWords.length === 0}
                  onClick={() =>
                    void startDictation(selectedWords.map((word) => word.word))
                  }
                >
                  <Icon name="headphones" />
                  开始听写（{selectedWords.length} 词）
                </button>
              </div>
            </section>
          </div>
        )}
      </div>

      <LibraryEditorDialog
        open={editor.open}
        mode={editor.mode}
        initialName={editor.mode === "edit" ? (activeLibrary ?? "") : ""}
        initialWords={editor.mode === "edit" ? words : []}
        onClose={() => setEditor({ open: false, mode: "create" })}
        onSaved={(name) => {
          void refreshLibraries().then(() => {
            setActiveLibrary(name);
            setReloadKey((value) => value + 1);
          });
        }}
      />

      <ConfirmDialog
        open={confirmDelete}
        title={`删除词库「${activeLibrary ?? ""}」？`}
        body={
          <>
            词库文件会被删除，相关统计记录会保留。此操作不可撤销。
          </>
        }
        confirmLabel="删除词库"
        danger
        onConfirm={() => void handleDelete()}
        onCancel={() => setConfirmDelete(false)}
      />
    </div>
  );
}
