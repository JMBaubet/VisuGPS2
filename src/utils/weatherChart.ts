/**
 * Outils purs de dessin des courbes météo.
 *
 * Les séries sont exprimées en distance, avec des valeurs facultatives. Les
 * helpers ne dépendent ni de Vue ni de Vuetify : ils produisent des chemins SVG
 * et des arrêts de dégradé à partir du profil d'un groupe.
 */
import type { WeatherProfilePoint } from '../stores/weather'

export type WeatherSeriesKey =
  | 'temperature'
  | 'wind'
  | 'gust'
  | 'precipitation'

export type WeatherAxisScaleMode = 'auto' | 'manuel'
export type WeatherXAxisMode = 'distance' | 'temps' | 'distanceTemps'
export const GUST_LINE_STYLES = ['continue', 'tirets', 'pointilles'] as const
export type GustLineStyle = (typeof GUST_LINE_STYLES)[number]
export const GUST_LINE_DASH: Record<GustLineStyle, string | undefined> = {
  continue: undefined,
  tirets: '6 4',
  pointilles: '2 4',
}

export interface WeatherSeriesAxis {
  scale: WeatherAxisScaleMode
  min: number
  max: number
}

export interface WeatherChartSettings {
  xMode: WeatherXAxisMode
  kmPerPixel: number
  axes: Record<WeatherSeriesKey, WeatherSeriesAxis>
  precipitationColor: string
  precipitationOpacity: number
  gustOpacity: number
  gustLineStyle: GustLineStyle
  temperatureColors: string[]
  windColors: string[]
  elevationColor: string
  elevationScale: WeatherAxisScaleMode
  elevationMin: number
  elevationMax: number
}

export interface ThresholdColorSet {
  temperatureColors: string[]
  windColors: string[]
  elevationColor: string
}

export interface ColorRun {
  start: number
  end: number
  color: string
}

export const WEATHER_SERIES_LABELS: Record<
  WeatherSeriesKey,
  { label: string; short: string; unit: string }
> = {
  temperature: { label: 'Température', short: 'T°', unit: '°C' },
  wind: { label: 'Vent moyen', short: 'Vent', unit: 'km/h' },
  gust: { label: 'Rafales', short: 'Raf.', unit: 'km/h' },
  precipitation: { label: 'Précipitations', short: 'Pluie', unit: 'mm/h' },
}

export const TEMPERATURE_THRESHOLDS = [5, 10, 15, 20, 25, 30, 35, 40]

export const TEMPERATURE_BAND_LABELS = [
  '≤ 5 °C',
  '5–10 °C',
  '10–15 °C',
  '15–20 °C',
  '20–25 °C',
  '25–30 °C',
  '30–35 °C',
  '35–40 °C',
]

export const WIND_BAND_LABELS = [
  '0–10',
  '10–20',
  '20–30',
  '30–40',
  '40–50',
  '50–60',
  '60–70',
  '70–80',
  '80+',
]

/** Couleur fixe de la série de précipitations. */
export const PRECIPITATION_COLOR = '#4FC3F7FF'

export function seriesValue(
  point: WeatherProfilePoint,
  key: WeatherSeriesKey,
): number | null {
  switch (key) {
    case 'temperature':
      return point.temperatureC
    case 'wind':
      return point.windKmh
    case 'gust':
      return point.windGustKmh
    case 'precipitation':
      return point.precipitationMm
  }
}

type Rgba = [number, number, number, number]

function parseColor(value: string): Rgba | null {
  const match = /^#([0-9a-f]{6})([0-9a-f]{2})?$/i.exec(value.trim())
  if (!match) return null
  const hex = match[1]
  const alpha = match[2] ?? 'ff'
  return [
    Number.parseInt(hex.slice(0, 2), 16),
    Number.parseInt(hex.slice(2, 4), 16),
    Number.parseInt(hex.slice(4, 6), 16),
    Number.parseInt(alpha, 16),
  ]
}

function mixColor(from: string, to: string, fraction: number): string {
  const first = parseColor(from)
  const second = parseColor(to)
  if (!first || !second) return fraction < 0.5 ? from : to
  const t = Math.min(1, Math.max(0, fraction))
  const channels = first.map((channel, index) =>
    Math.round(channel + (second[index] - channel) * t),
  )
  return `#${channels
    .map(channel => channel.toString(16).padStart(2, '0'))
    .join('')
    .toUpperCase()}`
}

/** Index de bande utilisé par les pastilles et les marqueurs. */
export function temperatureBand(value: number): number {
  for (let index = 0; index < TEMPERATURE_THRESHOLDS.length; index++) {
    if (value <= TEMPERATURE_THRESHOLDS[index]) return index
  }
  return TEMPERATURE_THRESHOLDS.length - 1
}

/**
 * Couleur continue d'une température, interpolée entre les seuils.
 * En dehors de la plage, la couleur de l'extrémité est conservée.
 */
export function temperatureColor(
  value: number,
  colors: string[],
): string {
  const fallback = colors[0] ?? '#3F51B5FF'
  if (colors.length === 0) return fallback
  if (value <= TEMPERATURE_THRESHOLDS[0]) return colors[0] ?? fallback
  for (let index = 1; index < TEMPERATURE_THRESHOLDS.length; index++) {
    if (value <= TEMPERATURE_THRESHOLDS[index]) {
      const lower = TEMPERATURE_THRESHOLDS[index - 1]
      const upper = TEMPERATURE_THRESHOLDS[index]
      const fraction = (value - lower) / (upper - lower)
      return mixColor(
        colors[index - 1] ?? fallback,
        colors[index] ?? fallback,
        fraction,
      )
    }
  }
  return colors[colors.length - 1] ?? fallback
}

/**
 * Couleur d'un repère d'altitude de température (tous les 5 °C).
 *
 * Un repère à 5 °C porte la couleur de la bande qui commence à 5 °C (bleu),
 * celui à 10 °C la couleur de la bande 10–15 °C (teal), etc. Sous 5 °C, on
 * garde la couleur de la bande froide.
 */
export function temperatureAxisColor(
  value: number,
  colors: string[],
): string {
  const fallback = colors[0] ?? '#3F51B5FF'
  if (value < TEMPERATURE_THRESHOLDS[0]) {
    return colors[0] ?? fallback
  }
  const thresholdIndex = TEMPERATURE_THRESHOLDS.findIndex(
    threshold => Math.abs(value - threshold) < 1e-9,
  )
  if (thresholdIndex >= 0) {
    return (
      colors[Math.min(thresholdIndex + 1, colors.length - 1)] ??
      fallback
    )
  }
  return colors[temperatureBand(value)] ?? fallback
}

export function windBand(value: number): number {
  return Math.min(8, Math.max(0, Math.floor(value / 10)))
}

export function colorForValue(
  key: WeatherSeriesKey,
  value: number,
  colors: ThresholdColorSet,
): string {
  if (key === 'temperature') {
    return (
      colors.temperatureColors[temperatureBand(value)] ??
      colors.temperatureColors[0] ??
      '#3F51B5FF'
    )
  }
  if (key === 'wind' || key === 'gust') {
    return (
      colors.windColors[windBand(value)] ??
      colors.windColors[0] ??
      '#4CAF50FF'
    )
  }
  return PRECIPITATION_COLOR
}

/** Bornes automatiques d'une série ; `null` s'il n'y a aucune valeur. */
export function computeBounds(
  values: (number | null)[],
  includeZero = false,
): { min: number; max: number } | null {
  const finite = values.filter(
    (value): value is number => value !== null && Number.isFinite(value),
  )
  if (finite.length === 0) return null
  let min = Math.min(...finite)
  let max = Math.max(...finite)
  if (includeZero) min = Math.min(0, min)
  if (max <= min) max = min + 1
  const padding = (max - min) * 0.08
  min = includeZero ? Math.max(0, min - padding) : min - padding
  max += padding
  return { min, max }
}

export function valueToY(
  value: number,
  min: number,
  max: number,
  top: number,
  height: number,
): number {
  const span = max - min || 1
  const ratio = (value - min) / span
  return top + height - Math.min(1, Math.max(0, ratio)) * height
}

/** Chemin d'une série, interrompu à chaque valeur manquante. */
export function buildLinePath(
  points: WeatherProfilePoint[],
  xMaxDistanceM: number,
  key: WeatherSeriesKey,
  plotLeft: number,
  plotWidth: number,
  plotTop: number,
  plotHeight: number,
  min: number,
  max: number,
): string {
  if (xMaxDistanceM <= 0) return ''
  const parts: string[] = []
  let penDown = false
  for (const point of points) {
    const value = seriesValue(point, key)
    if (value === null) {
      penDown = false
      continue
    }
    const x = plotLeft + (point.distanceM / xMaxDistanceM) * plotWidth
    const y = valueToY(value, min, max, plotTop, plotHeight)
    parts.push(
      `${penDown ? 'L' : 'M'}${x.toFixed(2)} ${y.toFixed(2)}`,
    )
    penDown = true
  }
  return parts.join(' ')
}

/**
 * Chemin d'une aire remplie depuis l'axe des abscisses jusqu'à la série.
 * Chaque segment continu de valeurs est fermé séparément sur la ligne de base.
 */
export function buildSeriesAreaPath(
  points: WeatherProfilePoint[],
  xMaxDistanceM: number,
  key: WeatherSeriesKey,
  plotLeft: number,
  plotWidth: number,
  plotTop: number,
  plotHeight: number,
  min: number,
  max: number,
  baselineY?: number,
): string {
  if (xMaxDistanceM <= 0) return ''
  const baseY =
    baselineY ?? valueToY(min, min, max, plotTop, plotHeight)
  const parts: string[] = []
  let run: { x: number; y: number }[] = []

  const flush = (): void => {
    if (run.length === 0) return
    const first = run[0]!
    const last = run[run.length - 1]!
    const line = run
      .map(point => `${point.x.toFixed(2)} ${point.y.toFixed(2)}`)
      .join(' L')
    parts.push(
      `M${first.x.toFixed(2)} ${baseY.toFixed(2)} L${line} L${last.x.toFixed(2)} ${baseY.toFixed(2)} Z`,
    )
    run = []
  }

  for (const point of points) {
    const value = seriesValue(point, key)
    if (value === null) {
      flush()
      continue
    }
    const x = plotLeft + (point.distanceM / xMaxDistanceM) * plotWidth
    const y = valueToY(value, min, max, plotTop, plotHeight)
    run.push({ x, y })
  }
  flush()
  return parts.join(' ')
}

/**
 * Décompose une série en plages de couleur. Les bornes sont des fractions de
 * l'axe des abscisses ; une plage s'arrête à la distance où la couleur change.
 */
export function buildColorRuns(
  points: WeatherProfilePoint[],
  xMaxDistanceM: number,
  key: WeatherSeriesKey,
  colors: ThresholdColorSet,
): ColorRun[] {
  if (xMaxDistanceM <= 0) return []
  const runs: ColorRun[] = []
  let runStart: number | null = null
  let runColor: string | null = null
  let previousX = 0
  for (const point of points) {
    const x = Math.min(1, Math.max(0, point.distanceM / xMaxDistanceM))
    const value = seriesValue(point, key)
    if (value === null) {
      if (runStart !== null && runColor !== null) {
        runs.push({ start: runStart, end: previousX, color: runColor })
      }
      runStart = null
      runColor = null
      previousX = x
      continue
    }
    const color = colorForValue(key, value, colors)
    if (runColor === null || runStart === null) {
      runStart = x
      runColor = color
    } else if (color !== runColor) {
      runs.push({ start: runStart, end: x, color: runColor })
      runStart = x
      runColor = color
    }
    previousX = x
  }
  if (runStart !== null && runColor !== null) {
    runs.push({ start: runStart, end: previousX, color: runColor })
  }
  return runs
}

/** Aplatit les arrêts pour un `linearGradient` SVG (changement net de teinte). */
export function gradientStops(runs: ColorRun[]): {
  offset: number
  color: string
}[] {
  const stops: { offset: number; color: string }[] = []
  for (const run of runs) {
    stops.push({ offset: run.start, color: run.color })
    stops.push({ offset: run.end, color: run.color })
  }
  return stops
}

const MAX_TEMPERATURE_GRADIENT_STOPS = 240

/**
 * Arrêts de dégradé continus de la courbe de température.
 *
 * Les seuils fournissent les couleurs d'ancrage ; entre deux seuils, la
 * couleur est interpolée. L'échantillonnage est plafonné pour limiter le
 * nombre d'arrêts SVG envoyés au navigateur.
 */
export function buildTemperatureGradientStops(
  points: WeatherProfilePoint[],
  xMaxDistanceM: number,
  colors: string[],
): { offset: number; color: string }[] {
  if (xMaxDistanceM <= 0) return []
  const samples = points.filter(
    (point): point is WeatherProfilePoint & { temperatureC: number } =>
      point.temperatureC !== null &&
      Number.isFinite(point.temperatureC),
  )
  if (samples.length === 0) return []

  const stride = Math.max(
    1,
    Math.ceil(samples.length / MAX_TEMPERATURE_GRADIENT_STOPS),
  )
  const stops: { offset: number; color: string }[] = []
  for (let index = 0; index < samples.length; index += stride) {
    const point = samples[index]
    const offset = Math.min(
      1,
      Math.max(0, point.distanceM / xMaxDistanceM),
    )
    const color = temperatureColor(point.temperatureC, colors)
    const previous = stops[stops.length - 1]
    if (previous && offset <= previous.offset + 1e-6) {
      previous.color = color
    } else {
      stops.push({ offset, color })
    }
  }
  const last = samples[samples.length - 1]
  if (last) {
    const lastOffset = Math.min(
      1,
      Math.max(0, last.distanceM / xMaxDistanceM),
    )
    const lastColor = temperatureColor(last.temperatureC, colors)
    const previous = stops[stops.length - 1]
    if (!previous || lastOffset > previous.offset + 1e-6) {
      stops.push({ offset: lastOffset, color: lastColor })
    } else {
      previous.color = lastColor
    }
  }
  if (stops.length === 0) return []
  if (stops[0].offset > 0) {
    stops.unshift({ offset: 0, color: stops[0].color })
  }
  const finalStop = stops[stops.length - 1]
  if (finalStop.offset < 1) {
    stops.push({ offset: 1, color: finalStop.color })
  }
  return stops
}

export interface WeatherElevationSample {
  distanceM: number
  elevationM: number | null
}

export interface ElevationBounds {
  min: number
  max: number
}

/** Aire du profil altimétrique, utilisée comme fond de la popup. */
export function buildElevationArea(
  points: WeatherElevationSample[],
  xMaxDistanceM: number,
  plotLeft: number,
  plotWidth: number,
  plotTop: number,
  plotHeight: number,
  forcedBounds: ElevationBounds | null = null,
): string {
  if (xMaxDistanceM <= 0) return ''
  const elevations = points
    .map(point => point.elevationM)
    .filter((value): value is number => value !== null)
  if (elevations.length < 2) return ''
  const min =
    forcedBounds && forcedBounds.max > forcedBounds.min
      ? forcedBounds.min
      : Math.min(...elevations)
  const max =
    forcedBounds && forcedBounds.max > forcedBounds.min
      ? forcedBounds.max
      : Math.max(...elevations)
  if (max <= min) return ''
  const parts: string[] = []
  let started = false
  let firstX = 0
  let lastX = 0
  for (const point of points) {
    if (point.elevationM === null) continue
    const x = plotLeft + (point.distanceM / xMaxDistanceM) * plotWidth
    const elevation = Math.min(max, Math.max(min, point.elevationM))
    const y = valueToY(elevation, min, max, plotTop, plotHeight)
    parts.push(`${started ? 'L' : 'M'}${x.toFixed(2)} ${y.toFixed(2)}`)
    if (!started) firstX = x
    lastX = x
    started = true
  }
  if (parts.length < 2) return ''
  const bottom = plotTop + plotHeight
  return `${parts.join(' ')} L${lastX.toFixed(2)} ${bottom.toFixed(2)} L${firstX.toFixed(2)} ${bottom.toFixed(2)} Z`
}

/** Heure locale `HH:MM` d'un point de passage. */
export function passageClock(point: WeatherProfilePoint): string {
  return point.passageLocal.slice(11, 16)
}
