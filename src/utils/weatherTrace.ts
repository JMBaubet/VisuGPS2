/**
 * Coloration de la trace GPX par la palette vent du PRD (§7.2).
 *
 * La direction de chaque tronçon est déduite de la géométrie réelle de la
 * trace, puis confrontée au vent interpolé au même point de passage. La teinte
 * de base encode la direction relative du vent (face, 3/4 face, 3/4 dos, dos)
 * et l'intensité de la variante Vuetify encode la force par paliers de
 * 10 km/h, de `lighten-4` à `darken-4`. Le calcul est volontairement
 * indépendant du profil météo : celui-ci fournit le vent, mais les arrêts de
 * couleur ne sont pas précalculés côté Rust.
 */
import type { TracePoint } from '../stores/traces'
import type {
  WeatherProfile,
  WeatherProfilePoint,
} from '../stores/weather'
import {
  bearing,
  bearingDelta,
  haversineMeters,
} from './geo'
import { green, orange, red, yellow } from 'vuetify/util/colors'

export const TRACE_MISSING_COLOR = '#78909C'

/** Nombre maximal d'arrêts envoyés au `line-gradient` Mapbox. */
export const MAX_TRACE_GRADIENT_STOPS = 2000

export interface TraceGradientStop {
  progress: number
  color: string
}

interface WindAtDistance {
  windKmh: number | null
  windDirectionDeg: number | null
}

type VuetifyWindShade =
  | 'lighten4'
  | 'lighten3'
  | 'lighten2'
  | 'lighten1'
  | 'base'
  | 'darken1'
  | 'darken2'
  | 'darken3'
  | 'darken4'

interface VuetifyWindPalette {
  lighten4: string
  lighten3: string
  lighten2: string
  lighten1: string
  base: string
  darken1: string
  darken2: string
  darken3: string
  darken4: string
}

const WIND_DIRECTION_PALETTES: {
  key: string
  label: string
  maxAngle: number
  colors: VuetifyWindPalette
}[] = [
  { key: 'face', label: 'Face', maxAngle: 45, colors: red },
  { key: 'three-quarter-face', label: '3/4 face', maxAngle: 90, colors: orange },
  { key: 'three-quarter-tail', label: '3/4 dos', maxAngle: 135, colors: yellow },
  { key: 'tail', label: 'Dos', maxAngle: 180, colors: green },
]

const WIND_SPEED_SHADES: {
  maxKmh: number
  shade: VuetifyWindShade
}[] = [
  { maxKmh: 10, shade: 'lighten4' },
  { maxKmh: 20, shade: 'lighten3' },
  { maxKmh: 30, shade: 'lighten2' },
  { maxKmh: 40, shade: 'lighten1' },
  { maxKmh: 50, shade: 'base' },
  { maxKmh: 60, shade: 'darken1' },
  { maxKmh: 70, shade: 'darken2' },
  { maxKmh: 80, shade: 'darken3' },
  { maxKmh: Number.POSITIVE_INFINITY, shade: 'darken4' },
]

/** Légende de la palette : teinte de direction et rampe de force. */
export const TRACE_WIND_DIRECTIONS = WIND_DIRECTION_PALETTES.map(
  direction => ({
    key: direction.key,
    label: direction.label,
    color: direction.colors.base,
    gradient: `linear-gradient(90deg, ${direction.colors.lighten4}, ${direction.colors.darken4})`,
  }),
)

/**
 * Couleur d'un point de trace.
 *
 * La teinte de base suit la direction relative ; l'intensité suit la force
 * par paliers de 10 km/h. Gris lorsque le vent est absent ou inférieur à
 * 1 km/h.
 */
export function traceColorFor(
  windKmh: number | null,
  windDirectionDeg: number | null,
  headingDeg: number | null,
): string {
  if (
    windKmh === null ||
    windDirectionDeg === null ||
    headingDeg === null ||
    windKmh < 1
  ) {
    return TRACE_MISSING_COLOR
  }
  const relativeAbs = Math.abs(
    ((windDirectionDeg - headingDeg + 540) % 360) - 180,
  )
  const direction =
    WIND_DIRECTION_PALETTES.find(entry => relativeAbs < entry.maxAngle) ??
    WIND_DIRECTION_PALETTES[WIND_DIRECTION_PALETTES.length - 1]
  const shade =
    WIND_SPEED_SHADES.find(entry => windKmh <= entry.maxKmh) ??
    WIND_SPEED_SHADES[WIND_SPEED_SHADES.length - 1]
  return direction.colors[shade.shade]
}

function segmentHeadings(points: TracePoint[]): (number | null)[] {
  const headings: (number | null)[] = points.map(() => null)
  const count = points.length
  if (count < 2) return headings

  let previous: number | null = null
  for (let index = 0; index < count - 1; index++) {
    const start = points[index]
    const end = points[index + 1]
    if (
      haversineMeters(start.lat, start.lon, end.lat, end.lon) >
      0.05
    ) {
      previous = bearing(start.lat, start.lon, end.lat, end.lon)
      headings[index] = previous
    } else if (previous !== null) {
      headings[index] = previous
    }
  }

  headings[count - 1] = previous

  let next: number | null = null
  for (let index = count - 2; index >= 0; index--) {
    if (headings[index] !== null) {
      next = headings[index]
    } else if (next !== null) {
      headings[index] = next
    }
  }
  return headings
}

/**
 * La progression `line-progress` de Mapbox est mesurée sur le plan de
 * projection Web Mercator, pas sur la sphère. On reproduit cette longueur pour
 * que les arrêts de couleur restent alignés sur les points du GPX.
 */
function webMercatorY(lat: number): number {
  const radians = (lat * Math.PI) / 180
  return Math.log(Math.tan(Math.PI / 4 + radians / 2))
}

function cumulativeLineProgress(points: TracePoint[]): {
  progress: number[]
  totalM: number
} {
  const distances: number[] = [0]
  for (let index = 1; index < points.length; index++) {
    const previous = points[index - 1]
    const current = points[index]
    const dx = ((current.lon - previous.lon) * Math.PI) / 180
    const dy =
      webMercatorY(current.lat) - webMercatorY(previous.lat)
    distances.push(
      distances[index - 1] + Math.hypot(dx, dy),
    )
  }
  const totalM = distances[distances.length - 1] ?? 0
  return {
    totalM,
    progress:
      totalM > 0
        ? distances.map(distance => distance / totalM)
        : distances.map(() => 0),
  }
}

function lerpNullable(
  first: number | null,
  second: number | null,
  fraction: number,
): number | null {
  if (first === null && second === null) return null
  if (first === null) return second
  if (second === null) return first
  return first + (second - first) * fraction
}

function bracketProfile(
  points: WeatherProfilePoint[],
  distanceM: number,
): { lower: WeatherProfilePoint; upper: WeatherProfilePoint; fraction: number } | null {
  if (points.length === 0) return null
  if (distanceM <= points[0].distanceM) {
    return { lower: points[0], upper: points[0], fraction: 0 }
  }
  const last = points[points.length - 1]
  if (distanceM >= last.distanceM) {
    return { lower: last, upper: last, fraction: 0 }
  }
  let low = 0
  let high = points.length - 1
  while (low < high) {
    const mid = (low + high) >> 1
    if (points[mid].distanceM < distanceM) low = mid + 1
    else high = mid
  }
  const upper = points[low]
  const lower = points[Math.max(0, low - 1)]
  const span = upper.distanceM - lower.distanceM
  return {
    lower,
    upper,
    fraction: span > 0 ? (distanceM - lower.distanceM) / span : 0,
  }
}

function windAtDistance(
  points: WeatherProfilePoint[],
  distanceM: number,
): WindAtDistance {
  const bracket = bracketProfile(points, distanceM)
  if (!bracket) return { windKmh: null, windDirectionDeg: null }
  const { lower, upper, fraction } = bracket
  const windKmh = lerpNullable(
    lower.windKmh,
    upper.windKmh,
    fraction,
  )
  let windDirectionDeg: number | null = null
  if (lower.windDirectionDeg !== null && upper.windDirectionDeg !== null) {
    const delta = bearingDelta(
      lower.windDirectionDeg,
      upper.windDirectionDeg,
    )
    windDirectionDeg =
      ((lower.windDirectionDeg + delta * fraction) % 360 + 360) % 360
  } else {
    windDirectionDeg =
      lower.windDirectionDeg ?? upper.windDirectionDeg
  }
  return { windKmh, windDirectionDeg }
}

function reduceStops(
  stops: TraceGradientStop[],
  maxStops: number,
): TraceGradientStop[] {
  if (stops.length <= maxStops) return stops
  const reduced: TraceGradientStop[] = []
  for (let step = 0; step < maxStops; step++) {
    const index = Math.round(
      (step * (stops.length - 1)) / (maxStops - 1),
    )
    const stop = stops[index]
    if (!stop) continue
    if (
      reduced.length > 0 &&
      reduced[reduced.length - 1].progress === stop.progress
    ) {
      continue
    }
    reduced.push(stop)
  }
  return reduced
}

/**
 * Arrêts du dégradé le long de la trace, exprimés en progression Web Mercator.
 *
 * La progression suit la longueur de la ligne tel que Mapbox l'affiche ; le
 * vent est, lui, lu à la distance cumulée 3D du GPX pour rester cohérent avec
 * les heures de passage du profil.
 */
export function buildTraceGradientStops(
  tracePoints: TracePoint[],
  profile: WeatherProfile | null,
  maxStops = MAX_TRACE_GRADIENT_STOPS,
): TraceGradientStop[] {
  if (!profile || tracePoints.length < 2) return []
  const headings = segmentHeadings(tracePoints)
  const { progress } = cumulativeLineProgress(tracePoints)
  const stops: TraceGradientStop[] = []
  let previousProgress = -1

  for (let index = 0; index < tracePoints.length; index++) {
    const currentProgress = progress[index] ?? 0
    if (currentProgress <= previousProgress) continue
    const wind = windAtDistance(
      profile.points,
      tracePoints[index].distance_m,
    )
    stops.push({
      progress: currentProgress,
      color: traceColorFor(
        wind.windKmh,
        wind.windDirectionDeg,
        headings[index] ?? null,
      ),
    })
    previousProgress = currentProgress
  }

  if (stops.length === 0) return []
  if (stops[0].progress > 0) {
    stops.unshift({ progress: 0, color: stops[0].color })
  }
  const last = stops[stops.length - 1]
  if (last.progress < 1) {
    stops.push({ progress: 1, color: last.color })
  }
  return reduceStops(stops, maxStops)
}

/** Position le long de la trace à une distance cumulée 3D donnée. */
export function tracePositionAtDistance(
  points: TracePoint[],
  distanceM: number,
): [number, number] | null {
  if (points.length === 0) return null
  const first = points[0]
  const last = points[points.length - 1]
  if (distanceM <= first.distance_m) return [first.lon, first.lat]
  if (distanceM >= last.distance_m) return [last.lon, last.lat]

  let low = 0
  let high = points.length - 1
  while (low < high) {
    const mid = (low + high) >> 1
    if (points[mid].distance_m < distanceM) low = mid + 1
    else high = mid
  }
  const upper = points[low]
  const lower = points[Math.max(0, low - 1)]
  const span = upper.distance_m - lower.distance_m
  const fraction = span > 0 ? (distanceM - lower.distance_m) / span : 0
  return [
    lower.lon + (upper.lon - lower.lon) * fraction,
    lower.lat + (upper.lat - lower.lat) * fraction,
  ]
}
