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
  list: "M2 4h12M2 8h12M2 12h12",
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
