/** An already-active stage on the first snapshot is historical, not a new event. */
export class StageNotice {
  private seen = false;
  private initialized = false;
  private previous = false;
  accept(active: boolean): boolean {
    const trigger = this.initialized && !this.seen && !this.previous && active;
    if (active) this.seen = true;
    this.initialized = true;
    this.previous = active;
    return trigger;
  }
}

/** Position a notice below the timer baseline at every viewport scale. */
export function noticeY(
  viewHeight: number,
  configuredY: number,
  timerY: number,
  scale: number,
): number {
  return Math.max(viewHeight * configuredY, timerY + Math.max(24, 22 * scale));
}
