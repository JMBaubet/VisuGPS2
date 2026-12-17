<template>
  <svg
    class="weather-combined"
    :width="totalWidth"
    :height="CHART_HEIGHT"
    :viewBox="`0 0 ${totalWidth} ${CHART_HEIGHT}`"
    role="img"
    aria-label="Courbes météo combinées"
  >
    <defs>
      <linearGradient
        v-for="series in gradientSeries"
        :id="series.gradientId"
        :key="series.gradientId"
        gradientUnits="userSpaceOnUse"
        :x1="plotLeft"
        y1="0"
        :x2="plotLeft + plotWidth"
        y2="0"
      >
        <stop
          v-for="(stop, index) in series.stops"
          :key="`${series.gradientId}-${index}`"
          :offset="stop.offset"
          :stop-color="stop.color"
        />
      </linearGradient>
      <filter :id="glowId" x="-20%" y="-20%" width="140%" height="140%">
        <feGaussianBlur stdDeviation="3" />
      </filter>
    </defs>

    <rect
      :x="plotLeft"
      :y="PLOT_TOP"
      :width="plotWidth"
      :height="PLOT_HEIGHT"
      class="weather-combined__plot"
    />

    <path
      v-if="showElevation && elevationArea"
      :d="elevationArea"
      :fill="settings.elevationColor"
    />

    <line
      :x1="plotLeft"
      :y1="PLOT_BOTTOM"
      :x2="plotLeft + plotWidth"
      :y2="PLOT_BOTTOM"
      class="weather-combined__axis"
    />

    <g v-for="(series, index) in axesLeft" :key="`left-${series.key}`">
      <text
        :x="axisX('gauche', index, axesLeft.length)"
        :y="PLOT_TOP - 12"
        text-anchor="end"
        class="weather-combined__axis-label"
        :fill="series.color"
      >
        {{ series.label }}
      </text>
      <text
        v-for="tick in series.ticks"
        :key="`${series.key}-${tick.y}`"
        :x="axisX('gauche', index, axesLeft.length)"
        :y="tick.y"
        text-anchor="end"
        dominant-baseline="middle"
        class="weather-combined__tick"
        :fill="series.color"
      >
        {{ tick.label }}
      </text>
    </g>

    <g v-for="(series, index) in axesRight" :key="`right-${series.key}`">
      <text
        :x="axisX('droite', index, axesRight.length)"
        :y="PLOT_TOP - 12"
        text-anchor="start"
        class="weather-combined__axis-label"
        :fill="series.color"
      >
        {{ series.label }}
      </text>
      <text
        v-for="tick in series.ticks"
        :key="`${series.key}-${tick.y}`"
        :x="axisX('droite', index, axesRight.length)"
        :y="tick.y"
        text-anchor="start"
        dominant-baseline="middle"
        class="weather-combined__tick"
        :fill="series.color"
      >
        {{ tick.label }}
      </text>
    </g>

    <path
      v-for="series in haloSeries"
      :key="`halo-${series.key}`"
      :d="series.path"
      fill="none"
      :stroke="series.color"
      stroke-linecap="round"
      stroke-linejoin="round"
      stroke-width="9"
      stroke-opacity="0.5"
      vector-effect="non-scaling-stroke"
      :filter="`url(#${glowId})`"
      pointer-events="none"
    />

    <path
      v-for="series in lineSeries"
      :key="series.key"
      :d="series.path"
      fill="none"
      :stroke="series.stroke"
      :stroke-dasharray="series.key === 'gust' ? '6 4' : undefined"
      stroke-linecap="round"
      stroke-linejoin="round"
      stroke-width="2.3"
      vector-effect="non-scaling-stroke"
    />

    <g v-for="(tick, index) in xTicks" :key="`x-${tick.progress}`">
      <text
        v-if="showDistance"
        :x="tick.x"
        :y="PLOT_BOTTOM + 14"
        :text-anchor="tickAnchor(index)"
        class="weather-combined__tick"
      >
        {{ tick.distanceLabel }}
      </text>
      <text
        v-if="showTime && tick.timeLabel"
        :x="tick.x"
        :y="PLOT_BOTTOM + (showDistance ? 27 : 14)"
        :text-anchor="tickAnchor(index)"
        class="weather-combined__tick weather-combined__time"
      >
        {{ tick.timeLabel }}
      </text>
    </g>
  </svg>
</template>

<script setup lang="ts">
import { computed, useId } from 'vue'
import type { WeatherProfile } from '../../stores/weather'
import { useWeatherChartSettings } from '../../composables/useWeatherChartSettings'
import {
  buildColorRuns,
  buildElevationArea,
  buildLinePath,
  computeBounds,
  gradientStops,
  haloColorForSeries,
  passageClock,
  WEATHER_SERIES_LABELS,
  type ColorRun,
  type ThresholdColorSet,
  type WeatherAxisSide,
  type WeatherSeriesKey,
} from '../../utils/weatherChart'

const props = defineProps<{
  profile: WeatherProfile
  series: WeatherSeriesKey[]
  showElevation: boolean
  sharedMaxDistanceM: number
}>()

const uid = useId()
const { settings } = useWeatherChartSettings()
const glowId = `weather-combined-glow-${uid}`

const PLOT_TOP = 28
const PLOT_HEIGHT = 220
const PLOT_BOTTOM = PLOT_TOP + PLOT_HEIGHT
const CHART_HEIGHT = PLOT_BOTTOM + 38
const SIDE_PADDING = 10
const AXIS_COLUMN_WIDTH = 48

const colors = computed<ThresholdColorSet>(() => ({
  temperatureColors: settings.value.temperatureColors,
  windColors: settings.value.windColors,
  elevationColor: settings.value.elevationColor,
}))

const plotWidth = computed(() =>
  Math.max(
    1,
    ((Math.max(props.sharedMaxDistanceM, 1) / 1000) /
      settings.value.kmPerPixel),
  ),
)

const visibleSeries = computed(() =>
  props.series.filter((key): key is WeatherSeriesKey => key in WEATHER_SERIES_LABELS),
)

interface PreparedSeries {
  key: WeatherSeriesKey
  axis: WeatherAxisSide
  ticks: { y: number; label: string }[]
  runs: ColorRun[]
  stops: { offset: number; color: string }[]
  gradientId: string
}

interface RenderedSeries extends PreparedSeries {
  path: string
  stroke: string
}

interface AxisView {
  key: WeatherSeriesKey
  position: WeatherAxisSide
  label: string
  color: string | undefined
  ticks: { y: number; label: string }[]
}

function axisGroupKey(key: WeatherSeriesKey): WeatherSeriesKey {
  return key === 'gust' ? 'wind' : key
}

function seriesValues(key: WeatherSeriesKey): (number | null)[] {
  return props.profile.points.map(point => {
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
    return null
  })
}

function axisBounds(
  key: WeatherSeriesKey,
): { min: number; max: number } | null {
  const group = axisGroupKey(key)
  const axis = settings.value.axes[group]
  if (axis.scale === 'manuel' && axis.max > axis.min) {
    return { min: axis.min, max: axis.max }
  }
  const values =
    group === 'wind'
      ? [...seriesValues('wind'), ...seriesValues('gust')]
      : seriesValues(group)
  return computeBounds(values, group !== 'temperature')
}

function formatTick(value: number): string {
  return value.toLocaleString('fr-FR', { maximumFractionDigits: 1 })
}

function ticksFor(bounds: { min: number; max: number }): {
  y: number
  label: string
}[] {
  const mid = (bounds.min + bounds.max) / 2
  return [
    { y: PLOT_TOP, label: formatTick(bounds.max) },
    { y: PLOT_TOP + PLOT_HEIGHT / 2, label: formatTick(mid) },
    { y: PLOT_BOTTOM, label: formatTick(bounds.min) },
  ]
}

const preparedSeries = computed<PreparedSeries[]>(() => {
  const result: PreparedSeries[] = []
  for (const key of visibleSeries.value) {
    const bounds = axisBounds(key)
    if (!bounds) continue
    const runs =
      key === 'precipitation'
        ? []
        : buildColorRuns(
            props.profile.points,
            props.sharedMaxDistanceM,
            key,
            colors.value,
          )
    const gradientId = `weather-combined-${uid}-${key}`
    result.push({
      key,
      axis: settings.value.axes[key].position,
      ticks: ticksFor(bounds),
      runs,
      stops: gradientStops(runs),
      gradientId,
    })
  }
  return result
})

const axisViews = computed<AxisView[]>(() => {
  const result: AxisView[] = []
  const seen = new Set<WeatherSeriesKey>()
  for (const key of visibleSeries.value) {
    const group = axisGroupKey(key)
    if (seen.has(group)) continue
    seen.add(group)
    const bounds = axisBounds(group)
    if (!bounds) continue
    const visibleInGroup = visibleSeries.value.filter(
      candidate => axisGroupKey(candidate) === group,
    )
    const labels = visibleInGroup.map(
      candidate => WEATHER_SERIES_LABELS[candidate].short,
    )
    result.push({
      key: group,
      position: settings.value.axes[group].position,
      label:
        group === 'wind' && visibleInGroup.length > 1
          ? 'Vent / raf.'
          : labels[0] ?? WEATHER_SERIES_LABELS[group].short,
      color:
        group === 'precipitation'
          ? settings.value.precipitationColor
          : undefined,
      ticks: ticksFor(bounds),
    })
  }
  return result
})

const axesLeft = computed(() =>
  axisViews.value.filter(series => series.position === 'gauche'),
)
const axesRight = computed(() =>
  axisViews.value.filter(series => series.position === 'droite'),
)

const plotLeft = computed(
  () =>
    SIDE_PADDING + axesLeft.value.length * AXIS_COLUMN_WIDTH,
)

const totalWidth = computed(
  () =>
    plotLeft.value +
    plotWidth.value +
    SIDE_PADDING +
    axesRight.value.length * AXIS_COLUMN_WIDTH,
)

const seriesData = computed<RenderedSeries[]>(() => {
  const result: RenderedSeries[] = []
  for (const series of preparedSeries.value) {
    const key = series.key
    const bounds = axisBounds(key)
    if (!bounds) continue
    const path = buildLinePath(
      props.profile.points,
      props.sharedMaxDistanceM,
      key,
      plotLeft.value,
      plotWidth.value,
      PLOT_TOP,
      PLOT_HEIGHT,
      bounds.min,
      bounds.max,
    )
    if (!path) continue
    result.push({
      ...series,
      path,
      stroke:
        key === 'precipitation'
          ? settings.value.precipitationColor
          : `url(#${series.gradientId})`,
    })
  }
  return result
})

const gradientSeries = computed(() =>
  seriesData.value.filter(series => series.key !== 'precipitation'),
)

const lineSeries = computed(() => seriesData.value)

const haloSeries = computed(() =>
  seriesData.value
    .map(series => ({
      key: series.key,
      path: series.path,
      color: haloColorForSeries(series.key),
    }))
    .filter(
      (series): series is { key: WeatherSeriesKey; path: string; color: string } =>
        series.color !== null,
    ),
)

const elevationBounds = computed(() =>
  settings.value.elevationScale === 'manuel' &&
  settings.value.elevationMax > settings.value.elevationMin
    ? {
        min: settings.value.elevationMin,
        max: settings.value.elevationMax,
      }
    : null,
)

const elevationArea = computed(() =>
  buildElevationArea(
    props.profile.elevationProfile.length > 1
      ? props.profile.elevationProfile
      : props.profile.points,
    props.sharedMaxDistanceM,
    plotLeft.value,
    plotWidth.value,
    PLOT_TOP,
    PLOT_HEIGHT,
    elevationBounds.value,
  ),
)

const showDistance = computed(
  () =>
    settings.value.xMode === 'distance' ||
    settings.value.xMode === 'distanceTemps',
)

const showTime = computed(
  () =>
    settings.value.xMode === 'temps' ||
    settings.value.xMode === 'distanceTemps',
)

const xTicks = computed(() => {
  const maxLabelDistance = Math.max(props.sharedMaxDistanceM, 1)
  return [0, 0.25, 0.5, 0.75, 1].map(progress => {
    const distanceM = maxLabelDistance * progress
    let timeLabel: string | null = null
    if (distanceM <= props.profile.totalDistanceM + 1) {
      let closest = props.profile.points[0]
      let bestDelta = Number.POSITIVE_INFINITY
      for (const point of props.profile.points) {
        const delta = Math.abs(point.distanceM - distanceM)
        if (delta < bestDelta) {
          bestDelta = delta
          closest = point
        }
      }
      if (closest) timeLabel = passageClock(closest)
    }
    return {
      progress,
      x: plotLeft.value + progress * plotWidth.value,
      distanceLabel: `${(distanceM / 1000).toLocaleString('fr-FR', {
        maximumFractionDigits: 1,
      })} km`,
      timeLabel,
    }
  })
})

function axisX(
  side: WeatherAxisSide,
  index: number,
  count: number,
): number {
  if (side === 'gauche') {
    return (
      SIDE_PADDING +
      index * AXIS_COLUMN_WIDTH +
      AXIS_COLUMN_WIDTH -
      4
    )
  }
  return (
    SIDE_PADDING +
    plotLeft.value +
    plotWidth.value +
    count * AXIS_COLUMN_WIDTH -
    (index + 1) * AXIS_COLUMN_WIDTH +
    4
  )
}

function tickAnchor(index: number): 'start' | 'middle' | 'end' {
  if (index === 0) return 'start'
  if (index === 4) return 'end'
  return 'middle'
}
</script>

<style scoped>
.weather-combined {
  display: block;
  overflow: visible;
}

.weather-combined__plot {
  fill: rgba(var(--v-theme-on-surface), 0.025);
}

.weather-combined__axis {
  stroke: rgba(var(--v-theme-on-surface), 0.25);
  stroke-width: 1;
  vector-effect: non-scaling-stroke;
}

.weather-combined__axis-label {
  fill: rgba(var(--v-theme-on-surface), 0.85);
  font-size: 9px;
  font-weight: 700;
}

.weather-combined__tick {
  fill: rgba(var(--v-theme-on-surface), 0.62);
  font-size: 9px;
}

.weather-combined__time {
  fill: rgba(var(--v-theme-on-surface), 0.48);
}
</style>
