import defaults from "./projection.json" with { type: "json" };
// Pure planar homography. Coordinates are CSS/canvas-independent numeric values.
export type Point = { x: number; y: number };
export type Ellipse = {
  x: number;
  y: number;
  a: number;
  b: number;
  rotation: number;
};
export type Calibration = {
  horizontal: number;
  vertical: number;
  perspective: number;
  centerX: number;
};
export type Projection = {
  scale: number;
  offsetX: number;
  offsetY: number;
  worldWidth: number;
  worldHeight: number;
  calibration: Calibration;
};
export const CALIBRATION: Calibration = Object.freeze(defaults);
export function validateCalibration(c: Calibration): Calibration {
  if (
    !c ||
    ![c.horizontal, c.vertical, c.perspective, c.centerX].every(
      Number.isFinite,
    ) ||
    c.horizontal <= 0 ||
    c.vertical <= 0 ||
    c.perspective < 0
  )
    throw new RangeError("invalid calibration");
  return c;
}
const { horizontal: a, vertical: b, perspective: k, centerX: cx } = CALIBRATION;
// Matrices share the same coefficients. The inverse is scaled homogeneously by b.
export const H = Object.freeze([a, -k / 2, 0.5 - cx * a, 0, b, 0, 0, -k, 1]);
export const INVERSE_H = Object.freeze([
  b / a,
  cx * k,
  cx * b - b / (2 * a),
  0,
  1,
  0,
  0,
  k,
  b,
]);
function finite(...values: number[]) {
  if (!values.every(Number.isFinite))
    throw new RangeError("non-finite projection input");
}
export function projectPoint(
  x: number,
  y: number,
  c: Calibration = CALIBRATION,
): Point {
  const {
    horizontal: a,
    vertical: b,
    perspective: k,
    centerX: cx,
  } = validateCalibration(c);
  finite(x, y);
  const q = 1 - k * y;
  if (q <= 1e-12)
    throw new RangeError("point outside finite projection domain");
  return { x: 0.5 + (a * (x - cx)) / q, y: (b * y) / q };
}
export function unprojectPoint(
  u: number,
  v: number,
  c: Calibration = CALIBRATION,
): Point {
  const {
    horizontal: a,
    vertical: b,
    perspective: k,
    centerX: cx,
  } = validateCalibration(c);
  finite(u, v);
  const d = b + k * v;
  if (d <= 1e-12) throw new RangeError("point outside finite inverse domain");
  const y = v / d;
  return { x: cx + ((u - 0.5) * (1 - k * y)) / a, y };
}
/** Analytic conic projection using inverse-H coefficients; never samples the circle. */
export function projectCircle(
  x: number,
  y: number,
  r: number,
  c: Calibration = CALIBRATION,
): Ellipse {
  const {
    horizontal: a,
    vertical: b,
    perspective: k,
    centerX: cx,
  } = validateCalibration(c);
  finite(x, y, r);
  if (r < 0) throw new RangeError("negative radius");
  if (1 - k * y <= k * r + 1e-12)
    throw new RangeError("circle intersects projection horizon");
  if (r === 0) {
    const p = projectPoint(x, y, c);
    return { x: p.x, y: p.y, a: 0, b: 0, rotation: 0 };
  }
  // Substitute inverse homography into (X-x)^2+(Y-y)^2=r^2 and collect Q.
  const eu = b / a,
    ev = (cx - x) * k,
    ec = (cx - x) * b - b / (2 * a),
    fv = 1 - y * k,
    fc = -y * b;
  const A = eu * eu,
    B = eu * ev,
    D = ev * ev + fv * fv - r * r * k * k;
  const l = eu * ec,
    m = ev * ec + fv * fc - r * r * k * b;
  const det = A * D - B * B;
  if (!(det > 0) && Number.isFinite(det))
    throw new RangeError("degenerate conic");
  const px = (B * m - D * l) / det,
    py = (B * l - A * m) / det;
  // -det(Q)/det(A) is algebraically equal to p^T A p-c, but stable for small radii.
  const size = (r * r * (eu * b) * (eu * b)) / det;
  const gap = Math.hypot(A - D, 2 * B),
    max = (A + D + gap) / 2,
    min = det / max;
  if (
    ![px, py, size, max, min].every(Number.isFinite) ||
    size <= 0 ||
    min <= 0 ||
    max <= 0
  )
    throw new RangeError("invalid projected ellipse");
  const major = Math.sqrt(size / min),
    minor = Math.sqrt(size / max);
  let rotation =
    gap <= 1e-14 * Math.max(A, D)
      ? 0
      : 0.5 * Math.atan2(2 * B, A - D) + Math.PI / 2;
  rotation =
    ((((rotation + Math.PI / 2) % Math.PI) + Math.PI) % Math.PI) - Math.PI / 2;
  return { x: px, y: py, a: major, b: minor, rotation };
}
export function makeProjection(
  worldWidth: number,
  worldHeight: number,
  displayWidth: number,
  displayHeight: number,
  calibration: Calibration = CALIBRATION,
): Projection {
  finite(worldWidth, worldHeight, displayWidth, displayHeight);
  if (Math.min(worldWidth, worldHeight, displayWidth, displayHeight) <= 0)
    throw new RangeError("dimensions must be positive");
  const corners = [
    projectPoint(0, 0, calibration),
    projectPoint(worldWidth, 0, calibration),
    projectPoint(0, worldHeight, calibration),
    projectPoint(worldWidth, worldHeight, calibration),
  ];
  const left = Math.min(...corners.map((p) => p.x)),
    right = Math.max(...corners.map((p) => p.x));
  const top = Math.min(...corners.map((p) => p.y)),
    bottom = Math.max(...corners.map((p) => p.y));
  const scale = Math.min(
    displayWidth / (right - left),
    displayHeight / (bottom - top),
  );
  return {
    scale,
    offsetX: (displayWidth - scale * (right - left)) / 2 - scale * left,
    offsetY: (displayHeight - scale * (bottom - top)) / 2 - scale * top,
    worldWidth,
    worldHeight,
    calibration,
  };
}
export function makePaddedProjection(
  worldWidth: number,
  worldHeight: number,
  width: number,
  height: number,
  padding = 24,
  calibration: Calibration = CALIBRATION,
): Projection {
  finite(width, height, padding);
  if (width <= 0 || height <= 0 || padding < 0)
    throw new RangeError("invalid viewport");
  const margin = Math.min(padding, width / 8, height / 8);
  const p = makeProjection(
    worldWidth,
    worldHeight,
    width - 2 * margin,
    height - 2 * margin,
    calibration,
  );
  return { ...p, offsetX: p.offsetX + margin, offsetY: p.offsetY + margin };
}
export function toScreen(point: Point, p: Projection): Point {
  const uv = projectPoint(point.x, point.y, p.calibration);
  return { x: p.offsetX + p.scale * uv.x, y: p.offsetY + p.scale * uv.y };
}
export function toLogic(point: Point, p: Projection): Point {
  return unprojectPoint(
    (point.x - p.offsetX) / p.scale,
    (point.y - p.offsetY) / p.scale,
    p.calibration,
  );
}
/** Clip in screen space before inverse projection: vertical first, then the
 * horizontal span of the field trapezoid at that screen height. */
export function clipScreenToBattlefield(point: Point, p: Projection): Point {
  const a = toScreen({ x: 0, y: 0 }, p),
    b = toScreen({ x: p.worldWidth, y: 0 }, p),
    c = toScreen({ x: 0, y: p.worldHeight }, p),
    d = toScreen({ x: p.worldWidth, y: p.worldHeight }, p);
  const y = Math.max(Math.min(a.y, c.y), Math.min(Math.max(a.y, c.y), point.y));
  const t = (y - a.y) / (c.y - a.y),
    left = a.x + (c.x - a.x) * t,
    right = b.x + (d.x - b.x) * t;
  return {
    x: Math.max(
      Math.min(left, right),
      Math.min(Math.max(left, right), point.x),
    ),
    y,
  };
}
export function toScreenEllipse(ellipse: Ellipse, p: Projection): Ellipse {
  return {
    x: p.offsetX + p.scale * ellipse.x,
    y: p.offsetY + p.scale * ellipse.y,
    a: p.scale * ellipse.a,
    b: p.scale * ellipse.b,
    rotation: ellipse.rotation,
  };
}
/** Full width is expressed in world units. */
export function pathCorners(start: Point, end: Point, width: number): Point[] {
  finite(start.x, start.y, end.x, end.y, width);
  if (width < 0) throw new RangeError("negative path width");
  const dx = end.x - start.x,
    dy = end.y - start.y,
    length = Math.hypot(dx, dy);
  if (length === 0) return [];
  const nx = ((-dy / length) * width) / 2,
    ny = ((dx / length) * width) / 2;
  return [
    { x: start.x + nx, y: start.y + ny },
    { x: end.x + nx, y: end.y + ny },
    { x: end.x - nx, y: end.y - ny },
    { x: start.x - nx, y: start.y - ny },
  ];
}
/** Intersect a forward logical strip with the rectangular battlefield. */
export function clippedForwardStrip(
  source: Point,
  target: Point,
  width: number,
  worldWidth: number,
  worldHeight: number,
  maxLength?: number,
): Point[] {
  finite(
    source.x,
    source.y,
    target.x,
    target.y,
    width,
    worldWidth,
    worldHeight,
  );
  const dx = target.x - source.x,
    dy = target.y - source.y,
    len = Math.hypot(dx, dy);
  if (len === 0 || width <= 0 || worldWidth <= 0 || worldHeight <= 0) return [];
  if (
    maxLength !== undefined &&
    (!Number.isFinite(maxLength) || maxLength <= 0)
  )
    return [];
  const reach =
    maxLength ??
    Math.hypot(worldWidth, worldHeight) * 3 +
      Math.hypot(source.x, source.y) +
      width;
  let poly = pathCorners(
    source,
    { x: source.x + (dx / len) * reach, y: source.y + (dy / len) * reach },
    width,
  );
  for (const [axis, bound, greater] of [
    ["x", 0, true],
    ["x", worldWidth, false],
    ["y", 0, true],
    ["y", worldHeight, false],
  ] as const) {
    const out: Point[] = [];
    for (let i = 0; i < poly.length; i++) {
      const a = poly[i],
        b = poly[(i + 1) % poly.length],
        inside = (v: Point) => (greater ? v[axis] >= bound : v[axis] <= bound);
      const ia = inside(a),
        ib = inside(b);
      if (ia) out.push(a);
      if (ia !== ib) {
        const t = (bound - a[axis]) / (b[axis] - a[axis]);
        out.push({ x: a.x + (b.x - a.x) * t, y: a.y + (b.y - a.y) * t });
      }
    }
    poly = out;
    if (!poly.length) break;
  }
  return poly;
}

/** Nearest logical target inside an optional circular cast range. */
export function constrainCast(
  origin: Point,
  target: Point,
  radius: number,
  width: number,
  height: number,
): Point {
  finite(origin.x, origin.y, target.x, target.y, radius, width, height);
  if (radius < 0 || width <= 0 || height <= 0)
    throw new RangeError("invalid cast range");
  const dx = target.x - origin.x,
    dy = target.y - origin.y,
    dist = Math.hypot(dx, dy);
  let x = target.x,
    y = target.y;
  if (dist > radius) {
    const scale = Math.max(Math.abs(dx), Math.abs(dy));
    const nx = dx / scale,
      ny = dy / scale,
      norm = Math.hypot(nx, ny);
    x = origin.x + (nx / norm) * radius;
    y = origin.y + (ny / norm) * radius;
  }
  return {
    x: Math.max(0, Math.min(width, x)),
    y: Math.max(0, Math.min(height, y)),
  };
}

/** Clamp to cast radius and the caster's current half, in world coordinates. */
export function constrainHalfCast(
  origin: Point,
  target: Point,
  radius: number,
  width: number,
  height: number,
): Point {
  const point = constrainCast(origin, target, radius, width, height),
    middle = width / 2;
  return {
    ...point,
    x:
      origin.x <= middle
        ? Math.min(point.x, middle)
        : Math.max(point.x, middle),
  };
}
