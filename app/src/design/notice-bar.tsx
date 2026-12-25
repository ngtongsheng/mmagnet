// A bar across the window that says something holds everything up, with the one thing to do about it.

import { Button, type IconSlot } from "@ngtongsheng/design-system";
import { drawn } from "./icon.tsx";
import "./base.css";
import "./job-tone.css";
import "./notice-bar.css";

interface NoticeBarProps {
  icon: IconSlot;
  /** What is wrong, in bold. */
  title: string;
  text: string;
  /** The action's button. */
  label: string;
  onClick: () => void;
  disabled?: boolean;
}

export function NoticeBar({ icon, title, text, label, onClick, disabled }: NoticeBarProps) {
  return (
    <div className="ui-notice-bar ui-tone-held">
      {drawn(icon)}
      <strong className="ui-notice-bar-title">{title}</strong>
      <span className="ui-notice-bar-text">{text}</span>
      <Button label={label} size="small" onClick={onClick} disabled={disabled} />
    </div>
  );
}
