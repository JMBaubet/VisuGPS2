<template>
  <svg
    v-if="hasPath"
    class="weather-curve-chart"
    viewBox="0 0 320 100"
    preserveAspectRatio="none"
    aria-hidden="true"
  >
    <defs>
      <linearGradient
        v-for="gradient in gradients"
        :id="gradient.id"
        :key="gradient.id"
        gradientUnits="userSpaceOnUse"
        x1="4"
        y1="0"
        x2="316"
        y2="0"
      >
        <stop
          v-for="(stop, index) in gradient.stops"
          :key="`${gradient.id}-${index}`"
          :offset="stop.offset"
          :stop-color="stop.color"
        />
      </linearGradient>
    </defs>

    <path
      v-if="elevationArea"
      :d="elevationArea"
      :fill="elevationColor"
    />

    <path
      v-if="kind === 'precipitation' && precipitation.area"
      :d="precipitation.area"
      :fill="precipitationColor"
      :fill-opacity="precipitationOpacity"
    />

    <line
      x1="4"
      :y1="BASELINE_Y"
      x2="316"
      :y2="BASELINE_Y"
      class="weather-curve-chart__baseline"
    />

    <path
      v-for="path in paths"
      :key="path.id"
      :d="path.d"
      fill="none"
      :stroke="path.stroke"
      :stroke-dasharray="path.dash"
      :stroke-opacity="path.opacity"
      stroke-linecap="round"
      stroke-linejoin="round"
      stroke-width="2.2"
      vector-effect="non-scaling-stroke"
    />
  </svg>
</template>

<script setup lang="ts">
import { computed, useId } from 'vue'
import type { WeatherProfile } from '../../stores/weather'
import {
  buildColorRuns,
  buildElevationArea,
  buildLinePath,
  buildSeriesAreaPath,
  buildTemperatureGradientStops,
  computeBounds,
  gradientStops,
  GUST_LINE_DASH,
  type ColorRun,
  type GustLineStyle,
  type ThresholdColorSet,
  type WeatherSeriesKey,
} from '../../utils/weatherChart'

const props = defineProps<{
  profile: WeatherProfile
  kind: 'temperature' | 'wind' | 'precipitation'
  temperatureColors: string[]
  windColors: string[]
  elevationColor: string
  precipitationColor: string
  precipitationOpacity: number
  gustOpacity: number
  gustLineStyle: GustLineStyle
  elevationScale: 'auto' | 'manuel'
  elevationMin: number
  elevationMax: number
}>()

const uid = useId()
const PLOT_LEFT = 4
const PLOT_WIDTH = 312
const PLOT_TOP = 5
const BASELINE_Y = 92
const PLOT_HEIGHT = BASELINE_Y - PLOT_TOP

const colors = computed<ThresholdColorSet>(() => ({
  temperatureColors: props.temperatureColors,
  windColors: props.windColors,
  elevationColor: '',
}))

const elevationBounds = computed(() =>
  props.elevationScale === 'manuel' &&
  props.elevationMax > props.elevationMin
    ? { min: props.elevationMin, max: props.elevationMax }
    : null,
)

const elevationArea = computed(() =>
  buildElevationArea(
    props.profile.elevationProfile.length > 1
      ? props.profile.elevationProfile
      : props.profile.points,
    props.profile.totalDistanceM,
    PLOT_LEFT,
    PLOT_WIDTH,
    PLOT_TOP,
    BASELINE_Y - PLOT_TOP,
    elevationBounds.value,
  ),
)

const temperature = computed(() => {
  const values = props.profile.points.map(point => point.temperatureC)
  const bounds = computeBounds(values)
  const path =
    bounds === null
      ? ''
      : buildLinePath(
          props.profile.points,
          props.profile.totalDistanceM,
          'temperature',
          PLOT_LEFT,
          PLOT_WIDTH,
          PLOT_TOP,
          PLOT_HEIGHT,
          bounds.min,
          bounds.max,
        )
  return {
    path,
    bounds,
    stops: buildTemperatureGradientStops(
      props.profile.points,
      props.profile.totalDistanceM,
      props.temperatureColors,
    ),
  }
})

const wind = computed(() => {
  const values = [
    ...props.profile.points.map(point => point.windKmh),
    ...props.profile.points.map(point => point.windGustKmh),
  ]
  const bounds = computeBounds(values, true)
  const pathFor = (key: WeatherSeriesKey): string =>
    bounds === null
      ? ''
      : buildLinePath(
          props.profile.points,
          props.profile.totalDistanceM,
          key,
          PLOT_LEFT,
          PLOT_WIDTH,
          PLOT_TOP,
          PLOT_HEIGHT,
          bounds.min,
          bounds.max,
        )
  return {
    bounds,
    windPath: pathFor('wind'),
    gustPath: pathFor('gust'),
    windRuns: buildColorRuns(
      props.profile.points,
      props.profile.totalDistanceM,
      'wind',
      colors.value,
    ),
    gustRuns: buildColorRuns(
      props.profile.points,
      props.profile.totalDistanceM,
      'gust',
      colors.value,
    ),
  }
})

const precipitation = computed(() => {
  const values = props.profile.points.map(point => point.precipitationMm)
  const bounds = computeBounds(values, true)
  const path =
    bounds === null
      ? ''
      : buildLinePath(
          props.profile.points,
          props.profile.totalDistanceM,
          'precipitation',
          PLOT_LEFT,
          PLOT_WIDTH,
          PLOT_TOP,
          PLOT_HEIGHT,
          bounds.min,
          bounds.max,
        )
  return {
    path,
    bounds,
    area:
      bounds === null
        ? ''
        : buildSeriesAreaPath(
            props.profile.points,
            props.profile.totalDistanceM,
            'precipitation',
            PLOT_LEFT,
            PLOT_WIDTH,
            PLOT_TOP,
            PLOT_HEIGHT,
            bounds.min,
            bounds.max,
            BASELINE_Y,
          ),
  }
})

function runsGradient(
  suffix: string,
  runs: ColorRun[],
): { id: string; stops: { offset: number; color: string }[] } {
  return {
    id: `weather-chart-${uid}-${suffix}`,
    stops: gradientStops(runs),
  }
}

function stopsGradient(
  suffix: string,
  stops: { offset: number; color: string }[],
): { id: string; stops: { offset: number; color: string }[] } {
  return {
    id: `weather-chart-${uid}-${suffix}`,
    stops,
  }
}

const gradients = computed(() => {
  if (props.kind === 'temperature') {
    return [stopsGradient('temperature', temperature.value.stops)]
  }
  if (props.kind === 'wind') {
    return [
      runsGradient('wind', wind.value.windRuns),
      runsGradient('gust', wind.value.gustRuns),
    ]
  }
  return []
})

const paths = computed(() => {
  if (props.kind === 'temperature') {
    return temperature.value.path
      ? [
          {
            id: 'temperature',
            d: temperature.value.path,
            stroke: `url(#weather-chart-${uid}-temperature)`,
          },
        ]
      : []
  }
  if (props.kind === 'wind') {
    const result: {
      id: string
      d: string
      stroke: string
      dash?: string
      opacity?: number
    }[] = []
    if (wind.value.windPath) {
      result.push({
        id: 'wind',
        d: wind.value.windPath,
        stroke: `url(#weather-chart-${uid}-wind)`,
      })
    }
    if (wind.value.gustPath) {
      result.push({
        id: 'gust',
        d: wind.value.gustPath,
        stroke: `url(#weather-chart-${uid}-gust)`,
        dash: GUST_LINE_DASH[props.gustLineStyle],
        opacity: props.gustOpacity,
      })
    }
    return result
  }
  return precipitation.value.path
    ? [
        {
          id: 'precipitation',
          d: precipitation.value.path,
          stroke: props.precipitationColor,
        },
      ]
    : []
})

const hasPath = computed(() => paths.value.some(path => path.d.length > 0))
</script>

<style scoped>
.weather-curve-chart {
  display: block;
  width: 100%;
  height: 104px;
  overflow: visible;
}

.weather-curve-chart__baseline {
  stroke: rgba(var(--v-theme-on-surface), 0.12);
  stroke-width: 1;
  vector-effect: non-scaling-stroke;
}
</style>
