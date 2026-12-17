<template>
  <div class="weather-map">
    <div ref="mapContainer" class="weather-map__canvas" />

    <MapStyleWidget v-if="hasMapboxKey" view="weather" />

    <div v-if="missingKey" class="weather-map__center">
      <v-card
        class="weather-map__key-card"
        variant="tonal"
        max-width="430"
      >
        <v-icon icon="mdi-map-marker-off-outline" size="38" class="mb-2" />
        <p class="text-body-2">
          La carte Mapbox nécessite une clé. Renseignez
          <code>Systeme.Key.mapBox</code> dans les paramètres de la vue.
        </p>
      </v-card>
    </div>

    <div v-else-if="mapLoading" class="weather-map__center">
      <v-progress-circular
        :size="44"
        :width="4"
        color="primary"
        indeterminate
      />
    </div>

    <div
      v-if="hasMapboxKey && mapReady && notice"
      class="weather-map__notice"
      :class="`weather-map__notice--${notice.type}`"
    >
      <v-progress-circular
        v-if="notice.loading"
        :size="14"
        :width="2"
        color="white"
        indeterminate
      />
      <v-icon v-else :icon="notice.icon" size="16" />
      <span>{{ notice.text }}</span>
    </div>

    <div v-if="hasMapboxKey && mapReady" class="weather-map__legend">
      <div class="weather-map__legend-title">Couleur de la trace</div>
      <div
        class="weather-map__legend-bar"
        :style="{
          background: `linear-gradient(90deg, ${TRACE_TAILWIND_COLOR}, ${TRACE_CROSSWIND_COLOR}, ${TRACE_HEADWIND_COLOR})`,
        }"
      />
      <div class="weather-map__legend-labels">
        <span>Vent de dos</span>
        <span>Travers</span>
        <span>Vent de face</span>
      </div>
      <div class="weather-map__legend-caption">
        Composante de face, écrêtée à ±30 km/h
      </div>
      <div class="weather-map__legend-missing">
        <span
          class="weather-map__legend-missing-dot"
          :style="{ backgroundColor: TRACE_MISSING_COLOR }"
        />
        Vent calme ou donnée manquante
      </div>
    </div>
  </div>
</template>

<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref, shallowRef, watch } from 'vue'
import mapboxgl from 'mapbox-gl'
import type { ExpressionSpecification } from 'mapbox-gl'
import 'mapbox-gl/dist/mapbox-gl.css'
import { useSettingsStore } from '../../stores/settings'
import { useTracesStore } from '../../stores/traces'
import type { TracePoint, TraceVariant } from '../../stores/traces'
import type {
  WeatherProfile,
  WeatherProfilePoint,
} from '../../stores/weather'
import { useWeatherChartSettings } from '../../composables/useWeatherChartSettings'
import MapStyleWidget from '../map/MapStyleWidget.vue'
import { DEFAULT_MAP_STYLE_ID, styleUrlFor } from '../../utils/mapStyles'
import { applyMapRelief, MAP_3D_PITCH } from '../../utils/mapTheme'
import { windBand } from '../../utils/weatherChart'
import { weatherCodeDisplay } from '../../utils/weatherCodes'
import {
  buildTraceGradientStops,
  tracePositionAtDistance,
  TRACE_CROSSWIND_COLOR,
  TRACE_HEADWIND_COLOR,
  TRACE_MISSING_COLOR,
  TRACE_TAILWIND_COLOR,
} from '../../utils/weatherTrace'

const props = defineProps<{
  traceId: string
  variant: TraceVariant
  profile: WeatherProfile | null
  profileLoading: boolean
  profileError: string | null
}>()

const TRACE_SOURCE_ID = 'weather-trace'
const TRACE_CASING_LAYER_ID = 'weather-trace-casing'
const TRACE_LAYER_ID = 'weather-trace-line'
const MAP_CENTER: [number, number] = [2.6, 46.6]
const MAP_ZOOM = 5.5
const TRACE_WIDTH = 5.5
const TRACE_CASING_WIDTH = 9
const FIT_PADDING = 56

const settingsStore = useSettingsStore()
const tracesStore = useTracesStore()
const { settings: chartSettings } = useWeatherChartSettings()

const mapContainer = ref<HTMLDivElement | null>(null)
const map = shallowRef<mapboxgl.Map | null>(null)
const mapReady = ref(false)
const keyLoaded = ref(false)
const mapboxKey = ref('')
const tracePoints = shallowRef<TracePoint[]>([])
const traceLoading = ref(false)
const traceError = ref<string | null>(null)

const markers: mapboxgl.Marker[] = []
const windArrows: { element: HTMLElement; directionDeg: number }[] = []
let currentStyleUrl = ''
let fitPending = false
let alive = true
let traceRequestId = 0

const hasMapboxKey = computed(() => mapboxKey.value.length > 0)
const missingKey = computed(
  () => keyLoaded.value && mapboxKey.value.length === 0,
)
const mapLoading = computed(
  () =>
    !keyLoaded.value ||
    (hasMapboxKey.value && !mapReady.value),
)

const notice = computed<{
  type: 'info' | 'warning' | 'error'
  icon: string
  text: string
  loading: boolean
} | null>(() => {
  if (traceLoading.value) {
    return {
      type: 'info',
      icon: 'mdi-map-search-outline',
      text: 'Chargement de la trace…',
      loading: true,
    }
  }
  if (traceError.value) {
    return {
      type: 'error',
      icon: 'mdi-alert-circle-outline',
      text: traceError.value,
      loading: false,
    }
  }
  if (props.profileError) {
    return {
      type: 'warning',
      icon: 'mdi-alert-outline',
      text: props.profileError,
      loading: false,
    }
  }
  if (props.profileLoading) {
    return {
      type: 'info',
      icon: 'mdi-chart-line',
      text: 'Calcul des couleurs météo…',
      loading: true,
    }
  }
  if (!props.profile) {
    return {
      type: 'info',
      icon: 'mdi-information-outline',
      text: 'Prévisions indisponibles : la trace est affichée sans couleur météo.',
      loading: false,
    }
  }
  return null
})

const traceSourceData = computed<
  GeoJSON.FeatureCollection<GeoJSON.LineString>
>(() => {
  const coordinates: [number, number][] = tracePoints.value.map(point => [
    point.lon,
    point.lat,
  ])
  if (coordinates.length < 2) {
    return { type: 'FeatureCollection', features: [] }
  }
  return {
    type: 'FeatureCollection',
    features: [
      {
        type: 'Feature',
        properties: {},
        geometry: { type: 'LineString', coordinates },
      },
    ],
  }
})

const gradientStops = computed(() =>
  buildTraceGradientStops(tracePoints.value, props.profile),
)

const gradientExpression = computed<ExpressionSpecification>(() => {
  const expression: unknown[] = [
    'interpolate',
    ['linear'],
    ['line-progress'],
  ]
  const stops = gradientStops.value
  if (stops.length === 0) {
    expression.push(0, TRACE_MISSING_COLOR, 1, TRACE_MISSING_COLOR)
  } else {
    for (const stop of stops) {
      expression.push(stop.progress, stop.color)
    }
  }
  return expression as ExpressionSpecification
})

function styleSettingId(): string {
  const value = settingsStore.getParamDef('Carte.Style.weather.style')?.value
  return typeof value === 'string' ? value : DEFAULT_MAP_STYLE_ID
}

function mode3DSetting(): boolean {
  return (
    settingsStore.getParamDef('Carte.Style.weather.mode3D')?.value === true
  )
}

function whenMapReady(handler: () => void): void {
  if (mapReady.value && map.value) handler()
}

function ensureTraceLayers(instance: mapboxgl.Map): void {
  if (!instance.getSource(TRACE_SOURCE_ID)) {
    instance.addSource(TRACE_SOURCE_ID, {
      type: 'geojson',
      data: traceSourceData.value,
      lineMetrics: true,
    })
  }
  if (!instance.getLayer(TRACE_CASING_LAYER_ID)) {
    instance.addLayer({
      id: TRACE_CASING_LAYER_ID,
      type: 'line',
      source: TRACE_SOURCE_ID,
      layout: {
        'line-cap': 'round',
        'line-join': 'round',
      },
      paint: {
        'line-width': TRACE_CASING_WIDTH,
        'line-color': '#FFFFFF',
        'line-opacity': 0.9,
      },
    })
  }
  if (!instance.getLayer(TRACE_LAYER_ID)) {
    instance.addLayer({
      id: TRACE_LAYER_ID,
      type: 'line',
      source: TRACE_SOURCE_ID,
      layout: {
        'line-cap': 'round',
        'line-join': 'round',
      },
      paint: {
        'line-width': TRACE_WIDTH,
        'line-gradient': gradientExpression.value,
      },
    })
  }
}

function applyTrace(): void {
  const instance = map.value
  if (!instance || !mapReady.value) return
  ensureTraceLayers(instance)
  const source = instance.getSource(
    TRACE_SOURCE_ID,
  ) as mapboxgl.GeoJSONSource | undefined
  source?.setData(traceSourceData.value)
  if (instance.getLayer(TRACE_LAYER_ID)) {
    instance.setPaintProperty(
      TRACE_LAYER_ID,
      'line-gradient',
      gradientExpression.value,
    )
  }
}

function fitTrace(): void {
  const instance = map.value
  if (!instance || !mapReady.value) return
  if (tracePoints.value.length === 0) return
  const bounds = new mapboxgl.LngLatBounds()
  for (const point of tracePoints.value) {
    bounds.extend([point.lon, point.lat])
  }
  instance.fitBounds(bounds, {
    padding: FIT_PADDING,
    maxZoom: 16,
    duration: 0,
  })
}

function clearMarkers(): void {
  for (const marker of markers) marker.remove()
  markers.length = 0
  windArrows.length = 0
}

/** Couleur de texte lisible sur la pastille de force du vent. */
function contrastTextColor(background: string): string {
  const match = /^#([0-9a-f]{6})/i.exec(background.trim())
  if (!match) return '#FFFFFF'
  const value = Number.parseInt(match[1], 16)
  const red = (value >> 16) & 255
  const green = (value >> 8) & 255
  const blue = value & 255
  const luminance = (0.2126 * red + 0.7152 * green + 0.0722 * blue) / 255
  return luminance > 0.6 ? '#0F172A' : '#FFFFFF'
}

function windForceColor(speedKmh: number | null): string {
  if (speedKmh === null) return '#9E9E9E'
  const colors = chartSettings.value.windColors
  return colors[windBand(speedKmh)] ?? colors[0] ?? '#4CAF50FF'
}

function createWeatherMarkerElement(point: WeatherProfilePoint): {
  element: HTMLDivElement
  arrow: HTMLElement | null
  windDirectionDeg: number | null
} {
  const display = weatherCodeDisplay(point.weatherCode)
  const element = document.createElement('div')
  element.className = 'weather-map-marker'
  element.style.width = '36px'
  element.style.height = '36px'

  const temperature =
    point.temperatureC === null
      ? null
      : `${Math.round(point.temperatureC)}°C`
  const passage = point.passageLocal.slice(11, 16)
  element.title = [
    display.label,
    temperature ?? 'température indisponible',
    `passage ${passage}`,
    point.windKmh === null
      ? 'vent indisponible'
      : `vent ${Math.round(point.windKmh)} km/h`,
  ].join(' · ')
  element.setAttribute('aria-label', element.title)

  const circle = document.createElement('div')
  circle.style.width = '36px'
  circle.style.height = '36px'
  circle.style.borderRadius = '50%'
  circle.style.border = `2px solid ${display.color}`
  circle.style.background = '#FFFFFF'
  circle.style.display = 'flex'
  circle.style.alignItems = 'center'
  circle.style.justifyContent = 'center'
  circle.style.boxShadow = '0 1px 4px rgba(15, 23, 42, 0.35)'

  const icon = document.createElement('i')
  icon.className = `mdi ${display.icon}`
  icon.style.color = display.color
  icon.style.fontSize = '21px'
  icon.style.lineHeight = '1'
  circle.appendChild(icon)
  element.appendChild(circle)

  let badgeTop = 38
  if (temperature !== null) {
    const badge = document.createElement('span')
    badge.textContent = temperature
    badge.style.position = 'absolute'
    badge.style.top = `${badgeTop}px`
    badge.style.left = '50%'
    badge.style.transform = 'translateX(-50%)'
    badge.style.padding = '1px 5px'
    badge.style.borderRadius = '8px'
    badge.style.background = '#FFFFFF'
    badge.style.color = '#0F172A'
    badge.style.fontSize = '11px'
    badge.style.fontWeight = '700'
    badge.style.lineHeight = '1.4'
    badge.style.whiteSpace = 'nowrap'
    badge.style.boxShadow = '0 1px 3px rgba(15, 23, 42, 0.3)'
    element.appendChild(badge)
    badgeTop += 21
  }

  let arrow: HTMLElement | null = null
  if (point.windKmh !== null || point.windDirectionDeg !== null) {
    const background = windForceColor(point.windKmh)
    const foreground = contrastTextColor(background)
    const windBadge = document.createElement('span')
    windBadge.style.position = 'absolute'
    windBadge.style.top = `${badgeTop}px`
    windBadge.style.left = '50%'
    windBadge.style.transform = 'translateX(-50%)'
    windBadge.style.display = 'inline-flex'
    windBadge.style.alignItems = 'center'
    windBadge.style.gap = '3px'
    windBadge.style.padding = '1px 5px'
    windBadge.style.borderRadius = '8px'
    windBadge.style.background = background
    windBadge.style.color = foreground
    windBadge.style.fontSize = '10px'
    windBadge.style.fontWeight = '700'
    windBadge.style.lineHeight = '1.4'
    windBadge.style.whiteSpace = 'nowrap'
    windBadge.style.boxShadow = '0 1px 3px rgba(15, 23, 42, 0.3)'

    if (point.windDirectionDeg !== null) {
      arrow = document.createElement('i')
      arrow.className = 'mdi mdi-arrow-up-bold'
      arrow.style.display = 'inline-block'
      arrow.style.fontSize = '12px'
      arrow.style.lineHeight = '1'
      arrow.style.transformOrigin = 'center'
      const bearing = map.value?.getBearing() ?? 0
      arrow.style.transform = `rotate(${point.windDirectionDeg + 180 - bearing}deg)`
      windBadge.appendChild(arrow)
    }

    const value = document.createElement('span')
    value.textContent =
      point.windKmh === null
        ? '—'
        : `${Math.round(point.windKmh)} km/h`
    windBadge.appendChild(value)
    element.appendChild(windBadge)
  }

  return {
    element,
    arrow,
    windDirectionDeg: point.windDirectionDeg,
  }
}

function renderMarkers(): void {
  clearMarkers()
  const instance = map.value
  if (!instance || !mapReady.value || !props.profile) return
  if (tracePoints.value.length === 0) return

  for (const point of props.profile.points) {
    if (!point.marker) continue
    const position = tracePositionAtDistance(
      tracePoints.value,
      point.distanceM,
    )
    if (!position) continue
    const { element, arrow, windDirectionDeg } =
      createWeatherMarkerElement(point)
    const marker = new mapboxgl.Marker({ element, anchor: 'center' })
      .setLngLat(position)
      .addTo(instance)
    markers.push(marker)
    if (arrow && windDirectionDeg !== null) {
      windArrows.push({ element: arrow, directionDeg: windDirectionDeg })
    }
  }
}

/**
 * Oriente les flèches du vent selon le nord affiché par la carte. La direction
 * Open-Meteo est une provenance ; la flèche suit le flux (provenance + 180°).
 */
function updateWindArrows(): void {
  const bearing = map.value?.getBearing() ?? 0
  for (const entry of windArrows) {
    entry.element.style.transform = `rotate(${entry.directionDeg + 180 - bearing}deg)`
  }
}

function applyBaseStyle(): void {
  const instance = map.value
  if (!instance || !mapReady.value) return
  const url = styleUrlFor(styleSettingId())
  if (url === currentStyleUrl) return
  currentStyleUrl = url
  instance.setStyle(url, {
    diff: false,
    localFontFamily: undefined,
    localIdeographFontFamily: undefined,
  })
}

async function initializeMap(token: string): Promise<void> {
  if (!mapContainer.value || !alive) return
  mapboxgl.accessToken = token
  const mode3D = mode3DSetting()
  const styleUrl = styleUrlFor(styleSettingId())
  const instance = new mapboxgl.Map({
    container: mapContainer.value,
    style: styleUrl,
    center: MAP_CENTER,
    zoom: MAP_ZOOM,
    pitch: mode3D ? MAP_3D_PITCH : 0,
    bearing: 0,
    antialias: true,
  })
  currentStyleUrl = styleUrl
  map.value = instance

  instance.addControl(
    new mapboxgl.NavigationControl({ showCompass: true, visualizePitch: true }),
    'top-right',
  )
  instance.addControl(
    new mapboxgl.ScaleControl({ maxWidth: 100, unit: 'metric' }),
    'bottom-right',
  )
  instance.on('rotate', updateWindArrows)

  instance.on('error', event => {
    const message = event?.error?.message ?? ''
    if (/access token|401|403|token/i.test(message)) {
      console.warn('[Météo] clé Mapbox refusée :', message)
    } else if (message) {
      console.warn('[Mapbox]', message)
    }
  })

  instance.on('load', () => {
    mapReady.value = true
    ensureTraceLayers(instance)
    applyTrace()
    applyMapRelief(instance, mode3DSetting(), 0)
    renderMarkers()
    if (fitPending) {
      fitTrace()
      fitPending = false
    }
  })

  instance.on('style.load', () => {
    if (!mapReady.value) return
    if (instance.getSource(TRACE_SOURCE_ID)) return
    ensureTraceLayers(instance)
    applyTrace()
    if (mode3DSetting()) applyMapRelief(instance, true, 0)
  })
}

async function loadMapboxKey(): Promise<void> {
  try {
    const value = await settingsStore.getSettingValue('Systeme.Key.mapBox')
    if (!alive) return
    mapboxKey.value = typeof value === 'string' ? value.trim() : ''
  } catch (cause) {
    console.error('Lecture de la clé Mapbox météo impossible :', cause)
  } finally {
    keyLoaded.value = true
  }
  if (alive && mapboxKey.value) {
    await initializeMap(mapboxKey.value)
  }
}

async function loadTracePoints(): Promise<void> {
  const requestId = ++traceRequestId
  traceLoading.value = true
  traceError.value = null
  tracePoints.value = []
  if (mapReady.value) {
    applyTrace()
    renderMarkers()
  }

  if (!props.traceId) {
    traceLoading.value = false
    return
  }

  try {
    const points = await tracesStore.getTracePoints(
      props.traceId,
      props.variant,
    )
    if (!alive || requestId !== traceRequestId) return
    tracePoints.value = points
    if (mapReady.value) {
      applyTrace()
      renderMarkers()
      fitTrace()
    } else {
      fitPending = true
    }
  } catch (cause) {
    if (!alive || requestId !== traceRequestId) return
    traceError.value =
      cause instanceof Error ? cause.message : String(cause)
  } finally {
    if (requestId === traceRequestId) traceLoading.value = false
  }
}

function destroyMap(): void {
  clearMarkers()
  if (map.value) {
    map.value.remove()
    map.value = null
  }
  mapReady.value = false
  currentStyleUrl = ''
  fitPending = false
}

onMounted(() => {
  void loadMapboxKey()
  void loadTracePoints()
})

onUnmounted(() => {
  alive = false
  traceRequestId += 1
  destroyMap()
})

watch(
  () => [props.traceId, props.variant] as const,
  () => {
    void loadTracePoints()
  },
)

watch(
  () => props.profile,
  () => {
    applyTrace()
    renderMarkers()
  },
)

watch(
  () => settingsStore.getParamDef('Carte.Style.weather.style')?.value,
  () => whenMapReady(applyBaseStyle),
)

watch(
  () => settingsStore.getParamDef('Carte.Style.weather.mode3D')?.value,
  value => {
    whenMapReady(() => {
      const instance = map.value
      if (instance) applyMapRelief(instance, value === true)
    })
  },
)

watch(
  () => chartSettings.value.windColors,
  () => {
    renderMarkers()
  },
)
</script>

<style scoped>
.weather-map {
  position: relative;
  width: 100%;
  height: 100%;
  min-height: 0;
  overflow: hidden;
  background: rgb(var(--v-theme-surface));
}

.weather-map__canvas {
  position: absolute;
  inset: 0;
}

.weather-map__center {
  position: absolute;
  inset: 0;
  z-index: 4;
  display: flex;
  align-items: center;
  justify-content: center;
  padding: 24px;
  pointer-events: none;
}

.weather-map__key-card {
  max-width: 430px;
  padding: 24px;
  text-align: center;
  pointer-events: auto;
}

.weather-map__notice {
  position: absolute;
  top: 12px;
  left: 12px;
  z-index: 5;
  display: flex;
  align-items: flex-start;
  gap: 7px;
  max-width: min(420px, calc(100% - 120px));
  padding: 6px 10px;
  border: 1px solid rgba(255, 255, 255, 0.18);
  border-radius: 7px;
  background: rgba(15, 23, 42, 0.9);
  color: #FFFFFF;
  font-size: 0.76rem;
  line-height: 1.35;
  box-shadow: 0 2px 8px rgba(15, 23, 42, 0.25);
}

.weather-map__notice--warning {
  border-color: rgba(255, 193, 7, 0.7);
}

.weather-map__notice--error {
  border-color: rgba(244, 67, 54, 0.8);
}

.weather-map__legend {
  position: absolute;
  bottom: 16px;
  left: 16px;
  z-index: 5;
  width: 228px;
  padding: 9px 11px 8px;
  border: 1px solid rgba(255, 255, 255, 0.18);
  border-radius: 8px;
  background: rgba(15, 23, 42, 0.9);
  color: #FFFFFF;
  box-shadow: 0 2px 8px rgba(15, 23, 42, 0.25);
}

.weather-map__legend-title {
  font-size: 0.7rem;
  font-weight: 700;
  letter-spacing: 0.02em;
  text-transform: uppercase;
  opacity: 0.75;
}

.weather-map__legend-bar {
  height: 8px;
  margin-top: 6px;
  border-radius: 4px;
}

.weather-map__legend-labels {
  display: flex;
  justify-content: space-between;
  margin-top: 4px;
  font-size: 0.67rem;
  opacity: 0.9;
}

.weather-map__legend-caption {
  margin-top: 4px;
  font-size: 0.6rem;
  opacity: 0.62;
}

.weather-map__legend-missing {
  display: flex;
  align-items: center;
  gap: 5px;
  margin-top: 5px;
  font-size: 0.65rem;
  opacity: 0.75;
}

.weather-map__legend-missing-dot {
  width: 8px;
  height: 8px;
  border-radius: 50%;
}
</style>
