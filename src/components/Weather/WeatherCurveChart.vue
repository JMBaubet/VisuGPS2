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
      <filter :id="glowId" x="-20%" y="-20%" width="140%" height="140%">
        <feGaussianBlur stdDeviation="2" />
      </filter>
    </defs>

    <path
      v-if="elevationArea"
      :d="elevationArea"
      :fill="elevationColor"
    />

    <line
      x1="4"
      :y1="BASELINE_Y"
      x2="316"
      :y2="BASELINE_Y"
      class="weather-curve-chart__baseline"
    />

    <path
      v-for="halo in haloPaths"
      :key="`halo-${halo.id}`"
      :d="halo.d"
      fill="none"
      :stroke="halo.color"
      stroke-linecap="round"
      stroke-linejoin="round"
      stroke-width="8"
      stroke-opacity="0.5"
      vector-effect="non-scaling-stroke"
      :filter="`url(#${glowId})`"
      pointer-events="none"
    />

    <path
      v-for="path in paths"
      :key="path.id"
      :d="path.d"
      fill="none"
      :stroke="path.stroke"
      :stroke-dasharray="path.dashed ? '5 4' : undefined"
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
  computeBounds,
  gradientStops,
  TEMPERATURE_HALO_COLOR,
  WIND_HALO_COLOR,
  type ColorRun,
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
  elevationScale: 'auto' | 'manuel'
  elevationMin: number
  elevationMax: number
}>()

const uid = useId()
const glowId = `weather-chart-glow-${uid}`
const PLOT_LEFT = 4
const PLOT_WIDTH = 312
const PLOT_TOP = 5
const PLOT_HEIGHT = 78
const BASELINE_Y = 92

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
    runs: buildColorRuns(
      props.profile.points,
      props.profile.totalDistanceM,
      'temperature',
      colors.value,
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
  return { path, bounds }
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

const gradients = computed(() => {
  if (props.kind === 'temperature') {
    return [runsGradient('temperature', temperature.value.runs)]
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
            dashed: false,
          },
        ]
      : []
  }
  if (props.kind === 'wind') {
    const result: {
      id: string
      d: string
      stroke: string
      dashed: boolean
    }[] = []
    if (wind.value.windPath) {
      result.push({
        id: 'wind',
        d: wind.value.windPath,
        stroke: `url(#weather-chart-${uid}-wind)`,
        dashed: false,
      })
    }
    if (wind.value.gustPath) {
      result.push({
        id: 'gust',
        d: wind.value.gustPath,
        stroke: `url(#weather-chart-${uid}-gust)`,
        dashed: true,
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
          dashed: false,
        },
      ]
    : []
})

const hasPath = computed(() => paths.value.some(path => path.d.length > 0))

const haloPaths = computed(() => {
  if (props.kind === 'precipitation') return []
  const color =
    props.kind === 'temperature'
      ? TEMPERATURE_HALO_COLOR
      : WIND_HALO_COLOR
  return paths.value.map(path => ({
    id: path.id,
    d: path.d,
    color,
  }))
})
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
