<script setup lang="ts">
/**
 * Quatrième instance Mapbox GL de l'application, dédiée à la restitution des
 * passages multiples.
 *
 * Elle porte le contrat de rendu de la spécification : la trace de fond en
 * indigo, puis les emprunts détectés en teal avec un liseré blanc — la
 * **référence** la plus épaisse et **sous** les autres — et les bornes de la
 * trace. Le segment suivi reprend les couleurs de son édition (vert pour la
 * référence, jaune pour l'aller, rouge pour le retour) et s'épaissit. Un segment
 * écarté par l'utilisateur est rendu à faible opacité.
 *
 * Le fichier de description ne stocke que les **bornes** des emprunts : la
 * portion complète est reconstituée ici en joignant `pointEntree` /
 * `pointSortie` avec les points de la trace (`multirideMapFeatures`).
 *
 * Le composant ne connaît ni le store ni la vue : il reçoit ses données en props
 * et remonte les intentions. Les couches sont déclarées une fois au `load`, puis
 * seules les données sont mises à jour.
 */
import { ref, shallowRef, computed, onMounted, onUnmounted, watch } from 'vue'
import mapboxgl from 'mapbox-gl'
import 'mapbox-gl/dist/mapbox-gl.css'
import type { MultiridePassage } from '../../stores/multiride'
import type { TracePoint } from '../../stores/traces'
import { useSettingsStore } from '../../stores/settings'
import { snapToPoint } from '../../algorithms/segmentBounds'
import type { MultirideBoundsDraft, MultirideEditTarget } from './multirideFormat'
import MapStyleWidget from '../map/MapStyleWidget.vue'
import {
  MULTIRIDE_MAP_CENTER,
  MULTIRIDE_MAP_ZOOM,
  SOURCE_IDS,
  initMultirideLayers,
  setPassageData,
  setTraceData,
} from './multirideMapLayers'
import { buildMultirideRender, passageCoords, segmentBounds } from './multirideMapFeatures'
import { PIN_COLORS, createPinElement } from '../../utils/mapPins'
import { MAP_3D_PITCH, applyMapRelief, framePadding, type FrameInsets } from '../../utils/mapTheme'
import { DEFAULT_MAP_STYLE_ID, styleUrlFor } from '../../utils/mapStyles'

/**
 * Place occupée par la fenêtre d'action, en haut à gauche de la carte
 * (320 px de large, posée à 16 px). Le cadrage d'un segment réserve cette
 * largeur pour que la portion ne passe pas dessous.
 */
const ACTION_PANEL_RESERVE = 336

const props = defineProps<{
  /** Emprunts détectés, tous segments confondus. */
  passages: MultiridePassage[]
  /** Points de la trace (altitude et distance cumulée), pour découper les emprunts. */
  tracePoints: TracePoint[]
  /** Segment mis en avant (`null` : aucun). */
  selectedSegment: number | null
  /**
   * Segments hérités de la principale : leur verdict et leurs bornes sont
   * verrouillés, aucun popup ne s'ouvre au clic.
   */
  sharedSegments: number[]
  /** Emprunt dont les bornes sont en cours d'édition (`null` : aucune édition). */
  editing: MultirideEditTarget | null
}>()

const emit = defineEmits<{
  'select-segment': [segment: number]
  /** Brouillon des bornes pendant un glissement (`null` : plus de brouillon). */
  'draft-bounds': [draft: MultirideBoundsDraft | null]
  /** Bornes relâchées : elles ont changé et demandent à être enregistrées. */
  'commit-bounds': [draft: MultirideBoundsDraft]
}>()

const settingsStore = useSettingsStore()

const mapContainer = ref<HTMLDivElement | null>(null)
const map = shallowRef<mapboxgl.Map | null>(null)
const mapReady = ref(false)
const hasMapboxKey = ref(false)

/** File d'attente des rendus demandés avant que la carte soit prête. */
const readyQueue: Array<() => void> = []

let currentPopup: mapboxgl.Popup | null = null
let resizeObserver: ResizeObserver | null = null
/** URL du style actuellement posé sur la carte (compare les changements). */
let currentStyleUrl = ''
/** Premier cadrage : la vue s'ouvre sur la trace entière, une seule fois. */
let framed = false

/** Poignées de l'emprunt en cours d'édition (`null` : aucune). */
const startHandle = shallowRef<mapboxgl.Marker | null>(null)
const endHandle = shallowRef<mapboxgl.Marker | null>(null)
/** Brouillon des bornes, publié pendant un glissement. */
const draft = ref<MultirideBoundsDraft | null>(null)
/** Points projetés à l'écran : figés pour la durée d'un glissement. */
let projectedTrace: mapboxgl.Point[] = []
/** Un glissement de poignée est en cours. */
let draggingHandle = false

/** Exécute `fn` dès que la carte est prête, sinon met en file d'attente. */
function whenMapReady(fn: () => void): void {
  if (mapReady.value && map.value) fn()
  else readyQueue.push(fn)
}

const placeholderVisible = computed(() => !hasMapboxKey.value)

/**
 * Emprunts tels que la carte les dessine : celui en cours d'édition est rendu
 * avec les bornes du **brouillon**, pour que son trait suive les poignées sans
 * attendre l'enregistrement.
 */
const displayedPassages = computed(() => {
  const current = draft.value
  const target = props.editing
  if (!current || !target) return props.passages
  return props.passages.map((passage) =>
    passage.segment === target.segment && passage.passage === current.passage
      ? { ...passage, pointEntree: current.startPoint, pointSortie: current.endPoint }
      : passage,
  )
})

// ─── Popups ───────────────────────────────────────────────────────────

/** Ouvre le popup unique sur le HTML porté par la feature cliquée. */
function showPopupAt(e: mapboxgl.MapLayerMouseEvent): void {
  e.originalEvent.stopPropagation()
  const html = e.features?.[0]?.properties?.popupHtml as string | undefined
  if (currentPopup) {
    currentPopup.remove()
    currentPopup = null
  }
  if (!html || !map.value) return
  currentPopup = new mapboxgl.Popup({ offset: 10, maxWidth: '320px' })
    .setLngLat(e.lngLat)
    .setHTML(html)
    .addTo(map.value)
}

// ─── Interactions ─────────────────────────────────────────────────────

/** Clic sur un emprunt : popup, et sélection de son segment dans la liste. */
function onPassageClick(e: mapboxgl.MapLayerMouseEvent): void {
  // Pendant l'édition, la carte appartient aux poignées : un clic ne doit ni
  // ouvrir un popup ni recadrer la vue sur un autre segment.
  if (props.editing) return
  const segment = e.features?.[0]?.properties?.segment
  // Segment hérité : rien à afficher — son verdict et ses bornes viennent de la
  // principale. Le clic le met seulement en évidence.
  if (
    typeof segment === 'number' &&
    props.sharedSegments.includes(segment)
  ) {
    emit('select-segment', segment)
    return
  }
  showPopupAt(e)
  if (typeof segment === 'number') emit('select-segment', segment)
}

/** Survol d'un emprunt : curseur main. Aucun épaississement (il dépasserait la trace). */
function onPassageEnter(_e: mapboxgl.MapLayerMouseEvent): void {
  if (props.editing) return
  if (mapContainer.value) mapContainer.value.style.cursor = 'pointer'
}

/** Sortie du pointeur : curseur normal. */
function onPassageLeave(): void {
  if (mapContainer.value) mapContainer.value.style.cursor = ''
}

// ─── Rendu ────────────────────────────────────────────────────────────

/** Pousse la trace, ses bornes et les emprunts dans les sources de la carte. */
function render(fit = false): void {
  whenMapReady(() => {
    const instance = map.value
    if (!instance) return

    const built = buildMultirideRender(
      displayedPassages.value,
      props.tracePoints,
      props.selectedSegment,
      props.editing,
    )
    setTraceData(instance, built.trace, built.ends)
    setPassageData(instance, built.passages)

    if (fit && !framed && built.bounds) {
      frameOn(built.bounds)
      framed = true
    }
  })
}

/**
 * Cadre la carte sur une emprise.
 *
 * Le padding place l'emprise à **80 %** de l'espace utile : 10 % de marge de
 * chaque côté, après réservation des panneaux fixes (`insets`). Aucun plafond de
 * zoom : une portion courte doit occuper la même part de la carte qu'une longue.
 */
function frameOn(
  coords: [number, number][],
  insets: FrameInsets = {},
  duration = 600,
): void {
  const instance = map.value
  if (!instance || coords.length < 2) return
  const bounds = new mapboxgl.LngLatBounds(coords[0], coords[0])
  for (const c of coords) bounds.extend(c)
  instance.fitBounds(bounds, {
    padding: framePadding(instance.getContainer(), insets),
    duration,
  })
}

/** Cadre la carte sur l'étendue d'un segment (clic dans la liste ou la carte). */
function frameOnSegment(segment: number): void {
  whenMapReady(() => {
    const coords = segmentBounds(props.passages, props.tracePoints, segment)
    if (coords) frameOn(coords, { left: ACTION_PANEL_RESERVE })
  })
}

// ─── Édition des bornes ───────────────────────────────────────────────

/** Emprunt en cours d'édition, tel qu'il est dans les données reçues. */
function editedPassage(): MultiridePassage | null {
  const target = props.editing
  if (!target) return null
  return (
    props.passages.find(
      (passage) =>
        passage.segment === target.segment && passage.passage === target.passage,
    ) ?? null
  )
}

/** Point de trace d'un numéro de point (1-based), ou `null` hors trace. */
function pointAtNumber(pointNumber: number): TracePoint | null {
  if (pointNumber < 1 || pointNumber > props.tracePoints.length) return null
  return props.tracePoints[pointNumber - 1]
}

/** Crée une poignée draggable, ancrée sur un point de la trace. */
function createHandle(
  role: 'start' | 'end',
  pointNumber: number,
): mapboxgl.Marker | null {
  const instance = map.value
  const point = pointAtNumber(pointNumber)
  if (!instance || !point) return null

  // Même repère que les bornes de la vue Altimétrie : pin vert au début, pin
  // rouge à la fin, pointe sur le point de trace.
  const element = createPinElement(
    role === 'start' ? PIN_COLORS.start : PIN_COLORS.end,
    role === 'start' ? "Début de l'emprunt" : "Fin de l'emprunt",
  )
  if (!element) return null
  // Même rang que les poignées de l'audit : au-dessus des étiquettes.
  element.style.zIndex = '2400'

  const marker = new mapboxgl.Marker({ element, draggable: true, anchor: 'bottom' })
    .setLngLat([point.lon, point.lat])
    .addTo(instance)

  // Le panoramique de la carte écouterait le même geste : on le coupe dès
  // l'appui, et on le rétablit au relâcher — y compris quand aucun glissement
  // n'a eu lieu, auquel cas `dragend` ne viendrait jamais.
  element.addEventListener('mousedown', () => {
    instance.dragPan.disable()
    window.addEventListener(
      'mouseup',
      () => {
        if (map.value === instance) instance.dragPan.enable()
      },
      { once: true },
    )
  })

  marker.on('dragstart', () => beginDrag())
  marker.on('drag', () => onHandleDrag(role, marker))
  marker.on('dragend', () => endDrag())
  return marker
}

/** (Re)place les poignées de l'emprunt édité, sans les recréer. */
function ensureHandles(): void {
  if (draggingHandle) return
  const passage = editedPassage()
  if (!passage || !mapReady.value) {
    removeHandles()
    return
  }

  const startPoint = draft.value?.startPoint ?? passage.pointEntree
  const endPoint = draft.value?.endPoint ?? passage.pointSortie
  const start = pointAtNumber(startPoint)
  const end = pointAtNumber(endPoint)
  if (!start || !end) {
    removeHandles()
    return
  }

  if (!startHandle.value) startHandle.value = createHandle('start', startPoint)
  else startHandle.value.setLngLat([start.lon, start.lat])
  if (!endHandle.value) endHandle.value = createHandle('end', endPoint)
  else endHandle.value.setLngLat([end.lon, end.lat])
}

/** Retire les poignées de la carte. */
function removeHandles(): void {
  startHandle.value?.remove()
  startHandle.value = null
  endHandle.value?.remove()
  endHandle.value = null
}

/** Début d'un glissement : la trace est projetée une fois, le brouillon posé. */
function beginDrag(): void {
  const instance = map.value
  const passage = editedPassage()
  if (!instance || !passage) return

  draggingHandle = true
  // La carte ne se déplace pas pendant un glissement : projeter les points une
  // fois suffit, et évite une reprojection à chaque mouvement.
  projectedTrace = props.tracePoints.map((point) =>
    instance.project([point.lon, point.lat]),
  )
  draft.value = {
    passage: passage.passage,
    startPoint: passage.pointEntree,
    endPoint: passage.pointSortie,
  }
  emit('draft-bounds', draft.value)
}

/**
 * Accroche la poignée glissée au point de trace le plus proche, puis borne
 * l'ordre des deux bornes : deux points au moins les séparent toujours.
 */
function onHandleDrag(role: 'start' | 'end', marker: mapboxgl.Marker): void {
  const instance = map.value
  const current = draft.value
  if (!instance || !draggingHandle || !current) return

  const target = instance.project(marker.getLngLat())
  const currentPoint = role === 'start' ? current.startPoint : current.endPoint
  const snapped = snapToPoint(
    projectedTrace,
    { x: target.x, y: target.y },
    {
      currentIndex: currentPoint - 1,
      // Une poignée glissée revient toujours sur la trace, même loin d'elle.
      maxDistancePx: Number.POSITIVE_INFINITY,
    },
  )
  if (snapped === null) return

  const pointNumber = snapped + 1
  const startPoint =
    role === 'start'
      ? Math.min(pointNumber, current.endPoint - 1)
      : current.startPoint
  const endPoint =
    role === 'end' ? Math.max(pointNumber, current.startPoint + 1) : current.endPoint

  const start = pointAtNumber(startPoint)
  const end = pointAtNumber(endPoint)
  if (!start || !end) return

  draft.value = { passage: current.passage, startPoint, endPoint }
  startHandle.value?.setLngLat([start.lon, start.lat])
  endHandle.value?.setLngLat([end.lon, end.lat])
  emit('draft-bounds', draft.value)
}

/** Relâchement : les bornes changées partent à l'enregistrement, sinon retour. */
function endDrag(): void {
  if (!draggingHandle) return
  draggingHandle = false
  projectedTrace = []

  const passage = editedPassage()
  const current = draft.value
  if (!passage || !current) {
    resetDraft()
    return
  }

  const changed =
    current.startPoint !== passage.pointEntree ||
    current.endPoint !== passage.pointSortie

  // Au relâchement, les poignées sont replacées sur les points retenus :
  // Mapbox les aurait laissées à la position du pointeur.
  const start = pointAtNumber(current.startPoint)
  const end = pointAtNumber(current.endPoint)
  if (start) startHandle.value?.setLngLat([start.lon, start.lat])
  if (end) endHandle.value?.setLngLat([end.lon, end.lat])

  if (!changed) {
    resetDraft()
    return
  }

  // Le brouillon reste affiché jusqu'à l'arrivée de l'état enregistré : les
  // poignées ne sautent pas en arrière pendant l'aller-retour avec Rust.
  emit('commit-bounds', current)
}

/** Abandonne le brouillon et replace les poignées sur l'état enregistré. */
function resetDraft(): void {
  draft.value = null
  emit('draft-bounds', null)
  ensureHandles()
}

// ─── Cycle de vie de la carte ─────────────────────────────────────────

/** Identifiant de style réglé pour la vue (`Carte.Style.multiride.style`). */
function styleSettingId(): string {
  const value = settingsStore.getParamDef('Carte.Style.multiride.style')?.value
  return typeof value === 'string' ? value : DEFAULT_MAP_STYLE_ID
}

/** Relief 3D réglé pour la vue (`Carte.Style.multiride.mode3D`). */
function mode3DSetting(): boolean {
  return settingsStore.getParamDef('Carte.Style.multiride.mode3D')?.value === true
}

/** Applique le style réglé s'il diffère de celui de la carte. */
function applyBaseStyle(): void {
  const instance = map.value
  if (!instance || !mapReady.value) return
  const url = styleUrlFor(styleSettingId())
  if (url === currentStyleUrl) return
  currentStyleUrl = url
  // `diff: false` : toutes les sources et couches personnalisées sont retirées
  // puis recréées par `style.load` — aucun état résiduel. Les deux propriétés de
  // police locales sont requises par le type de Mapbox.
  instance.setStyle(url, {
    diff: false,
    localFontFamily: undefined,
    localIdeographFontFamily: undefined,
  })
}

/** Écouteurs des emprunts, liés une fois et conservés après `setStyle`. */
const passageHandlers = {
  onClick: (e: mapboxgl.MapLayerMouseEvent) => onPassageClick(e),
  onEnter: (e: mapboxgl.MapLayerMouseEvent) => onPassageEnter(e),
  onLeave: () => onPassageLeave(),
}

/**
 * Reconstruit les couches après un changement de style et rejoue les données.
 *
 * `initMultirideLayers` est idempotente : après `setStyle` les sources ont
 * disparu, elle les recrée. Les écouteurs ne sont pas réattachés — ils
 * survivent au changement de style.
 */
function rebootstrapLayers(): void {
  const instance = map.value
  if (!instance || !mapReady.value) return
  initMultirideLayers(instance, passageHandlers, false)
  applyMapRelief(instance, mode3DSetting(), 0)
  render(false)
  ensureHandles()
}

async function initializeMap(token: string): Promise<void> {
  if (!mapContainer.value) return

  mapboxgl.accessToken = token
  const styleId = styleSettingId()
  const mode3D = mode3DSetting()
  const instance = new mapboxgl.Map({
    container: mapContainer.value,
    style: styleUrlFor(styleId),
    center: MULTIRIDE_MAP_CENTER,
    zoom: MULTIRIDE_MAP_ZOOM,
    pitch: mode3D ? MAP_3D_PITCH : 0,
    antialias: true,
  })
  currentStyleUrl = styleUrlFor(styleId)
  map.value = instance

  instance.addControl(
    new mapboxgl.NavigationControl({ showCompass: true, visualizePitch: true }),
    'top-right',
  )

  instance.on('error', (e) => {
    const message = e?.error?.message ?? ''
    if (/access token|401|403|token/i.test(message)) {
      console.warn('[Multiride] clé Mapbox refusée :', message)
    } else if (message) {
      console.warn('[Mapbox]', message)
    }
  })

  instance.on('load', () => {
    mapReady.value = true
    initMultirideLayers(instance, passageHandlers)
    applyMapRelief(instance, mode3DSetting(), 0)
    // Une édition ouverte avant le chargement de la carte retrouve ses poignées.
    ensureHandles()

    const queue = readyQueue.splice(0)
    for (const fn of queue) {
      try {
        fn()
      } catch (err) {
        console.error(err)
      }
    }
  })

  // Après un changement de style (le premier `style.load` précède `load`).
  instance.on('style.load', () => {
    if (!mapReady.value) return
    if (instance.getSource(SOURCE_IDS.trace)) return
    rebootstrapLayers()
  })
}

function destroyMap(): void {
  if (currentPopup) {
    currentPopup.remove()
    currentPopup = null
  }
  removeHandles()
  draft.value = null
  draggingHandle = false
  projectedTrace = []
  framed = false
  if (map.value) {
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
    token = String((await settingsStore.getSettingValue('Systeme.Key.mapBox')) ?? '')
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

  // Premier rendu : la carte se cadre sur la trace dès que ses données sont là.
  render(true)
})

onUnmounted(() => {
  resizeObserver?.disconnect()
  resizeObserver = null
  destroyMap()
})

// Réactivité : les données reçues sont repoussées dans les sources. Les emprunts
// passent par le rendu affiché, qui porte le brouillon de l'édition en cours.
watch(() => props.tracePoints, () => render(true))
watch(displayedPassages, () => render(!framed))

// Entrée en édition ou changement d'emprunt édité : les poignées suivent, le
// liseré blanc passe sur le seul emprunt en cours d'édition, la carte se cadre
// sur l'emprunt, et tout disparaît dès que l'édition se referme.
watch(
  () => [props.editing?.segment ?? null, props.editing?.passage ?? null],
  () => {
    draft.value = null
    removeHandles()
    render(false)
    whenMapReady(() => {
      ensureHandles()
      const passage = editedPassage()
      if (passage) {
        frameOn(passageCoords(passage, props.tracePoints), {
          left: ACTION_PANEL_RESERVE,
        })
      }
    })
  },
)

// État enregistré : le brouillon a fait son office, les poignées se replacent
// sur les bornes que la commande a retenues.
watch(
  () => props.passages,
  () => {
    if (draggingHandle) return
    draft.value = null
    ensureHandles()
  },
)

// Le suivi d'un segment cadre la carte sur son étendue — c'est aussi ce que
// produit un clic sur un emprunt, qui remonte la sélection au parent. Le rendu
// est rejoué : les emprunts du segment prennent la couleur et l'épaisseur
// d'édition, les autres restent en teal.
watch(
  () => props.selectedSegment,
  (segment) => {
    render(false)
    if (segment !== null) frameOnSegment(segment)
  },
)

// La clé Mapbox peut être saisie après le montage : la carte se crée alors.
watch(
  () => settingsStore.settings,
  async () => {
    let token = ''
    try {
      token = String(
        (await settingsStore.getSettingValue('Systeme.Key.mapBox')) ?? '',
      )
    } catch {
      token = ''
    }
    const wasEmpty = !hasMapboxKey.value
    hasMapboxKey.value = !!token

    if (!token && map.value) {
      destroyMap()
      return
    }
    if (token && wasEmpty && !map.value) {
      await initializeMap(token)
      render(true)
    }
  },
)

// Style et relief de la carte : le widget écrit les réglages de la vue, la
// carte les suit. Les observateurs ne se déclenchent que sur un vrai
// changement de valeur.
watch(
  () => settingsStore.getParamDef('Carte.Style.multiride.style')?.value,
  () => whenMapReady(() => applyBaseStyle()),
)

watch(
  () => settingsStore.getParamDef('Carte.Style.multiride.mode3D')?.value,
  value => {
    whenMapReady(() => {
      if (map.value) applyMapRelief(map.value, value === true)
    })
  },
)
</script>

<template>
  <div class="mrl-map-wrapper">
    <div ref="mapContainer" class="mrl-map-canvas" />

    <MapStyleWidget v-if="!placeholderVisible" view="multiride" />

    <v-empty-state
      v-if="placeholderVisible"
      class="mrl-map-placeholder"
      icon="mdi-map-outline"
      title="Clé Mapbox requise"
      text="Renseignez la clé dans les paramètres (Systeme.Key.mapBox) pour afficher la carte."
    />
  </div>
</template>

<style scoped>
.mrl-map-wrapper {
  position: relative;
  width: 100%;
  height: 100%;
}

.mrl-map-canvas {
  width: 100%;
  height: 100%;
}

.mrl-map-placeholder {
  position: absolute;
  inset: 0;
  background: rgba(0, 0, 0, 0.35);
}

/* Le contenu du popup est créé par Mapbox et inséré sous le conteneur, donc
   hors de l'arbre du composant : `:deep` est nécessaire pour l'atteindre. */
:deep(.mrl-popup) {
  font-size: 12px;
  line-height: 1.5;
}
</style>
