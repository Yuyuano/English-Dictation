/** Small reusable Fluent-style primitives shared by pages. */
import type { ReactNode } from "react";

import { Icon, type IconName } from "./Icon";

export function EmptyState({
  icon,
  title,
  description,
  actions,
}: {
  icon: IconName;
  title: string;
  description?: ReactNode;
  actions?: ReactNode;
}) {
  return (
    <div className="empty">
      <span className="empty__icon">
        <Icon name={icon} size={32} />
      </span>
      <div className="empty__title">{title}</div>
      {description ? <div className="empty__desc">{description}</div> : null}
      {actions ? <div className="empty__actions">{actions}</div> : null}
    </div>
  );
}

export function ProgressBar({
  value,
  thin = false,
  tone,
  ariaLabel,
}: {
  /** 0..1 */
  value: number;
  thin?: boolean;
  tone?: "success" | "warning" | "danger";
  ariaLabel?: string;
}) {
  const percent = Math.max(0, Math.min(1, value)) * 100;
  return (
    <div
      className={`progress${thin ? " progress--thin" : ""}`}
      role="progressbar"
      aria-valuemin={0}
      aria-valuemax={100}
      aria-valuenow={Math.round(percent)}
      aria-label={ariaLabel}
    >
      <div className="progress__fill" data-tone={tone} style={{ width: `${percent}%` }} />
    </div>
  );
}

export function Switch({
  checked,
  onChange,
  ariaLabel,
  disabled = false,
}: {
  checked: boolean;
  onChange: (checked: boolean) => void;
  ariaLabel: string;
  disabled?: boolean;
}) {
  return (
    <label className="switch">
      <input
        type="checkbox"
        checked={checked}
        aria-label={ariaLabel}
        disabled={disabled}
        onChange={(event) => onChange(event.currentTarget.checked)}
      />
      <span className="switch__track" aria-hidden="true" />
      <span className="switch__thumb" aria-hidden="true" />
    </label>
  );
}

export function Kbd({ keys }: { keys: string[] }) {
  return (
    <span className="kbd-group" aria-hidden="true">
      {keys.map((key) => (
        <kbd className="kbd" key={key}>
          {key}
        </kbd>
      ))}
    </span>
  );
}

export function InlineMessage({
  tone,
  icon,
  children,
}: {
  tone: "success" | "warning" | "error" | "info" | "muted";
  icon?: IconName;
  children: ReactNode;
}) {
  return (
    <div className="inline-message" data-tone={tone} role={tone === "error" ? "alert" : "status"}>
      {icon ? <Icon name={icon} /> : null}
      <span>{children}</span>
    </div>
  );
}

export function SectionLabel({ children }: { children: ReactNode }) {
  return <div className="section-label">{children}</div>;
}
