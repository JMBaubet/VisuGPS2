/**
 * Édition des bornes d'un segment le long d'une trace — moteur pur.
 *
 * Un « segment » est ici une portion de trace délimitée par deux bornes : le
 * module fournit de quoi **poser** ces bornes au doigt, de quoi les **ordonner**
 * et les **mesurer**, et de quoi **découper** la trace entre elles. Il sert
 * aujourd'hui à l'édition des bornes d'un emprunt de passage multiple, et le
 * même besoin existe pour les tunnels, les montées et les anomalies d'audit —
 * d'où un module à part, sans dépendance UI : la projection à l'écran est
 * fournie par l'appelant (`map.project`), la géométrie reste celle de la trace.
 *
 * Deux **types d'attachement** :
 * - **au point** (`snapToPoint`) : la borne se cale sur un point de la trace —
 *   c'est l'attachement des passages multiples et, plus tard, des audits, où la
 *   borne est un numéro de `<trkpt>` ;
 * - **sur la trace** (`snapOnTrace`) : la borne glisse le long du tracé et
 *   s'interpole entre deux points — c'est ce que demandent les tunnels et les
 *   montées, dont les bornes sont des kilomètres.
 *
 * Le **départage des superpositions** est la raison d'être de la tolérance
 * d'accrochage : une trace qui repasse sur elle-même offre plusieurs points à
 * la même place, et une borne ne doit pas sauter d'un passage à l'autre quand on
 * la frôle. Parmi les points tenus pour superposés, on garde celui dont l'indice
 * est le plus proche de la borne d'origine (`currentIndex`), exactement comme le
 * faisait `nearestRawIndex` du prototype.
 */

/** Point de trace minimal : coordonnées et distance cumulée depuis le départ. */
export interface TraceMeasurePoint {
  lat: number
  lon: number
  /** Distance parcourue depuis le départ de la trace (m). */
  distance_m: number
}

/** Coordonnée géographique nue, sans distance cumulée. */
export interface TraceCoordinate {
  lat: number
  lon: number
}

/** Coordonnée projetée à l'écran (px), telle que la fournit `map.project`. */
export interface ScreenPoint {
  x: number
  y: number
}

/**
 * Position d'une borne sur la trace.
 *
 * `index` désigne le point d'appui ; `fraction` la part parcourue vers le point
 * suivant (`0` = sur le point). L'attachement au point ne produit que des
 * fractions nulles ; l'attachement sur la trace les utilise.
 */
export interface TracePosition {
  index: number
  fraction: number
}

/** Options d'accrochage, communes aux deux types d'attachement. */
export interface SnapOptions {
  /** Distance à l'écran (px) au-delà de laquelle la borne n'est pas accrochée. */
  maxDistancePx?: number
  /**
   * Indice de la borne d'origine — celui du point le plus proche avant le
   * déplacement. Il départage les passages superposés : à distance comparable,
   * le candidat le plus proche de cet indice l'emporte.
   */
  currentIndex?: number
  /** Écart à l'écran (px) sous lequel deux candidats sont tenus pour superposés. */
  overlapTolerancePx?: number
}

/** Rayon d'accrochage par défaut (px) : le rayon de clic des autres vues. */
const DEFAULT_MAX_DISTANCE_PX = 40
/** Écart par défaut (px) en deçà duquel deux points sont superposés. */
const DEFAULT_OVERLAP_TOLERANCE_PX = 2
/** Garde-fou de comparaison des fractions interpolées. */
const FRACTION_EPSILON = 1e-9

// ─── Positions ────────────────────────────────────────────────────────

/** Position sur un point de la trace. */
export function atPoint(index: number): TracePosition {
  return { index, fraction: 0 }
}

/** Valeur comparable d'une position : `index + fraction`. */
export function positionValue(position: TracePosition): number {
  return position.index + position.fraction
}

/** Deux positions désignent-elles le même endroit ? */
export function positionsEqual(a: TracePosition, b: TracePosition): boolean {
  return a.index === b.index && Math.abs(a.fraction - b.fraction) < FRACTION_EPSILON
}

/** Les deux positions, ordonnées le long de la trace. */
export function orderPositions(
  a: TracePosition,
  b: TracePosition,
): [TracePosition, TracePosition] {
  return positionValue(a) <= positionValue(b) ? [a, b] : [b, a]
}

/** Ramène une position dans les limites de la trace. */
export function clampPosition(
  points: readonly TraceMeasurePoint[],
  position: TracePosition,
): TracePosition {
  if (points.length === 0) return atPoint(0)
  const index = Math.max(0, Math.min(Math.round(position.index), points.length - 1))
  if (index === points.length - 1) return atPoint(index)
  return {
    index,
    fraction: Math.max(0, Math.min(position.fraction, 1 - FRACTION_EPSILON)),
  }
}

// ─── Accrochage ───────────────────────────────────────────────────────

/** Distance euclidienne à l'écran. */
function screenDistance(a: ScreenPoint, b: ScreenPoint): number {
  return Math.hypot(a.x - b.x, a.y - b.y)
}

/**
 * Point de la trace le plus proche de `target` (px), ou `null`.
 *
 * Les points projetés sont calculés une fois par l'appelant : ils ne changent
 * pas pendant un glissement, et les reprojeter à chaque mouvement coûterait
 * cher sur une trace de plusieurs dizaines de milliers de points.
 */
export function snapToPoint(
  projected: readonly ScreenPoint[],
  target: ScreenPoint,
  options: SnapOptions = {},
): number | null {
  if (projected.length === 0) return null
  const max = options.maxDistancePx ?? DEFAULT_MAX_DISTANCE_PX
  const tolerance = options.overlapTolerancePx ?? DEFAULT_OVERLAP_TOLERANCE_PX

  let nearest = -1
  let nearestDistance = Number.POSITIVE_INFINITY
  for (let index = 0; index < projected.length; index++) {
    const distance = screenDistance(projected[index], target)
    if (distance < nearestDistance) {
      nearestDistance = distance
      nearest = index
    }
  }
  if (nearest < 0 || nearestDistance > max) return null
  if (options.currentIndex === undefined) return nearest

  // Départage des superpositions : le candidat à distance comparable le plus
  // proche de l'indice d'origine l'emporte.
  const current = options.currentIndex
  const limit = nearestDistance + tolerance
  let chosen = nearest
  let chosenGap = Math.abs(nearest - current)
  for (let index = 0; index < projected.length; index++) {
    if (index === nearest) continue
    if (screenDistance(projected[index], target) > limit) continue
    const gap = Math.abs(index - current)
    if (gap < chosenGap) {
      chosen = index
      chosenGap = gap
    }
  }
  return chosen
}

/**
 * Position sur le tracé la plus proche de `target` (px), ou `null`.
 *
 * Chaque segment `[i, i+1]` est projeté orthogonalement ; la fraction obtenue est
 * bornée à `[0, 1]`, si bien que le résultat reste toujours sur la trace.
 */
export function snapOnTrace(
  projected: readonly ScreenPoint[],
  target: ScreenPoint,
  options: SnapOptions = {},
): TracePosition | null {
  if (projected.length < 2) return null
  const max = options.maxDistancePx ?? DEFAULT_MAX_DISTANCE_PX
  const tolerance = options.overlapTolerancePx ?? DEFAULT_OVERLAP_TOLERANCE_PX
  const last = projected.length - 2

  let nearest = -1
  let nearestFraction = 0
  let nearestDistance = Number.POSITIVE_INFINITY
  for (let index = 0; index <= last; index++) {
    const candidate = closestOnSegment(projected[index], projected[index + 1], target)
    if (candidate.distance < nearestDistance) {
      nearestDistance = candidate.distance
      nearest = index
      nearestFraction = candidate.fraction
    }
  }
  if (nearest < 0 || nearestDistance > max) return null
  if (options.currentIndex === undefined) {
    return { index: nearest, fraction: nearestFraction }
  }

  const current = options.currentIndex
  const limit = nearestDistance + tolerance
  let chosen = nearest
  let chosenFraction = nearestFraction
  let chosenGap = Math.abs(nearest - current)
  for (let index = 0; index <= last; index++) {
    if (index === nearest) continue
    const candidate = closestOnSegment(projected[index], projected[index + 1], target)
    if (candidate.distance > limit) continue
    const gap = Math.abs(index - current)
    if (gap < chosenGap) {
      chosen = index
      chosenFraction = candidate.fraction
      chosenGap = gap
    }
  }
  return { index: chosen, fraction: chosenFraction }
}

/** Projection orthogonale d'un point sur un segment, fraction bornée à `[0, 1]`. */
function closestOnSegment(
  from: ScreenPoint,
  to: ScreenPoint,
  target: ScreenPoint,
): { fraction: number; distance: number } {
  const dx = to.x - from.x
  const dy = to.y - from.y
  const length2 = dx * dx + dy * dy
  if (length2 === 0) {
    return { fraction: 0, distance: screenDistance(from, target) }
  }
  const raw = ((target.x - from.x) * dx + (target.y - from.y) * dy) / length2
  const fraction = Math.max(0, Math.min(1, raw))
  return {
    fraction,
    distance: screenDistance(target, {
      x: from.x + fraction * dx,
      y: from.y + fraction * dy,
    }),
  }
}

// ─── Mesure ───────────────────────────────────────────────────────────

/** Point de trace d'un indice, ou `undefined` hors limites. */
function pointAt(
  points: readonly TraceMeasurePoint[],
  index: number,
): TraceMeasurePoint | undefined {
  return index >= 0 && index < points.length ? points[index] : undefined
}

/**
 * Coordonnée d'une position, interpolée quand elle tombe entre deux points.
 *
 * Suppose la trace non vide ; une position hors limites est ramenée au point
 * le plus proche.
 */
export function positionCoordinate(
  points: readonly TraceMeasurePoint[],
  position: TracePosition,
): TraceCoordinate {
  const clamped = clampPosition(points, position)
  const from = points[clamped.index]
  const to = pointAt(points, clamped.index + 1)
  if (!to || clamped.fraction === 0) return { lat: from.lat, lon: from.lon }
  return {
    lat: from.lat + (to.lat - from.lat) * clamped.fraction,
    lon: from.lon + (to.lon - from.lon) * clamped.fraction,
  }
}

/**
 * Distance cumulée (km) d'une position.
 *
 * C'est la distance **le long de la trace**, pas la distance euclidienne entre
 * deux bornes : la même métrique que les kilomètres du fichier de description.
 */
export function positionKm(
  points: readonly TraceMeasurePoint[],
  position: TracePosition,
): number {
  if (points.length === 0) return 0
  const clamped = clampPosition(points, position)
  const from = points[clamped.index]
  const to = pointAt(points, clamped.index + 1)
  if (!to) return from.distance_m / 1000
  const distance = from.distance_m + clamped.fraction * (to.distance_m - from.distance_m)
  return distance / 1000
}

/**
 * Position correspondant à une distance cumulée (km), bornée à la trace.
 *
 * L'usage visé est celui des tunnels et des montées, dont les bornes sont des
 * kilomètres : la conversion est l'exacte réciproque de [`positionKm`].
 */
export function kmToPosition(
  points: readonly TraceMeasurePoint[],
  km: number,
): TracePosition {
  if (points.length === 0) return atPoint(0)
  const target = km * 1000
  const last = points.length - 1
  if (target <= points[0].distance_m) return atPoint(0)
  if (target >= points[last].distance_m) return atPoint(last)

  // Dernier point dont la distance cumulée ne dépasse pas la cible.
  let low = 0
  let high = last
  while (low < high) {
    const middle = Math.ceil((low + high) / 2)
    if (points[middle].distance_m <= target) low = middle
    else high = middle - 1
  }
  const from = points[low]
  const to = pointAt(points, low + 1)
  if (!to) return atPoint(low)
  const span = to.distance_m - from.distance_m
  const fraction = span > 0 ? (target - from.distance_m) / span : 0
  return { index: low, fraction }
}

/**
 * Portion de trace entre deux positions, bornes comprises.
 *
 * Les extrémités sont interpolées quand elles tombent entre deux points ; les
 * points intermédiaires sont rendus tels quels. C'est la géométrie d'un
 * brouillon de borne, et celle qu'un rendu de trait consomme.
 */
export function traceSlice(
  points: readonly TraceMeasurePoint[],
  start: TracePosition,
  end: TracePosition,
): TraceCoordinate[] {
  if (points.length === 0) return []
  const [from, to] = orderPositions(
    clampPosition(points, start),
    clampPosition(points, end),
  )

  const coordinates: TraceCoordinate[] = [positionCoordinate(points, from)]
  for (let index = from.index + 1; index < to.index; index++) {
    const point = points[index]
    coordinates.push({ lat: point.lat, lon: point.lon })
  }
  coordinates.push(positionCoordinate(points, to))
  return coordinates
}
