/** Compact navigation sidebar: primary navigation + engine/data status. */
import { useAppStore } from "../store/app";
import { Icon, type IconName } from "./Icon";

interface NavItem {
  view: "library" | "dictation" | "stats" | "settings";
  label: string;
  icon: IconName;
  shortcut: string;
}

const NAV_ITEMS: NavItem[] = [
  { view: "library", label: "词库", icon: "library", shortcut: "Ctrl+1" },
  { view: "dictation", label: "听写", icon: "headphones", shortcut: "Ctrl+2" },
  { view: "stats", label: "统计", icon: "chart", shortcut: "Ctrl+3" },
  { view: "settings", label: "设置", icon: "settings", shortcut: "Ctrl+4" },
];

function ttsLabel(state: string): string {
  switch (state) {
    case "ready":
      return "语音已就绪";
    case "speaking":
      return "正在朗读…";
    case "starting":
      return "语音准备中…";
    case "error":
      return "语音不可用";
    default:
      return "语音空闲";
  }
}

export function Sidebar() {
  const view = useAppStore((state) => state.view);
  const setView = useAppStore((state) => state.setView);
  const ttsState = useAppStore((state) => state.ttsState);
  const version = useAppStore((state) => state.version);
  const libraries = useAppStore((state) => state.libraries);
  const material = useAppStore((state) => state.material);

  return (
    <aside className="sidebar">
      <div className="sidebar__section">工作台</div>
      <nav className="sidebar__nav" aria-label="主导航">
        {NAV_ITEMS.map((item) => {
          const active = view === item.view;
          return (
            <button
              key={item.view}
              type="button"
              className="nav-item"
              aria-current={active ? "page" : undefined}
              title={`${item.label} (${item.shortcut})`}
              onClick={() => setView(item.view)}
            >
              <Icon name={item.icon} className="nav-item__icon" />
              <span className="nav-item__label">{item.label}</span>
              {item.view === "library" && libraries.length > 0 ? (
                <span className="nav-item__meta">{libraries.length}</span>
              ) : null}
            </button>
          );
        })}
      </nav>

      <div className="sidebar__spacer" />

      <div className="sidebar__footer">
        <div className="sidebar__status">
          <span className="tts-dot" data-state={ttsState} aria-hidden="true" />
          <span>{ttsLabel(ttsState)}</span>
        </div>
        {material && material.supported === false ? (
          <div className="sidebar__status" title={material.reason ?? undefined}>
            <Icon name="warning" size={12} />
            <span>亚克力不可用</span>
          </div>
        ) : null}
        <div className="sidebar__status">
          <span className="t-num">v{version || "…"}</span>
          <span aria-hidden="true">·</span>
          <span className="t-num">{libraries.length} 个词库</span>
        </div>
      </div>
    </aside>
  );
}