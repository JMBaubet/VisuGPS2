<template>
  <div class="alt-map">
    <div ref="mapContainer" class="alt-map__canvas" />

    <MapStyleWidget v-if="hasMapboxKey" view="altimetrie" slope />

    <v-card
      v-if="candidates.length > 0 && candidatePoint"
      class="alt-map__candidates"
      :style="candidateStyle"
      @click.stop
    >
      <v-list density="compact" nav>
        <v-list-subheader>Choisir le passage</v-list-subheader>
        <v-list-item
          v-for="(candidate, index) in candidates"
          :key="`${candidate.km}-${index}`"
          @click="chooseCandidate(candidate)"
        >
          <v-list-item-title>{{ formatPickKm(candidate.km) }}</v-list-item-title>
        </v-list-item>
      </v-list>
    </v-card>

    <v-progress-circular
      v-if="mapLoading"
      class="alt-map__loading"
      :size="48"
      :width="6"
      color="primary"
      indeterminate
    />

    <v-empty-state
      v-if="!hasMapboxKey"
      class="alt-map__placeholder"
      icon="mdi-map-outline"
      title="Clé Mapbox requise"
      text="Renseignez la clé dans les paramètres (Systeme.Key.mapBox) pour afficher la carte."
    />
  </div>
</template>

<script setup lang="ts">
/**
 * Carte 3D de la vue Altimétrie.
 *
 * Elle superpose :
 * - les segments de pente colorés — ou d'un aplat indigo si le réglage
 *   `Altimetrie.Visualisation.colorerPentes` est coupé — découpés sur la
 *   géométrie d'origine de la trace nettoyée (`trace.geojson`), sans liseré ;
 * - les montées non sélectionnées en teal ;
 * - les bornes vallée/sommet des montées ;
 * - la montée sélectionnée : ses segments de pente redessinés au-dessus et
 *   épaissis.
 *
 * En mode Tunnels, les bornes de montée sont masquées et un layer de tunnels
 * est affiché : trait teal de la charte, tunnel sélectionné en bleu épaissi. Un
 * groupe fusionné est peint en une seule bande continue, du premier au dernier
 * portail.
 *
 * En mode création, un clic près de la trace est projeté sur le segment le plus
 * proche et alimente la création d'une montée ou d'un tunnel ; les passages
 * superposés sont proposés dans un petit menu avec leur kilomètre.
 *
 * Le terrain Mapbox est activé (relief, pitch 60) et les couches sont drapées
 * sur le relief. Le composant ne connaît ni le store ni la vue : il reçoit ses
 * données en props, émet les créations et expose `centerOnDistance` au widget
 * de profil.
 */
import { computed, onMounted, onUnmounted, ref, shallowRef, watch } from 'vue'
import mapboxgl from 'mapbox-gl'
import type { ExpressionSpecification, MapMouseEvent } from 'mapbox-gl'
import 'mapbox-gl/dist/mapbox-gl.css'
import type { AltimetrieFile } from '../../stores/altimetrie'
import type { Tunnel } from '../../stores/tunnels'
import { useSettingsStore } from '../../stores/settings'
import { MIN_CLIMB_LENGTH_KM } from '../../utils/altimetrieClimbs'
import {
  kmToPosition,
  snapOnTrace,
  snapToPoint,
  type TraceMeasurePoint,
} from '../../algorithms/segmentBounds'
import {
  pickTraceCandidates,
  type TracePickCandidate,
} from '../../utils/altimetrieMapPick'
import {
  MIN_TUNNEL_LENGTH_KM,
  tunnelRangeOverlaps,
} from '../../utils/altimetrieTunnels'
import MapStyleWidget from '../map/MapStyleWidget.vue'
import {
  MAP_3D_PITCH,
  MAP_COLORS,
  applyMapRelief,
  casingWidth,
  framePadding,
} from '../../utils/mapTheme'
import { DEFAULT_MAP_STYLE_ID, styleUrlFor } from '../../utils/mapStyles'
import { PIN_COLORS, createPinElement } from '../../utils/mapPins'
import {
  ALTIMETRIE_LAYER_IDS,
  ALTIMETRIE_SOURCE_IDS,
  addAltimetrieLayers,
  buildClimbFeatures,
  buildCreationPickFeature,
  buildMarkerFeatures,
  buildSegmentFeatures,
  buildSelectedClimbSegments,
  buildTunnelEndpointFeatures,
  buildTunnelFeatures,
  buildTracePath,
  buildValidatedClimbFeatures,
  coordinateAtDistance,
  emptyFC,
  geojsonSource,
  profilePointAt,
  slicePathCoordinates,
  sliceProfileCoordinates,
  type TracePath,
} from './altimetrieMapLayers'

const props = defineProps<{
  /** Onglet actif : montées ou tunnels. */
  mode: 'climbs' | 'tunnels'
  file: AltimetrieFile | null
  /** Géométrie complète de la trace (`trace.geojson`). */
  traceGeometry: GeoJSON.Feature | null
  selectedClimbId: number | null
  /** Tunnels physiques ; un groupe fusionné est peint comme une bande unique. */
  tunnels: Tunnel[]
  selectedTunnelIds: string[]
  /** Création en cours : montée, tunnel, ou aucune. */
  creationKind: 'climb' | 'tunnel' | null
}>()

const emit = defineEmits<{
  'create-climb': [payload: { startKm: number; endKm: number }]
  'create-tunnel': [payload: { startKm: number; endKm: number }]
  'create-error': [message: string]
  'create-tunnel-error': [message: string]
  'draft-bounds': [
    payload: { climbId: number; handle: 'valley' | 'summit'; km: number },
  ]
  'edit-bounds': [
    payload: { climbId: number; handle: 'valley' | 'summit'; km: number },
  ]
  'draft-tunnel-bounds': [
    payload: { tunnelId: string; handle: 'entrance' | 'exit'; km: number },
  ]
  'edit-tunnel-bounds': [
    payload: { tunnelId: string; handle: 'entrance' | 'exit'; km: number },
  ]
}>()

type DragTarget =
  | {
      kind: 'climb'
      climbId: number
      handle: 'valley' | 'summit'
      startKm: number
    }
  | {
      kind: 'tunnel'
      tunnelId: string
      handle: 'entrance' | 'exit'
      startKm: number
    }

const settingsStore = useSettingsStore()

const mapContainer = ref<HTMLDivElement | null>(null)
const map = shallowRef<mapboxgl.Map | null>(null)
const mapReady = ref(false)
const hasMapboxKey = ref(false)

/** Rayon écran de sélection d'un passage autour du clic (pixels). */
const PICK_RADIUS_PX = 24

/** Hauteur réservée au widget de profil, en bas de la carte. */
const PROFILE_RESERVE = 320

/** Premier point de la création en cours, en kilomètres. */
const creationKm = ref<number | null>(null)
/** Passages proposés quand plusieurs points se superposent. */
const candidates = ref<TracePickCandidate[]>([])
/** Position écran du menu de candidats. */
const candidatePoint = ref<{ x: number; y: number } | null>(null)

/** Glissement en cours d'une borne sélectionnée. */
let dragState: DragTarget | null = null
/** Profil projeté et ses distances cumulées, figés pour la durée du glissement. */
let dragMeasures: TraceMeasurePoint[] = []
let dragProjected: mapboxgl.Point[] = []
let dragMoved = false
let dragLastKm = 0
/** Le curseur survole-t-il une borne déplaçable ? */
let hoverDraggable = false

const candidateStyle = computed(() => {
  const point = candidatePoint.value
  const container = mapContainer.value
  if (!point || !container) return {}

  const width = 220
  const height = Math.min(48 + candidates.value.length * 36, 280)
  const left = Math.max(
    8,
    Math.min(point.x + 8, container.clientWidth - width - 8),
  )
  const top = Math.max(
    8,
    Math.min(point.y + 8, container.clientHeight - height - 8),
  )
  return { left: `${left}px`, top: `${top}px`, width: `${width}px` }
})

/** File d'attente des rendus demandés avant que la carte soit prête. */
const readyQueue: Array<() => void> = []

let resizeObserver: ResizeObserver | null = null
/** Premier cadrage : la carte s'ouvre sur la trace entière, une seule fois. */
let framed = false
/** URL du style actuellement posé sur la carte (compare les changements). */
let currentStyleUrl = ''

const mapLoading = computed(() => hasMapboxKey.value && !mapReady.value)

/** Chemin d'origine de la trace, avec distances cumulées 2D. */
const tracePath = computed(() => buildTracePath(props.traceGeometry))

/** Dernier contenu poussé dans la source des segments. */
let lastSegmentsSource: AltimetrieFile['segments'] | null = null
let lastSegmentsPath: TracePath | null = null

/** Valeur d'un paramètre via son chemin. */
function getParam(path: string): unknown {
  return settingsStore.getParamDef(path)?.value
}

/** Identifiant de style réglé pour la vue (`Carte.Style.altimetrie.style`). */
function styleSettingId(): string {
  const value = settingsStore.getParamDef('Carte.Style.altimetrie.style')?.value
  return typeof value === 'string' ? value : DEFAULT_MAP_STYLE_ID
}

/** Relief 3D réglé pour la vue (`Carte.Style.altimetrie.mode3D`). */
function mode3DSetting(): boolean {
  return settingsStore.getParamDef('Carte.Style.altimetrie.mode3D')?.value === true
}

/** Applique le style réglé s'il diffère de celui de la carte. */
function applyBaseStyle(): void {
  const instance = map.value
  if (!instance || !mapReady.value) return
  const url = styleUrlFor(styleSettingId())
  if (url === currentStyleUrl) return
  currentStyleUrl = url
  // `diff: false` : les sources et couches personnalisées sont toutes retirées
  // puis recréées par l'écouteur `style.load` — aucun état résiduel. Les deux
  // propriétés de police locales sont requises par le type de Mapbox.
  instance.setStyle(url, {
    diff: false,
    localFontFamily: undefined,
    localIdeographFontFamily: undefined,
  })
}

/**
 * Applique les réglages `Altimetrie.Visualisation` aux couches Mapbox.
 *
 * `colorerPentes` choisit la couleur des segments : catégorie de pente, ou
 * aplat indigo de la charte. Les montées non sélectionnées (teal) restent plus
 * larges que la trace pour la recouvrir. La montée sélectionnée est redessinée
 * au-dessus **à la largeur de la trace**, avec un liseré blanc ; elle garde ses
 * couleurs de pente en mode « pentes » et prend le violet d'édition en mode uni.
 * Une montée **validée** est verte en mode uni ; en mode « pentes », elle n'est
 * pas recouverte et un liseré vert sous la trace la signale.
 */
function applyLayerStyle(): void {
  const instance = map.value
  if (!instance || !mapReady.value) return
  if (!instance.getLayer(ALTIMETRIE_LAYER_IDS.segments)) return

  const largeurBrute = Number(
    getParam('Altimetrie.Visualisation.largeurTrace') ?? 5,
  )
  const largeurTrace = Number.isFinite(largeurBrute) ? largeurBrute : 5
  const pentes = getParam('Altimetrie.Visualisation.colorerPentes') !== false
  const couleurSegments = pentes
    ? (['get', 'color'] as unknown as ExpressionSpecification)
    : MAP_COLORS.trace
  const couleurSelection = pentes
    ? (['get', 'color'] as unknown as ExpressionSpecification)
    : ([
        'case',
        ['boolean', ['get', 'validated'], false],
        MAP_COLORS.validated,
        MAP_COLORS.edition,
      ] as unknown as ExpressionSpecification)
  // Le liseré de la montée sélectionnée est vert quand elle est validée : en
  // mode « pentes », c'est lui qui porte le vert (la ligne garde ses pentes).
  const couleurCasingSelection = [
    'case',
    ['boolean', ['get', 'validated'], false],
    MAP_COLORS.validated,
    '#ffffff',
  ] as unknown as ExpressionSpecification
  // Montées validées : vert uni quand la pente n'est pas affichée ; en mode
  // « pentes », la montée n'est pas recouverte (transparente) et c'est le liseré
  // vert sous la trace qui la signale.
  const couleurClimb = pentes
    ? ([
        'case',
        ['boolean', ['get', 'validated'], false],
        'rgba(0, 0, 0, 0)',
        MAP_COLORS.segment,
      ] as unknown as ExpressionSpecification)
    : ([
        'case',
        ['boolean', ['get', 'validated'], false],
        MAP_COLORS.validated,
        MAP_COLORS.segment,
      ] as unknown as ExpressionSpecification)

  instance.setPaintProperty(
    ALTIMETRIE_LAYER_IDS.segments,
    'line-color',
    couleurSegments,
  )
  instance.setPaintProperty(
    ALTIMETRIE_LAYER_IDS.segments,
    'line-width',
    largeurTrace,
  )
  instance.setPaintProperty(
    ALTIMETRIE_LAYER_IDS.validatedClimbCasing,
    'line-width',
    casingWidth(largeurTrace),
  )
  instance.setPaintProperty(
    ALTIMETRIE_LAYER_IDS.validatedClimbCasing,
    'line-opacity',
    pentes ? 1 : 0,
  )
  instance.setPaintProperty(ALTIMETRIE_LAYER_IDS.climbs, 'line-color', couleurClimb)
  instance.setPaintProperty(
    ALTIMETRIE_LAYER_IDS.climbs,
    'line-width',
    largeurTrace + 2,
  )
  instance.setPaintProperty(
    ALTIMETRIE_LAYER_IDS.selected,
    'line-color',
    couleurSelection,
  )
  instance.setPaintProperty(
    ALTIMETRIE_LAYER_IDS.selected,
    'line-width',
    largeurTrace,
  )
  instance.setPaintProperty(
    ALTIMETRIE_LAYER_IDS.selectedCasing,
    'line-color',
    couleurCasingSelection,
  )
  instance.setPaintProperty(
    ALTIMETRIE_LAYER_IDS.selectedCasing,
    'line-width',
    casingWidth(largeurTrace),
  )
}

function whenMapReady(fn: () => void): void {
  if (mapReady.value && map.value) fn()
  else readyQueue.push(fn)
}

/**
 * Chemin utilisable pour le découpage.
 *
 * La géométrie d'origine et le profil partagent la même base de distances 2D.
 * Un écart trop important (points sans altitude ignorés par l'analyse) ferait
 * glisser les segments : on retombe alors sur le profil échantillonné.
 */
function usableTracePath(): TracePath | null {
  const file = props.file
  const path = tracePath.value
  if (!file || !path) return null

  const expected = file.trace.totalDistanceM
  if (expected > 0 && Math.abs(path.totalM - expected) / expected > 0.02) {
    return null
  }
  return path
}

/** Chemin utilisé pour la sélection, avec repli sur le profil échantillonné. */
function creationPath(): {
  coordinates: [number, number][]
  cumulative: number[]
} | null {
  const path = usableTracePath()
  if (path) {
    return { coordinates: path.coordinates, cumulative: path.cumulative }
  }

  const profile = props.file?.profile
  if (!profile || profile.length < 2) return null
  return {
    coordinates: profile.map(point => [point.lon, point.lat]),
    cumulative: profile.map(point => point.d),
  }
}

/** Kilomètre affiché dans le menu de choix d'un passage. */
function formatPickKm(km: number): string {
  return `${km.toFixed(3).replace('.', ',')} km`
}

/** Curseur de la carte selon création, glissement ou survol. */
function updateCursor(): void {
  const canvas = map.value?.getCanvas()
  if (!canvas) return
  if (dragState) {
    canvas.style.cursor = 'grabbing'
    return
  }
  if (props.creationKind) {
    canvas.style.cursor = 'crosshair'
    return
  }
  canvas.style.cursor = hoverDraggable ? 'ew-resize' : ''
}

/** Ferme le menu de candidats sans changer le premier point. */
function closeCandidates(): void {
  candidates.value = []
  candidatePoint.value = null
}

/** Signale une erreur au parent, avec le bon événement selon le mode. */
function emitCreationError(message: string): void {
  if (props.creationKind === 'tunnel') {
    emit('create-tunnel-error', message)
  } else if (props.creationKind === 'climb') {
    emit('create-error', message)
  }
}

/** Le point tombe-t-il déjà dans un tunnel ou une montée existante ? */
function isInsideExisting(km: number): boolean {
  if (props.creationKind === 'tunnel') {
    return props.tunnels.some(
      tunnel => km >= tunnel.startKm && km <= tunnel.endKm,
    )
  }
  if (props.creationKind === 'climb') {
    return (props.file?.climbs ?? []).some(
      climb => km >= climb.startKm && km <= climb.endKm,
    )
  }
  return false
}

/** La plage sélectionnée chevauche-t-elle un élément existant ? */
function hasCreationOverlap(startKm: number, endKm: number): boolean {
  if (props.creationKind === 'tunnel') {
    return tunnelRangeOverlaps(props.tunnels, startKm, endKm)
  }
  if (props.creationKind === 'climb') {
    return (props.file?.climbs ?? []).some(
      climb => startKm < climb.endKm && endKm > climb.startKm,
    )
  }
  return false
}

/** Enregistre un point de création, puis émet la création au second. */
function selectCreationPoint(candidate: TracePickCandidate): void {
  const kind = props.creationKind
  if (!kind) return

  if (creationKm.value === null) {
    if (isInsideExisting(candidate.km)) {
      emitCreationError(
        kind === 'climb'
          ? "Le point de vallée doit être en dehors d'une montée existante."
          : "Le point d'entrée doit être en dehors d'un tunnel existant.",
      )
      return
    }
    creationKm.value = candidate.km
    render(false)
    return
  }

  const startKm = Math.min(creationKm.value, candidate.km)
  const endKm = Math.max(creationKm.value, candidate.km)
  const minimum = kind === 'climb' ? MIN_CLIMB_LENGTH_KM : MIN_TUNNEL_LENGTH_KM

  if (endKm - startKm < minimum) {
    emitCreationError(
      kind === 'climb'
        ? 'La montée doit couvrir au moins 50 m.'
        : 'Le tunnel doit couvrir au moins 10 m.',
    )
    return
  }
  if (hasCreationOverlap(startKm, endKm)) {
    emitCreationError(
      kind === 'climb'
        ? 'La montée chevauche une montée existante.'
        : 'Le tunnel chevauche un tunnel existant.',
    )
    return
  }

  if (kind === 'climb') {
    emit('create-climb', { startKm, endKm })
  } else {
    emit('create-tunnel', { startKm, endKm })
  }
}

/** Retient le passage choisi dans le menu. */
function chooseCandidate(candidate: TracePickCandidate): void {
  closeCandidates()
  selectCreationPoint(candidate)
}

/** Clic sur la carte en mode création. */
function onMapClick(event: MapMouseEvent): void {
  if (!props.creationKind) return
  if (candidates.value.length > 0) {
    closeCandidates()
    return
  }

  const instance = map.value
  const path = creationPath()
  if (!instance || !path) return

  const screenCoordinates = path.coordinates.map(coordinate => {
    const point = instance.project(coordinate)
    return [point.x, point.y] as [number, number]
  })
  const picks = pickTraceCandidates(
    path.coordinates,
    screenCoordinates,
    path.cumulative,
    { x: event.point.x, y: event.point.y },
    PICK_RADIUS_PX,
  )

  if (picks.length === 0) {
    emitCreationError('Cliquez plus près de la trace.')
    return
  }
  if (picks.length === 1) {
    selectCreationPoint(picks[0])
    return
  }

  candidates.value = picks
  candidatePoint.value = { x: event.point.x, y: event.point.y }
}

/** Réinitialise la sélection de création en cours. */
function resetCreation(): void {
  creationKm.value = null
  candidates.value = []
  candidatePoint.value = null
  render(false)
}

/** Point du canvas correspondant à un événement souris. */
function canvasPoint(event: MouseEvent): mapboxgl.Point | null {
  const canvas = map.value?.getCanvas()
  if (!canvas) return null
  const rect = canvas.getBoundingClientRect()
  return new mapboxgl.Point(event.clientX - rect.left, event.clientY - rect.top)
}

/**
 * Projette les points de la trace à l'écran et retient leurs distances cumulées.
 *
 * La grille est celle des **points de la trace** — la même que le backend
 * résout (`find_idx_at_dist`), d'où le repli identique à la création si la
 * géométrie d'origine s'écarte de l'analyse. Le profil ne conviendrait pas : il
 * n'est échantillonné que tous les 50 m, et un petit glissement reviendrait au
 * point d'origine. Projeter une fois suffit — le panoramique est coupé.
 */
function captureDragGeometry(): void {
  const instance = map.value
  const path = creationPath()
  if (!instance || !path) {
    dragMeasures = []
    dragProjected = []
    return
  }
  dragMeasures = path.coordinates.map((coordinate, index) => ({
    lat: coordinate[1],
    lon: coordinate[0],
    distance_m: path.cumulative[index] ?? 0,
  }))
  dragProjected = dragMeasures.map(point =>
    instance.project([point.lon, point.lat]),
  )
}

/** Borne sélectionnée sous le point, ou null. */
function dragTargetAt(point: mapboxgl.Point): DragTarget | null {
  const instance = map.value
  if (!instance || !mapReady.value) return null

  if (props.mode === 'climbs') {
    const features = instance.queryRenderedFeatures(point, {
      layers: [
        ALTIMETRIE_LAYER_IDS.markers,
        ALTIMETRIE_LAYER_IDS.climbPins,
      ],
    })
    for (const feature of features) {
      // `draggable` porte à la fois la sélection et le gel d'une montée validée.
      if (feature.properties?.draggable !== true) continue
      const role = String(feature.properties?.role ?? '')
      if (role !== 'valley' && role !== 'summit') continue
      const climbId = Number(feature.properties?.climbId)
      if (!Number.isFinite(climbId)) continue
      const climb = props.file?.climbs.find(
        candidate => candidate.id === climbId,
      )
      if (!climb) continue
      return {
        kind: 'climb',
        climbId,
        handle: role,
        startKm: role === 'valley' ? climb.startKm : climb.endKm,
      }
    }
    return null
  }

  const features = instance.queryRenderedFeatures(point, {
    layers: [
      ALTIMETRIE_LAYER_IDS.tunnelEndpointCircles,
      ALTIMETRIE_LAYER_IDS.tunnelEndpointPins,
    ],
  })
  for (const feature of features) {
    if (feature.properties?.selected !== true) continue
    if (feature.properties?.draggable !== true) continue
    const role = String(feature.properties?.role ?? '')
    if (role !== 'entry' && role !== 'exit') continue
    const tunnelId = String(feature.properties?.tunnelId ?? '')
    if (!tunnelId) continue
    const tunnel = props.tunnels.find(
      candidate => candidate.id === tunnelId,
    )
    if (!tunnel) continue
    return {
      kind: 'tunnel',
      tunnelId,
      handle: role === 'entry' ? 'entrance' : 'exit',
      startKm: role === 'entry' ? tunnel.startKm : tunnel.endKm,
    }
  }
  return null
}

/**
 * Démarre le glissement d'une borne sélectionnée.
 *
 * L'écouteur est posé sur le canvas en phase **capture** : il intercepte le
 * mousedown avant le `dragPan` de Mapbox. Sans cela, la carte commence à se
 * déplacer avant que notre handler ne puisse désactiver le panoramique.
 */
function onCanvasMouseDown(event: MouseEvent): void {
  if (event.button !== 0) return
  if (props.creationKind || dragState) return

  const instance = map.value
  const canvas = instance?.getCanvas()
  if (!instance || !canvas) return

  const point = canvasPoint(event)
  if (!point) return
  const target = dragTargetAt(point)
  if (!target) return

  event.preventDefault()
  event.stopPropagation()

  dragState = target
  dragLastKm = target.startKm
  dragMoved = false
  hoverDraggable = false
  captureDragGeometry()

  instance.dragPan.disable()
  window.addEventListener('mousemove', onDragMove)
  window.addEventListener('mouseup', onDragEnd)
  window.addEventListener('blur', onDragEnd)
  updateCursor()
}

/**
 * Accroche la borne au tracé sous le curseur, sans écriture.
 *
 * Montées : au **point** du profil le plus proche. Tunnels : **sur la trace**,
 * entre deux échantillons. La borne d'origine départage les tronçons
 * superposés — la trace peut repasser sur elle-même.
 */
function onDragMove(event: MouseEvent): void {
  const target = dragState
  if (!target || dragProjected.length === 0) return

  const point = canvasPoint(event)
  if (!point) return
  // Position de la borne d'origine : elle départage les superpositions.
  const current = kmToPosition(dragMeasures, target.startKm)

  if (target.kind === 'climb') {
    const index = snapToPoint(dragProjected, point, {
      currentIndex: current.index,
    })
    if (index === null) return
    dragMoved = true
    dragLastKm = dragMeasures[index].distance_m / 1000
    emit('draft-bounds', {
      climbId: target.climbId,
      handle: target.handle,
      km: dragLastKm,
    })
    return
  }

  const position = snapOnTrace(dragProjected, point, {
    currentIndex: current.index,
  })
  if (position === null) return
  const from = dragMeasures[position.index]
  const to = dragMeasures[position.index + 1] ?? from
  dragMoved = true
  dragLastKm =
    (from.distance_m +
      position.fraction * (to.distance_m - from.distance_m)) /
    1000
  emit('draft-tunnel-bounds', {
    tunnelId: target.tunnelId,
    handle: target.handle,
    km: dragLastKm,
  })
}

/** Termine le glissement et valide la borne si la souris a bougé. */
function onDragEnd(): void {
  const target = dragState
  const moved = dragMoved
  const km = dragLastKm
  cleanupDrag()
  if (!target || !moved) return

  if (target.kind === 'climb') {
    emit('edit-bounds', {
      climbId: target.climbId,
      handle: target.handle,
      km,
    })
  } else {
    emit('edit-tunnel-bounds', {
      tunnelId: target.tunnelId,
      handle: target.handle,
      km,
    })
  }
}

/** Réactive le déplacement de carte et détache les écouteurs. */
function cleanupDrag(): void {
  dragState = null
  dragMoved = false
  dragMeasures = []
  dragProjected = []
  map.value?.dragPan.enable()
  window.removeEventListener('mousemove', onDragMove)
  window.removeEventListener('mouseup', onDragEnd)
  window.removeEventListener('blur', onDragEnd)
  updateCursor()
}

/** Curseur de survol d'une borne sélectionnée. */
function onMapHoverMove(event: MapMouseEvent): void {
  if (dragState || props.creationKind) return
  const next = dragTargetAt(event.point) !== null
  if (next !== hoverDraggable) {
    hoverDraggable = next
    updateCursor()
  }
}

/** Quitte la carte : le curseur redevient normal. */
function onCanvasLeave(): void {
  if (dragState || !hoverDraggable) return
  hoverDraggable = false
  updateCursor()
}

/** Pousse les données courantes dans les sources de la carte. */
function render(fit = false): void {
  whenMapReady(() => {
    const instance = map.value
    if (!instance) return

    const file = props.file
    const path = usableTracePath()
    const segmentsSource = geojsonSource(
      instance,
      ALTIMETRIE_SOURCE_IDS.segments,
    )
    const climbsSource = geojsonSource(instance, ALTIMETRIE_SOURCE_IDS.climbs)
    const validatedClimbsSource = geojsonSource(
      instance,
      ALTIMETRIE_SOURCE_IDS.validatedClimbs,
    )
    const markersSource = geojsonSource(instance, ALTIMETRIE_SOURCE_IDS.markers)
    const selectedSource = geojsonSource(instance, ALTIMETRIE_SOURCE_IDS.selected)
    const tunnelsSource = geojsonSource(instance, ALTIMETRIE_SOURCE_IDS.tunnels)
    const tunnelEndpointsSource = geojsonSource(
      instance,
      ALTIMETRIE_SOURCE_IDS.tunnelEndpoints,
    )
    const creationSource = geojsonSource(
      instance,
      ALTIMETRIE_SOURCE_IDS.creationPick,
    )

    // Les segments ne changent pas pendant un glissement : on ne reconstruit
    // la géométrie complète que lorsque le fichier ou le chemin change.
    if (
      file &&
      (file.segments !== lastSegmentsSource || path !== lastSegmentsPath)
    ) {
      segmentsSource?.setData(buildSegmentFeatures(file, path))
      lastSegmentsSource = file.segments
      lastSegmentsPath = path
    } else if (!file) {
      segmentsSource?.setData(emptyFC())
      lastSegmentsSource = null
      lastSegmentsPath = null
    }

    if (props.mode === 'tunnels') {
      tunnelsSource?.setData(
        file
          ? buildTunnelFeatures(
              file,
              props.tunnels,
              props.selectedTunnelIds,
              path,
            )
          : emptyFC(),
      )
      tunnelEndpointsSource?.setData(
        file
          ? buildTunnelEndpointFeatures(
              file,
              props.tunnels,
              props.selectedTunnelIds,
              path,
            )
          : emptyFC(),
      )
      markersSource?.setData(emptyFC())
      selectedSource?.setData(emptyFC())
      climbsSource?.setData(emptyFC())
      validatedClimbsSource?.setData(emptyFC())
    } else {
      tunnelsSource?.setData(emptyFC())
      tunnelEndpointsSource?.setData(emptyFC())
      if (file) {
        markersSource?.setData(
          buildMarkerFeatures(file, props.selectedClimbId, path),
        )
        selectedSource?.setData(
          buildSelectedClimbSegments(file, props.selectedClimbId, path),
        )
        climbsSource?.setData(
          buildClimbFeatures(file, props.selectedClimbId, path),
        )
        validatedClimbsSource?.setData(
          buildValidatedClimbFeatures(file, path),
        )
      } else {
        markersSource?.setData(emptyFC())
        selectedSource?.setData(emptyFC())
        climbsSource?.setData(emptyFC())
        validatedClimbsSource?.setData(emptyFC())
      }
    }

    creationSource?.setData(
      file && creationKm.value !== null
        ? buildCreationPickFeature(file, creationKm.value, path)
        : emptyFC(),
    )

    if (fit && !framed && fitTrace()) {
      framed = true
    }
  })
}

/** Coordonnées de la trace : géométrie complète, sinon profil échantillonné. */
function traceCoordinates(): [number, number][] {
  const path = tracePath.value
  if (path) return path.coordinates
  return (
    props.file?.profile.map(
      point => [point.lon, point.lat] as [number, number],
    ) ?? []
  )
}

/** Cadre la carte sur la trace entière. Retourne `true` si un cadrage a eu lieu. */
function fitTrace(): boolean {
  const instance = map.value
  if (!instance) return false

  const coordinates = traceCoordinates()
  const first = coordinates[0]
  if (!first || coordinates.length < 2) return false

  const bounds = new mapboxgl.LngLatBounds(first, first)
  for (const coordinate of coordinates) bounds.extend(coordinate)
  instance.fitBounds(bounds, {
    padding: framePadding(instance.getContainer(), { bottom: PROFILE_RESERVE }),
    duration: 0,
  })
  return true
}

/** Cadre la carte sur la montée sélectionnée. */
function fitSelectedClimb(id: number): void {
  whenMapReady(() => {
    const instance = map.value
    if (!instance || !props.file || props.selectedClimbId !== id) return

    const climb = props.file.climbs.find(entry => entry.id === id)
    if (!climb) return

    const path = usableTracePath()
    const coordinates = path
      ? slicePathCoordinates(path, climb.startKm * 1000, climb.endKm * 1000)
      : sliceProfileCoordinates(
          props.file.profile,
          climb.startKm * 1000,
          climb.endKm * 1000,
        )
    const first = coordinates[0]
    if (!first || coordinates.length < 2) return

    const bounds = new mapboxgl.LngLatBounds(first, first)
    for (const coordinate of coordinates) bounds.extend(coordinate)
    instance.fitBounds(bounds, {
      padding: framePadding(instance.getContainer(), { bottom: PROFILE_RESERVE }),
      duration: 600,
    })
  })
}

/** Cadre la carte sur le groupe de tunnels sélectionné. */
function fitSelectedTunnels(): void {
  whenMapReady(() => {
    const instance = map.value
    if (!instance || !props.file || props.selectedTunnelIds.length === 0) {
      return
    }

    const selected = props.tunnels.filter(tunnel =>
      props.selectedTunnelIds.includes(tunnel.id),
    )
    if (selected.length === 0) return

    const startM = Math.min(...selected.map(tunnel => tunnel.startKm)) * 1000
    const endM = Math.max(...selected.map(tunnel => tunnel.endKm)) * 1000
    const path = usableTracePath()
    const coordinates = path
      ? slicePathCoordinates(path, startM, endM)
      : sliceProfileCoordinates(props.file.profile, startM, endM)
    const first = coordinates[0]
    if (!first || coordinates.length < 2) return

    const bounds = new mapboxgl.LngLatBounds(first, first)
    for (const coordinate of coordinates) bounds.extend(coordinate)
    instance.fitBounds(bounds, {
      padding: framePadding(instance.getContainer(), { bottom: PROFILE_RESERVE }),
      duration: 600,
    })
  })
}

/** Recentre la carte sur un point du profil (clic dans le widget). */
function centerOnDistance(distanceM: number): void {
  const instance = map.value
  if (!instance || !props.file) return

  const path = usableTracePath()
  if (path) {
    instance.easeTo({
      center: coordinateAtDistance(path, distanceM),
      duration: 500,
    })
    return
  }

  const point = profilePointAt(props.file.profile, distanceM)
  if (!point) return
  instance.easeTo({ center: [point.lon, point.lat], duration: 500 })
}

/**
 * (Re)crée le relief, les sources et les couches, puis applique les réglages de
 * visualisation. Appelée au `load` et après chaque changement de style.
 */
function prepareLayers(): void {
  const instance = map.value
  if (!instance) return
  // Les sources sont (re)créées vides : la géométrie des segments doit être
  // recalculée même si le fichier n'a pas changé, sinon `render` la croirait
  // déjà poussée et la trace resterait invisible après un changement de style.
  lastSegmentsSource = null
  lastSegmentsPath = null
  applyMapRelief(instance, mode3DSetting(), 0)
  addAltimetrieLayers(instance)
  applyLayerStyle()
  updateCursor()
}

/** Repères DOM des extrémités de la trace (départ / arrivée). */
let extremityMarkers: mapboxgl.Marker[] = []

/**
 * Pose les repères « Départ » et « Arrivée » sur les extrémités de la trace.
 *
 * Les repères sont des **marqueurs DOM** : ils restent droits et lisibles sur
 * la carte inclinée du mode 3D, contrairement à une couche symbole drapée sur
 * le relief. Ils survivent à un changement de style ; seuls la destruction de
 * la carte et un changement de géométrie les recréent.
 */
function renderExtremityPins(): void {
  const instance = map.value
  if (!instance) return
  for (const marker of extremityMarkers) marker.remove()
  extremityMarkers = []

  const coordinates = tracePath.value?.coordinates
  let start = coordinates?.[0]
  let end = coordinates?.[coordinates.length - 1]
  if (!start || !end) {
    const first = props.file?.profile[0]
    const last = props.file?.profile[props.file.profile.length - 1]
    start = first ? [first.lon, first.lat] : undefined
    end = last ? [last.lon, last.lat] : undefined
  }
  if (!start || !end) return

  const pins = [
    { color: PIN_COLORS.start, title: 'Départ', position: start },
    { color: PIN_COLORS.end, title: 'Arrivée', position: end },
  ]
  for (const pin of pins) {
    const element = createPinElement(pin.color, pin.title)
    if (!element) continue
    element.style.zIndex = '2400'
    element.style.cursor = 'default'
    const marker = new mapboxgl.Marker({ element, anchor: 'bottom' })
      .setLngLat(pin.position)
      .addTo(instance)
    extremityMarkers.push(marker)
  }
}

async function initializeMap(token: string): Promise<void> {
  if (!mapContainer.value) return

  mapboxgl.accessToken = token
  const firstProfilePoint = props.file?.profile[0]
  const center: [number, number] = firstProfilePoint
    ? [firstProfilePoint.lon, firstProfilePoint.lat]
    : [2.6, 46.6]
  const styleId = styleSettingId()
  const mode3D = mode3DSetting()

  const instance = new mapboxgl.Map({
    container: mapContainer.value,
    style: styleUrlFor(styleId),
    center,
    zoom: 11,
    pitch: mode3D ? MAP_3D_PITCH : 0,
    bearing: 0,
    antialias: true,
  })
  currentStyleUrl = styleUrlFor(styleId)
  map.value = instance

  instance.on('click', onMapClick)
  instance.on('mousemove', onMapHoverMove)
  instance.on('movestart', closeCandidates)
  instance
    .getCanvas()
    .addEventListener('mousedown', onCanvasMouseDown, true)
  instance.getCanvas().addEventListener('mouseleave', onCanvasLeave)

  instance.addControl(
    new mapboxgl.NavigationControl({ showCompass: true, visualizePitch: true }),
    'top-right',
  )

  instance.on('error', event => {
    const message = event?.error?.message ?? ''
    if (/access token|401|403|token/i.test(message)) {
      console.warn('[Altimetrie] clé Mapbox refusée :', message)
    } else if (message) {
      console.warn('[Mapbox]', message)
    }
  })

  instance.on('load', () => {
    mapReady.value = true
    prepareLayers()

    const queue = readyQueue.splice(0)
    for (const fn of queue) {
      try {
        fn()
      } catch (error) {
        console.error(error)
      }
    }
    render(true)
    renderExtremityPins()
  })

  // Après un changement de style (le premier `style.load` précède `load`) : les
  // couches sont recréées et les données rejouées, sans recadrer la carte. Si
  // nos sources sont encore là, il n'y a rien à refaire.
  instance.on('style.load', () => {
    if (!mapReady.value) return
    if (instance.getSource(ALTIMETRIE_SOURCE_IDS.segments)) return
    prepareLayers()
    render(false)
  })
}

function destroyMap(): void {
  framed = false
  lastSegmentsSource = null
  lastSegmentsPath = null
  readyQueue.length = 0
  for (const marker of extremityMarkers) marker.remove()
  extremityMarkers = []
  creationKm.value = null
  candidates.value = []
  candidatePoint.value = null
  window.removeEventListener('mousemove', onDragMove)
  window.removeEventListener('mouseup', onDragEnd)
  window.removeEventListener('blur', onDragEnd)
  dragState = null
  dragMoved = false
  hoverDraggable = false
  if (map.value) {
    const canvas = map.value.getCanvas()
    canvas.removeEventListener('mousedown', onCanvasMouseDown, true)
    canvas.removeEventListener('mouseleave', onCanvasLeave)
    try {
      map.value.remove()
    } catch {
      /* destruction best-effort */
    }
  }
  map.value = null
  mapReady.value = false
}

onMounted(async () => {
  let token = ''
  try {
    token = String(
      (await settingsStore.getSettingValue('Systeme.Key.mapBox')) ?? '',
    )
  } catch {
    token = ''
  }
  hasMapboxKey.value = !!token
  if (!hasMapboxKey.value) return

  await initializeMap(token)

  if (mapContainer.value) {
    resizeObserver = new ResizeObserver(() => {
      map.value?.resize()
    })
    resizeObserver.observe(mapContainer.value)
  }
})

onUnmounted(() => {
  resizeObserver?.disconnect()
  resizeObserver = null
  destroyMap()
})

watch(
  () => props.file,
  () => render(false),
)

watch(
  () => props.traceGeometry,
  () => {
    render(!framed)
    renderExtremityPins()
  },
)

watch(
  () => props.selectedClimbId,
  id => {
    render(false)
    if (props.mode === 'climbs' && id !== null) fitSelectedClimb(id)
  },
)

watch(
  () => props.creationKind,
  () => {
    resetCreation()
    updateCursor()
  },
)

watch(
  () => props.mode,
  () => {
    if (dragState) cleanupDrag()
    render(false)
    if (props.mode === 'tunnels' && props.selectedTunnelIds.length > 0) {
      fitSelectedTunnels()
    }
  },
)

watch(
  () => props.tunnels,
  () => render(false),
)

watch(
  // Le tableau est recréé à chaque brouillon de borne ; seul un vrai
  // changement d'identifiants doit recadrer la caméra.
  () => props.selectedTunnelIds.join('|'),
  (key, previous) => {
    render(false)
    if (props.mode === 'tunnels' && key && key !== previous) {
      fitSelectedTunnels()
    }
  },
)

watch(
  () => settingsStore.settings,
  () => applyLayerStyle(),
  { deep: true },
)

// Style et relief de la carte : le widget écrit les réglages de la vue, la
// carte les suit. Les observateurs ne se déclenchent que sur un vrai
// changement de valeur.
watch(
  () => settingsStore.getParamDef('Carte.Style.altimetrie.style')?.value,
  () => whenMapReady(() => applyBaseStyle()),
)

watch(
  () => settingsStore.getParamDef('Carte.Style.altimetrie.mode3D')?.value,
  value => {
    whenMapReady(() => {
      if (map.value) applyMapRelief(map.value, value === true)
    })
  },
)

defineExpose({
  centerOnDistance,
  fitTrace,
})
</script>

<style scoped>
.alt-map {
  position: relative;
  width: 100%;
  height: 100%;
}

.alt-map__canvas {
  position: absolute;
  inset: 0;
}

.alt-map__candidates {
  position: absolute;
  z-index: 5;
  max-height: 280px;
  overflow-y: auto;
}

.alt-map__loading {
  position: absolute;
  top: 50%;
  left: 50%;
  transform: translate(-50%, -50%);
}

.alt-map__placeholder {
  position: absolute;
  inset: 0;
  background: rgb(var(--v-theme-surface));
}
</style>
