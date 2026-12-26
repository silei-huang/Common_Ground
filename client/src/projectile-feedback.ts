import type { Snapshot } from "./model";
type Shot = Snapshot["projectiles"][number];
/** Retain short-lived visuals briefly without replaying stale projectiles after a pause. */
export class ProjectileFeedback {
  private pending = new Map<number, { shot: Shot; at: number }>();
  private rendered = new Set<number>();
  observe(shots: Shot[], now = performance.now()) {
    for (const shot of shots) {
      if (this.rendered.has(shot.id)) continue;
      this.pending.set(shot.id, { shot, at: now });
    }
    while (this.pending.size > 256)
      this.pending.delete(this.pending.keys().next().value!);
  }
  take(current: Shot[], now = performance.now()): Shot[] {
    const present = new Set(current.map((s) => s.id));
    const result = current.slice();
    for (const [id, item] of this.pending)
      if (!present.has(id) && now - item.at < 250) result.push(item.shot);
    for (const shot of result) {
      this.rendered.add(shot.id);
      this.pending.delete(shot.id);
    }
    for (const [id, item] of this.pending)
      if (now - item.at >= 250) this.pending.delete(id);
    while (this.rendered.size > 8192)
      this.rendered.delete(this.rendered.values().next().value!);
    return result;
  }
  clearPending() {
    this.pending.clear();
  }
}
