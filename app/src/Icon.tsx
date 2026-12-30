const PATHS = {
  select: "M4 2l9 6-4 1-2 4z",
  measure: "M1 11L11 1l4 4L5 15zM4 8l2 2M7 5l2 2",
  move: "M8 1v14M1 8h14M8 1L6 3M8 1l2 2M8 15l-2-2M8 15l2-2M1 8l2-2M1 8l2 2M15 8l-2-2M15 8l-2 2",
  rotate: "M13 8a5 5 0 1 1-2-4M11 1v3H8",
  scale: "M2 14V9M2 14h5M2 14L13 3M9 3h4v4",
  box: "M8 1.5l6 3v7l-6 3-6-3v-7zM2 4.5l6 3 6-3M8 7.5v7",
  extrude: "M3 9h10v5H3zM8 7V1M6 3l2-2 2 2",
  bevel: "M2 14V7l5-5h7",
  loop: "M2 3h12v10H2zM8 1v14",
  cut: "M2 14L13 3l1 3-7 7",
  terrain: "M1 13l4-7 3 4 2-3 5 6z",
  entity: "M8 1l2 5 5 2-5 2-2 5-2-5-5-2 5-2z",
  one: "M2 3h12v10H2z",
  four: "M2 3h12v10H2zM8 3v10M2 8h12",
  file: "M3 1h6l4 4v10H3zM9 1v4h4",
  undo: "M6 3L2 7l4 4M2 7h8a4 4 0 0 1 0 8H7",
  redo: "M10 3l4 4-4 4M14 7H6a4 4 0 0 0 0 8h3",
  open: "M1 13V3h5l1.5 2H13v2M1 13l2.5-6H15l-2.5 6z",
  save: "M2 2h9l3 3v9H2zM5 2v4h5V2M4 14V9h8v5",
  fit: "M1 5V1h4M11 1h4v4M15 11v4h-4M5 15H1v-4M5 5h6v6H5z",
  right: "M6 3l5 5-5 5",
  down: "M3 6l5 5 5-5",
  close: "M3 3l10 10M13 3L3 13",
  list: "M2 4h12M2 8h12M2 12h12",
  ok: "M3 8.5l3.5 3.5L13 4.5",
  warn: "M8 2l7 12H1zM8 6v4M8 12v.5",
  play: "M4 2l9 6-9 6z",
  palette: "M10 2l4 4-6 6-4-4zM4 8c-2 1-1 4-3 5 3 1 5 0 6-2",
} as const;

export type IconName = keyof typeof PATHS;

export function Icon({ name, size = 16 }: { name: IconName; size?: number }) {
  return (
    <svg className="icon" width={size} height={size} viewBox="0 0 16 16" aria-hidden="true">
      <path d={PATHS[name]} />
    </svg>
  );
}
