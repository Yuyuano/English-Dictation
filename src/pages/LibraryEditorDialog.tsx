/** Create/edit vocabulary library dialog (dense inline row editor, Zod-validated). */
import { useEffect, useId, useRef, useState } from "react";

import { ConfirmDialog } from "../components/ConfirmDialog";
import { Icon } from "../components/Icon";
import { InlineMessage } from "../components/primitives";
import { describeError } from "../lib/errors";
import { ipc } from "../lib/ipc";
import { firstIssueMessage, libraryNameSchema, wordsSchema } from "../lib/schemas";
import { isBackendError, type Word } from "../lib/types";
import { notify } from "../store/app";
import "./LibraryEditorDialog.css";

interface EditorRow {
  id: number;
  word: string;
  meaning: string;
}

let rowSequence = 0;

function toRows(words: Word[]): EditorRow[] {
  if (words.length === 0) {
    rowSequence += 1;
    return [{ id: rowSequence, word: "", meaning: "" }];
  }
  return words.map((word) => {
    rowSequence += 1;
    return { id: rowSequence, word: word.word, meaning: word.meaning };
  });
}

interface LibraryEditorDialogProps {
  open: boolean;
  mode: "create" | "edit";
  initialName: string;
  initialWords: Word[];
  onClose: () => void;
  onSaved: (name: string) => void;
}

export function LibraryEditorDialog({
  open,
  mode,
  initialName,
  initialWords,
  onClose,
  onSaved,
}: LibraryEditorDialogProps) {
  const titleId = useId();
  const nameRef = useRef<HTMLInputElement>(null);
  const rowsEndRef = useRef<HTMLDivElement>(null);
  const [name, setName] = useState(initialName);
  const [rows, setRows] = useState<EditorRow[]>(toRows(initialWords));
  const [error, setError] = useState<string | null>(null);
  const [saving, setSaving] = useState(false);
  const [confirmOverwrite, setConfirmOverwrite] = useState(false);

  // Re-initialize whenever the dialog opens (create vs edit).
  useEffect(() => {
    if (!open) return;
    setName(initialName);
    setRows(toRows(initialWords));
    setError(null);
    setSaving(false);
    setConfirmOverwrite(false);
    const timer = window.setTimeout(() => {
      if (mode === "create") nameRef.current?.focus();
      rowsEndRef.current?.querySelector<HTMLInputElement>("input")?.focus();
    }, 0);
    return () => window.clearTimeout(timer);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [open, mode]);

  useEffect(() => {
    if (!open) return;
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key === "Escape" && !saving) {
        event.stopPropagation();
        onClose();
      }
    };
    window.addEventListener("keydown", onKeyDown, true);
    return () => window.removeEventListener("keydown", onKeyDown, true);
  }, [open, saving, onClose]);

  if (!open) return null;

  const updateRow = (id: number, patch: Partial<EditorRow>) => {
    setRows((previous) =>
      previous.map((row) => (row.id === id ? { ...row, ...patch } : row)),
    );
  };

  const addRow = () => {
    rowSequence += 1;
    setRows((previous) => [...previous, { id: rowSequence, word: "", meaning: "" }]);
    window.setTimeout(() => {
      rowsEndRef.current?.scrollIntoView({ block: "end" });
    }, 0);
  };

  const removeRow = (id: number) => {
    setRows((previous) => {
      if (previous.length <= 1) return previous;
      return previous.filter((row) => row.id !== id);
    });
  };

  const save = async (overwrite: boolean) => {
    setError(null);
    const nameResult = libraryNameSchema.safeParse(name);
    if (!nameResult.success) {
      setError(firstIssueMessage(nameResult));
      nameRef.current?.focus();
      return;
    }
    const filled = rows
      .map((row) => ({ word: row.word.trim(), meaning: row.meaning.trim() }))
      .filter((row) => row.word || row.meaning);
    if (filled.length === 0) {
      setError("请至少录入一个单词");
      return;
    }
    const wordsResult = wordsSchema.safeParse(filled);
    if (!wordsResult.success) {
      setError(firstIssueMessage(wordsResult));
      return;
    }
    setSaving(true);
    try {
      const words: Word[] = wordsResult.data;
      const summary =
        mode === "create"
          ? await ipc.createLibrary(nameResult.data, words, overwrite)
          : await ipc.updateLibrary(initialName, words);
      notify("success", mode === "create" ? `已保存词库「${summary.name}」` : "词库已更新");
      onSaved(summary.name);
      onClose();
    } catch (caught) {
      if (
        mode === "create" &&
        isBackendError(caught) &&
        caught.code === "library_error" &&
        caught.message.includes("已存在")
      ) {
        setConfirmOverwrite(true);
      } else {
        setError(describeError(caught));
      }
    } finally {
      setSaving(false);
    }
  };

  return (
    <>
      <div
        className="modal-backdrop"
        onMouseDown={(event) => {
          if (event.target === event.currentTarget && !saving) onClose();
        }}
      >
        <div
          className="modal modal--wide editor"
          role="dialog"
          aria-modal="true"
          aria-labelledby={titleId}
        >
          <div className="editor__header">
            <h2 className="modal__title" id={titleId}>
              {mode === "create" ? "新建词库" : `编辑词库「${initialName}」`}
            </h2>
            <span className="t-caption t-num">{rows.length} 行</span>
          </div>

          <div className="editor__field">
            <label className="editor__label" htmlFor="library-name">
              词库名称
            </label>
            <input
              id="library-name"
              ref={nameRef}
              className="input"
              value={name}
              placeholder="例如：CET4 核心词"
              aria-invalid={error ? "true" : undefined}
              disabled={mode === "edit"}
              maxLength={64}
              onChange={(event) => setName(event.target.value)}
              onKeyDown={(event) => {
                if (event.key === "Enter") {
                  event.preventDefault();
                  rowsEndRef.current?.querySelector<HTMLInputElement>("input")?.focus();
                }
              }}
            />
          </div>

          {error ? (
            <InlineMessage tone="error" icon="error">
              {error}
            </InlineMessage>
          ) : (
            <InlineMessage tone="muted">
              单词留空的行会被忽略；保存时会检查重复单词。
            </InlineMessage>
          )}

          <div className="editor__rows scroll-y">
            {rows.map((row, index) => (
              <div className="editor-row" key={row.id}>
                <span className="editor-row__index t-num">{index + 1}</span>
                <input
                  className="input editor-row__word"
                  value={row.word}
                  maxLength={120}
                  placeholder="单词"
                  aria-label={`第 ${index + 1} 行单词`}
                  onChange={(event) => updateRow(row.id, { word: event.target.value })}
                  onKeyDown={(event) => {
                    if (event.key === "Enter") {
                      event.preventDefault();
                      const meaning =
                        event.currentTarget.parentElement?.querySelector<HTMLInputElement>(
                          ".editor-row__meaning",
                        );
                      meaning?.focus();
                    }
                  }}
                />
                <input
                  className="input editor-row__meaning"
                  value={row.meaning}
                  maxLength={240}
                  placeholder="释义（可留空）"
                  aria-label={`第 ${index + 1} 行释义`}
                  onChange={(event) => updateRow(row.id, { meaning: event.target.value })}
                  onKeyDown={(event) => {
                    if (event.key === "Enter") {
                      event.preventDefault();
                      if (index === rows.length - 1) addRow();
                      else {
                        const nextRow = event.currentTarget
                          .closest(".editor-row")
                          ?.nextElementSibling?.querySelector<HTMLInputElement>(".editor-row__word");
                        nextRow?.focus();
                      }
                    }
                  }}
                />
                <button
                  type="button"
                  className="btn btn--icon"
                  aria-label={`删除第 ${index + 1} 行`}
                  title="删除该行"
                  disabled={rows.length <= 1}
                  onClick={() => removeRow(row.id)}
                >
                  <Icon name="dismiss" />
                </button>
              </div>
            ))}
            <div ref={rowsEndRef} />
          </div>

          <button type="button" className="btn btn--secondary editor__add" onClick={addRow}>
            <Icon name="add" />
            添加单词
          </button>

          <div className="modal__actions">
            <button
              type="button"
              className="btn btn--secondary"
              disabled={saving}
              onClick={onClose}
            >
              取消
            </button>
            <button
              type="button"
              className="btn btn--primary btn--wide"
              disabled={saving}
              onClick={() => void save(false)}
            >
              {saving ? "保存中…" : "保存词库"}
            </button>
          </div>
        </div>
      </div>

      <ConfirmDialog
        open={confirmOverwrite}
        title={`覆盖已有词库「${name.trim()}」？`}
        body="同名词库已存在，继续保存会覆盖它的全部单词。"
        confirmLabel="覆盖保存"
        danger
        busy={saving}
        onConfirm={() => {
          setConfirmOverwrite(false);
          void save(true);
        }}
        onCancel={() => setConfirmOverwrite(false)}
      />
    </>
  );
}
