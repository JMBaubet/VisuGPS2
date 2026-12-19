<template>
  <div class="weather-combined">
    <div
      ref="scroller"
      class="weather-combined__scroller"
      @scroll="onPlotScroll"
    >
      <svg
        class="weather-combined__content"
        :width="totalWidth"
        :height="CHART_HEIGHT"
        :viewBox="`0 0 ${totalWidth} ${CHART_HEIGHT}`"
        role="img"
        aria-label="Courbes météo"
        @pointerdown="onChartPointerDown"
        @pointermove="onChartPointerMove"
        @pointerup="onChartPointerUp"
        @pointercancel="onChartPointerCancel"
        @lostpointercapture="onLostPointerCapture"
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
          :stroke-dasharray="
            series.key === 'gust'
              ? GUST_LINE_DASH[settings.gustLineStyle]
              : undefined
          "
          :stroke-opacity="
            series.key === 'gust' ? settings.gustOpacity : undefined
          "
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
    </div>

    <svg
      class="weather-combined__fixed-axis weather-combined__fixed-axis--left"
      :width="plotLeft"
      :height="CHART_HEIGHT"
      :viewBox="`0 0 ${plotLeft} ${CHART_HEIGHT}`"
      aria-hidden="true"
    >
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
    </svg>

    <svg
      class="weather-combined__fixed-axis weather-combined__fixed-axis--right"
      :width="RIGHT_AXIS_WIDTH"
      :height="CHART_HEIGHT"
      :viewBox="`0 0 ${RIGHT_AXIS_WIDTH} ${CHART_HEIGHT}`"
      :style="{ left: `${rightAxisLeft}px` }"
      aria-hidden="true"
    >
      <g v-if="altitudeTicks.length">
        <text
          x="6"
          :y="PLOT_TOP - 12"
          text-anchor="start"
          class="weather-combined__axis-label"
        >
          Alt. (m)
        </text>
        <text
          v-for="tick in altitudeTicks"
          :key="`altitude-label-${tick.altitude}`"
          x="6"
          :y="tick.y"
          text-anchor="start"
          dominant-baseline="middle"
          class="weather-combined__tick"
        >
          {{ tick.label }}
        </text>
      </g>
    </svg>

    <div
      v-if="tooltip"
      class="weather-combined__tooltip"
      :class="`weather-combined__tooltip--${tooltip.kind}`"
      :style="{
        left: `${tooltip.left}px`,
        top: `${tooltip.top}px`,
        width: `${tooltip.width}px`,
      }"
    >
      <span
        class="weather-combined__tooltip-arrow"
        :style="{ left: `${tooltip.arrowLeft}px` }"
      />
      <div class="weather-combined__tooltip-head">{{ tooltip.header }}</div>
      <div
        v-for="(row, index) in tooltip.rows"
        :key="`tooltip-${index}`"
        class="weather-combined__tooltip-row"
      >
        <span v-if="row.label" class="weather-combined__tooltip-label">
          {{ row.label }}
        </span>
        <span class="weather-combined__tooltip-value">{{ row.value }}</span>
      </div>
    </div>
  </div>
</template>

<script setup lang="ts">
import {
  computed,
  onMounted,
  onUnmounted,
  ref,
  useId,
  watch,
} from 'vue'
import type {
  WeatherProfile,
  WeatherProfilePoint,
} from '../../stores/weather'
import { useWeatherChartSettings } from '../../composables/useWeatherChartSettings'
import {
  buildColorRuns,
  buildElevationArea,
  buildLinePath,
  buildSeriesAreaPath,
  buildTemperatureGradientStops,
  colorForValue,
  computeBounds,
  GUST_LINE_DASH,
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
  selectedDistanceM?: number | null
  scrollLeft?: number
}>()

const emit = defineEmits<{
  'select-distance': [distanceM: number | null]
  'scroll-left': [value: number]
}>()

const uid = useId()
const { settings } = useWeatherChartSettings()
const scroller = ref<HTMLDivElement | null>(null)
const scrollLeftValue = ref(0)
const scrollerWidth = ref(0)
let resizeObserver: ResizeObserver | null = null

const PLOT_TOP = 28
const PLOT_HEIGHT = 220
const PLOT_BOTTOM = PLOT_TOP + PLOT_HEIGHT
const CHART_HEIGHT = PLOT_BOTTOM + 38
const SIDE_PADDING = 10
const AXIS_COLUMN_WIDTH = 48
const ALTITUDE_AXIS_WIDTH = 58
const RIGHT_AXIS_WIDTH = SIDE_PADDING + ALTITUDE_AXIS_WIDTH
const ALTITUDE_STEP_M = 500
const X_AXIS_STEP_M = 10_000
const TOOLTIP_WIDTH = 160
const TOOLTIP_TOP_OFFSET = 8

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

const rightAxisLeft = computed(() => {
  const plotRightInViewport =
    plotLeft.value + plotWidth.value - scrollLeftValue.value
  const pinned = scrollerWidth.value - RIGHT_AXIS_WIDTH
  return Math.max(
    plotLeft.value,
    Math.min(pinned, plotRightInViewport),
  )
})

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

interface TooltipRow {
  label: string
  value: string
}

function nearestProfilePoint(distanceM: number): WeatherProfilePoint | null {
  let closest: WeatherProfilePoint | null = null
  let bestDelta = Number.POSITIVE_INFINITY
  for (const point of props.profile.points) {
    const delta = Math.abs(point.distanceM - distanceM)
    if (delta < bestDelta) {
      bestDelta = delta
      closest = point
    }
  }
  return closest
}

function nearestMagnetLandmark(
  distanceM: number,
): WeatherProfilePoint | null {
  let closest: WeatherProfilePoint | null = null
  let bestDelta = Number.POSITIVE_INFINITY
  let bestIsSummit = false
  for (const point of props.profile.points) {
    if (!point.marker && !point.summit) continue
    const delta = Math.abs(point.distanceM - distanceM)
    if (delta >= 500) continue
    const isSummit = Boolean(point.summit)
    if (
      delta < bestDelta - 1e-9 ||
      (Math.abs(delta - bestDelta) <= 1e-9 &&
        isSummit &&
        !bestIsSummit)
    ) {
      bestDelta = delta
      bestIsSummit = isSummit
      closest = point
    }
  }
  return closest
}

const selectedPoint = computed<WeatherProfilePoint | null>(() => {
  if (
    props.selectedDistanceM === null ||
    props.selectedDistanceM === undefined
  ) {
    return null
  }
  const landmark = nearestMagnetLandmark(props.selectedDistanceM)
  if (landmark) return landmark
  return nearestProfilePoint(props.selectedDistanceM)
})

const tooltipAnchorDistance = computed<number | null>(() => {
  const raw = props.selectedDistanceM
  if (raw === null || raw === undefined) return null
  const landmark = nearestMagnetLandmark(raw)
  return landmark ? landmark.distanceM : raw
})

const selectedPointKind = computed<
  'regular' | 'summit' | 'extrapolated'
>(() => {
  const point = selectedPoint.value
  if (!point) return 'extrapolated'
  if (point.summit) return 'summit'
  if (point.marker) return 'regular'
  return 'extrapolated'
})

function formatTooltipValue(value: number | null): string {
  if (value === null) return '—'
  return value.toLocaleString('fr-FR', { maximumFractionDigits: 1 })
}

const tooltipRows = computed<TooltipRow[]>(() => {
  const point = selectedPoint.value
  if (!point) return []
  if (visibleSeries.value.includes('temperature')) {
    return [
      {
        label: '',
        value: `${formatTooltipValue(point.temperatureC)} °C`,
      },
    ]
  }
  if (visibleSeries.value.includes('wind')) {
    return [
      {
        label: 'Vent',
        value: `${formatTooltipValue(point.windKmh)} km/h`,
      },
      {
        label: 'Rafales',
        value: `${formatTooltipValue(point.windGustKmh)} km/h`,
      },
    ]
  }
  if (visibleSeries.value.includes('precipitation')) {
    return [
      {
        label: '',
        value: `${formatTooltipValue(point.precipitationMm)} mm/h`,
      },
    ]
  }
  return []
})

const tooltip = computed(() => {
  const point = selectedPoint.value
  const selectedDistance = tooltipAnchorDistance.value
  if (
    !point ||
    selectedDistance === null ||
    tooltipRows.value.length === 0
  ) {
    return null
  }
  const maxDistance = Math.max(props.sharedMaxDistanceM, 1)
  const contentX =
    plotLeft.value +
    (Math.min(maxDistance, Math.max(0, selectedDistance)) / maxDistance) *
      plotWidth.value
  const viewportX = contentX - scrollLeftValue.value
  const visibleWidth = rightAxisLeft.value
  const available = Math.max(80, visibleWidth - plotLeft.value - 8)
  const width = Math.min(TOOLTIP_WIDTH, available)
  const left = Math.min(
    Math.max(plotLeft.value + 4, visibleWidth - width - 4),
    Math.max(plotLeft.value + 4, viewportX - width / 2),
  )
  const header = `Km : ${(point.distanceM / 1000).toLocaleString(
    'fr-FR',
    { maximumFractionDigits: 1 },
  )} - ${passageClock(point).replace(':', 'h')}`
  return {
    left,
    top: PLOT_BOTTOM + TOOLTIP_TOP_OFFSET,
    width,
    header,
    rows: tooltipRows.value,
    kind: selectedPointKind.value,
    arrowLeft: Math.min(width - 8, Math.max(8, viewportX - left)),
  }
})

function measureScroller(): void {
  scrollerWidth.value = scroller.value?.clientWidth ?? 0
}

function onPlotScroll(): void {
  const element = scroller.value
  if (!element) return
  scrollLeftValue.value = element.scrollLeft
  emit('scroll-left', element.scrollLeft)
}

function ensureDistanceVisible(distanceM: number): void {
  const element = scroller.value
  if (!element) return
  const landmark = nearestMagnetLandmark(distanceM)
  const target = landmark ? landmark.distanceM : distanceM
  const maxDistance = Math.max(props.sharedMaxDistanceM, 1)
  const contentX =
    plotLeft.value +
    (Math.min(maxDistance, Math.max(0, target)) / maxDistance) *
      plotWidth.value
  const viewportX = contentX - element.scrollLeft
  const visibleWidth =
    rightAxisLeft.value - plotLeft.value
  const margin = Math.min(
    TOOLTIP_WIDTH / 2 + 12,
    Math.max(20, visibleWidth / 3),
  )
  const leftBound = plotLeft.value + margin
  const rightBound = rightAxisLeft.value - margin
  let delta = 0
  if (viewportX < leftBound) delta = viewportX - leftBound
  else if (viewportX > rightBound) delta = viewportX - rightBound
  if (Math.abs(delta) < 0.5) return
  const maxScroll = Math.max(0, element.scrollWidth - element.clientWidth)
  const next = Math.min(maxScroll, Math.max(0, element.scrollLeft + delta))
  if (Math.abs(next - element.scrollLeft) < 0.5) return
  element.scrollLeft = next
  scrollLeftValue.value = next
  emit('scroll-left', next)
}

let activePointerId: number | null = null

function pointerCoordinates(
  event: PointerEvent,
): { x: number; y: number; distance: number } | null {
  const svg = event.currentTarget as SVGSVGElement | null
  if (!svg) return null
  const rect = svg.getBoundingClientRect()
  if (rect.width <= 0 || rect.height <= 0) return null
  const x =
    ((event.clientX - rect.left) / rect.width) * totalWidth.value
  const y =
    ((event.clientY - rect.top) / rect.height) * CHART_HEIGHT
  const distance = Math.min(
    Math.max(props.sharedMaxDistanceM, 1),
    Math.max(
      0,
      ((x - plotLeft.value) / plotWidth.value) *
        Math.max(props.sharedMaxDistanceM, 1),
    ),
  )
  return { x, y, distance }
}

function onChartPointerDown(event: PointerEvent): void {
  if (event.button !== 0) return
  const coords = pointerCoordinates(event)
  if (!coords) return
  if (
    coords.x < plotLeft.value ||
    coords.x > plotLeft.value + plotWidth.value ||
    coords.y < PLOT_TOP ||
    coords.y > PLOT_BOTTOM
  ) {
    return
  }
  event.preventDefault()
  const svg = event.currentTarget as SVGSVGElement
  activePointerId = event.pointerId
  svg.setPointerCapture(event.pointerId)
  emit('select-distance', coords.distance)
  ensureDistanceVisible(coords.distance)
}

function onChartPointerMove(event: PointerEvent): void {
  if (activePointerId !== event.pointerId) return
  const coords = pointerCoordinates(event)
  if (!coords) return
  emit('select-distance', coords.distance)
  ensureDistanceVisible(coords.distance)
}

function clearPointerSelection(pointerId?: number): void {
  if (
    activePointerId === null ||
    (pointerId !== undefined && pointerId !== activePointerId)
  ) {
    return
  }
  activePointerId = null
  emit('select-distance', null)
}

function onChartPointerUp(event: PointerEvent): void {
  if (activePointerId !== event.pointerId) return
  const svg = event.currentTarget as SVGSVGElement
  if (svg.hasPointerCapture(event.pointerId)) {
    svg.releasePointerCapture(event.pointerId)
  }
  clearPointerSelection(event.pointerId)
}

function onChartPointerCancel(event: PointerEvent): void {
  clearPointerSelection(event.pointerId)
}

function onLostPointerCapture(event: PointerEvent): void {
  clearPointerSelection(event.pointerId)
}

watch(
  () => props.scrollLeft,
  value => {
    if (typeof value !== 'number') return
    const element = scroller.value
    if (!element) return
    if (Math.abs(element.scrollLeft - value) > 0.5) {
      element.scrollLeft = value
    }
    scrollLeftValue.value = element.scrollLeft
    measureScroller()
  },
)

onMounted(() => {
  const element = scroller.value
  if (element) {
    if (typeof props.scrollLeft === 'number') {
      element.scrollLeft = props.scrollLeft
      scrollLeftValue.value = props.scrollLeft
    }
    measureScroller()
    resizeObserver = new ResizeObserver(measureScroller)
    resizeObserver.observe(element)
  }
})

onUnmounted(() => {
  resizeObserver?.disconnect()
  resizeObserver = null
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
  position: relative;
  display: block;
  width: 100%;
}

.weather-combined__scroller {
  width: 100%;
  overflow-x: auto;
  overflow-y: hidden;
  cursor: crosshair;
  touch-action: none;
  user-select: none;
  scrollbar-width: none;
  -ms-overflow-style: none;
}

.weather-combined__scroller::-webkit-scrollbar {
  display: none;
}

.weather-combined__content {
  display: block;
}

.weather-combined__fixed-axis {
  position: absolute;
  top: 0;
  z-index: 2;
  background: rgb(var(--v-theme-surface));
  cursor: default;
}

.weather-combined__fixed-axis--left {
  left: 0;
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

.weather-combined__tooltip {
  position: absolute;
  z-index: 4;
  box-sizing: border-box;
  padding: 6px 10px 7px;
  border: 1.5px solid var(--tooltip-border);
  border-radius: 6px;
  background: rgb(var(--v-theme-surface));
  color: rgb(var(--v-theme-on-surface));
  text-align: center;
  pointer-events: none;
  box-shadow: 0 2px 8px rgba(0, 0, 0, 0.22);
}

.weather-combined__tooltip--regular {
  --tooltip-border: rgb(var(--v-theme-on-surface));
}

.weather-combined__tooltip--summit {
  --tooltip-border: #2196F3;
}

.weather-combined__tooltip--extrapolated {
  --tooltip-border: rgba(var(--v-theme-on-surface), 0.55);
}

.weather-combined__tooltip-arrow {
  position: absolute;
  top: -8px;
  width: 0;
  height: 0;
  border-right: 5px solid transparent;
  border-bottom: 8px solid var(--tooltip-border);
  border-left: 5px solid transparent;
  transform: translateX(-50%);
}

.weather-combined__tooltip-head {
  font-size: 9.5px;
  line-height: 1.25;
  color: rgba(var(--v-theme-on-surface), 0.65);
  white-space: nowrap;
}

.weather-combined__tooltip-row {
  display: flex;
  justify-content: center;
  gap: 4px;
  margin-top: 2px;
  font-size: 12.5px;
  font-weight: 700;
  line-height: 1.2;
  white-space: nowrap;
}

.weather-combined__tooltip-label {
  font-size: 10px;
  font-weight: 500;
  color: rgba(var(--v-theme-on-surface), 0.62);
}
</style>
