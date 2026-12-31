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
  entity: "M8 15C5 11.5 3 8.8 3 6a5 5 0 0 1 10 0c0 2.8-2 5.5-5 9zM8 4.2a1.8 1.8 0 1 0 0 3.6 1.8 1.8 0 0 0 0-3.6z",
  model: "M8 1.5l5.5 3v4M8 1.5l-5.5 3v6L8 13.5M2.5 4.5L8 7.5l5.5-3M8 7.5v6M12.5 15v-5M10.5 12l2-2 2 2",
  one: "M2 3h12v10H2z",
  four: "M2 3h12v10H2zM8 3v10M2 8h12",
  share: "M8 10V1M5 4l3-3 3 3M2 8v6h12V8",
  camera: "M1.5 4.5h3l1.5-2h4l1.5 2h3v9h-13zM8 11.2a2.4 2.4 0 1 0 0-4.8 2.4 2.4 0 0 0 0 4.8z",
  eye: "M1 8s2.5-4.5 7-4.5S15 8 15 8s-2.5 4.5-7 4.5S1 8 1 8zM8 6a2 2 0 1 0 0 4 2 2 0 0 0 0-4z",
  file: "M3 1h6l4 4v10H3zM9 1v4h4",
  undo: "M6 3L2 7l4 4M2 7h8a4 4 0 0 1 0 8H7",
  redo: "M10 3l4 4-4 4M14 7H6a4 4 0 0 0 0 8h3",
  open: "M1 13V3h5l1.5 2H13v2M1 13l2.5-6H15l-2.5 6z",
  save: "M2 2h9l3 3v9H2zM5 2v4h5V2M4 14V9h8v5",
  fit: "M1 5V1h4M11 1h4v4M15 11v4h-4M5 15H1v-4M5 5h6v6H5z",
  right: "M6 3l5 5-5 5",
  corner: "M3 13V3h10M1.5 1.5h3v3h-3z",
  edge: "M2 13L14 3",
  middle: "M2 13L14 3M6.5 6.5h3v3h-3z",
  origin: "M8 1v5M8 10v5M1 8h5M10 8h5",
  magnet: "M3 2v6a5 5 0 0 0 10 0V2h-3v6a2 2 0 0 1-4 0V2zM3 5h3M10 5h3",
  point: "M4 12L12 4M1.5 11.5h3v3h-3zM11.5 1.5h3v3h-3z",
  down: "M3 6l5 5 5-5",
  close: "M3 3l10 10M13 3L3 13",
  list: "M2 4h12M2 8h12M2 12h12",
  ok: "M3 8.5l3.5 3.5L13 4.5",
  warn: "M8 2l7 12H1zM8 6v4M8 12v.5",
  play: "M4 2l9 6-9 6z",
  palette: "M10 2l4 4-6 6-4-4zM4 8c-2 1-1 4-3 5 3 1 5 0 6-2",
  room: "M1.5 5L8 1.5 14.5 5v6L8 14.5 1.5 11zM8 14.5V8M1.5 5L8 8l6.5-3",
  wall: "M1 4h14v9H1zM1 7h14M1 10h14M6 4v3M11 4v3M4 7v3M9 7v3M6 10v3M11 10v3",
  door: "M4 15V2h8v13M1 15h14M9.7 8.5v1",
  window: "M2 3h12v10H2zM8 3v10M2 8h12",
  stairs: "M1 14h14V2h-3.5v3H8v3H4.5v3H1z",
  ramp: "M1 13h14V4z",
  light: "M5.5 11a4.5 4.5 0 1 1 5 0v1.5h-5zM6.5 14.5h3",
  player: "M8 6a2.2 2.2 0 1 0 0-4.4A2.2 2.2 0 0 0 8 6zM3.5 15c0-4 1.5-6.5 4.5-6.5s4.5 2.5 4.5 6.5z",
  prop: "M3 3.5c0-2.7 10-2.7 10 0v9c0 2.7-10 2.7-10 0zM3 3.5c0 2.7 10 2.7 10 0M3 8c0 2.7 10 2.7 10 0",
  paint: "M2 2h10v4H2zM12 4h2.5v4H8v2M6.8 10h2.4v5H6.8z",
  help: "M8 15A7 7 0 1 0 8 1a7 7 0 0 0 0 14zM6 6.2c0-3 4-2.6 4-.2 0 1.5-2 1.5-2 3M8 11.5v.3",
  keys: "M1 4h14v8H1zM3.5 6.5h.1M6.5 6.5h.1M9.5 6.5h.1M12.5 6.5h.1M4.5 9.5h7",
  script: "M3 1h7l3 3v11H3zM6 7L4.5 9 6 11M10 7l1.5 2L10 11",
  spiral: "M8 1v14M8 4h5v2H8M8 6h6v2H8M8 8h5v2H8M8 10H3v2h5M8 12H4v2h4",
  arch: "M2 15V8a6 6 0 0 1 12 0v7h-3V8a3 3 0 0 0-6 0v7z",
  fence: "M1 6h14M1 11h14M3 3v11M8 3v11M13 3v11",
  drop: "M8 1v9M5 7l3 3 3-3M2 14h12",
  scatter: "M3 4h2v2H3zM10 2h2v2h-2zM7 7h2v2H7zM12 9h2v2h-2zM3 11h2v2H3zM9 12h2v2H9z",
  swap: "M2 5h10L9 2M14 11H4l3 3",
  plus: "M8 3v10M3 8h10",
  ai: "M8 1.5l1.5 4.5 5 2-5 2L8 14.5 6.5 10l-5-2 5-2z",
  stop: "M4 4h8v8H4z",
  sun: "M8 5a3 3 0 1 0 0 6 3 3 0 0 0 0-6zM8 1v2M8 13v2M1 8h2M13 8h2M3 3l1.4 1.4M11.6 11.6L13 13M13 3l-1.4 1.4M4.4 11.6L3 13",
  ball: "M8 2a6 6 0 1 0 0 12A6 6 0 0 0 8 2z",
  find: "M7 2.5a4.5 4.5 0 1 0 0 9 4.5 4.5 0 0 0 0-9zM10.5 10.5L14 14",
  cog: "M8 5.5a2.5 2.5 0 1 0 0 5 2.5 2.5 0 0 0 0-5zM6.7 1.5h2.6l.4 1.9 1.3.7 1.8-.6 1.3 2.2-1.4 1.3v2l1.4 1.3-1.3 2.2-1.8-.6-1.3.7-.4 1.9H6.7l-.4-1.9-1.3-.7-1.8.6-1.3-2.2L3.3 9V7L1.9 5.7l1.3-2.2 1.8.6 1.3-.7z",
} as const;

export type IconName = keyof typeof PATHS;

/** Scripts name their own icon, so it may not exist. */
export const iconOr = (name: string, other: IconName): IconName => (Object.hasOwn(PATHS, name) ? (name as IconName) : other);

export function Icon({ name, size = 16 }: { name: IconName; size?: number }) {
  return (
    <svg className="icon" width={size} height={size} viewBox="0 0 16 16" aria-hidden="true">
      <path d={PATHS[name]} />
    </svg>
  );
}
