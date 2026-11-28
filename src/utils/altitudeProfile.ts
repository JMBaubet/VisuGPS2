// Profil d'altitude des cartes secondaires (Multiride, Audit).
//
// Deux sources, une même forme `{ d, ele }` : le profil **lissé** de l'analyse
// altimétrique (Multiride, atteignable seulement après un audit validé) et le
// profil **brut** de la trace de travail (Audit). Le rendu est confié à
// `ProfileSparkline`, qui ne connaît que cette forme.

import { haversineMeters } from './geo'

/** Un point de profil : distance cumulée (m) et altitude (m). */
export interface ProfilePoint {
  d: number
  ele: number
}

/** Une plage à surligner sur le profil, dans une couleur donnée. */
export interface ProfileRange {
  startM: number
  endM: number
  color: string
  /** Plage principale (cœur d'une boucle) : bande plus soutenue. */
  strong?: boolean
}

/** Bornes d'altitude d'un profil, ou `null` s'il est vide. */
export function altitudeBounds(
  profile: ProfilePoint[],
): { min: number; max: number } | null {
  if (profile.length === 0) return null
  let min = Infinity
  let max = -Infinity
  for (const point of profile) {
    if (point.ele < min) min = point.ele
    if (point.ele > max) max = point.ele
  }
  return { min, max }
}

/**
 * Profil depuis des points de trace qui portent déjà leur distance cumulée
 * (`TracePoint.distance_m`) et leur altitude (`alt`). Une altitude absente
 * reprend la dernière altitude connue ; un point sans altitude connue est
 * ignoré — la position en distance reste celle de la trace.
 */
export function fromTracePoints(
  points: { alt: number | null; distance_m: number }[],
): ProfilePoint[] {
  const profile: ProfilePoint[] = []
  let lastEle: number | null = null
  for (const point of points) {
    const ele: number | null = point.alt ?? lastEle
    if (ele === null) continue
    lastEle = ele
    profile.push({ d: point.distance_m, ele })
  }
  return profile
}

/**
 * Distances cumulées 2D (Haversine) d'une suite de points — même base que le
 * découpage des segments, pour convertir un indice de point en distance.
 */
export function cumulativeDistances(
  points: { lat: number; lon: number }[],
): number[] {
  const distances: number[] = []
  let total = 0
  for (let i = 0; i < points.length; i++) {
    if (i > 0) {
      const previous = points[i - 1]!
      const point = points[i]!
      total += haversineMeters(
        previous.lat,
        previous.lon,
        point.lat,
        point.lon,
      )
    }
    distances.push(total)
  }
  return distances
}

/**
 * Profil depuis des points géographiques (`AuditPoint`) : distance cumulée 2D,
 * altitude **brute** (dernière altitude connue reportée). `distances` peut être
 * fourni pour éviter un second calcul lorsqu'il est déjà connu.
 */
export function fromGeoPoints(
  points: { lat: number; lon: number; ele?: number | null }[],
  distances: number[] = cumulativeDistances(points),
): ProfilePoint[] {
  const profile: ProfilePoint[] = []
  let lastEle: number | null = null
  for (let i = 0; i < points.length; i++) {
    const point = points[i]!
    const ele: number | null = point.ele ?? lastEle
    if (ele === null) continue
    lastEle = ele
    profile.push({ d: distances[i] ?? 0, ele })
  }
  return profile
}

/**
 * Polyligne du profil, en coordonnées du viewBox 100×26, sous-échantillonnée à
 * ~`samples` points. Même cadrage que les sparklines des cartes Altimétrie.
 */
export function downsamplePolyline(
  profile: ProfilePoint[],
  totalM: number,
  minAlt: number,
  maxAlt: number,
  samples = 90,
): string {
  if (profile.length < 2) return ''
  const total = totalM > 0 ? totalM : 1
  const range = Math.max(maxAlt - minAlt, 1)
  const step = Math.max(1, Math.ceil(profile.length / samples))
  const points: string[] = []

  const push = (point: ProfilePoint) => {
    const x = Math.min(100, Math.max(0, (point.d / total) * 100))
    const y = 24 - ((point.ele - minAlt) / range) * 22
    points.push(`${x.toFixed(2)},${y.toFixed(2)}`)
  }

  for (let i = 0; i < profile.length; i += step) push(profile[i]!)
  if ((profile.length - 1) % step !== 0) push(profile[profile.length - 1]!)

  return points.join(' ')
}
