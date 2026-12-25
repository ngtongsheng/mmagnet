// The drawings of the main screen, on a 24 x 24 grid.

const PATHS = {
  // Header and window
  shield: "M12 3.5l7 2.5v5.5c0 4.5-3 7.5-7 9-4-1.5-7-4.5-7-9V6z",
  settings: "M5 8h8M17 8h2M5 16h2M11 16h8M17 8a2 2 0 1 1-4 0 2 2 0 0 1 4 0M11 16a2 2 0 1 1-4 0 2 2 0 0 1 4 0",
  minimise: "M6 12h12",
  maximise: "M7 7h10v10H7z",
  close: "M7 7l10 10M17 7L7 17",
  // Dialogs
  minus: "M6 12h12",
  plus: "M12 5v14M5 12h14",
  plug: "M9 4v5M15 4v5M7 9h10v3a5 5 0 01-10 0zM12 17v3",
  // Job states
  list: "M4 7h16M4 12h16M4 17h16",
  download: "M12 4v11M7 11l5 5 5-5M5 20h14",
  search: "M17 11a6 6 0 1 1-12 0 6 6 0 0 1 12 0M15.5 15.5L20 20",
  hand: "M8 12V6.5a1.5 1.5 0 013 0V11m0-6a1.5 1.5 0 013 0v6m0-4.5a1.5 1.5 0 013 0V14a6 6 0 01-6 6c-3 0-4.2-1.5-6.5-5.5L4 12.5a1.4 1.4 0 012.3-1.5L8 13",
  "folder-check":
    "M3.5 7.5V18a1.5 1.5 0 001.5 1.5h14a1.5 1.5 0 001.5-1.5V9A1.5 1.5 0 0019 7.5h-7L10 5H5a1.5 1.5 0 00-1.5 1.5zM9 13.5l2.2 2.2 4-4",
  pause: "M9 6v12M15 6v12",
  // A passed check
  check: "M5 12.5l4.5 4.5L19 7.5",
} as const;

export type IconName = keyof typeof PATHS;

export const ICON_NAMES = Object.keys(PATHS) as IconName[];

interface IconProps {
  name: IconName;
  size: number;
}

export function Icon({ name, size }: IconProps) {
  return (
    <svg
      width={size}
      height={size}
      viewBox="0 0 24 24"
      fill="none"
      stroke="currentColor"
      // The small marks of a check are drawn heavier than the rest.
      strokeWidth={size <= 14 ? 2.6 : 1.8}
      strokeLinecap="round"
      strokeLinejoin="round"
      aria-hidden="true"
    >
      <path d={PATHS[name]} />
    </svg>
  );
}
