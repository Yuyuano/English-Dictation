/** Settings page: speech engine, practice, appearance, data and about sections. */
import { useCallback, useEffect, useRef, useState } from "react";

import { ConfirmDialog } from "../components/ConfirmDialog";
import { Icon } from "../components/Icon";
import { InlineMessage, SectionLabel, Switch } from "../components/primitives";
import { describeError } from "../lib/errors";
import { sliderProgress } from "../lib/format";
import { pickLegacyFolder } from "../lib/files";
import { ipc } from "../lib/ipc";
import type { LegacyImportReport, Settings, ThemeMode, TtsEngineKind } from "../lib/types";
import { notify, useAppStore } from "../store/app";
import "./SettingsPage.css";

const RATE_MIN = 60;
const RATE_MAX = 260;
const DELAY_OPTIONS: Array<{ label: string; value: number }> = [
  { label: "0.5 秒", value: 500 },
  { label: "1 秒", value: 1000 },
  { label: "1.5 秒", value: 1500 },
  { label: "2 秒", value: 2000 },
  { label: "3 秒", value: 3000 },
  { label: "5 秒", value: 5000 },
];
const THEME_OPTIONS: Array<{ label: string; value: ThemeMode }> = [
  { label: "浅色（默认）", value: "light" },
  { label: "深色", value: "dark" },
  { label: "跟随系统", value: "system" },
];

/** Engine choices, in the order required by docs/tts-online-design.md §7. */
const ENGINE_OPTIONS: Array<{ value: TtsEngineKind; label: string }> = [
  { value: "microsoft", label: "微软在线语音（Edge，免费，推荐）" },
  { value: "google", label: "谷歌在线语音（免费）" },
  { value: "custom", label: "自定义在线语音" },
  { value: "system", label: "Windows 离线语音" },
];

const ENGINE_HINTS: Record<TtsEngineKind, string> = {
  microsoft: "Edge 免费 Neural 音色，无需密钥；失败时自动回退到离线语音。",
  google: "谷歌翻译朗读接口，免费无需密钥；失败时自动回退到离线语音。",
  custom: "使用你自己填写的 URL 模板合成语音。",
  system: "使用 Windows 已安装的离线音色，不依赖网络。",
};

const ONLINE_ENGINE_LABEL: Partial<Record<TtsEngineKind, string>> = {
  microsoft: "微软在线语音（Edge）",
  google: "谷歌在线语音",
  custom: "自定义在线语音",
};

/**
 * Local mirror of the Rust-side `tts_custom_url` validation
 * (docs/tts-online-design.md §2): http(s), contains `{text}`, ≤1024, no spaces.
 * Invalid values stay local — the backend remains the final authority on save.
 */
function validateCustomUrl(value: string): string | null {
  const url = value.trim();
  if (!url) return null;
  if (url.length > 1024) return "地址不能超过 1024 个字符";
  if (!/^https?:\/\//i.test(url)) return "地址必须以 http:// 或 https:// 开头";
  if (!url.includes("{text}")) return "地址必须包含 {text} 占位符";
  if (/\s/.test(url)) return "地址不能包含空格或换行";
  return null;
}

export default function SettingsPage() {
  const settings = useAppStore((state) => state.settings);
  const tts = useAppStore((state) => state.tts);
  const material = useAppStore((state) => state.material);
  const version = useAppStore((state) => state.version);
  const dataDir = useAppStore((state) => state.dataDir);
  const libraries = useAppStore((state) => state.libraries);
  const activeLibrary = useAppStore((state) => state.activeLibrary);
  const persistSettings = useAppStore((state) => state.persistSettings);

  const [draft, setDraft] = useState<Settings | null>(settings);
  const [resetOpen, setResetOpen] = useState(false);
  const [importing, setImporting] = useState(false);
  const debounceRef = useRef<number | undefined>(undefined);
  // Engine the user picked locally but cannot persist yet (custom needs a URL
  // first — the backend rejects `custom` without a valid `{text}` template).
  const pendingEngineRef = useRef<TtsEngineKind | null>(null);

  useEffect(() => {
    const pending = pendingEngineRef.current;
    if (pending && settings && settings.ttsEngine !== pending) {
      setDraft({ ...settings, ttsEngine: pending });
    } else {
      setDraft(settings);
    }
  }, [settings]);

  useEffect(() => () => {
    if (debounceRef.current !== undefined) window.clearTimeout(debounceRef.current);
  }, []);

  const saveNow = useCallback(
    async (patch: Partial<Settings>) => {
      const base = useAppStore.getState().settings;
      if (!base) return;
      const next: Settings = { ...base, ...patch };
      setDraft(next);
      const saved = await persistSettings(next);
      if (!saved) return;
      const pending = pendingEngineRef.current;
      // Keep an unsaved "custom" selection visible until its URL is provided.
      setDraft(pending && saved.ttsEngine !== pending ? { ...saved, ttsEngine: pending } : saved);
    },
    [persistSettings],
  );

  const saveDebounced = useCallback(
    (patch: Partial<Settings>) => {
      setDraft((current) => (current ? { ...current, ...patch } : current));
      if (debounceRef.current !== undefined) window.clearTimeout(debounceRef.current);
      debounceRef.current = window.setTimeout(() => {
        void saveNow(patch);
      }, 300);
    },
    [saveNow],
  );

  /**
   * Commit a custom URL together with the `custom` engine (the backend rejects
   * `custom` while the template is missing/invalid). Debounced while typing,
   * immediate on blur / valid URL.
   */
  const saveCustomUrl = useCallback(
    (value: string) => {
      const trimmed = value.trim();
      if (!trimmed || validateCustomUrl(trimmed) !== null) return;
      pendingEngineRef.current = null;
      void saveNow({ ttsEngine: "custom", ttsCustomUrl: trimmed });
    },
    [saveNow],
  );

  const changeCustomUrl = useCallback(
    (value: string) => {
      setDraft((current) => (current ? { ...current, ttsCustomUrl: value } : current));
      if (validateCustomUrl(value) !== null || !value.trim()) return;
      if (debounceRef.current !== undefined) window.clearTimeout(debounceRef.current);
      debounceRef.current = window.setTimeout(() => {
        saveCustomUrl(value);
      }, 500);
    },
    [saveCustomUrl],
  );

  const testVoice = useCallback(() => {
    void ipc.speakWord("hello, this is a dictation test sentence", 1).catch((error: unknown) => {
      notify("error", describeError(error));
    });
  }, []);

  const importLegacy = useCallback(async () => {
    const folder = await pickLegacyFolder();
    if (!folder) {
      notify("info", "请在桌面应用中选择旧版数据文件夹");
      return;
    }
    setImporting(true);
    try {
      const report: LegacyImportReport = await ipc.importLegacyData(folder);
      const parts: string[] = [];
      if (report.librariesImported.length > 0) {
        parts.push(`导入 ${report.librariesImported.length} 个词库`);
      }
      if (report.statsRowsMerged > 0) {
        parts.push(`合并 ${report.statsRowsMerged} 条统计`);
      }
      if (report.librariesSkipped.length > 0) {
        parts.push(`跳过 ${report.librariesSkipped.length} 个文件`);
      }
      notify(
        parts.length > 0 ? "success" : "info",
        parts.length > 0 ? `旧版数据已导入：${parts.join("，")}` : report.statsMessage ?? "没有可导入的数据",
      );
      await useAppStore.getState().refreshLibraries();
    } catch (error) {
      notify("error", describeError(error));
    } finally {
      setImporting(false);
    }
  }, []);

  const resetStats = useCallback(async () => {
    if (!activeLibrary) return;
    setResetOpen(false);
    try {
      const removed = await ipc.resetStats(activeLibrary);
      notify("info", `已清除「${activeLibrary}」的 ${removed} 条统计`);
    } catch (error) {
      notify("error", describeError(error));
    }
  }, [activeLibrary]);

  if (!settings || !draft) {
    return (
      <div className="page settings-page">
        <div className="page__body settings-page__center">
          <InlineMessage tone="muted">正在载入设置…</InlineMessage>
        </div>
      </div>
    );
  }

  const speechReady = tts?.available ?? false;
  const acrylicSupported = material?.supported ?? false;

  const engineKind: TtsEngineKind = draft.ttsEngine ?? "microsoft";
  // `custom` cannot be persisted until a valid `{text}` URL exists (backend
  // rejects it), so track that locally instead of showing an error toast.
  const customEnginePending = engineKind === "custom" && settings.ttsEngine !== "custom";
  const enginePending = Boolean(tts?.kind && tts.kind !== settings.ttsEngine);
  const fallback = Boolean(tts?.fallback);
  const voices = tts?.voices ?? [];
  const onlineVoices = engineKind === "system" ? [] : voices;
  const systemVoices = engineKind === "system" ? voices : [];
  const customUrl = draft.ttsCustomUrl ?? "";
  const customUrlError = engineKind === "custom" ? validateCustomUrl(customUrl) : null;
  const customUrlReady =
    engineKind === "custom" && customUrl.trim().length > 0 && customUrlError === null;

  return (
    <div className="page settings-page">
      <header className="page__header">
        <div className="page__heading">
          <div className="page__eyebrow">偏好设置</div>
          <h1 className="page__title">设置</h1>
        </div>
        <div className="page__actions">
          <span className="settings-datadir t-caption t-truncate" title={dataDir}>
            {dataDir}
          </span>
        </div>
      </header>

      <div className="page__body settings-page__body scroll-y">
        {/* ---------- speech ---------- */}
        <section className="settings-group" aria-labelledby="settings-speech">
          <SectionLabel>
            <span id="settings-speech">语音</span>
          </SectionLabel>
          <div className="settings-card card">
            <div className="settings-row">
              <div className="settings-row__text">
                <span className="settings-row__label">语音引擎</span>
                <span className="settings-row__hint">
                  {ENGINE_HINTS[engineKind]}
                  {customEnginePending ? "填写下方 URL 后生效。" : null}
                </span>
              </div>
              <select
                className="select settings-row__control settings-engine"
                aria-label="语音引擎"
                value={engineKind}
                onChange={(event) => {
                  const kind = event.target.value as TtsEngineKind;
                  if (kind === "custom") {
                    const url = draft.ttsCustomUrl ?? "";
                    const hasValidUrl = url.trim().length > 0 && validateCustomUrl(url) === null;
                    if (!hasValidUrl) {
                      // Show the URL field first; persist once the template is valid.
                      pendingEngineRef.current = "custom";
                      setDraft((current) =>
                        current ? { ...current, ttsEngine: "custom" } : current,
                      );
                      return;
                    }
                  }
                  pendingEngineRef.current = null;
                  void saveNow({ ttsEngine: kind });
                }}
              >
                {ENGINE_OPTIONS.map((option) => (
                  <option key={option.value} value={option.value}>
                    {option.label}
                  </option>
                ))}
              </select>
            </div>

            <div className="settings-row">
              <div className="settings-row__text">
                <span className="settings-row__label">当前引擎</span>
                <span className="settings-row__hint">
                  {enginePending
                    ? "正在切换语音引擎…"
                    : customEnginePending
                      ? "自定义语音引擎待填写 URL"
                      : tts
                        ? tts.engine
                        : "正在检测语音引擎…"}
                </span>
              </div>
              <div className="settings-row__badges">
                {tts ? (
                  <>
                    {tts.kind ? (
                      <span className="badge" data-tone="neutral">
                        {tts.kind}
                      </span>
                    ) : null}
                    <span className="badge" data-tone={tts.online ? "accent" : "neutral"}>
                      {tts.online ? "在线" : "离线"}
                    </span>
                    <span className="badge" data-tone={tts.available ? "success" : "warning"}>
                      {tts.available ? "可用" : "不可用"}
                    </span>
                  </>
                ) : (
                  <InlineMessage tone="muted">正在检测…</InlineMessage>
                )}
              </div>
            </div>

            {fallback ? (
              <div className="settings-row settings-row--block">
                <InlineMessage tone="warning" icon="warning">
                  在线语音不可用，已回退到离线语音
                  {tts?.message ? `：${tts.message}` : "。"}
                </InlineMessage>
              </div>
            ) : null}

            {engineKind === "custom" ? (
              <div className="settings-row settings-row--stack">
                <div className="settings-row__text">
                  <span className="settings-row__label">自定义语音地址</span>
                  <span className="settings-row__hint">
                    必须包含 {"{text}"} 占位符，支持 http(s) 地址；保存时由后端再次校验。
                  </span>
                </div>
                <div className="settings-url">
                  <input
                    className="input settings-url__input"
                    type="url"
                    value={customUrl}
                    placeholder="https://example.com/tts?q={text}"
                    aria-label="自定义语音地址"
                    aria-invalid={customUrlError !== null}
                    spellCheck={false}
                    onChange={(event) => changeCustomUrl(event.target.value)}
                    onBlur={() => {
                      if (debounceRef.current !== undefined) {
                        window.clearTimeout(debounceRef.current);
                        debounceRef.current = undefined;
                      }
                      saveCustomUrl(customUrl);
                    }}
                  />
                  {customUrlError ? (
                    <InlineMessage tone="error" icon="warning">
                      {customUrlError}
                    </InlineMessage>
                  ) : customUrlReady ? (
                    <InlineMessage tone="success" icon="success">
                      地址格式正确，保存后由后端确认可用性
                    </InlineMessage>
                  ) : (
                    <InlineMessage tone="muted" icon="info">
                      未填写地址时自定义引擎无法朗读，请补充完整 URL 模板。
                    </InlineMessage>
                  )}
                </div>
              </div>
            ) : engineKind === "system" ? (
              <div className="settings-row">
                <div className="settings-row__text">
                  <span className="settings-row__label">系统音色</span>
                  <span className="settings-row__hint">
                    {systemVoices.length > 0
                      ? "使用 Windows 已安装的离线英语音色"
                      : "未检测到系统英文音色，将使用系统默认语音"}
                  </span>
                </div>
                <select
                  className="select settings-row__control settings-voice"
                  aria-label="发音人"
                  value={draft.ttsVoice ?? ""}
                  disabled={!tts}
                  onChange={(event) => void saveNow({ ttsVoice: event.target.value || null })}
                >
                  <option value="">系统默认英文语音</option>
                  {systemVoices.map((voice) => (
                    <option key={voice.id} value={voice.id} title={`${voice.id} · ${voice.language}`}>
                      {voice.name || voice.id}
                    </option>
                  ))}
                </select>
              </div>
            ) : (
              <div className="settings-row">
                <div className="settings-row__text">
                  <span className="settings-row__label">在线音色</span>
                  <span className="settings-row__hint">
                    {enginePending
                      ? "正在切换语音引擎…"
                      : onlineVoices.length > 0
                        ? `${ONLINE_ENGINE_LABEL[engineKind] ?? "在线引擎"} · 共 ${onlineVoices.length} 个英文音色`
                        : "音色列表暂不可用，将使用引擎默认英文音色"}
                  </span>
                </div>
                <select
                  className="select settings-row__control settings-voice"
                  aria-label="在线音色"
                  value={draft.ttsOnlineVoice ?? ""}
                  disabled={!tts}
                  onChange={(event) => void saveNow({ ttsOnlineVoice: event.target.value || null })}
                >
                  <option value="">引擎默认英文音色</option>
                  {onlineVoices.map((voice) => (
                    <option key={voice.id} value={voice.id} title={`${voice.id} · ${voice.language}`}>
                      {voice.name || voice.id}
                    </option>
                  ))}
                </select>
              </div>
            )}

            <div className="settings-row settings-row--stack">
              <div className="settings-row__text">
                <span className="settings-row__label">语速</span>
                <span className="settings-row__hint">约 {draft.ttsRate} 词/分</span>
              </div>
              <input
                className="slider settings-slider"
                type="range"
                min={RATE_MIN}
                max={RATE_MAX}
                step={5}
                value={draft.ttsRate}
                aria-label="语速"
                style={{ ["--slider-progress" as string]: sliderProgress(draft.ttsRate, RATE_MIN, RATE_MAX) }}
                onChange={(event) => saveDebounced({ ttsRate: Number(event.target.value) })}
              />
            </div>

            <div className="settings-row settings-row--stack">
              <div className="settings-row__text">
                <span className="settings-row__label">音量</span>
                <span className="settings-row__hint">{Math.round(draft.ttsVolume * 100)}%</span>
              </div>
              <input
                className="slider settings-slider"
                type="range"
                min={0}
                max={100}
                step={5}
                value={Math.round(draft.ttsVolume * 100)}
                aria-label="音量"
                style={{
                  ["--slider-progress" as string]: sliderProgress(draft.ttsVolume * 100, 0, 100),
                }}
                onChange={(event) => saveDebounced({ ttsVolume: Number(event.target.value) / 100 })}
              />
            </div>

            <div className="settings-row">
              <div className="settings-row__text">
                <span className="settings-row__label">出题朗读次数</span>
                <span className="settings-row__hint">每个单词自动朗读的遍数</span>
              </div>
              <select
                className="select settings-row__control"
                aria-label="出题朗读次数"
                value={String(draft.ttsRepeat)}
                onChange={(event) => void saveNow({ ttsRepeat: Number(event.target.value) })}
              >
                {[1, 2, 3, 4, 5].map((count) => (
                  <option key={count} value={count}>
                    {count} 遍
                  </option>
                ))}
              </select>
            </div>

            <div className="settings-row">
              <div className="settings-row__text">
                <span className="settings-row__label">测试发音</span>
                <span className="settings-row__hint">播放一句示例，确认音量、语速与引擎</span>
              </div>
              <button
                type="button"
                className="btn btn--secondary"
                disabled={!speechReady}
                onClick={testVoice}
              >
                <Icon name="speaker" />
                试听
              </button>
            </div>
          </div>
        </section>

        {/* ---------- practice ---------- */}
        <section className="settings-group" aria-labelledby="settings-practice">
          <SectionLabel>
            <span id="settings-practice">练习</span>
          </SectionLabel>
          <div className="settings-card card">
            <div className="settings-row">
              <div className="settings-row__text">
                <span className="settings-row__label">答对后自动下一题</span>
                <span className="settings-row__hint">延迟时间；按 Enter 可立即进入下一题</span>
              </div>
              <select
                className="select settings-row__control"
                aria-label="自动进入下一题延迟"
                value={String(draft.autoNextDelayMs)}
                onChange={(event) => void saveNow({ autoNextDelayMs: Number(event.target.value) })}
              >
                {DELAY_OPTIONS.map((option) => (
                  <option key={option.value} value={option.value}>
                    {option.label}
                  </option>
                ))}
              </select>
            </div>
            <div className="settings-row">
              <div className="settings-row__text">
                <span className="settings-row__label">显示释义</span>
                <span className="settings-row__hint">关闭后凭发音拼写，答错时才显示释义</span>
              </div>
              <Switch
                checked={draft.showMeaning}
                ariaLabel="显示释义"
                onChange={(checked) => void saveNow({ showMeaning: checked })}
              />
            </div>
          </div>
        </section>

        {/* ---------- appearance ---------- */}
        <section className="settings-group" aria-labelledby="settings-appearance">
          <SectionLabel>
            <span id="settings-appearance">外观</span>
          </SectionLabel>
          <div className="settings-card card">
            <div className="settings-row">
              <div className="settings-row__text">
                <span className="settings-row__label">主题</span>
                <span className="settings-row__hint">浅色为默认外观，可切换深色或跟随系统</span>
              </div>
              <div className="segmented" role="radiogroup" aria-label="主题">
                {THEME_OPTIONS.map((option) => (
                  <button
                    key={option.value}
                    type="button"
                    role="radio"
                    aria-checked={draft.theme === option.value}
                    className="segmented__item"
                    data-active={draft.theme === option.value}
                    onClick={() => void saveNow({ theme: option.value })}
                  >
                    {option.label}
                  </button>
                ))}
              </div>
            </div>

            <div className="settings-row">
              <div className="settings-row__text">
                <span className="settings-row__label">窗口亚克力</span>
                <span className="settings-row__hint">
                  {acrylicSupported
                    ? "使用 Windows 11 系统级模糊背景"
                    : (material?.reason ?? "当前系统不支持亚克力，将使用纯色背景")}
                </span>
              </div>
              <Switch
                checked={draft.acrylic && acrylicSupported}
                ariaLabel="窗口亚克力"
                disabled={!acrylicSupported}
                onChange={(checked) => void saveNow({ acrylic: checked })}
              />
            </div>

            <div className="settings-row">
              <div className="settings-row__text">
                <span className="settings-row__label">减少动效</span>
                <span className="settings-row__hint">关闭过渡与动画，适合远程桌面</span>
              </div>
              <Switch
                checked={draft.reduceMotion}
                ariaLabel="减少动效"
                onChange={(checked) => void saveNow({ reduceMotion: checked })}
              />
            </div>
          </div>
        </section>

        {/* ---------- data ---------- */}
        <section className="settings-group" aria-labelledby="settings-data">
          <SectionLabel>
            <span id="settings-data">数据</span>
          </SectionLabel>
          <div className="settings-card card">
            <div className="settings-row">
              <div className="settings-row__text">
                <span className="settings-row__label">数据目录</span>
                <span className="settings-row__hint settings-monospace" title={dataDir}>
                  {dataDir}
                </span>
              </div>
              <button
                type="button"
                className="btn btn--secondary"
                onClick={() => {
                  void ipc.openDataDir().catch((error: unknown) => {
                    notify("error", describeError(error));
                  });
                }}
              >
                <Icon name="folder" />
                打开目录
              </button>
            </div>
            <div className="settings-row">
              <div className="settings-row__text">
                <span className="settings-row__label">导入旧版数据</span>
                <span className="settings-row__hint">
                  从旧版 English Dictation 文件夹导入词库与统计
                </span>
              </div>
              <button
                type="button"
                className="btn btn--secondary"
                disabled={importing}
                onClick={() => void importLegacy()}
              >
                <Icon name="upload" />
                {importing ? "导入中…" : "选择文件夹"}
              </button>
            </div>
            <div className="settings-row">
              <div className="settings-row__text">
                <span className="settings-row__label">清除统计</span>
                <span className="settings-row__hint">
                  清除当前词库「{activeLibrary ?? "（未选择）"}」的练习记录
                </span>
              </div>
              <button
                type="button"
                className="btn btn--danger"
                disabled={!activeLibrary || libraries.length === 0}
                onClick={() => setResetOpen(true)}
              >
                清除统计
              </button>
            </div>
          </div>
        </section>

        {/* ---------- about ---------- */}
        <section className="settings-group" aria-labelledby="settings-about">
          <SectionLabel>
            <span id="settings-about">关于</span>
          </SectionLabel>
          <div className="settings-card card">
            <div className="settings-row">
              <div className="settings-row__text">
                <span className="settings-row__label">English Dictation</span>
                <span className="settings-row__hint">
                  离线英语听写练习 · Rust + Tauri v2 + React · MIT License
                </span>
              </div>
              <span className="badge t-num">v{version || "—"}</span>
            </div>
            <div className="settings-row">
              <div className="settings-row__text">
                <span className="settings-row__label">快捷键</span>
                <span className="settings-row__hint">
                  Ctrl+1~4 切换页面 · Enter 提交 · Ctrl+R 重听 · Ctrl+F 搜索
                </span>
              </div>
            </div>
          </div>
        </section>
      </div>

      <ConfirmDialog
        open={resetOpen}
        title={`清除「${activeLibrary ?? ""}」的统计？`}
        body="会删除该词库所有单词的练习记录，词库本身不受影响。此操作不可撤销。"
        confirmLabel="清除统计"
        danger
        onConfirm={() => void resetStats()}
        onCancel={() => setResetOpen(false)}
      />
    </div>
  );
}