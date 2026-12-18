<template>
  <svg
    class="weather-combined"
    :width="totalWidth"
    :height="CHART_HEIGHT"
    :viewBox="`0 0 ${totalWidth} ${CHART_HEIGHT}`"
    role="img"
    aria-label="Courbes météo"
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
    </defs>

    <rect
      :x="plotLeft"
      :y="PLOT_TOP"
      :width="plotWidth"
      :height="PLOT_HEIGHT"
      class="weather-combined__plot"
    />

    <path
      v-if="elevationArea"
      :d="elevationArea"
      :fill="settings.elevationColor"
    />

    <path
      v-if="precipitationArea"
      :d="precipitationArea"
      :fill="settings.precipitationColor"
      :fill-opacity="settings.precipitationOpacity"
    />

    <g class="weather-combined__altitude-grid">
      <line
        v-for="tick in altitudeTicks"
        :key="`altitude-${tick.altitude}`"
        :x1="plotLeft"
        :x2="plotLeft + plotWidth"
        :y1="tick.y"
        :y2="tick.y"
        stroke="rgba(var(--v-theme-on-surface), 0.24)"
        stroke-width="0.55"
        stroke-dasharray="2 4"
        vector-effect="non-scaling-stroke"
      />
    </g>

    <g v-for="series in axesLeft" :key="`grid-${series.key}`">
      <line
        v-for="tick in series.ticks"
        :key="`${series.key}-grid-${tick.y}`"
        :x1="plotLeft"
        :x2="plotLeft + plotWidth"
        :y1="tick.y"
        :y2="tick.y"
        :stroke="tick.color"
        stroke-width="0.5"
        stroke-dasharray="1 3"
        vector-effect="non-scaling-stroke"
        class="weather-combined__grid"
      />
    </g>

    <line
      :x1="plotLeft"
      :y1="PLOT_BOTTOM"
      :x2="plotLeft + plotWidth"
      :y2="PLOT_BOTTOM"
      class="weather-combined__axis"
    />

    <g v-for="(series, index) in axesLeft" :key="`left-${series.key}`">
      <text
        :x="axisX(index)"
        :y="PLOT_TOP - 12"
        text-anchor="end"
        class="weather-combined__axis-label"
        :fill="series.color"
      >
        {{ series.label }}
      </text>
      <template v-for="tick in series.ticks" :key="`${series.key}-tick-${tick.y}`">
        <text
          v-if="tick.label"
          :x="axisX(index)"
          :y="tick.y"
          text-anchor="end"
          dominant-baseline="middle"
          class="weather-combined__tick"
          :fill="tick.color"
        >
          {{ tick.label }}
        </text>
      </template>
    </g>

    <g v-if="altitudeTicks.length">
      <text
        :x="plotLeft + plotWidth + 6"
        :y="PLOT_TOP - 12"
        text-anchor="start"
        class="weather-combined__axis-label"
      >
        Alt. (m)
      </text>
      <text
        v-for="tick in altitudeTicks"
        :key="`altitude-label-${tick.altitude}`"
        :x="plotLeft + plotWidth + 6"
        :y="tick.y"
        text-anchor="start"
        dominant-baseline="middle"
        class="weather-combined__tick"
      >
        {{ tick.label }}
      </text>
    </g>

    <rect
      v-for="bar in precipitationBars"
      :key="`precip-${bar.distance}`"
      :x="bar.x"
      :y="bar.y"
      :width="bar.width"
      :height="bar.height"
      :fill="settings.precipitationColor"
      :fill-opacity="settings.precipitationOpacity"
      rx="0.4"
    />

    <path
      v-if="precipitationLine"
      :d="precipitationLine"
      fill="none"
      :stroke="settings.precipitationColor"
      stroke-linecap="round"
      stroke-linejoin="round"
      stroke-width="2.3"
      vector-effect="non-scaling-stroke"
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

    <g v-for="(tick, index) in xTicks" :key="`x-${tick.distance}`">
      <text
        v-if="showDistance"
        :x="tick.x"
        :y="PLOT_BOTTOM + 14"
        :text-anchor="tickAnchor(index, xTicks.length)"
        class="weather-combined__tick"
      >
        {{ tick.distanceLabel }}
      </text>
      <text
        v-if="showTime && tick.timeLabel"
        :x="tick.x"
        :y="PLOT_BOTTOM + (showDistance ? 27 : 14)"
        :text-anchor="tickAnchor(index, xTicks.length)"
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
  buildSeriesAreaPath,
  buildTemperatureGradientStops,
  colorForValue,
  computeBounds,
  gradientStops,
  passageClock,
  temperatureAxisColor,
  valueToY,
  WEATHER_SERIES_LABELS,
  type ThresholdColorSet,
  type WeatherSeriesKey,
  type WeatherElevationSample,
} from '../../utils/weatherChart'

const props = defineProps<{
  profile: WeatherProfile
  series: WeatherSeriesKey[]
  sharedMaxDistanceM: number
  boundsProfiles?: WeatherProfile[]
}>()

const uid = useId()
const { settings } = useWeatherChartSettings()

const PLOT_TOP = 28
const PLOT_HEIGHT = 220
const PLOT_BOTTOM = PLOT_TOP + PLOT_HEIGHT
const CHART_HEIGHT = PLOT_BOTTOM + 38
const SIDE_PADDING = 10
const AXIS_COLUMN_WIDTH = 48
const ALTITUDE_AXIS_WIDTH = 58
const ALTITUDE_STEP_M = 500
const X_AXIS_STEP_M = 10_000

const colors = computed<ThresholdColorSet>(() => ({
  temperatureColors: settings.value.temperatureColors,
  windColors: settings.value.windColors,
  elevationColor: settings.value.elevationColor,
}))

const plotWidth = computed(() =>
  Math.max(
    1,
    (Math.max(props.sharedMaxDistanceM, 1) / 1000) /
      settings.value.kmPerPixel,
  ),
)

const visibleSeries = computed(() =>
  props.series.filter((key): key is WeatherSeriesKey => key in WEATHER_SERIES_LABELS),
)

const profilesForBounds = computed<WeatherProfile[]>(() =>
  props.boundsProfiles?.length ? props.boundsProfiles : [props.profile],
)

interface PreparedSeries {
  key: WeatherSeriesKey
  stops: { offset: number; color: string }[]
  gradientId: string
}

interface RenderedSeries extends PreparedSeries {
  path: string
  stroke: string
}

interface AxisTick {
  y: number
  label: string
  color: string
}

interface AxisView {
  key: WeatherSeriesKey
  label: string
  color: string | undefined
  ticks: AxisTick[]
}

interface PrecipitationBar {
  distance: number
  x: number
  y: number
  width: number
  height: number
}

interface ElevationTick {
  altitude: number
  y: number
  label: string
}

function axisGroupKey(key: WeatherSeriesKey): WeatherSeriesKey {
  return key === 'gust' ? 'wind' : key
}

function axisStep(key: WeatherSeriesKey): number {
  if (key === 'temperature') return 5
  if (key === 'wind') return 10
  return 0.2
}

function seriesValues(
  profile: WeatherProfile,
  key: WeatherSeriesKey,
): (number | null)[] {
  return profile.points.map(point => {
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
      ? profilesForBounds.value.flatMap(profile => [
          ...seriesValues(profile, 'wind'),
          ...seriesValues(profile, 'gust'),
        ])
      : profilesForBounds.value.flatMap(profile =>
          seriesValues(profile, group),
        )
  const raw = computeBounds(values, group !== 'temperature')
  if (!raw) return null
  const step = axisStep(group)
  let min = Number((Math.floor((raw.min + 1e-9) / step) * step).toFixed(6))
  let max = Number((Math.ceil((raw.max - 1e-9) / step) * step).toFixed(6))
  if (max <= min) max = Number((min + step).toFixed(6))
  return { min, max }
}

function formatTick(value: number): string {
  return value.toLocaleString('fr-FR', { maximumFractionDigits: 1 })
}

function buildAxisTicks(
  group: WeatherSeriesKey,
  bounds: { min: number; max: number },
): AxisTick[] {
  const step = axisStep(group)
  const values: number[] = []
  const start = Math.ceil((bounds.min - 1e-9) / step) * step
  for (let value = start; value <= bounds.max + 1e-9; value += step) {
    values.push(Number(value.toFixed(6)))
  }
  const labelStride =
    group === 'precipitation'
      ? Math.max(1, Math.ceil(values.length / 14))
      : 1
  return values.map((value, index) => {
    const color =
      group === 'temperature'
        ? temperatureAxisColor(value, settings.value.temperatureColors)
        : group === 'wind'
          ? colorForValue('wind', value, colors.value)
          : settings.value.precipitationColor
    return {
      y: valueToY(
        value,
        bounds.min,
        bounds.max,
        PLOT_TOP,
        PLOT_HEIGHT,
      ),
      label:
        index % labelStride === 0 || index === values.length - 1
          ? formatTick(value)
          : '',
      color,
    }
  })
}

const preparedSeries = computed<PreparedSeries[]>(() => {
  const result: PreparedSeries[] = []
  for (const key of visibleSeries.value) {
    if (key === 'precipitation') continue
    const bounds = axisBounds(key)
    if (!bounds) continue
    const runs =
      key === 'temperature'
        ? []
        : buildColorRuns(
            props.profile.points,
            props.sharedMaxDistanceM,
            key,
            colors.value,
          )
    const stops =
      key === 'temperature'
        ? buildTemperatureGradientStops(
            props.profile.points,
            props.sharedMaxDistanceM,
            settings.value.temperatureColors,
          )
        : gradientStops(runs)
    result.push({
      key,
      stops,
      gradientId: `weather-combined-${uid}-${key}`,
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
      label:
        group === 'wind' && visibleInGroup.length > 1
          ? 'Vent / raf.'
          : labels[0] ?? WEATHER_SERIES_LABELS[group].short,
      color:
        group === 'precipitation'
          ? settings.value.precipitationColor
          : undefined,
      ticks: buildAxisTicks(group, bounds),
    })
  }
  return result
})

const axesLeft = computed(() => axisViews.value)

const plotLeft = computed(
  () => SIDE_PADDING + axesLeft.value.length * AXIS_COLUMN_WIDTH,
)

const totalWidth = computed(
  () =>
    plotLeft.value +
    plotWidth.value +
    SIDE_PADDING +
    ALTITUDE_AXIS_WIDTH,
)

const seriesData = computed<RenderedSeries[]>(() => {
  const result: RenderedSeries[] = []
  for (const series of preparedSeries.value) {
    const bounds = axisBounds(series.key)
    if (!bounds) continue
    const path = buildLinePath(
      props.profile.points,
      props.sharedMaxDistanceM,
      series.key,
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
      stroke: `url(#${series.gradientId})`,
    })
  }
  return result
})

const gradientSeries = computed(() => seriesData.value)
const lineSeries = computed(() => seriesData.value)

const precipitationBars = computed<PrecipitationBar[]>(() => {
  if (!visibleSeries.value.includes('precipitation')) return []
  const bounds = axisBounds('precipitation')
  if (!bounds) return []
  const maxDistance = Math.max(props.sharedMaxDistanceM, 1)
  const pixelsPerMeter = plotWidth.value / maxDistance
  const width = Math.max(
    1,
    Math.min(10, 500 * pixelsPerMeter * 0.7),
  )
  const bars: PrecipitationBar[] = []
  for (const point of props.profile.points) {
    if (
      point.precipitationMm === null ||
      point.precipitationMm <= 0
    ) {
      continue
    }
    const rawX =
      plotLeft.value + (point.distanceM / maxDistance) * plotWidth.value
    const x = Math.min(
      plotLeft.value + plotWidth.value - width,
      Math.max(plotLeft.value, rawX - width / 2),
    )
    const y = valueToY(
      point.precipitationMm,
      bounds.min,
      bounds.max,
      PLOT_TOP,
      PLOT_HEIGHT,
    )
    bars.push({
      distance: point.distanceM,
      x,
      y,
      width,
      height: Math.max(0, PLOT_BOTTOM - y),
    })
  }
  return bars
})

const precipitationArea = computed(() => {
  if (!visibleSeries.value.includes('precipitation')) return ''
  const bounds = axisBounds('precipitation')
  if (!bounds) return ''
  return buildSeriesAreaPath(
    props.profile.points,
    props.sharedMaxDistanceM,
    'precipitation',
    plotLeft.value,
    plotWidth.value,
    PLOT_TOP,
    PLOT_HEIGHT,
    bounds.min,
    bounds.max,
  )
})

const precipitationLine = computed(() => {
  if (!visibleSeries.value.includes('precipitation')) return ''
  const bounds = axisBounds('precipitation')
  if (!bounds) return ''
  return buildLinePath(
    props.profile.points,
    props.sharedMaxDistanceM,
    'precipitation',
    plotLeft.value,
    plotWidth.value,
    PLOT_TOP,
    PLOT_HEIGHT,
    bounds.min,
    bounds.max,
  )
})

const activeElevationSamples = computed<WeatherElevationSample[]>(() =>
  props.profile.elevationProfile.length > 1
    ? props.profile.elevationProfile
    : props.profile.points,
)

const elevationSamplesForBounds = computed<WeatherElevationSample[]>(() =>
  profilesForBounds.value.flatMap<WeatherElevationSample>(profile =>
    profile.elevationProfile.length > 1
      ? profile.elevationProfile
      : profile.points,
  ),
)

const resolvedElevationBounds = computed(() => {
  if (
    settings.value.elevationScale === 'manuel' &&
    settings.value.elevationMax > settings.value.elevationMin
  ) {
    return {
      min: settings.value.elevationMin,
      max: settings.value.elevationMax,
    }
  }
  const elevations = elevationSamplesForBounds.value
    .map(point => point.elevationM)
    .filter((value): value is number => value !== null)
  if (elevations.length < 2) return null
  const min = Math.min(...elevations)
  const max = Math.max(...elevations)
  if (max <= min) return null
  return { min, max }
})

const elevationArea = computed(() =>
  buildElevationArea(
    activeElevationSamples.value,
    props.sharedMaxDistanceM,
    plotLeft.value,
    plotWidth.value,
    PLOT_TOP,
    PLOT_HEIGHT,
    resolvedElevationBounds.value,
  ),
)

const altitudeTicks = computed<ElevationTick[]>(() => {
  const bounds = resolvedElevationBounds.value
  if (!bounds) return []
  const first =
    Math.ceil((bounds.min - 1e-9) / ALTITUDE_STEP_M) * ALTITUDE_STEP_M
  const ticks: ElevationTick[] = []
  for (
    let altitude = first;
    altitude <= bounds.max + 1e-9;
    altitude += ALTITUDE_STEP_M
  ) {
    ticks.push({
      altitude,
      y: valueToY(
        altitude,
        bounds.min,
        bounds.max,
        PLOT_TOP,
        PLOT_HEIGHT,
      ),
      label: Math.round(altitude).toLocaleString('fr-FR'),
    })
  }
  return ticks
})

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
  const maxDistance = Math.max(props.sharedMaxDistanceM, 1)
  const result: {
    distance: number
    x: number
    distanceLabel: string
    timeLabel: string | null
  }[] = []
  for (
    let distance = 0;
    distance <= maxDistance + 1e-6;
    distance += X_AXIS_STEP_M
  ) {
    let timeLabel: string | null = null
    if (distance <= props.profile.totalDistanceM + 1) {
      let closest = props.profile.points[0]
      let bestDelta = Number.POSITIVE_INFINITY
      for (const point of props.profile.points) {
        const delta = Math.abs(point.distanceM - distance)
        if (delta < bestDelta) {
          bestDelta = delta
          closest = point
        }
      }
      if (closest) timeLabel = passageClock(closest)
    }
    result.push({
      distance,
      x: plotLeft.value + (distance / maxDistance) * plotWidth.value,
      distanceLabel: `${(distance / 1000).toLocaleString('fr-FR', {
        maximumFractionDigits: 0,
      })} km`,
      timeLabel,
    })
  }
  return result
})

function axisX(index: number): number {
  return SIDE_PADDING + index * AXIS_COLUMN_WIDTH + AXIS_COLUMN_WIDTH - 4
}

function tickAnchor(
  index: number,
  count: number,
): 'start' | 'middle' | 'end' {
  if (index === 0) return 'start'
  if (index === count - 1) return 'end'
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
  font-size: 11px;
}

.weather-combined__time {
  fill: rgba(var(--v-theme-on-surface), 0.48);
}
</style>
