/** Private authoritative card-event notices; repeated snapshots are idempotent. */
export class CardNotices {
  private last = 0;
  private active: { text: string; until: number }[] = [];
  accept(events: [number, string, number][], tick: number, now: number) {
    for (const [id, text, eventTick] of events) {
      if (id <= this.last) continue;
      this.last = id;
      if (eventTick <= tick && tick - eventTick <= 180)
        this.active.push({ text, until: now + 3000 });
    }
    this.active = this.active.slice(-4);
  }
  visible(now: number): string[] {
    this.active = this.active.filter((n) => n.until > now);
    return this.active.map((n) => n.text);
  }
  clear() {
    this.active = [];
  }
}
