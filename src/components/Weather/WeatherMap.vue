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
      <div class="weather-map__trace-ramps">
        <div
          v-for="direction in TRACE_WIND_DIRECTIONS"
          :key="direction.key"
          class="weather-map__trace-ramp"
        >
          <span class="weather-map__trace-ramp-label">
            {{ direction.label }}
          </span>
          <span
            class="weather-map__trace-ramp-bar"
            :style="{ background: direction.gradient }"
          />
        </div>
      </div>
      <div class="weather-map__legend-caption">
        Teinte : direction relative · intensité : force (paliers de 10 km/h)
      </div>
      <div class="weather-map__legend-missing">
        <span
          class="weather-map__legend-missing-dot"
          :style="{ backgroundColor: TRACE_MISSING_COLOR }"
        />
        Vent calme ou donnée manquante
      </div>
      <div class="weather-map__marker-mode">
        <div class="weather-map__legend-title">Mini-widgets</div>
        <input
          class="weather-map__marker-slider"
          type="range"
          min="0"
          max="2"
          step="1"
          :value="markerModeIndex"
          aria-label="Contenu des mini-widgets"
          @input="onMarkerModeInput"
        >
        <div class="weather-map__marker-mode-labels">
          <span>Widget complet</span>
          <span>Vent seul</span>
          <span>Aucun widget</span>
        </div>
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
import { temperatureBand, windBand } from '../../utils/weatherChart'
import { weatherCodeDisplay } from '../../utils/weatherCodes'
import {
  buildTraceGradientStops,
  tracePositionAtDistance,
  TRACE_MISSING_COLOR,
  TRACE_WIND_DIRECTIONS,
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
const LEADER_SOURCE_ID = 'weather-leaders'
const LEADER_CASING_LAYER_ID = 'weather-leaders-casing'
const LEADER_LAYER_ID = 'weather-leaders-line'
const LEADER_DOT_LAYER_ID = 'weather-leaders-dot'
const MAP_CENTER: [number, number] = [2.6, 46.6]
const MAP_ZOOM = 5.5
const TRACE_WIDTH = 5.5
const TRACE_CASING_WIDTH = 9
const FIT_PADDING = 56
const LABEL_GAP = 8
const LABEL_MARGIN = 5
const LABEL_STEP = 30
const LABEL_MAX_RINGS = 60
const MAP_EDGE_MARGIN = 8

const LABEL_ANGLES = [270, 90, 0, 180, 225, 315, 135, 45]

interface MarkerEntry {
  marker: mapboxgl.Marker
  element: HTMLDivElement
  point: [number, number]
  distanceM: number
  summit: boolean
}

interface ScreenRect {
  left: number
  top: number
  right: number
  bottom: number
}

interface LabelCandidate {
  centerX: number
  centerY: number
  rect: ScreenRect
}

interface TraceOccupancy {
  cols: number
  rows: number
  cellSize: number
  cells: Uint8Array
}

const settingsStore = useSettingsStore()
const tracesStore = useTracesStore()
const { settings: chartSettings } = useWeatherChartSettings()

const MARKER_MODES = ['complet', 'vent', 'aucun'] as const
type MapMarkerMode = (typeof MARKER_MODES)[number]

const mapMarkerMode = computed<MapMarkerMode>(() => {
  const value = settingsStore.getParamDef(
    'Weather.Visualisation.Marqueurs.contenu',
  )?.value
  return value === 'vent' || value === 'aucun' ? value : 'complet'
})

const markerModeIndex = computed(() =>
  Math.max(0, MARKER_MODES.indexOf(mapMarkerMode.value)),
)

async function setMarkerMode(mode: MapMarkerMode): Promise<void> {
  if (mode === mapMarkerMode.value) return
  try {
    await settingsStore.updateSetting(
      'Weather.Visualisation.Marqueurs.contenu',
      mode,
    )
  } catch (cause) {
    console.error('Modification du contenu des mini-widgets impossible :', cause)
  }
}

function onMarkerModeInput(event: Event): void {
  const index = Number((event.target as HTMLInputElement).value)
  const mode = MARKER_MODES[index]
  if (mode) void setMarkerMode(mode)
}

const mapContainer = ref<HTMLDivElement | null>(null)
const map = shallowRef<mapboxgl.Map | null>(null)
const mapReady = ref(false)
const keyLoaded = ref(false)
const mapboxKey = ref('')
const tracePoints = shallowRef<TracePoint[]>([])
const traceLoading = ref(false)
const traceError = ref<string | null>(null)

const markerEntries: MarkerEntry[] = []
const windArrows: { element: HTMLElement; directionDeg: number }[] = []
let currentStyleUrl = ''
let fitPending = false
let alive = true
let traceRequestId = 0
let layoutFrame: number | null = null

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
  ensureLeaderLayers(instance)
}

function ensureLeaderLayers(instance: mapboxgl.Map): void {
  if (!instance.getSource(LEADER_SOURCE_ID)) {
    instance.addSource(LEADER_SOURCE_ID, {
      type: 'geojson',
      data: { type: 'FeatureCollection', features: [] },
    })
  }
  if (!instance.getLayer(LEADER_CASING_LAYER_ID)) {
    instance.addLayer({
      id: LEADER_CASING_LAYER_ID,
      type: 'line',
      source: LEADER_SOURCE_ID,
      filter: ['==', ['geometry-type'], 'LineString'],
      layout: { 'line-cap': 'round', 'line-join': 'round' },
      paint: {
        'line-width': 3.2,
        'line-color': 'rgba(15, 23, 42, 0.48)',
      },
    })
  }
  if (!instance.getLayer(LEADER_LAYER_ID)) {
    instance.addLayer({
      id: LEADER_LAYER_ID,
      type: 'line',
      source: LEADER_SOURCE_ID,
      filter: ['==', ['geometry-type'], 'LineString'],
      layout: { 'line-cap': 'round', 'line-join': 'round' },
      paint: {
        'line-width': 1.4,
        'line-color': '#FFFFFF',
        'line-opacity': 0.95,
      },
    })
  }
  if (!instance.getLayer(LEADER_DOT_LAYER_ID)) {
    instance.addLayer({
      id: LEADER_DOT_LAYER_ID,
      type: 'circle',
      source: LEADER_SOURCE_ID,
      filter: ['==', ['geometry-type'], 'Point'],
      paint: {
        'circle-radius': 3.2,
        'circle-color': '#FFFFFF',
        'circle-stroke-color': '#0F172A',
        'circle-stroke-width': 1.2,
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
  for (const entry of markerEntries) entry.marker.remove()
  markerEntries.length = 0
  windArrows.length = 0
  if (mapReady.value) updateLeaderData([])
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
  const windOnly = mapMarkerMode.value === 'vent'
  const element = document.createElement('div')
  const markerClasses = ['weather-marker']
  if (windOnly) markerClasses.push('weather-marker--wind-only')
  if (point.summit) markerClasses.push('weather-marker--summit')
  element.className = markerClasses.join(' ')

  const temperature =
    point.temperatureC === null
      ? '—'
      : `${Math.round(point.temperatureC)}°C`
  const precipitation =
    point.precipitationMm === null
      ? '—'
      : `${point.precipitationMm.toFixed(1)} mm/h`
  const wind =
    point.windKmh === null
      ? '—'
      : `${Math.round(point.windKmh)} km/h`
  const gust =
    point.windGustKmh === null
      ? '—'
      : `Raf. ${Math.round(point.windGustKmh)} km/h`
  const distanceKm = Math.round(point.distanceM / 1000)
  const passage = point.passageLocal.slice(11, 16)
  const passageLabel = passage.replace(':', 'h')
  const temperatureColor =
    point.temperatureC === null
      ? null
      : chartSettings.value.temperatureColors[
          temperatureBand(point.temperatureC)
        ] ?? null
  const showPrecipitation =
    point.precipitationMm !== null && point.precipitationMm > 0
  const titleParts = windOnly
    ? [`vent ${wind}`, `rafales ${gust}`]
    : [
        display.label,
        `km ${distanceKm}`,
        `température ${temperature}`,
        ...(showPrecipitation ? [`précipitations ${precipitation}`] : []),
        `vent ${wind}`,
        `rafales ${gust}`,
        `passage ${passage}`,
      ]
  if (point.summit) titleParts.unshift('sommet')
  element.title = titleParts.join(' · ')
  element.setAttribute('aria-label', element.title)

  if (point.summit) {
    const summitBadge = document.createElement('div')
    summitBadge.className = 'weather-marker__summit'
    const summitIcon = document.createElement('i')
    summitIcon.className = 'mdi mdi-image-filter-hdr'
    summitIcon.setAttribute('aria-hidden', 'true')
    const summitLabel = document.createElement('span')
    summitLabel.textContent = 'Sommet'
    summitBadge.append(summitIcon, summitLabel)
    element.appendChild(summitBadge)
  }

  const body = document.createElement('div')
  body.className = 'weather-marker__body'

  if (!windOnly) {
    const weatherColumn = document.createElement('div')
    weatherColumn.className = 'weather-marker__column'
    const iconCircle = document.createElement('div')
    iconCircle.className = 'weather-marker__weather-icon'
    iconCircle.style.borderColor = display.color

    const icon = document.createElement('i')
    icon.className = `mdi ${display.icon}`
    icon.style.color = display.color
    iconCircle.appendChild(icon)
    weatherColumn.appendChild(iconCircle)

    const temperatureElement = document.createElement('div')
    temperatureElement.className = 'weather-marker__temperature'
    temperatureElement.textContent = temperature
    if (temperatureColor !== null) {
      temperatureElement.style.color = temperatureColor
    }
    weatherColumn.appendChild(temperatureElement)

    if (showPrecipitation) {
      const precipitationElement = document.createElement('div')
      precipitationElement.className = 'weather-marker__precip'
      precipitationElement.textContent = precipitation
      weatherColumn.appendChild(precipitationElement)
    }
    body.appendChild(weatherColumn)
  }

  const windColumn = document.createElement('div')
  windColumn.className = 'weather-marker__column'
  const windCircle = document.createElement('div')
  windCircle.className = 'weather-marker__wind-arrow'
  const forceColor = windForceColor(point.windKmh)
  windCircle.style.background = forceColor
  windCircle.style.color = contrastTextColor(forceColor)
  windCircle.style.borderColor = windForceColor(point.windGustKmh)
  let arrow: HTMLElement | null = null
  if (point.windDirectionDeg !== null) {
    arrow = document.createElement('i')
    arrow.className = 'mdi mdi-arrow-up-bold weather-marker__arrow'
    const bearing = map.value?.getBearing() ?? 0
    arrow.style.transform = `rotate(${point.windDirectionDeg + 180 - bearing}deg)`
    windCircle.appendChild(arrow)
  } else {
    const unknownDirection = document.createElement('span')
    unknownDirection.className = 'weather-marker__arrow weather-marker__arrow--unknown'
    unknownDirection.textContent = '—'
    windCircle.appendChild(unknownDirection)
  }
  windColumn.appendChild(windCircle)

  const windElement = document.createElement('div')
  windElement.className = 'weather-marker__wind'
  windElement.textContent = wind
  windColumn.appendChild(windElement)

  const gustElement = document.createElement('div')
  gustElement.className = 'weather-marker__gust'
  gustElement.textContent = gust
  windColumn.appendChild(gustElement)
  body.appendChild(windColumn)
  element.appendChild(body)

  //if (!windOnly) {
    const distanceElement = document.createElement('div')
    distanceElement.className = 'weather-marker__distance'
    distanceElement.textContent = `Km ${distanceKm} - ${passageLabel}`
    element.appendChild(distanceElement)
  //}

  return {
    element,
    arrow,
    windDirectionDeg: point.windDirectionDeg,
  }
}

function renderMarkers(): void {
  clearMarkers()
  if (mapMarkerMode.value === 'aucun') return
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
    markerEntries.push({
      marker,
      element,
      point: position,
      distanceM: point.distanceM,
      summit: point.summit,
    })
    if (arrow && windDirectionDeg !== null) {
      windArrows.push({ element: arrow, directionDeg: windDirectionDeg })
    }
  }
  scheduleMarkerLayout()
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

function updateLeaderData(features: GeoJSON.Feature[]): void {
  const instance = map.value
  if (!instance || !mapReady.value) return
  ensureLeaderLayers(instance)
  const source = instance.getSource(
    LEADER_SOURCE_ID,
  ) as mapboxgl.GeoJSONSource | undefined
  if (!source) return
  const collection: GeoJSON.FeatureCollection = {
    type: 'FeatureCollection',
    features,
  }
  source.setData(collection)
}

function rectsOverlap(
  first: ScreenRect,
  second: ScreenRect,
  margin = 0,
): boolean {
  return (
    first.left < second.right + margin &&
    first.right + margin > second.left &&
    first.top < second.bottom + margin &&
    first.bottom + margin > second.top
  )
}

function rectContains(rect: ScreenRect, x: number, y: number): boolean {
  return (
    x >= rect.left - 2 &&
    x <= rect.right + 2 &&
    y >= rect.top - 2 &&
    y <= rect.bottom + 2
  )
}

function getMapObstacles(): ScreenRect[] {
  const container = mapContainer.value
  const root = container?.parentElement
  if (!container || !root) return []
  const mapRect = container.getBoundingClientRect()
  const nodes = root.querySelectorAll(
    '.weather-map__notice, .weather-map__legend, .map-style-widget, ' +
      '.mapboxgl-ctrl-top-right, .mapboxgl-ctrl-bottom-right, ' +
      '.mapboxgl-ctrl-bottom-left',
  )
  const obstacles: ScreenRect[] = []
  for (const node of nodes) {
    const bounds = node.getBoundingClientRect()
    if (bounds.width < 1 || bounds.height < 1) continue
    if (bounds.right < mapRect.left || bounds.left > mapRect.right) continue
    if (bounds.bottom < mapRect.top || bounds.top > mapRect.bottom) continue
    obstacles.push({
      left: bounds.left - mapRect.left - 4,
      top: bounds.top - mapRect.top - 4,
      right: bounds.right - mapRect.left + 4,
      bottom: bounds.bottom - mapRect.top + 4,
    })
  }
  return obstacles
}

function buildTraceOccupancy(
  instance: mapboxgl.Map,
  viewportWidth: number,
  viewportHeight: number,
): TraceOccupancy | null {
  if (tracePoints.value.length < 2) return null
  const cellSize = 8
  const cols = Math.ceil(viewportWidth / cellSize)
  const rows = Math.ceil(viewportHeight / cellSize)
  if (cols <= 0 || rows <= 0) return null
  const cells = new Uint8Array(cols * rows)
  for (const tracePoint of tracePoints.value) {
    const screen = instance.project([tracePoint.lon, tracePoint.lat])
    if (
      screen.x < -cellSize ||
      screen.y < -cellSize ||
      screen.x > viewportWidth + cellSize ||
      screen.y > viewportHeight + cellSize
    ) {
      continue
    }
    const centerCol = Math.floor(screen.x / cellSize)
    const centerRow = Math.floor(screen.y / cellSize)
    for (let row = centerRow - 1; row <= centerRow + 1; row++) {
      if (row < 0 || row >= rows) continue
      for (let col = centerCol - 1; col <= centerCol + 1; col++) {
        if (col < 0 || col >= cols) continue
        cells[row * cols + col] = 1
      }
    }
  }
  return { cols, rows, cellSize, cells }
}

function rectHitsTrace(rect: ScreenRect, occupancy: TraceOccupancy): boolean {
  const left = Math.max(0, Math.floor(rect.left / occupancy.cellSize))
  const right = Math.min(
    occupancy.cols - 1,
    Math.floor(rect.right / occupancy.cellSize),
  )
  const top = Math.max(0, Math.floor(rect.top / occupancy.cellSize))
  const bottom = Math.min(
    occupancy.rows - 1,
    Math.floor(rect.bottom / occupancy.cellSize),
  )
  if (left > right || top > bottom) return false
  for (let row = top; row <= bottom; row++) {
    for (let col = left; col <= right; col++) {
      if (occupancy.cells[row * occupancy.cols + col] === 1) return true
    }
  }
  return false
}

function findLabelCandidate(
  width: number,
  height: number,
  anchorX: number,
  anchorY: number,
  placed: ScreenRect[],
  anchors: { x: number; y: number }[],
  obstacles: ScreenRect[],
  viewportWidth: number,
  viewportHeight: number,
  avoidObstacles: boolean,
  avoidAnchors: boolean,
  traceOccupancy: TraceOccupancy | null,
  avoidTrace: boolean,
): LabelCandidate | null {
  const halfWidth = width / 2
  const halfHeight = height / 2
  for (let ring = 0; ring <= LABEL_MAX_RINGS; ring++) {
    for (const angleDeg of LABEL_ANGLES) {
      const angle = (angleDeg * Math.PI) / 180
      const ux = Math.cos(angle)
      const uy = Math.sin(angle)
      const base =
        Math.abs(ux) * halfWidth +
        Math.abs(uy) * halfHeight +
        LABEL_GAP
      const distance = base + ring * LABEL_STEP
      const centerX = anchorX + ux * distance
      const centerY = anchorY + uy * distance
      const rect: ScreenRect = {
        left: centerX - halfWidth,
        top: centerY - halfHeight,
        right: centerX + halfWidth,
        bottom: centerY + halfHeight,
      }
      if (
        rect.left < MAP_EDGE_MARGIN ||
        rect.top < MAP_EDGE_MARGIN ||
        rect.right > viewportWidth - MAP_EDGE_MARGIN ||
        rect.bottom > viewportHeight - MAP_EDGE_MARGIN
      ) {
        continue
      }
      if (placed.some(other => rectsOverlap(rect, other, LABEL_MARGIN))) {
        continue
      }
      if (
        avoidObstacles &&
        obstacles.some(other => rectsOverlap(rect, other, 0))
      ) {
        continue
      }
      if (
        avoidAnchors &&
        anchors.some(anchor => rectContains(rect, anchor.x, anchor.y))
      ) {
        continue
      }
      if (
        avoidTrace &&
        traceOccupancy &&
        rectHitsTrace(rect, traceOccupancy)
      ) {
        continue
      }
      return { centerX, centerY, rect }
    }
  }
  return null
}

function layoutMarkers(): void {
  const instance = map.value
  if (!instance || !mapReady.value) return
  if (markerEntries.length === 0) {
    updateLeaderData([])
    return
  }

  const container = instance.getContainer()
  const viewportWidth = container.clientWidth
  const viewportHeight = container.clientHeight
  const visibleEntries: {
    entry: MarkerEntry
    sx: number
    sy: number
    width: number
    height: number
  }[] = []

  for (const entry of markerEntries) {
    const screen = instance.project(entry.point)
    const visible =
      screen.x >= 0 &&
      screen.x <= viewportWidth &&
      screen.y >= 0 &&
      screen.y <= viewportHeight
    entry.element.style.display = visible ? '' : 'none'
    if (!visible) continue
    visibleEntries.push({
      entry,
      sx: screen.x,
      sy: screen.y,
      width: entry.element.offsetWidth || 156,
      height: entry.element.offsetHeight || 98,
    })
  }

  visibleEntries.sort((first, second) => {
    if (first.entry.summit !== second.entry.summit) {
      return first.entry.summit ? -1 : 1
    }
    return first.entry.distanceM - second.entry.distanceM
  })
  const obstacles = getMapObstacles()
  const traceOccupancy = buildTraceOccupancy(
    instance,
    viewportWidth,
    viewportHeight,
  )
  const anchors = visibleEntries.map(entry => ({
    x: entry.sx,
    y: entry.sy,
  }))
  const placed: ScreenRect[] = []
  const features: GeoJSON.Feature[] = []

  for (const item of visibleEntries) {
    const candidate =
      findLabelCandidate(
        item.width,
        item.height,
        item.sx,
        item.sy,
        placed,
        anchors,
        obstacles,
        viewportWidth,
        viewportHeight,
        true,
        true,
        traceOccupancy,
        true,
      ) ??
      findLabelCandidate(
        item.width,
        item.height,
        item.sx,
        item.sy,
        placed,
        anchors,
        obstacles,
        viewportWidth,
        viewportHeight,
        true,
        false,
        null,
        false,
      ) ??
      findLabelCandidate(
        item.width,
        item.height,
        item.sx,
        item.sy,
        placed,
        anchors,
        obstacles,
        viewportWidth,
        viewportHeight,
        false,
        false,
        null,
        false,
      )

    if (!candidate) {
      item.entry.element.style.display = 'none'
      continue
    }

    placed.push(candidate.rect)
    item.entry.element.style.display = ''
    item.entry.marker.setOffset([
      candidate.centerX - item.sx,
      candidate.centerY - item.sy,
    ])

    const dx = item.sx - candidate.centerX
    const dy = item.sy - candidate.centerY
    const scaleX =
      Math.abs(dx) > 0.001
        ? item.width / 2 / Math.abs(dx)
        : Number.POSITIVE_INFINITY
    const scaleY =
      Math.abs(dy) > 0.001
        ? item.height / 2 / Math.abs(dy)
        : Number.POSITIVE_INFINITY
    const edgeScale = Math.min(scaleX, scaleY)
    const edgeX = candidate.centerX + dx * edgeScale
    const edgeY = candidate.centerY + dy * edgeScale
    const start = instance.unproject([item.sx, item.sy])
    const end = instance.unproject([edgeX, edgeY])
    const startCoordinates = start.toArray()
    features.push({
      type: 'Feature',
      properties: {},
      geometry: {
        type: 'LineString',
        coordinates: [startCoordinates, end.toArray()],
      },
    })
    features.push({
      type: 'Feature',
      properties: {},
      geometry: { type: 'Point', coordinates: startCoordinates },
    })
  }

  updateLeaderData(features)
}

function scheduleMarkerLayout(): void {
  if (layoutFrame !== null) return
  layoutFrame = window.requestAnimationFrame(() => {
    layoutFrame = null
    layoutMarkers()
  })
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
  instance.on('move', scheduleMarkerLayout)
  instance.on('resize', scheduleMarkerLayout)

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
    scheduleMarkerLayout()
  })

  instance.on('style.load', () => {
    if (!mapReady.value) return
    ensureTraceLayers(instance)
    applyTrace()
    if (mode3DSetting()) applyMapRelief(instance, true, 0)
    scheduleMarkerLayout()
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
  if (layoutFrame !== null) {
    cancelAnimationFrame(layoutFrame)
    layoutFrame = null
  }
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
  () => [chartSettings.value.windColors, chartSettings.value.temperatureColors],
  () => {
    renderMarkers()
  },
)

watch(mapMarkerMode, () => {
  renderMarkers()
})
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
  border: 1px solid rgba(var(--v-theme-on-surface), 0.18);
  border-radius: 8px;
  background: rgb(var(--v-theme-surface));
  color: rgb(var(--v-theme-on-surface));
  box-shadow: 0 2px 10px rgba(0, 0, 0, 0.22);
}

.weather-map__legend-title {
  font-size: 0.7rem;
  font-weight: 700;
  letter-spacing: 0.02em;
  text-transform: uppercase;
  opacity: 0.75;
}

.weather-map__trace-ramps {
  display: grid;
  gap: 4px;
  margin-top: 6px;
}

.weather-map__trace-ramp {
  display: flex;
  align-items: center;
  gap: 6px;
}

.weather-map__trace-ramp-label {
  flex: 0 0 58px;
  font-size: 0.6rem;
  opacity: 0.85;
  white-space: nowrap;
}

.weather-map__trace-ramp-bar {
  flex: 1;
  height: 5px;
  border-radius: 3px;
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

.weather-map__marker-mode {
  margin-top: 8px;
  padding-top: 7px;
  border-top: 1px solid rgba(var(--v-theme-on-surface), 0.16);
}

.weather-map__marker-slider {
  display: block;
  width: 100%;
  margin: 7px 0 0;
  accent-color: rgb(var(--v-theme-primary));
  cursor: pointer;
}

.weather-map__marker-mode-labels {
  display: flex;
  justify-content: space-between;
  gap: 4px;
  margin-top: 2px;
  font-size: 0.53rem;
  line-height: 1.2;
  white-space: nowrap;
  opacity: 0.8;
}
</style>

<style>
/*
 * Mini-widgets des marqueurs : DOM créé hors du composant, donc styles
 * volontairement non scopés. Les couleurs viennent du thème Vuetify et des
 * palettes météo de l'application.
 */
.weather-marker {
  box-sizing: border-box;
  display: flex;
  flex-direction: column;
  width: 156px;
  overflow: hidden;
  border: 1px solid rgba(var(--v-theme-on-surface), 0.28);
  border-radius: 12px;
  background: rgb(var(--v-theme-surface));
  color: rgb(var(--v-theme-on-surface));
  font-family: inherit;
  line-height: 1.2;
  box-shadow: 0 3px 10px rgba(15, 23, 42, 0.28);
}

.weather-marker--summit {
  border-width: 2px;
}

.weather-marker__summit {
  display: flex;
  align-items: center;
  justify-content: center;
  gap: 3px;
  padding: 2px 5px;
  border-bottom: 1px solid rgba(var(--v-theme-on-surface), 0.16);
  background: rgba(var(--v-theme-primary), 0.16);
  color: rgb(var(--v-theme-primary));
  font-size: 0.58rem;
  font-weight: 700;
  letter-spacing: 0.03em;
  text-transform: uppercase;
}

.weather-marker__summit .mdi {
  font-size: 12px;
  line-height: 1;
}

.weather-marker__body {
  display: grid;
  grid-template-columns: 1fr 1fr;
  gap: 6px;
  padding: 7px 7px 5px;
}

.weather-marker__column {
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 2px;
  min-width: 0;
}

.weather-marker__weather-icon,
.weather-marker__wind-arrow {
  display: flex;
  align-items: center;
  justify-content: center;
  flex: 0 0 auto;
  width: 34px;
  height: 34px;
  border-radius: 50%;
}

.weather-marker__weather-icon {
  border: 2px solid;
  background: rgb(var(--v-theme-surface));
}

.weather-marker--summit .weather-marker__weather-icon {
  border-width: 3px;
}

.weather-marker__weather-icon .mdi {
  font-size: 21px;
  line-height: 1;
}

.weather-marker__wind-arrow {
  border: 3px solid rgba(var(--v-theme-on-surface), 0.18);
}

.weather-marker__arrow {
  display: inline-block;
  font-size: 21px;
  line-height: 1;
  transform-origin: center;
}

.weather-marker__arrow--unknown {
  font-size: 12px;
  font-weight: 700;
}

.weather-marker__temperature {
  font-size: 15px;
  font-weight: 700;
  line-height: 1.15;
  white-space: nowrap;
}

.weather-marker__precip {
  color: #1e88e5;
  font-size: 10.5px;
  font-weight: 600;
  line-height: 1.2;
  white-space: nowrap;
}

.weather-marker__wind {
  font-size: 11.5px;
  font-weight: 700;
  line-height: 1.15;
  white-space: nowrap;
}

.weather-marker__gust {
  color: rgba(var(--v-theme-on-surface), 0.62);
  font-size: 9.5px;
  line-height: 1.2;
  white-space: nowrap;
}

.weather-marker__distance {
  padding: 3px 6px 4px;
  border-top: 1px solid rgba(var(--v-theme-on-surface), 0.2);
  color: rgba(var(--v-theme-on-surface), 0.7);
  font-size: 10px;
  font-weight: 600;
  text-align: center;
  white-space: nowrap;
}

.weather-marker--wind-only {
  width: 82px;
}

.weather-marker--wind-only .weather-marker__body {
  grid-template-columns: 1fr;
  padding-bottom: 7px;
}
</style>
