/** Toast stack (top-right, glass surface, auto-dismiss handled by the store). */
import { useAppStore } from "../store/app";
import { Icon, type IconName } from "./Icon";

const ICON_MAP: Record<string, IconName> = {
  success: "success",
  info: "info",
  warning: "warning",
  error: "error",
};

export function ToastHost() {
  const toasts = useAppStore((state) => state.toasts);
  const dismiss = useAppStore((state) => state.dismissToast);

  if (toasts.length === 0) return null;
  return (
    <div className="toast-stack" aria-live="polite">
      {toasts.map((toast) => (
        <div
          key={toast.id}
          className="toast"
          role={toast.kind === "error" ? "alert" : "status"}
          data-tone={toast.kind}
        >
          <span className="toast__icon" data-tone={toast.kind}>
            <Icon name={ICON_MAP[toast.kind] ?? "info"} />
          </span>
          <div className="toast__text">{toast.message}</div>
          <button
            type="button"
            className="toast__close"
            aria-label="关闭通知"
            onClick={() => dismiss(toast.id)}
          >
            <Icon name="dismiss" size={14} />
          </button>
        </div>
      ))}
    </div>
  );
}
