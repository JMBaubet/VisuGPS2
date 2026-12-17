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

export type WeatherAxisSide = 'gauche' | 'droite'
export type WeatherAxisScaleMode = 'auto' | 'manuel'
export type WeatherXAxisMode = 'distance' | 'temps' | 'distanceTemps'

export interface WeatherSeriesAxis {
  position: WeatherAxisSide
  scale: WeatherAxisScaleMode
  min: number
  max: number
}

export interface WeatherChartSettings {
  xMode: WeatherXAxisMode
  kmPerPixel: number
  axes: Record<WeatherSeriesKey, WeatherSeriesAxis>
  precipitationColor: string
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

export const TEMPERATURE_BAND_LABELS = [
  '< 0 °C',
  '0–10 °C',
  '10–20 °C',
  '20–28 °C',
  '≥ 28 °C',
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

/** Halo des courbes à couleur dynamique : mauve pour la température. */
export const TEMPERATURE_HALO_COLOR = '#AB47BCFF'

/** Halo des courbes à couleur dynamique : bleu pour le vent et les rafales. */
export const WIND_HALO_COLOR = '#2962FFFF'

export function haloColorForSeries(key: WeatherSeriesKey): string | null {
  if (key === 'temperature') return TEMPERATURE_HALO_COLOR
  if (key === 'wind' || key === 'gust') return WIND_HALO_COLOR
  return null
}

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

export function temperatureBand(value: number): number {
  if (value < 0) return 0
  if (value < 10) return 1
  if (value < 20) return 2
  if (value < 28) return 3
  return 4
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
      '#F44336FF'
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
