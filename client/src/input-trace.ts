/** Opt-in, in-memory input diagnostics. Never records payloads or credentials. */
type TraceFields = Record<string, string | number | boolean | null | undefined>;
const enabled = (() => { try { return localStorage.getItem('cg-input-trace') === '1'; } catch { return false; } })();
const entries: Array<TraceFields> = [];
const limit = 4096;
let next = 0;
export function inputTrace(event: string, fields: TraceFields = {}) {
  if (!enabled) return;
  entries[next] = {event, time: Math.round(performance.now() * 10) / 10, ...fields};
  next = (next + 1) % limit;
}
if (enabled) {
  for (const name of ['pointerdown', 'pointermove', 'pointerup', 'pointercancel', 'lostpointercapture'] as const) {
    window.addEventListener(name, (e) => {
      const target = e.target instanceof Element ? e.target : null;
      inputTrace('event.' + name, {pointer: e.pointerId, eventTime: Math.round(e.timeStamp * 10) / 10, pointerType: e.pointerType, x: Math.round(e.clientX), y: Math.round(e.clientY), target: target?.id || target?.tagName || null, captured: target?.hasPointerCapture(e.pointerId) ?? false});
    }, true);
  }
  Object.assign(window, {cgInputTrace: {
    export: () => JSON.stringify({version: 1, entries: entries.length < limit ? entries.slice() : entries.slice(next).concat(entries.slice(0, next))}, null, 2),
    clear: () => { entries.length = 0; next = 0; },
  }});
}
