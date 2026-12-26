// Mirrors the server's integer per-level growth for the three formula-based effects.
export function detailLevelValues(kind, parameters, level, declared) {
  if (declared && typeof declared === "object") return declared;
  const keys =
    kind === "biting_cat"
      ? ["base_damage12", "base_damage3"]
      : ["disarming", "circling_birds"].includes(kind)
        ? ["base_damage"]
        : [];
  if (!keys.length) return null;
  const { base_level, growth_numerator, growth_denominator } = parameters;
  if (
    ![base_level, growth_numerator, growth_denominator, level].every(
      Number.isSafeInteger,
    ) ||
    base_level < 1 ||
    level < base_level ||
    level > 18 ||
    growth_numerator < 1 ||
    growth_denominator < 1
  )
    return null;
  const out = {};
  for (const key of keys) {
    let value = parameters[key];
    if (!Number.isSafeInteger(value) || value < 0) return null;
    for (let i = base_level; i < level; i++) {
      const next =
        value * growth_numerator + Math.floor(growth_denominator / 2);
      if (!Number.isSafeInteger(next)) return null;
      value = Math.floor(next / growth_denominator);
    }
    out[
      key === "base_damage"
        ? "damage"
        : key === "base_damage12"
          ? "damage12"
          : "damage3"
    ] = value;
  }
  return out;
}
