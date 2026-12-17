<template>
  <div ref="mapContainer" class="map-container"></div>
</template>

<script setup lang="ts">
/**
 * Composant carte Mapbox GL avec clustering des points de départ,
 * affichage des traces favorites et des traces affichées (dégradé).
 *
 * Couches (du bas vers le haut) :
 *   1. clusters / cluster-count / unclustered-point (points de départ)
 *   2. favorites-line          (LineString favoris, couleur favori, épaisseur 6)
 *   3. displayed-traces-line   (LineString dégradé, épaisseur 4) — au-dessus des favoris
 *
 * Conventions respectées :
 * - <script setup lang="ts">, imports relatifs
 * - Token Mapbox depuis settingsStore (Systeme.Key.mapBox)
 * - Données depuis tracesStore (pas de fetch direct)
 * - Debounce sur moveend pour limiter les recalculs
 * - Couleurs lues dans settingsStore (namespace Carte.*), fallback sur défauts
 */
import { ref, onMounted, onUnmounted, watch } from 'vue'
import { useRouter } from 'vue-router'
import mapboxgl from 'mapbox-gl'
import 'mapbox-gl/dist/mapbox-gl.css'
import { useSettingsStore } from '../../stores/settings'
import { useTracesStore } from '../../stores/traces'
import type { TraceMetadata } from '../../stores/traces'
import { useAppStore } from '../../stores/app'
import { useOsmStore } from '../../stores/osm'
import { useHermesStore } from '../../stores/hermes'
import { datasetGeometries } from '../../utils/hermesGeometry'
import { hexToRgbaString } from '../../utils/materialColors'
import { weatherFreshness } from '../../utils/weatherFreshness'

// --- Stores ---

const settingsStore = useSettingsStore()
const tracesStore = useTracesStore()
const appStore = useAppStore()
const osmStore = useOsmStore()
const hermesStore = useHermesStore()
const router = useRouter()

// --- Références ---

const mapContainer = ref<HTMLDivElement | null>(null)
let map: mapboxgl.Map | null = null
let moveEndTimer: ReturnType<typeof setTimeout> | null = null
const MOVE_END_DEBOUNCE_MS = 150
/** Observer du redimensionnement du conteneur (changement de thème, drawer…). */
let resizeObserver: ResizeObserver | null = null

const OSM_PREVIEW_SOURCE = 'osm-region-preview'
const OSM_PREVIEW_FILL = 'osm-region-preview-fill'
const OSM_PREVIEW_LINE = 'osm-region-preview-line'
const OSM_PRESENT_SOURCE = 'osm-present-regions'
const OSM_PRESENT_FILL = 'osm-present-regions-fill'
const OSM_PRESENT_LINE = 'osm-present-regions-line'

const HERMES_COVERAGE_SOURCE = 'hermes-dataset-coverage'
const HERMES_COVERAGE_FILL = 'hermes-dataset-coverage-fill'
const HERMES_COVERAGE_LINE = 'hermes-dataset-coverage-line'

// --- Lecture des paramètres (avec fallback sur les valeurs par défaut) ---

/** Valeur d'un paramètre via son chemin (ex. 'Carte.Favoris.couleurCluster'). */
function getParam(path: string): any {
  return settingsStore.getParamDef(path)?.value
}

/** Couleur d'un paramètre convertie en rgba(), avec fallback #RRGGBBAA. */
function getColor(path: string, fallback: string): string {
  return hexToRgbaString(getParam(path) ?? fallback)
}

// --- Construction GeoJSON : points de départ (source clusterisée 'traces') ---

/**
 * Construit un FeatureCollection GeoJSON à partir des traces du store.
 * Les coordonnées sont en [longitude, latitude] (convention Mapbox).
 * La propriété numérique `favorite` (0/1) permet de colorer les clusters
 * contenant au moins un favori.
 */
function buildTracesGeoJSON(): GeoJSON.FeatureCollection<GeoJSON.Geometry> {
  return {
    type: 'FeatureCollection',
    features: tracesStore.traces.map(t => ({
      type: 'Feature' as const,
      geometry: {
        type: 'Point' as const,
        coordinates: [t.stats.start_point.lon, t.stats.start_point.lat],
      },
      properties: {
        id: t.id,
        name: t.name,
        source: t.source,
        activity_type: t.activity_type,
        start_lat: t.stats.start_point.lat,
        start_lon: t.stats.start_point.lon,
        favorite: t.favorite ? 1 : 0,
      },
    })),
  }
}

// --- Expression de dégradé pour les traces affichées ---

/**
 * Construit l'expression Mapbox `line-gradient` à partir des paramètres.
 * Le dégradé s'appuie sur `line-progress` (0 → 1 le long de chaque segment).
 */
function buildGradientExpression(): mapboxgl.Expression {
  const debut = getColor('Carte.Traces.couleurDebut', '#2196F3FF')
  const fin = getColor('Carte.Traces.couleurFin', '#F44336FF')
  const activerMilieu = getParam('Carte.Traces.activerCouleurMilieu') ?? true
  const mid = getParam('Carte.Traces.positionCouleurMilieu') ?? 0.5

  if (activerMilieu) {
    const couleurMilieu = getColor('Carte.Traces.couleurMilieu', '#9C27B0FF')
    return [
      'interpolate',
      ['linear'],
      ['line-progress'],
      0, debut,
      mid, couleurMilieu,
      1, fin,
    ]
  }
  return [
    'interpolate',
    ['linear'],
    ['line-progress'],
    0, debut,
    1, fin,
  ]
}

// --- Couleur conditionnelle des clusters (favori en priorité) ---

/** Expression de couleur des clusters : favori d'abord, puis paliers existants. */
function buildClusterColorExpression(): mapboxgl.Expression {
  const couleurFavori = getColor('Carte.Favoris.couleurCluster', '#FFEB3BFF')
  return [
    'case',
    ['==', ['get', 'hasFavorite'], 1], couleurFavori,
    [
      'step',
      ['get', 'point_count'],
      '#51bbd6',
      10, '#f1f075',
      100, '#f28cb1',
    ],
  ]
}

/**
 * Expression de couleur des points de départ non clusterisés :
 * couleur de la trace favorite si favori, sinon la couleur par défaut.
 */
function buildPointColorExpression(): mapboxgl.Expression {
  const couleurFavori = getColor('Carte.Favoris.couleurTrace', '#FFEB3BFF')
  return [
    'case',
    ['==', ['get', 'favorite'], 1], couleurFavori,
    '#4264fb',
  ]
}

// --- Couches de clustering ---

/** Ajoute la source clusterisée et les 3 couches (clusters, compteur, points). */
function addClusterLayers() {
  if (!map) return

  map.addSource('traces', {
    type: 'geojson',
    data: buildTracesGeoJSON(),
    cluster: true,
    clusterRadius: 50,
    clusterMaxZoom: 14,
    // Propriété agrégée : 1 si le cluster contient au moins un favori.
    clusterProperties: { hasFavorite: ['max', ['get', 'favorite']] },
  })

  // Couche des clusters (favori en priorité, puis paliers par point_count)
  map.addLayer({
    id: 'clusters',
    type: 'circle',
    source: 'traces',
    filter: ['has', 'point_count'],
    paint: {
      'circle-color': buildClusterColorExpression(),
      'circle-radius': [
        'step',
        ['get', 'point_count'],
        20,
        30,
        40,
      ],
    },
  })

  // Compteur dans chaque cluster
  map.addLayer({
    id: 'cluster-count',
    type: 'symbol',
    source: 'traces',
    filter: ['has', 'point_count'],
    layout: {
      'text-field': '{point_count_abbreviated}',
      'text-size': 12,
    },
  })

  // Points individuels (non clusterisés) — favori coloré comme la trace favorite
  map.addLayer({
    id: 'unclustered-point',
    type: 'circle',
    source: 'traces',
    filter: ['!', ['has', 'point_count']],
    paint: {
      'circle-color': buildPointColorExpression(),
      'circle-radius': 8,
      'circle-stroke-width': 1,
      'circle-stroke-color': '#fff',
    },
  })
}

// --- Couches de LineString (favoris puis traces affichées) ---

/** Collection vide réutilisable pour initialiser les sources GeoJSON. */
function emptyCollection(): GeoJSON.FeatureCollection {
  return { type: 'FeatureCollection', features: [] }
}

/** Ajoute la couche des LineString favorites (couleur favori, épaisseur 6). */
function addFavoritesLayer() {
  if (!map) return

  const epaisseur = getParam('Carte.Favoris.epaisseur') ?? 6
  const couleurTrace = getColor('Carte.Favoris.couleurTrace', '#FFEB3BFF')

  map.addSource('favorites', { type: 'geojson', data: emptyCollection() })
  map.addLayer({
    id: 'favorites-line',
    type: 'line',
    source: 'favorites',
    layout: { 'line-cap': 'round', 'line-join': 'round' },
    paint: {
      'line-color': couleurTrace,
      'line-width': epaisseur,
    },
  })
}

/** Ajoute la couche des LineString affichées (dégradé, épaisseur 4). */
function addDisplayedTracesLayer() {
  if (!map) return

  const epaisseur = getParam('Carte.Traces.epaisseur') ?? 4

  // lineMetrics: true est OBLIGATOIRE pour que line-gradient soit rendu
  // (cf. documentation Mapbox GL JS — sans cette option, le dégradé est ignoré).
  map.addSource('displayed-traces', {
    type: 'geojson',
    data: emptyCollection(),
    lineMetrics: true,
  })
  map.addLayer({
    id: 'displayed-traces-line',
    type: 'line',
    source: 'displayed-traces',
    layout: { 'line-cap': 'round', 'line-join': 'round' },
    paint: {
      'line-width': epaisseur,
      'line-gradient': buildGradientExpression(),
    },
  })
}

/**
 * Ajoute la couche dédiée au « focus » (clic Info dans Circuit.vue).
 * Même représentation que les traces affichées (dégradé), mais initialement
 * masquée (visibility: 'none'). Elle n'affiche qu'une seule trace à la fois.
 */
function addFocusTracesLayer() {
  if (!map) return

  const epaisseur = getParam('Carte.Traces.epaisseur') ?? 4

  map.addSource('focus-traces', {
    type: 'geojson',
    data: emptyCollection(),
    lineMetrics: true,
  })
  map.addLayer({
    id: 'focus-traces-line',
    type: 'line',
    source: 'focus-traces',
    layout: {
      'line-cap': 'round',
      'line-join': 'round',
      'visibility': 'none', // masquée par défaut, activée lors d'un focus
    },
    paint: {
      'line-width': epaisseur,
      'line-gradient': buildGradientExpression(),
    },
  })
}

/**
 * Ajoute les couches d'aperçu OSM : régions présentes colorées selon leur
 * fraîcheur, puis région sélectionnée en bleu.
 */
function addOsmPreviewLayer() {
  if (!map) return

  const stateColor: mapboxgl.Expression = [
    'match',
    ['get', 'state'],
    'green',
    '#4CAF50',
    'yellow',
    '#FFC107',
    'orange',
    '#FF9800',
    '#9E9E9E',
  ]

  map.addSource(OSM_PRESENT_SOURCE, {
    type: 'geojson',
    data: emptyCollection(),
  })
  map.addLayer({
    id: OSM_PRESENT_FILL,
    type: 'fill',
    source: OSM_PRESENT_SOURCE,
    paint: {
      'fill-color': stateColor,
      'fill-opacity': 0.5,
    },
  })
  map.addLayer({
    id: OSM_PRESENT_LINE,
    type: 'line',
    source: OSM_PRESENT_SOURCE,
    paint: {
      'line-color': stateColor,
      'line-width': 1,
      'line-opacity': 0.8,
    },
  })

  map.addSource(OSM_PREVIEW_SOURCE, {
    type: 'geojson',
    data: emptyCollection(),
  })
  map.addLayer({
    id: OSM_PREVIEW_FILL,
    type: 'fill',
    source: OSM_PREVIEW_SOURCE,
    paint: {
      'fill-color': '#2196F3',
      'fill-opacity': 0.5,
    },
  })
  map.addLayer({
    id: OSM_PREVIEW_LINE,
    type: 'line',
    source: OSM_PREVIEW_SOURCE,
    paint: {
      'line-color': '#1976D2',
      'line-width': 2,
      'line-opacity': 0.9,
    },
  })
}

/**
 * Couverture du dataset hermes actif : une nappe bleue insérée sous les
 * clusters et les traces, à partir des régions et polygones déjà chargés.
 */
function addHermesCoverageLayer() {
  if (!map) return

  if (!map.getSource(HERMES_COVERAGE_SOURCE)) {
    map.addSource(HERMES_COVERAGE_SOURCE, {
      type: 'geojson',
      data: emptyCollection(),
    })
  }

  const beforeId = map.getLayer('clusters') ? 'clusters' : undefined
  if (!map.getLayer(HERMES_COVERAGE_FILL)) {
    map.addLayer(
      {
        id: HERMES_COVERAGE_FILL,
        type: 'fill',
        source: HERMES_COVERAGE_SOURCE,
        paint: {
          'fill-color': '#2196F3',
          'fill-opacity': 0.18,
        },
      },
      beforeId,
    )
  }
  if (!map.getLayer(HERMES_COVERAGE_LINE)) {
    map.addLayer(
      {
        id: HERMES_COVERAGE_LINE,
        type: 'line',
        source: HERMES_COVERAGE_SOURCE,
        paint: {
          'line-color': '#1976D2',
          'line-width': 2,
          'line-opacity': 0.9,
        },
      },
      beforeId,
    )
  }
}

/** Applique la couverture du dataset actif, ou vide la source s'il n'y en a pas. */
function applyHermesCoverage() {
  if (!map || !mapReady) return

  const source = map.getSource(HERMES_COVERAGE_SOURCE) as
    | mapboxgl.GeoJSONSource
    | undefined
  if (!source) return

  const dataset = hermesStore.activeDataset
  const features: GeoJSON.Feature[] = dataset
    ? datasetGeometries(
        dataset,
        hermesStore.regions,
        hermesStore.polygons,
      ).map(geometry => ({
        type: 'Feature',
        properties: {},
        geometry,
      }))
    : []

  source.setData({ type: 'FeatureCollection', features })
}

/** Applique les géométries des régions présentes, colorées par état. */
function applyPresentRegions() {
  if (!map || !mapReady) return

  const source = map.getSource(OSM_PRESENT_SOURCE) as
    | mapboxgl.GeoJSONSource
    | undefined
  if (!source) return

  const selectedId = osmStore.previewRegionId
  const features: GeoJSON.Feature[] = osmStore.presentRegions
    .filter(region => region.regionId !== selectedId)
    .map(region => ({
      type: 'Feature',
      properties: {
        regionId: region.regionId,
        state: region.state,
      },
      geometry: region.geometry,
    }))
  source.setData({ type: 'FeatureCollection', features })

  // À l'ouverture de la fenêtre, cadrer sur l'ensemble des régions présentes.
  if (!selectedId && features.length > 0) {
    const bounds = new mapboxgl.LngLatBounds()
    for (const region of osmStore.presentRegions) {
      bounds.extend([region.bbox[0], region.bbox[1]])
      bounds.extend([region.bbox[2], region.bbox[3]])
    }
    map.fitBounds(bounds, { padding: 80, duration: 600, essential: true })
  }
}

/** Applique la géométrie de région courante et cadre la carte dessus. */
function applyOsmPreview() {
  if (!map || !mapReady) return

  const source = map.getSource(OSM_PREVIEW_SOURCE) as
    | mapboxgl.GeoJSONSource
    | undefined
  if (!source) return

  const geometry = osmStore.previewGeometry
  const data: GeoJSON.FeatureCollection = geometry
    ? {
        type: 'FeatureCollection',
        features: [
          {
            type: 'Feature',
            properties: {},
            geometry,
          },
        ],
      }
    : emptyCollection()
  source.setData(data)

  const bounds = osmStore.previewBounds
  if (geometry && bounds) {
    const [minLon, minLat, maxLon, maxLat] = bounds
    map.fitBounds(
      [
        [minLon, minLat],
        [maxLon, maxLat],
      ],
      { padding: 80, duration: 600, essential: true },
    )
  }
}

/**
 * Calcule les bounds (LngLatBounds) d'une Feature LineString en parcourant
 * ses coordonnées. Utilisé par map.fitBounds lors du focus sur un circuit.
 */
function computeBounds(feature: GeoJSON.Feature): mapboxgl.LngLatBounds {
  const bounds = new mapboxgl.LngLatBounds()
  const geometry = feature.geometry
  if (geometry && geometry.type === 'LineString') {
    for (const coord of geometry.coordinates) {
      bounds.extend(coord as [number, number])
    }
  }
  return bounds
}

// --- Rechargement des géométries (favoris + traces affichées) ---

/**
 * Recharge les géométries des traces via le store (avec cache) et met à jour
 * les sources `favorites` et `displayed-traces`.
 */
async function refreshLineLayers() {
  if (!map) return

  const favoriteFeatures: GeoJSON.Feature[] = []
  const displayedFeatures: GeoJSON.Feature[] = []

  for (const t of tracesStore.traces) {
    if (!t.favorite && !t.is_displayed) continue
    try {
      const geometry = await tracesStore.getTraceGeometry(t.id)
      if (t.favorite) favoriteFeatures.push(geometry)
      if (t.is_displayed) displayedFeatures.push(geometry)
    } catch (error) {
      console.error(`Géométrie introuvable pour la trace ${t.id} :`, error)
    }
  }

  const favoritesSource = map.getSource('favorites') as mapboxgl.GeoJSONSource | undefined
  if (favoritesSource) {
    favoritesSource.setData({ type: 'FeatureCollection', features: favoriteFeatures })
  }

  const displayedSource = map.getSource('displayed-traces') as mapboxgl.GeoJSONSource | undefined
  if (displayedSource) {
    displayedSource.setData({ type: 'FeatureCollection', features: displayedFeatures })
  }
}

// --- Gestion des clics ---

/** Zoom d'expansion vers le centre d'un cluster (comportement par défaut). */
function expandCluster(feature: mapboxgl.MapboxGeoJSONFeature) {
  if (!map) return
  const clusterId = feature.properties?.cluster_id as number
  const source = map.getSource('traces') as mapboxgl.GeoJSONSource
  source.getClusterExpansionZoom(clusterId, (err, zoom) => {
    if (err || !map) return
    map.easeTo({
      center: (feature.geometry as GeoJSON.Point).coordinates as [number, number],
      zoom: zoom ?? map.getZoom(),
    })
  })
}

/**
 * Seuil de circuits en-deçà duquel un clic sur un cluster affiche le popup
 * listant les circuits ; au-delà, le cluster s'étend (zoom d'expansion).
 */
function getClusterPopupThreshold(): number {
  return getParam('Carte.Clusters.seuilPopupCircuits') ?? 10
}

/**
 * Clic sur un cluster :
 * - si le nombre de circuits est ≤ seuil → popup listant les circuits ;
 * - sinon → zoom d'expansion (comportement par défaut).
 */
function handleClusterClick(e: mapboxgl.MapMouseEvent) {
  if (!map) return
  const feature = e.features?.[0]
  if (!feature || !feature.properties || feature.properties.cluster_id == null) return

  const pointCount = feature.properties.point_count as number
  const threshold = getClusterPopupThreshold()

  // Au-delà du seuil : on étend le cluster (pas de popup, trop de circuits).
  if (pointCount > threshold) {
    expandCluster(feature)
    return
  }

  // En-deçà du seuil : on récupère les circuits du cluster et on affiche le popup.
  const clusterId = feature.properties.cluster_id as number
  const source = map.getSource('traces') as mapboxgl.GeoJSONSource
  // Capturer l'époque courante pour invalider cette ouverture si un zoom /
  // double-clic survient avant la fin de getClusterLeaves (asynchrone).
  const epoch = popupEpoch
  source.getClusterLeaves(clusterId, pointCount, 0, (err, leaves) => {
    if (err || !map) return
    // Annuler si une fermeture (zoom, double-clic…) a eu lieu entre-temps.
    if (epoch !== popupEpoch) return
    if (!leaves || leaves.length === 0) {
      expandCluster(feature)
      return
    }

    // Faire correspondre chaque feuille (point) à sa TraceMetadata via l'id.
    const ids = leaves
      .map(l => l.properties?.id as string | undefined)
      .filter((id): id is string => !!id)
    const traces = ids
      .map(id => tracesStore.traces.find(t => t.id === id))
      .filter((t): t is TraceMetadata => !!t)

    if (traces.length === 0) {
      expandCluster(feature)
      return
    }

    // Fermer un éventuel popup précédent.
    closeCurrentPopup()
    currentPopup_kind = 'cluster'
    currentPopup_traceIds = traces.map(t => t.id)

    const coords = (feature.geometry as GeoJSON.Point).coordinates as [number, number]
    const popup = new mapboxgl.Popup({ offset: 12, closeButton: true })
      .setLngLat(coords)
      .setDOMContent(buildClusterPopupContent(traces))
      .addTo(map)

    popup.on('close', onPopupClose)
    currentPopup = popup
  })
}

// --- Popups interactifs sur les points de départ et les clusters ---

/** Popup courant (point individuel OU cluster), pour le fermer/rafraîchir. */
let currentPopup: mapboxgl.Popup | null = null
/** Nature du popup courant : 'point' (un circuit) ou 'cluster' (liste de circuits). */
let currentPopup_kind: 'point' | 'cluster' | null = null
/** Id de la trace attachée au popup courant en mode 'point'. */
let currentPopup_traceId = ''
/** Ids des traces attachées au popup courant en mode 'cluster'. */
let currentPopup_traceIds: string[] = []
/**
 * Jeton d'invalidation des ouvertures de popup en cours.
 * Chaque fermeture (zoom, double-clic, fermeture manuelle) incrémente ce compteur ;
 * les ouvertures asynchrones capturent la valeur au démarrage et ne s'appliquent
 * que si elle n'a pas changé depuis. Cela évite qu'un popup ne se rouvre après
 * un zoom/double-clic (race condition sur getClusterLeaves).
 */
let popupEpoch = 0

/** Ferme et réinitialise le popup courant et invalide les ouvertures en cours. */
function closeCurrentPopup() {
  popupEpoch++ // invalide toute ouverture asynchrone en cours
  if (currentPopup) {
    currentPopup.remove()
    currentPopup = null
  }
  currentPopup_kind = null
  currentPopup_traceId = ''
  currentPopup_traceIds = []
}

/** Nettoyeur branché sur l'événement 'close' du popup. */
function onPopupClose() {
  popupEpoch++ // invalide les ouvertures en cours
  currentPopup = null
  currentPopup_kind = null
  currentPopup_traceId = ''
  currentPopup_traceIds = []
}

/**
 * Crée un bouton d'action du popup (icône MDI + titre) attaché à un id de trace.
 *
 * @param iconName nom d'icône MDI sans le préfixe (ex. 'mdi-pencil')
 * @param title    infobulle du bouton
 * @param onClick  rappel de clic (reçoit l'id de la trace)
 * @param traceId  identifiant de la trace concernée
 * @param color    couleur optionnelle de l'icône
 */
function createActionButton(
  iconName: string,
  title: string,
  onClick: (traceId: string) => void,
  traceId: string,
  color?: string,
): HTMLButtonElement {
  const btn = document.createElement('button')
  btn.title = title
  btn.style.cssText = [
    'border: none',
    'background: transparent',
    'cursor: pointer',
    'padding: 4px 6px',
    'font-size: 20px',
    'line-height: 1',
    'border-radius: 4px',
    'display: inline-flex',
    'align-items: center',
  ].join(';')
  if (color) btn.style.color = color

  const icon = document.createElement('i')
  icon.className = `mdi ${iconName}`
  btn.appendChild(icon)

  btn.addEventListener('mouseenter', () => { btn.style.background = 'rgba(0,0,0,0.08)' })
  btn.addEventListener('mouseleave', () => { btn.style.background = 'transparent' })
  btn.addEventListener('click', () => onClick(traceId))

  return btn
}

/**
 * Bascule le favori d'une trace via le store.
 * Le rafraîchissement du popup est pris en charge par le watch(traces).
 */
async function onPopupToggleFavorite(traceId: string) {
  const trace = tracesStore.traces.find(t => t.id === traceId)
  if (!trace) return
  await tracesStore.updateTrace(traceId, { favorite: !trace.favorite })
}

/**
 * Bascule l'affichage d'une trace via le store.
 * Le rafraîchissement du popup est pris en charge par le watch(traces).
 */
async function onPopupToggleDisplay(traceId: string) {
  const trace = tracesStore.traces.find(t => t.id === traceId)
  if (!trace) return
  await tracesStore.updateTrace(traceId, { is_displayed: !trace.is_displayed })
}

/** Placeholders pour les actions non câblées (éditer, groupes, météo). */
function onPopupEdit(_traceId: string) { /* TODO : édition de la trace */ }
function onPopupManageGroups(_traceId: string) { /* TODO : gestion des groupes */ }
function onPopupManageWeather(traceId: string) {
  void router.push({ name: 'weather', query: { traceId } })
}

/** Reconstruit le contenu du popup courant selon son mode (point ou cluster). */
function rebuildCurrentPopup() {
  if (!currentPopup || !map) return

  if (currentPopup_kind === 'point') {
    const trace = tracesStore.traces.find(t => t.id === currentPopup_traceId)
    if (!trace) return
    currentPopup.setDOMContent(buildPopupContent(trace))
  } else if (currentPopup_kind === 'cluster') {
    const traces = currentPopup_traceIds
      .map(id => tracesStore.traces.find(t => t.id === id))
      .filter((t): t is TraceMetadata => !!t)
    if (traces.length === 0) return
    currentPopup.setDOMContent(buildClusterPopupContent(traces))
  }
}

/**
 * Construit une ligne du popup : nom du circuit + icônes favori et affichage.
 * Utilisée par le popup de cluster (une ligne par circuit).
 */
function buildClusterRow(trace: TraceMetadata): HTMLElement {
  const row = document.createElement('div')
  row.style.cssText = 'display: flex; align-items: center; gap: 4px; padding: 2px 0;'

  const name = document.createElement('span')
  name.textContent = trace.name
  name.style.cssText = 'flex: 1; overflow: hidden; text-overflow: ellipsis; white-space: nowrap;'
  row.appendChild(name)

  const icons = document.createElement('div')
  icons.style.cssText = 'display: flex; align-items: center; gap: 0; flex-shrink: 0;'

  // Favori (orange si sélectionné)
  icons.appendChild(createActionButton(
    trace.favorite ? 'mdi-star' : 'mdi-star-outline',
    trace.favorite ? 'Retirer des favoris' : 'Ajouter aux favoris',
    onPopupToggleFavorite,
    trace.id,
    trace.favorite ? '#FB8C00' : undefined, // orange darken-1
  ))

  // Afficher (bleu si affiché)
  icons.appendChild(createActionButton(
    trace.is_displayed ? 'mdi-map-check' : 'mdi-map-check-outline',
    trace.is_displayed ? 'Masquer' : 'Afficher',
    onPopupToggleDisplay,
    trace.id,
    trace.is_displayed ? '#1976D2' : undefined, // blue
  ))

  row.appendChild(icons)
  return row
}

/**
 * Construit le contenu DOM du popup d'un cluster : une ligne par circuit,
 * chacune avec son nom et les icônes favori / affichage.
 */
function buildClusterPopupContent(traces: TraceMetadata[]): HTMLElement {
  const container = document.createElement('div')
  container.style.cssText = 'font-family: sans-serif; padding: 4px 0; min-width: 220px; max-width: 280px;'

  for (const trace of traces) {
    container.appendChild(buildClusterRow(trace))
  }
  return container
}

/**
 * Construit le contenu DOM du popup d'une trace : nom + 5 boutons d'action.
 * Les boutons Favoris et Afficher reflètent et basculent l'état de la trace ;
 * les boutons Éditer / Groupes / Météo sont des placeholders (icônes de Circuit.vue).
 */
function buildPopupContent(trace: TraceMetadata): HTMLElement {
  const container = document.createElement('div')
  container.style.cssText = 'font-family: sans-serif; padding: 4px 0; min-width: 180px;'

  const title = document.createElement('strong')
  title.textContent = trace.name
  title.style.cssText = 'display: block; margin-bottom: 6px;'
  container.appendChild(title)

  const actions = document.createElement('div')
  actions.style.cssText = 'display: flex; align-items: center; gap: 2px;'

  // Favori (orange si sélectionné, comme dans Circuit.vue)
  actions.appendChild(createActionButton(
    trace.favorite ? 'mdi-star' : 'mdi-star-outline',
    trace.favorite ? 'Retirer des favoris' : 'Ajouter aux favoris',
    onPopupToggleFavorite,
    trace.id,
    trace.favorite ? '#FB8C00' : undefined, // orange darken-1
  ))

  // Afficher (bleu si affiché)
  actions.appendChild(createActionButton(
    trace.is_displayed ? 'mdi-map-check' : 'mdi-map-check-outline',
    trace.is_displayed ? 'Masquer' : 'Afficher',
    onPopupToggleDisplay,
    trace.id,
    trace.is_displayed ? '#1976D2' : undefined, // blue
  ))

  actions.appendChild(createActionButton('mdi-pencil', 'Éditer', onPopupEdit, trace.id))
  actions.appendChild(createActionButton('mdi-account-group', 'Gérer les groupes…', onPopupManageGroups, trace.id))
  const weather = weatherFreshness(trace.weather_updated_at, Date.now())
  actions.appendChild(createActionButton(
    'mdi-sun-thermometer-outline',
    weather.level === 'none'
      ? 'Gérer la météo…'
      : `Gérer la météo — ${weather.label.toLowerCase()} (${weather.ageLabel})`,
    onPopupManageWeather,
    trace.id,
    weather.level === 'none' ? undefined : weather.color,
  ))

  container.appendChild(actions)
  return container
}

/** Clic sur un point individuel : popup interactif (nom + actions). */
function handlePointClick(e: mapboxgl.MapMouseEvent) {
  if (!map) return
  const feature = e.features?.[0]
  if (!feature || !feature.properties) return

  const coords = (feature.geometry as GeoJSON.Point).coordinates.slice() as [number, number]
  const traceId = feature.properties.id as string
  const trace = tracesStore.traces.find(t => t.id === traceId)
  if (!trace) return

  // Fermer un éventuel popup précédent.
  closeCurrentPopup()

  currentPopup_kind = 'point'
  currentPopup_traceId = trace.id
  const popup = new mapboxgl.Popup({ offset: 12, closeButton: true })
    .setLngLat(coords)
    .setDOMContent(buildPopupContent(trace))
    .addTo(map)

  // Nettoyage de la référence globale quand le popup est fermé.
  popup.on('close', onPopupClose)
  currentPopup = popup
}

// --- Gestion du curseur ---

/** Change le curseur en pointer au survol des clusters et points. */
function addCursorHandlers() {
  if (!map) return
  const canvas = map.getCanvas()

  // Clusters
  map.on('mouseenter', 'clusters', () => { canvas.style.cursor = 'pointer' })
  map.on('mouseleave', 'clusters', () => { canvas.style.cursor = '' })

  // Points individuels
  map.on('mouseenter', 'unclustered-point', () => { canvas.style.cursor = 'pointer' })
  map.on('mouseleave', 'unclustered-point', () => { canvas.style.cursor = '' })
}

// --- Synchronisation centre → store ---

/** Dernière vue sauvegardée (centre/zoom), pour n'écrire que les changements. */
let lastSavedView: { lat: number; lng: number; zoom: number } | null = null

/**
 * Persiste le centrage/zoom courant dans les paramètres cachés `Carte.Vue.*`
 * (best-effort, non bloquant). N'écrit que ce qui a réellement changé depuis
 * la dernière sauvegarde pour éviter les écritures redondantes.
 */
function persistMapView() {
  if (!map) return
  const c = map.getCenter()
  const zoom = map.getZoom()
  if (
    lastSavedView &&
    lastSavedView.lat === c.lat &&
    lastSavedView.lng === c.lng &&
    lastSavedView.zoom === zoom
  ) {
    return
  }
  lastSavedView = { lat: c.lat, lng: c.lng, zoom }
  const clamp = (v: number, min: number, max: number) => Math.min(max, Math.max(min, v))
  const lat = clamp(c.lat, -90, 90)
  const lng = clamp(c.lng, -180, 180)
  const warn = (e: unknown) => console.warn('[Map] Échec de la sauvegarde de la vue carte :', e)
  settingsStore.updateSetting('Carte.Vue.centreLat', lat).catch(warn)
  settingsStore.updateSetting('Carte.Vue.centreLng', lng).catch(warn)
  settingsStore.updateSetting('Carte.Vue.zoom', zoom).catch(warn)
}

/** Met à jour le centre dans le store (avec debounce). */
function onMapMoveEnd() {
  if (!map) return
  if (moveEndTimer) clearTimeout(moveEndTimer)
  moveEndTimer = setTimeout(() => {
    // Pendant un focus, ne pas mettre à jour le centre : sinon le tri des
    // circuits par distance (sortedTracesByDistance) se recalcule, ce qui
    // réordonne la liste CircuitsDrawer au lieu de la garder stable.
    if (tracesStore.focusedTraceId) return
    const c = map!.getCenter()
    tracesStore.updateMapCenter(c.lat, c.lng)
    // Mémoriser la vue (centrage/zoom) pour le prochain affichage.
    persistMapView()
    // Mettre a jour la liste des traces visibles dans le viewport.
    scheduleVisibleRefresh()
  }, MOVE_END_DEBOUNCE_MS)
}

// --- Identification des traces visibles dans le viewport ---

/**
 * Jeton d'invalidation pour le calcul des traces visibles.
 * Incrémenté a chaque nouveau declenchement ; si un calcul en cours
 * detecte un epoch different, il abandonne ses resultats (anti-race).
 */
let visibleEpoch = 0

/**
 * Promesifie l'appel callback de `source.getClusterLeaves`.
 * En cas d'erreur, resout avec un tableau vide (ne bloque pas les autres).
 */
function getClusterLeavesAsync(
  source: mapboxgl.GeoJSONSource,
  clusterId: number,
  limit: number,
  offset: number,
): Promise<GeoJSON.Feature[]> {
  return new Promise(resolve => {
    source.getClusterLeaves(clusterId, limit, offset, (err, features) => {
      if (err || !features) {
        resolve([])
      } else {
        resolve(features)
      }
    })
  })
}

/**
 * Recupere les identifiants des traces visibles dans le viewport courant :
 * - points individuels (couche 'unclustered-point') ;
 * - feuilles des clusters visibles (couche 'clusters', via getClusterLeaves).
 *
 * Le resultat est dedoublonne puis pousse dans le store via
 * `tracesStore.setVisibleTraceIds`, ce qui declenche le recompute de
 * `visibleTracesByDistance` et met a jour CircuitsDrawer.
 *
 * Un pattern d'epoch (visibleEpoch) est utilise pour annuler les resultats
 * perimes si un nouveau moveend survient avant la fin du calcul.
 */
async function refreshVisibleTraceIds() {
  if (!map || !mapReady) return
  // Pendant un focus, le drawer doit rester stable.
  if (tracesStore.focusedTraceId) return

  const epoch = ++visibleEpoch

  try {
    // 1. Points individuels visibles
    const unclustered = map.queryRenderedFeatures({
      layers: ['unclustered-point'],
    })
    const ids = new Set<string>()
    for (const f of unclustered) {
      const id = f.properties?.id as string | undefined
      if (id) ids.add(id)
    }

    // 2. Clusters visibles — extraire les feuilles de chaque cluster
    const clusters = map.queryRenderedFeatures({
      layers: ['clusters'],
    })
    const source = map.getSource('traces') as mapboxgl.GeoJSONSource

    // Lancer les getClusterLeaves en parallele (un par cluster).
    const leafPromises = clusters.map(feature => {
      const clusterId = feature.properties?.cluster_id as number
      const pointCount = feature.properties?.point_count as number
      if (clusterId == null || pointCount == null) return Promise.resolve<GeoJSON.Feature[]>([])
      return getClusterLeavesAsync(source, clusterId, pointCount, 0)
    })

    const leavesArrays = await Promise.all(leafPromises)

    // Verifier que l'epoch n'a pas change pendant l'attente asynchrone.
    if (epoch !== visibleEpoch) return

    for (const leaves of leavesArrays) {
      for (const leaf of leaves) {
        const id = leaf.properties?.id as string | undefined
        if (id) ids.add(id)
      }
    }

    // 3. Pousser le resultat dedoublonne dans le store.
    tracesStore.setVisibleTraceIds(ids)
  } catch (error) {
    // Ne pas bloquer l'UI en cas d'erreur inattendue.
    console.error('Erreur lors du calcul des traces visibles :', error)
  }
}

// --- Initialisation ---

/** Vue par défaut de la carte Accueil (France / Espagne). */
const DEFAULT_VIEW = { center: [2.0, 43.7] as [number, number], zoom: 5.15 }

/**
 * Charge la dernière vue mémorisée (centre/zoom) depuis les paramètres cachés
 * `Carte.Vue.*`. Repli sur la vue par défaut si les paramètres sont absents,
 * invalides ou inaccessibles.
 */
async function loadPersistedView(): Promise<{ center: [number, number]; zoom: number }> {
  try {
    const [lat, lng, zoom] = await Promise.all([
      settingsStore.getSettingValue('Carte.Vue.centreLat'),
      settingsStore.getSettingValue('Carte.Vue.centreLng'),
      settingsStore.getSettingValue('Carte.Vue.zoom'),
    ])
    const latN = Number(lat)
    const lngN = Number(lng)
    const zoomN = Number(zoom)
    if (
      Number.isFinite(latN) && latN >= -90 && latN <= 90 &&
      Number.isFinite(lngN) && lngN >= -180 && lngN <= 180 &&
      Number.isFinite(zoomN) && zoomN >= 0 && zoomN <= 22
    ) {
      return { center: [lngN, latN], zoom: zoomN }
    }
    return DEFAULT_VIEW
  } catch (e) {
    console.warn('[Map] Vue mémorisée indisponible, vue par défaut :', e)
    return DEFAULT_VIEW
  }
}

function initializeMap(initialView: { center: [number, number]; zoom: number }) {
  if (!mapContainer.value) return

  map = new mapboxgl.Map({
    container: mapContainer.value,
    style: 'mapbox://styles/mapbox/standard',
    zoom: initialView.zoom,
    center: initialView.center,
  })

  map.on('load', () => {
    // Ordre d'ajout des couches respecte le z-order (cf. spec §8) :
    // 1. points de départ (clusters), 2. favoris, 3. traces affichées (au-dessus).
    addClusterLayers()
    // Couverture hermes insérée avant les clusters : elle reste sous les traces.
    addHermesCoverageLayer()
    addFavoritesLayer()
    addDisplayedTracesLayer()
    addFocusTracesLayer()
    addOsmPreviewLayer()
    addCursorHandlers()

    // Les couches personnalisées sont en place : on autorise les watchers
    // à appliquer setPaintProperty / setData sans erreur « layer does not exist ».
    mapReady = true

    // Une région OSM sélectionnée avant le chargement de la carte est
    // appliquée dès que les couches existent.
    applyOsmPreview()
    applyPresentRegions()
    applyHermesCoverage()

    // Un signal de cadrage armé avant que la carte soit prête (import lancé
    // pendant le chargement du style) est honoré ici : le watch n'étant pas
    // immédiat, il ne le reprendrait pas.
    framePendingTrace()

    // Recharger les géométries des favoris et traces affichées.
    refreshLineLayers()

    // Synchroniser le centre initial
    const c = map!.getCenter()
    tracesStore.updateMapCenter(c.lat, c.lng)

    // Demander un recalcul des traces visibles. On force l'attente du
    // prochain etat stable (idle) car queryRenderedFeatures ne voit les
    // clusters qu'une fois qu'ils ont ete reellement rendus a l'ecran,
    // ce qui necessite au moins un cycle de rendu apres addSource.
    pendingVisibleRefresh = true
  })

  map.on('moveend', onMapMoveEnd)
  // Fermer le popup courant dès le début d'un zoom/dézoom (le cluster se
  // décompose et le popup ne correspondrait plus à son point d'ancrage).
  map.on('zoomstart', () => closeCurrentPopup())
  // Fermer le popup au double-clic (sur cluster ou point de départ) :
  // le double-clic déclenche aussi un zoom, mais dblclick garantit la
  // fermeture immédiate et invalide les ouvertures asynchrones en cours.
  map.on('dblclick', () => closeCurrentPopup())
  map.on('click', 'clusters', handleClusterClick)
  map.on('click', 'unclustered-point', handlePointClick)
  // Fermer le drawer de paramètres au clic sur la carte.
  map.on('click', () => {
    appStore.isSettingsDrawerOpen = false
  })
  // Des que la carte atteint un etat stable (rendu termine, clusters
  // calcules), effectuer un eventuel recalcul en attente des traces visibles.
  // C'est le seul moyen fiable d'interroger queryRenderedFeatures apres que
  // les clusters ont ete reellement dessines.
  map.on('idle', () => {
    if (pendingVisibleRefresh) {
      pendingVisibleRefresh = false
      if (visibleRefreshTimer) {
        clearTimeout(visibleRefreshTimer)
        visibleRefreshTimer = null
      }
      refreshVisibleTraceIds()
    }
  })
}

/**
 * True si un recalcul des traces visibles est en attente (demandé mais pas
 * encore effectué). Le handler 'idle' de la carte le consomme des que la carte
 * atteint un etat stable, garantissant que les clusters sont rendus.
 */
let pendingVisibleRefresh = false
/** Timer de secours : force le recalcul si l'état stable ('idle') n'arrive pas. */
let visibleRefreshTimer: ReturnType<typeof setTimeout> | null = null
/** Délai maximal d'attente de l'état stable avant recalcul forcé (ms). */
const VISIBLE_REFRESH_FALLBACK_MS = 800

/**
 * Demande un recalcul des traces visibles, **différé** jusqu'au prochain état
 * stable (evenement 'idle'). Juste après un `setData` de la source (import,
 * suppression, favori…), le re-clustering est **asynchrone** : interroger
 * `queryRenderedFeatures` immédiatement renverrait des données transitoires
 * (périmées ou vides) et la liste des circuits serait faussée (nouveau circuit
 * absent, circuits manquants jusqu'au prochain déplacement de carte). Un timer
 * de secours garantit le recalcul même si l'événement 'idle' n'arrivait pas.
 */
function scheduleVisibleRefresh() {
  if (!map || !mapReady) return
  pendingVisibleRefresh = true
  if (visibleRefreshTimer) clearTimeout(visibleRefreshTimer)
  visibleRefreshTimer = setTimeout(() => {
    visibleRefreshTimer = null
    pendingVisibleRefresh = false
    refreshVisibleTraceIds()
  }, VISIBLE_REFRESH_FALLBACK_MS)
}

// --- Réactivité : mise à jour des données sans recréer la carte ---

/** true une fois que les couches personnalisées ont été ajoutées au style. */
let mapReady = false

// --- État du focus temporaire (clic Info dans Circuit.vue) ---

/** Vue (centre + zoom) sauvegardée avant un focus, pour restauration à la fermeture. */
let savedCenter: mapboxgl.LngLat | null = null
let savedZoom = 0
/** Compteur d'epoch pour annuler un focus en cours de chargement asynchrone. */
let focusEpoch = 0

// Bascule favori / affichage / import / suppression : rafraîchir les sources.
watch(
  () => tracesStore.traces,
  () => {
    if (!map || !mapReady) return
    // 1. Mettre à jour les points de départ (avec la propriété favorite).
    const source = map.getSource('traces') as mapboxgl.GeoJSONSource | undefined
    if (source) {
      source.setData(buildTracesGeoJSON())
    }
    // 2. Recharger les LineStrings favorites / affichées.
    refreshLineLayers()
    // 3. Rafraîchir le popup courant (si ouvert) pour rester cohérent avec
    //    l'état modifié depuis n'importe où (Circuit.vue, popup, etc.).
    rebuildCurrentPopup()
    // 4. Recalculer les traces visibles des que la carte est stable (le
    //    reclustering apres setData est asynchrone ; on attend l'etat idle).
    scheduleVisibleRefresh()
  },
  { deep: true },
)

// Région OSM sélectionnée dans la fenêtre de gestion : aperçu sur la carte.
watch(
  () => osmStore.previewGeometry,
  () => applyOsmPreview(),
)

// Régions présentes : coloration par état et exclusion de la sélection.
watch(
  () => [osmStore.presentRegions, osmStore.previewRegionId] as const,
  () => applyPresentRegions(),
)

// Couverture du dataset hermes actif : recalculée quand le dataset actif ou
// les géométries de régions/polygones changent.
watch(
  () =>
    [
      hermesStore.activeDatasetId,
      hermesStore.datasets,
      hermesStore.regions,
      hermesStore.polygons,
    ] as const,
  () => applyHermesCoverage(),
)

// Focus temporaire sur un circuit (clic Info) : isoler la trace et la cadrer.
watch(
  () => tracesStore.focusedTraceId,  async (newId) => {
    if (!map || !mapReady) return
    const epoch = ++focusEpoch
    const duration = getParam('Carte.Traces.dureeFlyTo') ?? 500

    if (newId) {
      // --- Ouverture du focus ---
      // 1. Sauvegarder la vue courante pour pouvoir la restaurer à la fermeture.
      savedCenter = map.getCenter()
      savedZoom = map.getZoom()
      // 2. Masquer les autres traces (favoris + traces affichées forcées).
      if (map.getLayer('favorites-line')) {
        map.setLayoutProperty('favorites-line', 'visibility', 'none')
      }
      if (map.getLayer('displayed-traces-line')) {
        map.setLayoutProperty('displayed-traces-line', 'visibility', 'none')
      }
      // 3. Charger la géométrie de la trace ciblée et l'afficher dans la couche dédiée.
      try {
        const geom = await tracesStore.getTraceGeometry(newId)
        if (epoch !== focusEpoch) return // un autre focus (ou fermeture) a pris le dessus
        const source = map.getSource('focus-traces') as mapboxgl.GeoJSONSource | undefined
        if (source) {
          source.setData({ type: 'FeatureCollection', features: [geom] })
        }
        if (map.getLayer('focus-traces-line')) {
          map.setLayoutProperty('focus-traces-line', 'visibility', 'visible')
        }
        // 4. Cadrer la carte sur la trace (fitBounds calcule centre + zoom optimaux).
        map.fitBounds(computeBounds(geom), { padding: 60, duration, essential: true })
      } catch (error) {
        console.error(`Géométrie introuvable pour le focus sur la trace ${newId} :`, error)
      }
    } else {
      // --- Fermeture du focus ---
      // 1. Masquer la couche dédiée.
      if (map.getLayer('focus-traces-line')) {
        map.setLayoutProperty('focus-traces-line', 'visibility', 'none')
      }
      // 2. Réafficher les favoris et traces affichées (leurs données sont toujours en source).
      if (map.getLayer('favorites-line')) {
        map.setLayoutProperty('favorites-line', 'visibility', 'visible')
      }
      if (map.getLayer('displayed-traces-line')) {
        map.setLayoutProperty('displayed-traces-line', 'visibility', 'visible')
      }
      // 3. Restaurer la vue sauvegardée.
      if (savedCenter) {
        map.flyTo({ center: savedCenter, zoom: savedZoom, duration, essential: true })
      }
    }
  },
)
/**
 * Import d'une trace : cadre la carte sur la trace nouvellement importée,
 * demandée par le signal one-shot `traceToFrameId` (posé par `importerGpx`).
 * La trace occupe au plus 80 % de la hauteur et de la largeur de la carte
 * (marge de 10 % de chaque côté).
 *
 * Le signal n'est consommé que lorsque la carte est **prête** : tant qu'elle ne
 * l'est pas il reste armé, et le cadrage est repris par le handler `load`. Le
 * watch n'étant pas immédiat, un signal posé avant que la carte soit prête
 * serait sinon perdu — et resterait armé, hors du contrat one-shot.
 *
 * À l'inverse, un cadrage **tenté** consomme le signal même s'il échoue : ses
 * causes sont durables (géométrie illisible, GPX disparu), un second essai
 * échouerait à l'identique, et un signal gardé armé ferait sauter la carte plus
 * tard, au retour sur l'accueil, sur un import que l'utilisateur a oublié.
 */
async function framePendingTrace() {
  const id = tracesStore.traceToFrameId
  if (!map || !mapReady || !id) return

  // One-shot : consommé dès qu'il est honoré, que le cadrage réussisse ou non.
  tracesStore.traceToFrameId = null

  try {
    const geom = await tracesStore.getTraceGeometry(id)
    const bounds = computeBounds(geom)
    const rect = map.getContainer().getBoundingClientRect()
    map.fitBounds(bounds, {
      padding: {
        top: rect.height * 0.1,
        bottom: rect.height * 0.1,
        left: rect.width * 0.1,
        right: rect.width * 0.1,
      },
      duration: getParam('Carte.Traces.dureeFlyTo') ?? 500,
      essential: true,
    })
  } catch (error) {
    console.error(`Cadrage impossible pour la trace ${id} :`, error)
  }
}

// Le signal change : le cadrage est honoré dès que la carte est prête (sinon
// `framePendingTrace` le laisse armé pour le handler `load`).
watch(() => tracesStore.traceToFrameId, framePendingTrace)
watch(
  () => settingsStore.settings,
  () => {
    if (!map || !mapReady) return
    // Les couches attendues doivent exister avant tout setPaintProperty.
    if (!map.getLayer('clusters')
      || !map.getLayer('unclustered-point')
      || !map.getLayer('favorites-line')
      || !map.getLayer('displayed-traces-line')) {
      return
    }

    // Couleur des clusters (favori en priorité).
    map.setPaintProperty('clusters', 'circle-color', buildClusterColorExpression())

    // Couleur des points de départ non clusterisés (favori → couleur trace favorite).
    map.setPaintProperty('unclustered-point', 'circle-color', buildPointColorExpression())

    // Couche favoris : couleur + épaisseur.
    const couleurTrace = getColor('Carte.Favoris.couleurTrace', '#FFEB3BFF')
    const epaisseurFavori = getParam('Carte.Favoris.epaisseur') ?? 6
    map.setPaintProperty('favorites-line', 'line-color', couleurTrace)
    map.setPaintProperty('favorites-line', 'line-width', epaisseurFavori)

    // Couche traces affichées : épaisseur + dégradé.
    const epaisseurTrace = getParam('Carte.Traces.epaisseur') ?? 4
    map.setPaintProperty('displayed-traces-line', 'line-width', epaisseurTrace)
    map.setPaintProperty('displayed-traces-line', 'line-gradient', buildGradientExpression())

    // Couche focus (même représentation que les traces affichées).
    if (map.getLayer('focus-traces-line')) {
      map.setPaintProperty('focus-traces-line', 'line-width', epaisseurTrace)
      map.setPaintProperty('focus-traces-line', 'line-gradient', buildGradientExpression())
    }
  },
  { deep: true },
)

// Changement de thème (clair ↔ sombre) : appliquer la classe sombre et
// resynchroniser le canvas. On évite de binder isDarkMode dans le template
// (un re-render du template par Vue désynchronise le canvas Mapbox) ; on
// bascule la classe CSS à la main puis on force un resize au frame suivant.
watch(
  () => appStore.isDarkMode,
  (dark) => {
    if (!mapContainer.value) return
    mapContainer.value.classList.toggle('map-dark', dark)
    // Le changement de thème recalcule la mise en page Vuetify : attendre le
    // prochain frame pour que les dimensions soient stabilisées avant resize().
    requestAnimationFrame(() => map?.resize())
  },
)

// --- Cycle de vie ---

onMounted(async () => {
  // Charger la couverture hermes en parallèle du reste ; elle s'affichera dès
  // que la carte et les listes seront prêtes.
  void hermesStore.ensureCoverageData()

  // Appliquer la classe sombre dès le montage si le thème actif est sombre.
  if (mapContainer.value && appStore.isDarkMode) {
    mapContainer.value.classList.add('map-dark')
  }

  // Charger le token Mapbox depuis les paramètres
  let token = ''
  try {
    token = await settingsStore.getSettingValue('Systeme.Key.mapBox')
  } catch (error) {
    console.error('Failed to retrieve MapBox token from settings:', error)
  }

  mapboxgl.accessToken = token || ''

  // Restaurer la dernière vue mémorisée (centrage/zoom) avant l'initialisation.
  const initialView = await loadPersistedView()

  // Initialiser la carte
  initializeMap(initialView)

  // Surveiller le redimensionnement du conteneur pour recalculer le canvas.
  // Un changement de thème recalcule la mise en page Vuetify (variables CSS),
  // ce qui modifie les dimensions du conteneur sans que Mapbox ne le détecte ;
  // map.resize() resynchronise le canvas avec la nouvelle taille.
  if (mapContainer.value) {
    resizeObserver = new ResizeObserver(() => {
      map?.resize()
    })
    resizeObserver.observe(mapContainer.value)
  }
})

onUnmounted(() => {
  mapReady = false
  if (moveEndTimer) clearTimeout(moveEndTimer)
  if (visibleRefreshTimer) clearTimeout(visibleRefreshTimer)
  if (resizeObserver) {
    resizeObserver.disconnect()
    resizeObserver = null
  }
  closeCurrentPopup()
  // Le focus est un état de store : il survit à la navigation, alors que les
  // deux gardes qui le consomment (moveend et refreshVisibleTraceIds)
  // disparaissent avec cette carte. Un focus encore armé au retour figerait la
  // liste des circuits pour toute la session — il meurt donc avec la carte.
  tracesStore.focusedTraceId = null
  if (map) {
    map.remove()
    map = null
  }
})
</script>

<style>
/* make the map container fill its parent */
.map-container {
  width: 100%;
  height: 100%;
}

/*
 * Thème sombre des popups Mapbox.
 * Par défaut, .mapboxgl-popup-content a un fond blanc (#fff) codé en dur.
 * En mode sombre, on bascule le fond, le texte et la pointe (tip) du popup.
 * Les popups étant des enfants du conteneur de la carte, le sélecteur
 * .map-dark .mapboxgl-popup-* les cible uniquement quand le thème est sombre.
 */
.map-dark .mapboxgl-popup-content {
  background: #1e1e1e; /* grey-darken-4 (cohérent avec le thème Vuetify dark) */
  color: #ffffff;
}

/* Bouton de fermeture du popup : couleur claire en mode sombre */
.map-dark .mapboxgl-popup-close-button {
  color: #ffffff;
}

/* Pointe (tip) du popup : couleur du fond sombre */
.map-dark.mapboxgl-popup-anchor-top .mapboxgl-popup-tip,
.map-dark .mapboxgl-popup-anchor-top .mapboxgl-popup-tip {
  border-bottom-color: #1e1e1e;
}
.map-dark.mapboxgl-popup-anchor-bottom .mapboxgl-popup-tip,
.map-dark .mapboxgl-popup-anchor-bottom .mapboxgl-popup-tip {
  border-top-color: #1e1e1e;
}
.map-dark.mapboxgl-popup-anchor-left .mapboxgl-popup-tip,
.map-dark .mapboxgl-popup-anchor-left .mapboxgl-popup-tip {
  border-right-color: #1e1e1e;
}
.map-dark.mapboxgl-popup-anchor-right .mapboxgl-popup-tip,
.map-dark .mapboxgl-popup-anchor-right .mapboxgl-popup-tip {
  border-left-color: #1e1e1e;
}
</style>
