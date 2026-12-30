import type { MapData } from "./map";

/** Shows what the map says about one thing. Changing values comes with the building tools. */
export function Properties({ map, item: index }: { map: MapData; item: number }) {
  const item = map.items[index];
  const parts = map.items.filter((i) => i.parent === index);
  const size = item.high.map((h, i) => Math.round((h - item.low[i]) * 100) / 100);
  const brush = item.kind === "brush";
  const materials = brush ? item.materials : [...new Set(parts.flatMap((p) => p.materials))];
  const broken = item.broken || parts.some((p) => p.broken);
  return (
    <div className="props">
      <h2>{brush ? "Brush" : item.label}</h2>
      {broken && <p className="warn">This brush is not a closed shape, so the compiler may drop it.</p>}
      {item.hidden && <p className="muted">Hidden in the map file, so the views leave it out.</p>}
      <dl>
        {brush && <Value name="id" value={item.id} />}
        {(brush || parts.length > 0) && <Value name="size" value={size.join(" × ")} />}
        {brush && <Value name="sides" value={String(item.sides)} />}
        {parts.length > 0 && <Value name="brushes" value={String(parts.length)} />}
        {item.values.map(([k, v], i) => (
          <Value key={i} name={k} value={v} />
        ))}
      </dl>
      {materials.length > 0 && <h3>Materials</h3>}
      {materials.map((m) => (
        <p key={m} className="path">
          {map.materials[m]}
        </p>
      ))}
      {item.outputs.length > 0 && <h3>Outputs</h3>}
      <dl>
        {item.outputs.map(([k, v], i) => (
          // Newer maps separate the parts with an invisible character.
          <Value key={i} name={k} value={v.split(/[,\x1b]/).filter(Boolean).join(", ")} />
        ))}
      </dl>
    </div>
  );
}

function Value({ name, value }: { name: string; value: string }) {
  return (
    <>
      <dt title={name}>{name}</dt>
      <dd>{value || "\u00a0"}</dd>
    </>
  );
}
