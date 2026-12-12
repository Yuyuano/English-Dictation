/** Dictation quiz + result screen. */
import { useCallback, useEffect, useMemo, useRef, useState } from "react";

import { ConfirmDialog } from "../components/ConfirmDialog";
import { Icon } from "../components/Icon";
import { EmptyState, InlineMessage, Kbd, ProgressBar } from "../components/primitives";
import { describeError } from "../lib/errors";
import { evaluation, formatDuration, questionLabel } from "../lib/format";
import { ipc } from "../lib/ipc";
import type { QuestionView, RoundResultView, SubmitResult, Word } from "../lib/types";
import { notify, useAppStore } from "../store/app";
import "./DictationPage.css";

type Phase = "loading" | "empty" | "quiz" | "result";

interface Feedback {
  tone: "idle" | "success" | "error" | "practice" | "skip";
  message: string;
  canReplay?: boolean;
}



export default function DictationPage() {
  const setView = useAppStore((state) => state.setView);
  const settings = useAppStore((state) => state.settings);
  const tts = useAppStore((state) => state.tts);
  const ttsState = useAppStore((state) => state.ttsState);

  const [phase, setPhase] = useState<Phase>("loading");
  const [libName, setLibName] = useState("");
  const [question, setQuestion] = useState<QuestionView | null>(null);
  const [result, setResult] = useState<RoundResultView | null>(null);
  const [answer, setAnswer] = useState("");
  const [feedback, setFeedback] = useState<Feedback>({ tone: "idle", message: "" });
  const [locked, setLocked] = useState(false);
  const [submitting, setSubmitting] = useState(false);
  const [confirmEnd, setConfirmEnd] = useState(false);
  const [shake, setShake] = useState(false);

  const inputRef = useRef<HTMLInputElement>(null);
  const autoNextTimer = useRef<number | undefined>(undefined);

  const clearAutoNext = useCallback(() => {
    if (autoNextTimer.current !== undefined) {
      window.clearTimeout(autoNextTimer.current);
      autoNextTimer.current = undefined;
    }
  }, []);

  const focusInput = useCallback(() => {
    window.setTimeout(() => {
      inputRef.current?.focus();
      inputRef.current?.select();
    }, 0);
  }, []);

  const enterResult = useCallback(async () => {
    clearAutoNext();
    try {
      const summary = await ipc.getRoundResult();
      setResult(summary);
      setPhase("result");
    } catch (error) {
      notify("error", describeError(error));
    }
  }, [clearAutoNext]);

  const goNext = useCallback(async () => {
    clearAutoNext();
    try {
      const next = await ipc.advanceQuestion();
      if (!next) {
        await enterResult();
        return;
      }
      setQuestion(next);
      setAnswer("");
      setLocked(false);
      setFeedback({ tone: "idle", message: "" });
      focusInput();
    } catch (error) {
      notify("error", describeError(error));
    }
  }, [clearAutoNext, enterResult, focusInput]);

  // Restore an in-flight session when the page is opened (or the result of a
  // round that just finished, e.g. after navigating away and back).
  useEffect(() => {
    let cancelled = false;
    void (async () => {
      try {
        const session = await ipc.getDictationSession();
        if (cancelled) return;
        if (session) {
          setLibName(session.libName);
          setQuestion(session.question);
          setPhase("quiz");
          focusInput();
          return;
        }
        const summary = await ipc.getRoundResult().catch(() => null);
        if (cancelled) return;
        if (summary && summary.answered > 0) {
          setResult(summary);
          setPhase("result");
          return;
        }
        setPhase("empty");
      } catch (error) {
        if (cancelled) return;
        notify("error", describeError(error));
        setPhase("empty");
      }
    })();
    return () => {
      cancelled = true;
    };
  }, [focusInput]);

  useEffect(() => clearAutoNext, [clearAutoNext]);

  const submit = useCallback(async () => {
    if (phase !== "quiz" || !question || locked || submitting) return;
    const text = answer.trim();
    if (!text) {
      setFeedback({ tone: "error", message: "请先输入拼写" });
      inputRef.current?.focus();
      return;
    }
    setSubmitting(true);
    try {
      const outcome: SubmitResult = await ipc.submitAnswer(text);
      if (outcome.correct) {
        const history =
          outcome.historyTotal > 0
            ? `该词历史正确率 ${Math.round((outcome.historyCorrect / outcome.historyTotal) * 100)}%`
            : "首次作答";
        setFeedback({
          tone: "success",
          message: outcome.scored ? `正确 · ${history}` : "已经写对了，点「下一题」继续",
        });
        setLocked(true);
        const delay = settings?.autoNextDelayMs ?? 2000;
        autoNextTimer.current = window.setTimeout(() => {
          void goNext();
        }, delay);
      } else {
        const tone = outcome.scored ? "error" : "practice";
        setFeedback({
          tone,
          message: outcome.scored
            ? `正确答案：${outcome.expected}（可重写练习，不再计分）`
            : `还不对，正确答案：${outcome.expected}`,
        });
        setShake(true);
        window.setTimeout(() => setShake(false), 180);
        focusInput();
      }
    } catch (error) {
      notify("error", describeError(error));
    } finally {
      setSubmitting(false);
    }
  }, [answer, focusInput, goNext, locked, phase, question, settings?.autoNextDelayMs, submitting]);

  const replay = useCallback(() => {
    if (phase !== "quiz") return;
    void ipc.replayCurrent().catch((error: unknown) => {
      notify("error", describeError(error));
    });
  }, [phase]);

  const skip = useCallback(() => {
    if (phase !== "quiz") return;
    setFeedback({ tone: "skip", message: "已跳过，本题记为一次错误" });
    void goNext();
  }, [goNext, phase]);

  const finish = useCallback(async () => {
    setConfirmEnd(false);
    clearAutoNext();
    try {
      const summary = await ipc.endDictation();
      setResult(summary);
      setPhase("result");
    } catch (error) {
      notify("error", describeError(error));
    }
  }, [clearAutoNext]);

  const backToLibrary = useCallback(async () => {
    clearAutoNext();
    try {
      await ipc.clearDictation();
    } catch {
      // leaving the screen must never be blocked by an IPC hiccup
    }
    setView("library");
  }, [clearAutoNext, setView]);

  const retryWords = useCallback(
    async (words: Word[]) => {
      if (words.length === 0) return;
      try {
        const next = await ipc.startDictation(libName, words.map((word) => word.word));
        setQuestion(next);
        setAnswer("");
        setFeedback({ tone: "idle", message: "" });
        setLocked(false);
        setResult(null);
        setPhase("quiz");
        focusInput();
      } catch (error) {
        notify("error", describeError(error));
      }
    },
    [focusInput, libName],
  );

  // Global shortcuts: Ctrl+R replay, Enter submit/advance.
  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      if (phase !== "quiz") return;
      if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === "r") {
        event.preventDefault();
        replay();
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [phase, replay]);

  const total = question?.total ?? result?.total ?? 0;
  const answered = result?.answered ?? question?.index ?? 0;
  const progress = total > 0 ? Math.min(1, (question?.index ?? answered) / total) : 0;
  const showMeaning = settings?.showMeaning ?? true;
  const speechUnavailable = tts !== null && tts.available === false;
  const isSpeaking = ttsState === "speaking";
  const meaningHidden = useMemo(() => {
    if (!question) return false;
    if (showMeaning) return false;
    return !locked && feedback.tone === "idle";
  }, [feedback.tone, locked, question, showMeaning]);

  if (phase === "loading") {
    return (
      <div className="page dictation-page">
        <div className="page__body dictation-page__center">
          <InlineMessage tone="muted">正在载入听写…</InlineMessage>
        </div>
      </div>
    );
  }

  if (phase === "empty") {
    return (
      <div className="page dictation-page">
        <div className="page__body dictation-page__center">
          <EmptyState
            icon="headphones"
            title="当前没有进行中的听写"
            description="到词库页勾选单词后开始一轮听写，答题会按首次作答计入统计。"
            actions={
              <button type="button" className="btn btn--primary" onClick={() => setView("library")}>
                去选择词库
              </button>
            }
          />
        </div>
      </div>
    );
  }

  if (phase === "result" && result) {
    const accuracy = result.accuracy;
    return (
      <div className="page dictation-page">
        <div className="page__body dictation-page__center">
          <section className="dictation-result" aria-label="听写结果">
            <div className="dictation-result__eyebrow">
              <span>{result.finishedAll ? "本轮完成" : "提前结束"}</span>
              <span aria-hidden="true">·</span>
              <span className="t-num">{libName}</span>
              <span aria-hidden="true">·</span>
              <span className="t-num">用时 {formatDuration(result.durationMs)}</span>
            </div>

            <div className="dictation-result__score">
              <span className="t-display-40">{Math.round(accuracy * 100)}</span>
              <span className="dictation-result__score-unit">%</span>
            </div>
            <div className="dictation-result__bar">
              <ProgressBar value={accuracy} ariaLabel="本轮正确率" />
            </div>
            <p className="t-body dictation-result__verdict">{evaluation(accuracy)}</p>

            <div className="dictation-result__stats">
              <div className="dictation-result__stat">
                <span className="dictation-result__stat-value t-num">{result.score}</span>
                <span className="dictation-result__stat-label">答对</span>
              </div>
              <div className="dictation-result__stat">
                <span className="dictation-result__stat-value t-num">
                  {result.answered - result.score}
                </span>
                <span className="dictation-result__stat-label">错误</span>
              </div>
              <div className="dictation-result__stat">
                <span className="dictation-result__stat-value t-num">
                  {result.answered}/{result.total}
                </span>
                <span className="dictation-result__stat-label">完成题数</span>
              </div>
            </div>

            {result.wrongWords.length > 0 ? (
              <div className="dictation-result__wrong">
                <div className="dictation-result__wrong-head">
                  <span className="section-label">错词回顾</span>
                  <span className="t-caption t-num">{result.wrongWords.length} 个</span>
                </div>
                <ul className="dictation-result__wrong-list">
                  {result.wrongWords.map((word, index) => (
                    <li
                      key={`${word.word}-${index}`}
                      className="dictation-result__wrong-row"
                      style={{ animationDelay: `${Math.min(index, 6) * 30}ms` }}
                    >
                      <span className="dictation-result__wrong-word">{word.word}</span>
                      <span className="dictation-result__wrong-meaning">{word.meaning || "—"}</span>
                      <button
                        type="button"
                        className="btn btn--icon"
                        aria-label={`播放 ${word.word}`}
                        title="播放发音"
                        onClick={() => {
                          void ipc.speakWord(word.word, 1).catch((error: unknown) => {
                            notify("error", describeError(error));
                          });
                        }}
                      >
                        <Icon name="speaker" />
                      </button>
                    </li>
                  ))}
                </ul>
              </div>
            ) : (
              <InlineMessage tone="success" icon="success">
                本轮全部答对，没有错词。
              </InlineMessage>
            )}

            <div className="dictation-result__actions">
              {result.wrongWords.length > 0 ? (
                <button
                  type="button"
                  className="btn btn--primary btn--wide"
                  onClick={() => void retryWords(result.wrongWords)}
                >
                  <Icon name="replay" />
                  错词重练（{result.wrongWords.length} 词）
                </button>
              ) : null}
              <button
                type="button"
                className="btn btn--secondary btn--wide"
                onClick={() => void retryWords(result.roundWords)}
              >
                再来一轮
              </button>
              <button type="button" className="btn btn--ghost" onClick={() => void backToLibrary()}>
                返回词库
              </button>
            </div>
          </section>
        </div>
      </div>
    );
  }

  if (!question) {
    return (
      <div className="page dictation-page">
        <div className="page__body dictation-page__center">
          <InlineMessage tone="muted">正在载入听写…</InlineMessage>
        </div>
      </div>
    );
  }

  const feedbackTone =
    feedback.tone === "success"
      ? ("success" as const)
      : feedback.tone === "skip"
        ? ("warning" as const)
        : feedback.tone === "error" || feedback.tone === "practice"
          ? ("error" as const)
          : ("muted" as const);

  return (
    <div className="page dictation-page">
      <div className="page__body dictation-page__center">
        <section className="dictation-card panel" aria-label="听写答题">
          <header className="dictation-card__head">
            <span className="t-caption t-num">
              {questionLabel(question.index, question.total)}
            </span>
            <span className="dictation-card__lib t-caption t-truncate">{libName}</span>
            <span
              className="dictation-card__speech t-caption"
              data-state={isSpeaking ? "speaking" : ttsState}
            >
              <span className="tts-dot" data-state={isSpeaking ? "speaking" : ttsState} aria-hidden="true" />
              {isSpeaking ? "正在朗读" : "就绪"}
            </span>
          </header>

          <div className="dictation-card__progress">
            <ProgressBar value={progress} ariaLabel={`第 ${question.index} 题，共 ${question.total} 题`} />
          </div>

          <div className="dictation-card__prompt">
            <div className="dictation-card__meaning" aria-live="polite">
              {meaningHidden
                ? "凭发音拼写这个单词"
                : question.hasMeaning
                  ? question.meaning
                  : "（该词没有释义）"}
            </div>
            <div className="dictation-card__history t-caption">
              {question.historyTotal > 0
                ? `历史正确率 ${Math.round((question.historyCorrect / question.historyTotal) * 100)}% · 练习 ${question.historyTotal} 次`
                : "首次练习这个词"}
            </div>
            <button
              type="button"
              className="btn btn--secondary dictation-card__replay"
              data-speaking={isSpeaking ? "true" : undefined}
              disabled={speechUnavailable}
              onClick={replay}
            >
              <Icon name={isSpeaking ? "stop" : "speaker"} />
              再听一遍
              <Kbd keys={["Ctrl", "R"]} />
            </button>
            {speechUnavailable ? (
              <InlineMessage tone="warning" icon="warning">
                {tts?.message ?? "语音不可用，仍可凭释义作答"}
              </InlineMessage>
            ) : null}
          </div>

          <input
            ref={inputRef}
            className="input dictation-card__input"
            data-shake={shake ? "true" : undefined}
            style={{ borderColor: locked ? "var(--success-border)" : undefined }}
            value={answer}
            autoFocus
            autoComplete="off"
            autoCorrect="off"
            autoCapitalize="off"
            spellCheck={false}
            disabled={locked}
            placeholder="输入你听到的单词，回车提交"
            aria-label="拼写输入"
            aria-invalid={feedback.tone === "error" || feedback.tone === "practice" ? "true" : undefined}
            onChange={(event) => setAnswer(event.target.value)}
            onKeyDown={(event) => {
              if (event.key !== "Enter") return;
              event.preventDefault();
              if (locked) void goNext();
              else void submit();
            }}
          />

          <div className="dictation-card__feedback" aria-live="polite">
            {feedback.message ? (
              <InlineMessage
                tone={feedbackTone}
                icon={
                  feedback.tone === "success"
                    ? "checkmark"
                    : feedback.tone === "skip"
                      ? "arrow-right"
                      : feedback.tone === "idle"
                        ? undefined
                        : "dismiss"
                }
              >
                {feedback.message}
              </InlineMessage>
            ) : (
              <span className="t-caption t-tertiary">Enter 提交 · Ctrl+R 重听</span>
            )}
          </div>

          <footer className="dictation-card__actions">
            <button
              type="button"
              className="btn btn--ghost btn--sm"
              onClick={() => setConfirmEnd(true)}
            >
              <Icon name="dismiss" size={14} />
              结束本轮
            </button>
            <div className="toolbar__spacer" />
            <button
              type="button"
              className="btn btn--secondary"
              title="未作答时跳过着记为一次错误"
              onClick={skip}
            >
              跳过
            </button>
            {locked ? (
              <button type="button" className="btn btn--primary btn--wide" onClick={() => void goNext()}>
                下一题
                <Icon name="arrow-right" />
              </button>
            ) : (
              <button
                type="button"
                className="btn btn--primary btn--wide"
                disabled={submitting || answer.trim().length === 0}
                onClick={() => void submit()}
              >
                {submitting ? "提交中…" : "提交"}
              </button>
            )}
          </footer>
        </section>
      </div>

      <ConfirmDialog
        open={confirmEnd}
        title="结束本轮听写？"
        body={
          question.index > 1
            ? "已经作答的题目会计入统计，未作答的题目不会保存。"
            : "本轮还没有作答，结束后不会写入统计。"
        }
        confirmLabel="结束并查看结果"
        onConfirm={() => void finish()}
        onCancel={() => setConfirmEnd(false)}
      />
    </div>
  );
}