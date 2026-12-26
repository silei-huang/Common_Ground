export type DisplayMode = "auto" | "desktop" | "mobile";
const key = "cg-display-mode-v1";
export function readDisplayMode(): DisplayMode {
  try {
    const value = localStorage.getItem(key);
    return value === "desktop" || value === "mobile" ? value : "auto";
  } catch {
    return "auto";
  }
}
export function effectiveDisplayMode(
  mode: DisplayMode,
  coarse: boolean,
): "desktop" | "mobile" {
  return mode === "auto" ? (coarse ? "mobile" : "desktop") : mode;
}
export function applyDisplayMode(mode: DisplayMode): void {
  document.documentElement.dataset.displayMode = effectiveDisplayMode(
    mode,
    matchMedia("(pointer: coarse)").matches,
  );
}
export function setDisplayMode(mode: DisplayMode): void {
  try {
    localStorage.setItem(key, mode);
  } catch {}
  applyDisplayMode(mode);
  window.dispatchEvent(new Event("cg-display-mode"));
}
export function bindDisplayMode(select: HTMLSelectElement): () => void {
  const update = () => {
    select.value = readDisplayMode();
    applyDisplayMode(readDisplayMode());
  };
  const changed = () => setDisplayMode(select.value as DisplayMode);
  select.addEventListener("change", changed);
  window.addEventListener("cg-display-mode", update);
  const media = matchMedia("(pointer: coarse)");
  media.addEventListener("change", update);
  update();
  return () => {
    select.removeEventListener("change", changed);
    window.removeEventListener("cg-display-mode", update);
    media.removeEventListener("change", update);
  };
}
