// What an AI helper did to the open map, and how far back undoing it goes.

/** One thing the helper did, or is doing. */
export interface HelperStep {
  id: number;
  text: string;
  icon: string;
  detail: string;
  failed: boolean;
  /** Versions of the map around it, when it changed something. */
  before: number | null;
  after: number | null;
}

export interface HelperState {
  on: boolean;
  stopped: boolean;
  /** Such as "Claude". Empty until something happens. */
  who: string;
  working: HelperStep[];
  steps: HelperStep[];
}

/** Every version undo can reach, oldest first, and whether a helper made it. */
export type Versions = [number, boolean][];

export const NOBODY: HelperState = { on: false, stopped: false, who: "", working: [], steps: [] };

const has = (versions: Versions, number: number | null) => number !== null && versions.some((v) => v[0] === number);

/** It changed the map, but that was undone. */
export const isUndone = (step: HelperStep, versions: Versions) => step.after !== null && !has(versions, step.after);

/** The version to go back to so that this step stays and everything after it goes. */
export function keepUpTo(step: HelperStep, versions: Versions): number | null {
  const last = versions.at(-1)?.[0];
  return has(versions, step.after) && step.after !== last ? step.after : null;
}

/** The version from before the helper's first change that is still there. */
export function beforeAll(steps: HelperStep[], versions: Versions): number | null {
  const first = steps.find((s) => has(versions, s.after));
  return first && has(versions, first.before) ? first.before : null;
}

/** How many changes of the person themselves would go too. */
export function ownLost(versions: Versions, to: number): number {
  const at = versions.findIndex((v) => v[0] === to);
  return at < 0 ? 0 : versions.slice(at + 1).filter((v) => !v[1]).length;
}
