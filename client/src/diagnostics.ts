// Aggregate timings locally; update the UI only once every two seconds.
class Timing {
  private previous: number | null = null;
  private count = 0;
  private intervals = 0;
  private total = 0;
  private maximum = 0;
  private minimum = Infinity;

  record(now: number): void {
    if (this.previous !== null) {
      const interval = now - this.previous;
      this.total += interval;
      this.maximum = Math.max(this.maximum, interval);
      this.minimum = Math.min(this.minimum, interval);
      this.intervals++;
    }
    this.previous = now;
    this.count++;
  }

  report(elapsed: number): string {
    const result =
      this.count === 0
        ? "无数据"
        : `${((this.count * 1000) / elapsed).toFixed(1)} Hz；间隔最小/平均/最大 ${this.intervals ? this.minimum.toFixed(1) : "—"}/${this.intervals ? (this.total / this.intervals).toFixed(1) : "—"}/${this.intervals ? this.maximum.toFixed(1) : "—"} ms`;
    this.count = 0;
    this.intervals = 0;
    this.total = 0;
    this.maximum = 0;
    this.minimum = Infinity;
    return result;
  }
}

export function diagnostics(element: HTMLElement) {
  const snapshots = new Timing();
  const frames = new Timing();
  let lastReport = performance.now();
  let cardInfo = "";
  let receiveDepth = 0,
    receivePeak = 0,
    receiveWaitMax = 0,
    receiveProcessMax = 0;
  let visualInfo = "";
  let inputInfo = "";
  let targetRate = 60,
    previousTick: number | null = null,
    tickDelta: number | null = null,
    bytes = 0,
    lastSnapshotAt: number | null = null;
  let visualState: {
    received: number;
    rendered: number;
    latestId: number | null;
    renderedId: number | null;
    pending: number;
    delayMs: number | null;
  } | null = null;
  const timer = setInterval(() => {
    const now = performance.now();
    const elapsed = now - lastReport;
    lastReport = now;
    if (visualState) {
      const s = visualState;
      visualInfo = ` | 视觉 收到/绘制 ${s.received}/${s.rendered} 待绘制 ${s.pending} 最近接收/绘制ID ${s.latestId ?? "—"}/${s.renderedId ?? "—"} 首帧延迟 ${s.delayMs === null ? "—" : s.delayMs.toFixed(0) + " ms"}`;
    }
    element.textContent = `目标 ${targetRate} Hz | 快照 ${snapshots.report(elapsed)} Tick间隔 ${tickDelta ?? "—"} 距上次 ${lastSnapshotAt === null ? "—" : (now - lastSnapshotAt).toFixed(0) + " ms"} 流量 ${((bytes * 1000) / elapsed / 1024).toFixed(1)} KiB/s | 绘制 ${frames.report(elapsed)} | 接收队列 当前/峰值 ${receiveDepth}/${receivePeak} 等待/处理最大 ${receiveWaitMax.toFixed(1)}/${receiveProcessMax.toFixed(1)} ms${cardInfo}${visualInfo}${inputInfo}`;
    receivePeak = receiveDepth;
    receiveWaitMax = 0;
    receiveProcessMax = 0;
    bytes = 0;
  }, 2000);
  return {
    dispose: () => clearInterval(timer),
    queued: () => {
      receiveDepth++;
      receivePeak = Math.max(receivePeak, receiveDepth);
      return performance.now();
    },
    processing: (queuedAt: number) => {
      const now = performance.now();
      receiveWaitMax = Math.max(receiveWaitMax, now - queuedAt);
      return now;
    },
    processed: (startedAt: number) => {
      receiveDepth = Math.max(0, receiveDepth - 1);
      receiveProcessMax = Math.max(
        receiveProcessMax,
        performance.now() - startedAt,
      );
    },
    input: (message: string) => {
      inputInfo = ` | 拖卡 ${message}`;
    },
    visual: (s: NonNullable<typeof visualState>) => {
      visualState = s;
    },
    targetRate: (rate: number) => {
      targetRate = rate;
    },
    snapshot: (tick: number, size: number) => {
      lastSnapshotAt = performance.now();
      snapshots.record(lastSnapshotAt);
      if (previousTick !== null) tickDelta = tick - previousTick;
      previousTick = tick;
      bytes += size;
    },
    frame: () => frames.record(performance.now()),
    cards: (
      cards: { kind: string; level: number; effect_level?: number | null }[],
    ) => {
      cardInfo = cards.length
        ? " | 卡牌等级 " +
          cards
            .map(
              (c) =>
                `${c.kind} Lv${c.level}${c.effect_level == null ? "" : ` → Lv${c.effect_level}`}`,
            )
            .join("、")
        : "";
    },
  };
}
