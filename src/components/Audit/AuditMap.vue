<script setup lang="ts">
/**
 * Troisième instance Mapbox GL de l'application, dédiée à l'audit GPX.
 *
 * Elle porte le rendu de l'anomalie (IHM §3.4 à §3.7) :
 * - **trace de travail** et marqueurs Départ/Arrivée ;
 * - **traits et points des anomalies** dans deux couches data-driven (un layer
 *   unique porte des features hétérogènes, chacune décrivant sa couleur et sa
 *   taille) ;
 * - **croix Kåsa** (centre du cercle ajusté) des boucles giratoires, en
 *   marqueurs HTML ;
 * - **étiquettes draguables** des points de l'anomalie sélectionnée, reliées à
 *   leur point par un trait de liaison mis à jour à chaque mouvement de carte.
 *
 * Cinq **registres de couches** remplacent les `layerGroup` de la référence. Un
 * seul popup est actif à la fois : les features portent leur HTML dans
 * `properties.popupHtml`, aucune n'a de popup en propre.
 *
 * Le placement des étiquettes et les ancres de routage sont calculés côté Rust
 * (`audit_map_overlay`) : le composant ne fait que créer les marqueurs DOM aux
 * positions reçues.
 */
import { ref, shallowRef, computed, onMounted, onUnmounted, watch } from 'vue'
import mapboxgl from 'mapbox-gl'
import 'mapbox-gl/dist/mapbox-gl.css'
import {
  useAuditStore,
  type DeletePreview,
  type EditSegment,
  type EditorMode,
  type Finding,
  type LatLon,
  type LabelItem,
  type SelectedEditSegment,
} from '../../stores/audit'
import { useSettingsStore } from '../../stores/settings'
import { useAppStore } from '../../stores/app'
import MapStyleWidget from '../map/MapStyleWidget.vue'
import {
  AUDIT_COLORS,
  AUDIT_MAP_CENTER,
  AUDIT_MAP_ZOOM,
  LAYER_IDS,
  attachRegistries,
  createRegistries,
  detachRegistries,
  emptyFC,
  initAuditLayers,
  publishLabelLeaders,
} from './auditMapLayers'
import { buildEditRender, buildEditorRender, buildFindingRender } from './auditMapFeatures'
import { snapToPoint } from '../../algorithms/segmentBounds'
import {
  clampCorrectionRange,
  correctionDomain,
  type CorrectionDomain,
  type CorrectionKind,
} from '../../utils/auditRanges'
import { PIN_COLORS, createPinElement } from '../../utils/mapPins'
import { MAP_3D_PITCH, MAP_WIDTHS, applyMapRelief, framePadding } from '../../utils/mapTheme'
import { DEFAULT_MAP_STYLE_ID, styleUrlFor } from '../../utils/mapStyles'

/**
 * Place occupée par le panneau d'action, en haut à gauche de la carte
 * (320 px de large, posé à 16 px). Le cadrage d'une anomalie réserve cette
 * largeur pour que la portion ne passe pas dessous.
 */
const ACTION_PANEL_RESERVE = 336

const auditStore = useAuditStore()
const settingsStore = useSettingsStore()
const appStore = useAppStore()

const mapContainer = ref<HTMLDivElement | null>(null)
const map = shallowRef<mapboxgl.Map | null>(null)
const mapReady = ref(false)
const hasMapboxKey = ref(false)

/** File d'attente des rendus demandés avant que la carte soit prête. */
const readyQueue: Array<() => void> = []
/** Les cinq registres fonctionnels (trace, appliqué, aperçu, anomalies, suppression). */
const regs = createRegistries()

let currentPopup: mapboxgl.Popup | null = null
let resizeObserver: ResizeObserver | null = null
/** URL du style actuellement posé sur la carte (compare les changements). */
let currentStyleUrl = ''
/**
 * Anomalie dont l'aperçu de routage a déjà recadré la carte. Les requêtes
 * suivantes (déplacement d'ancre) ne recadrent plus : la carte ne doit pas
 * bouger sous le curseur pendant le réglage.
 */
let routeFitFor: string | null = null

/** Étiquette affichée : marqueur DOM, offset courant et trait de liaison. */
interface LabelMarker {
  marker: mapboxgl.Marker
  el: HTMLElement
  span: HTMLElement
  /** Indice du point dans la trace de travail (masquage en aperçu AR). */
  index: number
  lngLat: [number, number]
  dx: number
  dy: number
  /** Offset de référence, restauré au double-clic. */
  baseDx: number
  baseDy: number
  color: string
  lineRef: GeoJSON.Feature | null
}
let labelMarkers: LabelMarker[] = []
let labelLeaderFeatures: GeoJSON.Feature[] = []
/** Croix Kåsa des boucles (marqueurs HTML). */
let crossMarkers: mapboxgl.Marker[] = []
/**
 * Poignées de l'aperçu de suppression (début, fin) et de la vue de routage
 * (ancres amont/aval). Elles sont **persistantes** : un rendu d'aperçu met leur
 * position à jour, il ne les recrée pas — sinon le glissement serait perdu.
 */
let deleteHandles: mapboxgl.Marker[] = []
let routeHandles: mapboxgl.Marker[] = []
/** Glissement de poignée en cours (nature et borne). */
let handleDrag: { kind: 'delete' | 'route'; role: 0 | 1 } | null = null
/** Points de la trace projetés, figés pour la durée du glissement. */
let handleProjected: mapboxgl.Point[] = []
/** Domaine de correction et nature du réglage, figés au début du glissement. */
let handleDomain: CorrectionDomain | null = null
let handleKind: CorrectionKind = 'ar'
/** Dernière plage envoyée à l'aperçu : un pas de curseur, pas un pixel. */
let lastPreviewRange: [number, number] | null = null
/**
 * Features brutes des points, par anomalie. L'aperçu de suppression en dérive
 * des copies restylées : la sortie de vue restaure l'état sans re-détection.
 */
const basePointsByFinding = new Map<string, GeoJSON.Feature[]>()
/** Coordonnées couvertes par le rendu de chaque anomalie (centrage). */
const boundsListByFinding = new Map<string, [number, number][]>()

/** Exécute `fn` dès que la carte est prête, sinon met en file d'attente. */
function whenMapReady(fn: () => void): void {
  if (mapReady.value && map.value) fn()
  else readyQueue.push(fn)
}

// ─── Popups ───────────────────────────────────────────────────────────

/** Ouvre le popup unique sur le HTML porté par la feature cliquée. */
function showPopupAt(e: mapboxgl.MapLayerMouseEvent): void {
  // Pendant une édition, les clics servent au chemin, pas aux popups.
  if (auditStore.editorMode) return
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

// ─── Cycle de vie de la carte ─────────────────────────────────────────

/** Identifiant de style réglé pour la vue (`Carte.Style.audit.style`). */
function styleSettingId(): string {
  const value = settingsStore.getParamDef('Carte.Style.audit.style')?.value
  return typeof value === 'string' ? value : DEFAULT_MAP_STYLE_ID
}

/** Relief 3D réglé pour la vue (`Carte.Style.audit.mode3D`). */
function mode3DSetting(): boolean {
  return settingsStore.getParamDef('Carte.Style.audit.mode3D')?.value === true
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

/**
 * Reconstruit les couches après un changement de style et rejoue les données.
 *
 * `setStyle` efface sources et couches personnalisées : les registres sont
 * réinitialisés puis réattachés, les couches recréées sans réattacher leurs
 * écouteurs (ils survivent à `setStyle`), le relief est réappliqué et l'état
 * courant redessiné — sans recadrer la carte, l'utilisateur n'a changé que le
 * fond.
 */
function rebootstrapLayers(): void {
  const instance = map.value
  if (!instance || !mapReady.value) return

  detachRegistries(regs)
  attachRegistries(regs, instance)
  initAuditLayers(instance, regs, showPopupAt, undefined, false)
  applyMapRelief(instance, mode3DSetting(), 0)
  replayCurrentState(false)
}

async function initializeMap(token: string): Promise<void> {
  if (!mapContainer.value) return

  mapboxgl.accessToken = token
  const styleId = styleSettingId()
  const mode3D = mode3DSetting()
  const instance = new mapboxgl.Map({
    container: mapContainer.value,
    style: styleUrlFor(styleId),
    center: AUDIT_MAP_CENTER,
    zoom: AUDIT_MAP_ZOOM,
    pitch: mode3D ? MAP_3D_PITCH : 0,
    antialias: true,
  })
  currentStyleUrl = styleUrlFor(styleId)
  map.value = instance

  // Clics de l'éditeur de trace : ajoutés une seule fois, ils survivent aux
  // changements de style et ne servent que pendant une édition.
  instance.on('click', onEditorMapClick)

  instance.addControl(
    new mapboxgl.NavigationControl({ showCompass: true, visualizePitch: true }),
    'top-right',
  )

  instance.on('error', (e) => {
    const message = e?.error?.message ?? ''
    if (/access token|401|403|token/i.test(message)) {
      console.warn('[Audit] clé Mapbox refusée :', message)
    } else if (message) {
      console.warn('[Mapbox]', message)
    }
  })

  instance.on('load', () => {
    mapReady.value = true
    attachRegistries(regs, instance)
    initAuditLayers(instance, regs, showPopupAt, onEditSegmentClick)
    applyMapRelief(instance, mode3DSetting(), 0)

    const queue = readyQueue.splice(0)
    for (const fn of queue) {
      try {
        fn()
      } catch (err) {
        console.error(err)
      }
    }
    replayCurrentState()

    instance.on('move', updateLabelLines)
    instance.on('zoom', updateLabelLines)
    instance.on('resize', updateLabelLines)
  })

  // Après un changement de style (le premier `style.load` précède `load`).
  instance.on('style.load', () => {
    if (!mapReady.value) return
    if (instance.getSource(LAYER_IDS.trace)) return
    rebootstrapLayers()
  })
}

/** Rejoue l'état courant après (re)chargement de la carte. */
function replayCurrentState(fit = true): void {
  if (!map.value || !mapReady.value) return
  if (auditStore.working.length === 0) return
  renderBaseTrace(fit)
  renderEdits()
  renderManualHandles()
  renderEditorDraft()
  renderAnalysis()
  renderLabels()
  renderRoutePreview()
  renderRouteSliders()
}

/**
 * Sélection d'un segment d'édition : le clic ne calcule rien, il publie le
 * segment visé dans le store (liseré blanc) et laisse le panneau décider de la
 * suite (menu de ré-routage).
 */
function onEditSegmentClick(e: mapboxgl.MapLayerMouseEvent): void {
  if (auditStore.editorMode) return
  e.originalEvent.stopPropagation()
  const props = e.features?.[0]?.properties as
    | { editId?: string; segmentIndex?: number }
    | undefined
  if (!props?.editId || props.segmentIndex === undefined) return
  // Le menu du segment remplace le panneau d'action de l'anomalie.
  auditStore.selectFinding(null)
  auditStore.selectEditSegment({
    editId: props.editId,
    segmentIndex: Number(props.segmentIndex),
  })
}

/**
 * Cadre une modification (clic dans la liste) ou un segment (clic sur la
 * carte) à 80 % de l'espace utile, en réservant la place du menu.
 */
function fitEditSegment(selection: SelectedEditSegment): void {
  whenMapReady(() => {
    const instance = map.value
    if (!instance) return
    const edit = auditStore.edits.find((item) => item.id === selection.editId)
    if (!edit) return
    const points = auditStore.working
    const indexById = new Map<number, number>()
    points.forEach((point, index) => indexById.set(point.id, index))

    const segments = selection.whole
      ? edit.segments
      : [edit.segments[selection.segmentIndex]].filter(
          (segment) => segment !== undefined,
        )

    const bounds = new mapboxgl.LngLatBounds()
    let count = 0
    for (const segment of segments) {
      if (!segment) continue
      const start = indexById.get(segment.startId)
      const end = indexById.get(segment.endId)
      if (start === undefined || end === undefined || end < start) continue
      for (let index = start; index <= end; index++) {
        bounds.extend([points[index].lon, points[index].lat])
        count++
      }
    }
    if (count < 2) return
    instance.fitBounds(bounds, {
      padding: framePadding(instance.getContainer(), {
        left: ACTION_PANEL_RESERVE,
      }),
      duration: 600,
    })
  })
}

/** Zoom permettant de voir un rayon de `radiusM` mètres autour d'une latitude. */
function zoomForRadius(
  instance: mapboxgl.Map,
  lat: number,
  radiusM: number,
): number {
  const container = instance.getContainer()
  const usableWidth = Math.max(1, container.clientWidth - ACTION_PANEL_RESERVE)
  const usableHeight = Math.max(1, container.clientHeight)
  const radiusPx = Math.max(1, Math.min(usableWidth, usableHeight) / 2)
  const metersPerPixel = radiusM / radiusPx
  const zoom = Math.log2(
    (156543.03392 * Math.cos((lat * Math.PI) / 180)) / metersPerPixel,
  )
  return Math.min(20, Math.max(1, zoom))
}

/** Centre la carte sur l'extrémité à déporter, avec un rayon d'environ 2 km. */
function focusEditExtremity(mode: EditorMode): void {
  if (mode !== 'start' && mode !== 'end') return
  const points = auditStore.working
  if (points.length === 0) return
  const point = mode === 'start' ? points[0] : points[points.length - 1]
  whenMapReady(() => {
    const instance = map.value
    if (!instance) return
    instance.easeTo({
      center: [point.lon, point.lat],
      zoom: zoomForRadius(instance, point.lat, 2000),
      padding: { left: ACTION_PANEL_RESERVE },
      duration: 600,
    })
  })
}

/** Publie les segments des éditions manuelles (profil et sélection). */
function renderEdits(): void {
  whenMapReady(() => {
    const features = buildEditRender(
      auditStore.working,
      auditStore.edits,
      auditStore.selectedEditSegment,
      // Mode alternative : la principale reste en fond ; les portions sont en
      // bleu ciel, les déports en vert clair (départ) et rouge clair (arrivée)
      // pour les distinguer des portions.
      auditStore.alternativeMode
        ? {
            start: PIN_COLORS.startLight,
            portion: AUDIT_COLORS.alternative,
            end: PIN_COLORS.endLight,
          }
        : null,
    )
    const collection: GeoJSON.FeatureCollection = {
      type: 'FeatureCollection',
      features,
    }
    for (const id of [
      LAYER_IDS.editCasing,
      LAYER_IDS.editStart,
      LAYER_IDS.editStartManual,
      LAYER_IDS.editPortion,
      LAYER_IDS.editPortionManual,
      LAYER_IDS.editEnd,
      LAYER_IDS.editEndManual,
    ]) {
      regs.edits.update(id, collection)
    }
  })
}

// ─── Points médians d'un segment manuel ──────────────────────────────

/** Poignées (sommets et points médians) du segment manuel sélectionné. */
let midpointMarkers: mapboxgl.Marker[] = []
/** Un dépôt de point médian est en cours d'enregistrement. */
let midpointBusy = false

/** Retire les poignées de points médians. */
function clearMidpoints(): void {
  for (const marker of midpointMarkers) marker.remove()
  midpointMarkers = []
}

/** Petite poignée ronde, distincte des pins des extrémités. */
function midpointElement(): HTMLDivElement {
  const element = document.createElement('div')
  element.style.width = '12px'
  element.style.height = '12px'
  element.style.borderRadius = '50%'
  element.style.background = '#ffffff'
  element.style.border = '3px solid #7E57C2'
  element.style.boxShadow = '0 1px 3px rgba(0, 0, 0, 0.45)'
  element.style.cursor = 'grab'
  element.style.zIndex = '2450'
  element.title = 'Point médian — glissez pour ajouter un sommet'
  return element
}

/** Poignée d'un sommet manuel déjà posé. */
function vertexElement(): HTMLDivElement {
  const element = document.createElement('div')
  element.style.width = '14px'
  element.style.height = '14px'
  element.style.borderRadius = '50%'
  element.style.background = '#7E57C2'
  element.style.border = '2px solid #ffffff'
  element.style.boxShadow = '0 1px 3px rgba(0, 0, 0, 0.45)'
  element.style.cursor = 'grab'
  element.style.zIndex = '2460'
  element.title = 'Sommet — glissez pour ajuster'
  return element
}

/**
 * Affiche les poignées d'un segment manuel sélectionné : les **sommets déjà
 * posés** (déplaçables pour corriger un dépôt imprécis) et un **point médian**
 * par sous-segment, dont le dépôt ajoute un sommet et scinde le segment.
 */
function renderManualHandles(): void {
  clearMidpoints()
  const instance = map.value
  const selection = auditStore.selectedEditSegment
  if (!instance || !selection || auditStore.editorMode) return
  const edit = auditStore.edits.find((item) => item.id === selection.editId)
  const segment = edit?.segments[selection.segmentIndex]
  if (!segment || segment.profile !== 'manual') return

  const points = auditStore.working
  const indexById = new Map<number, number>()
  points.forEach((point, index) => indexById.set(point.id, index))
  const ordered = [segment.startId, ...segment.pointIds, segment.endId].map(
    (id) => indexById.get(id),
  )
  if (ordered.some((index) => index === undefined)) return
  const indices = ordered as number[]

  /** Coupe le panoramique pendant le glissement d'une poignée. */
  const disablePan = (marker: mapboxgl.Marker): void => {
    marker.getElement().addEventListener('mousedown', () => {
      instance.dragPan.disable()
      window.addEventListener(
        'mouseup',
        () => {
          if (map.value === instance) instance.dragPan.enable()
        },
        { once: true },
      )
    })
  }

  // Sommets manuels existants : ajustables après un dépôt imprécis.
  segment.pointIds.forEach((id, vertex) => {
    const index = indexById.get(id)
    const point = index === undefined ? undefined : points[index]
    if (!point) return
    const marker = new mapboxgl.Marker({
      element: vertexElement(),
      anchor: 'center',
      draggable: true,
    })
      .setLngLat([point.lon, point.lat])
      .addTo(instance)
    disablePan(marker)
    marker.on('dragend', () => {
      void moveManualVertex(selection, segment, vertex, marker)
    })
    midpointMarkers.push(marker)
  })

  // Points médians : un par sous-segment, sous les sommets.
  for (let sub = 0; sub < indices.length - 1; sub++) {
    const from = points[indices[sub]]
    const to = points[indices[sub + 1]]
    if (!from || !to) continue
    const marker = new mapboxgl.Marker({
      element: midpointElement(),
      anchor: 'center',
      draggable: true,
    })
      .setLngLat([(from.lon + to.lon) / 2, (from.lat + to.lat) / 2])
      .addTo(instance)
    disablePan(marker)
    marker.on('dragend', () => {
      void insertMidpoint(selection, segment, sub, marker)
    })
    midpointMarkers.push(marker)
  }
}

/** Altitude interpolée le long d'un sous-segment, au prorata du projeté. */
function interpolatedElevation(
  from: { lat: number; lon: number; ele?: number | null },
  to: { lat: number; lon: number; ele?: number | null },
  position: LatLon,
): number | null {
  const dx = to.lon - from.lon
  const dy = to.lat - from.lat
  const length2 = dx * dx + dy * dy
  const fraction =
    length2 > 0
      ? Math.min(
          1,
          Math.max(
            0,
            ((position.lon - from.lon) * dx + (position.lat - from.lat) * dy) /
              length2,
          ),
        )
      : 0.5
  if (from.ele == null || to.ele == null) return null
  return from.ele + (to.ele - from.ele) * fraction
}

/** Enregistre la ligne brisée manuelle du segment sélectionné. */
async function persistManualInterior(
  selection: SelectedEditSegment,
  interior: LatLon[],
): Promise<void> {
  if (midpointBusy) return
  midpointBusy = true
  try {
    await auditStore.rerouteSegment(
      selection.editId,
      selection.segmentIndex,
      'manual',
      interior,
    )
  } catch {
    // En cas d'échec, les poignées reprennent les positions de l'état réel.
    renderManualHandles()
  } finally {
    midpointBusy = false
  }
}

/** Déplace un sommet manuel déjà posé et réenregistre la ligne brisée. */
async function moveManualVertex(
  selection: SelectedEditSegment,
  segment: EditSegment,
  vertex: number,
  marker: mapboxgl.Marker,
): Promise<void> {
  const candidate = marker.getLngLat()
  const points = auditStore.working
  const indexById = new Map<number, number>()
  points.forEach((point, index) => indexById.set(point.id, index))
  const ordered = [segment.startId, ...segment.pointIds, segment.endId].map(
    (id) => indexById.get(id),
  )
  if (ordered.some((index) => index === undefined)) return
  const indices = ordered as number[]
  const previous = points[indices[vertex]]
  const next = points[indices[vertex + 2]]
  const interior: LatLon[] = segment.pointIds.map((id) => {
    const index = indexById.get(id)
    const point = index === undefined ? undefined : points[index]
    return {
      lat: point?.lat ?? 0,
      lon: point?.lon ?? 0,
      ele: point?.ele ?? null,
    }
  })
  const current = interior[vertex]
  if (!current) return
  const position = { lat: candidate.lat, lon: candidate.lng }
  interior[vertex] = {
    ...current,
    lat: position.lat,
    lon: position.lon,
    ele: interpolatedElevation(
      previous ?? current,
      next ?? current,
      position,
    ),
  }
  await persistManualInterior(selection, interior)
}

/** Dépose un point médian : l'insère entre les deux bornes du sous-segment. */
async function insertMidpoint(
  selection: SelectedEditSegment,
  segment: EditSegment,
  sub: number,
  marker: mapboxgl.Marker,
): Promise<void> {
  if (midpointBusy) return
  const candidate = marker.getLngLat()
  const points = auditStore.working
  const indexById = new Map<number, number>()
  points.forEach((point, index) => indexById.set(point.id, index))
  const ordered = [segment.startId, ...segment.pointIds, segment.endId].map(
    (id) => indexById.get(id),
  )
  if (ordered.some((index) => index === undefined)) return
  const indices = ordered as number[]
  const from = points[indices[sub]]
  const to = points[indices[sub + 1]]
  if (!from || !to) return

  const interior: LatLon[] = segment.pointIds.map((id) => {
    const index = indexById.get(id)
    const point = index === undefined ? undefined : points[index]
    return {
      lat: point?.lat ?? 0,
      lon: point?.lon ?? 0,
      ele: point?.ele ?? null,
    }
  })
  interior.splice(sub, 0, {
    lat: candidate.lat,
    lon: candidate.lng,
    ele: interpolatedElevation(from, to, {
      lat: candidate.lat,
      lon: candidate.lng,
    }),
  })
  await persistManualInterior(selection, interior)
}

// ─── Éditeur de trace (session en cours) ─────────────────────────────

/** Pins provisoires des nœuds du chemin en cours d'édition. */
let editorMarkers: mapboxgl.Marker[] = []

/** Retire les pins provisoires de l'éditeur. */
function clearEditorMarkers(): void {
  for (const marker of editorMarkers) marker.remove()
  editorMarkers = []
}

/** Portion de trace qui sera remplacée par l'édition en cours. */
function replacedSpanCoords(): { lat: number; lon: number }[] {
  const mode = auditStore.editorMode
  if (!mode) return []
  const points = auditStore.working
  const nodes = auditStore.editorNodes

  if (mode === 'portion') {
    const first = nodes[0]
    const last = nodes[nodes.length - 1]
    if (!first || !last || nodes.length < 2) return []
    if (first.anchorId === null || last.anchorId === null) return []
    const from = points.findIndex((p) => p.id === first.anchorId)
    const to = points.findIndex((p) => p.id === last.anchorId)
    if (from < 0 || to <= from + 1) return []
    return points.slice(from + 1, to).map((p) => ({ lat: p.lat, lon: p.lon }))
  }

  // Départ : l'ancre est le dernier nœud (les points de passage sont préfixés) ;
  // arrivée : elle ouvre la liste.
  const anchor = mode === 'start' ? nodes[nodes.length - 1] : nodes[0]
  if (!anchor || anchor.anchorId === null) return []
  const index = points.findIndex((p) => p.id === anchor.anchorId)
  if (index < 0) return []
  const from = mode === 'start' ? 0 : index + 1
  const to = mode === 'start' ? index - 1 : points.length - 1
  if (to < from) return []
  return points.slice(from, to + 1).map((p) => ({ lat: p.lat, lon: p.lon }))
}

/** Publie le chemin en cours (profil, géométrie) et ses nœuds. */
function renderEditorDraft(): void {
  whenMapReady(() => {
    if (!auditStore.editorMode) {
      const empty = emptyFC()
      regs.edits.update(LAYER_IDS.editDraft, empty)
      regs.edits.update(LAYER_IDS.editDraftManual, empty)
      clearEditorMarkers()
      return
    }
    const collection: GeoJSON.FeatureCollection = {
      type: 'FeatureCollection',
      features: buildEditorRender(
        auditStore.editorNodes,
        auditStore.editorProfiles,
        auditStore.editorCoords,
        replacedSpanCoords(),
      ),
    }
    regs.edits.update(LAYER_IDS.editDraft, collection)
    regs.edits.update(LAYER_IDS.editDraftManual, collection)
    renderEditorMarkers()
  })
}

/** Pins des nœuds : ancre verte/rouge, points de passage violets. */
function renderEditorMarkers(): void {
  clearEditorMarkers()
  const instance = map.value
  if (!instance) return
  const nodes = auditStore.editorNodes
  const mode = auditStore.editorMode
  if (!mode || nodes.length === 0) return
  const isStart = mode === 'start'

  nodes.forEach((node, index) => {
    const anchored = node.anchorId !== null
    const color = anchored
      ? mode === 'portion'
        ? index === 0
          ? PIN_COLORS.start
          : PIN_COLORS.end
        : isStart
          ? PIN_COLORS.start
          : PIN_COLORS.end
      : '#7E57C2'
    const title = anchored
      ? mode === 'portion'
        ? index === 0
          ? 'Début de la portion'
          : 'Fin de la portion'
        : isStart
          ? 'Point de reprise'
          : 'Point de sortie'
      : mode === 'portion'
        ? 'Point de passage'
        : isStart
          ? index === 0
            ? 'Nouveau départ'
            : 'Point de passage'
          : index === nodes.length - 1
            ? 'Nouvelle arrivée'
            : 'Point de passage'
    const element = createPinElement(color, title)
    if (!element) return
    element.style.zIndex = '2400'
    const marker = new mapboxgl.Marker({ element, anchor: 'bottom' })
      .setLngLat([node.lon, node.lat])
      .addTo(instance)
    editorMarkers.push(marker)
  })
}

/** Poignées numérotées des points d'ancrage candidats. */
let anchorCandidateMarkers: mapboxgl.Marker[] = []
/** Évite qu'un clic sur une étiquette soit aussi traité par la carte. */
let suppressMapClick = false

/** Retire les étiquettes des points candidats. */
function clearAnchorCandidates(): void {
  for (const marker of anchorCandidateMarkers) marker.remove()
  anchorCandidateMarkers = []
}

/** Étiquette cliquable portant le numéro du point (1-based). */
function anchorCandidateElement(index: number): HTMLDivElement {
  const element = document.createElement('div')
  element.textContent = String(index + 1)
  element.title = `Point ${index + 1}`
  element.style.minWidth = '20px'
  element.style.height = '20px'
  element.style.padding = '0 5px'
  element.style.borderRadius = '10px'
  element.style.background = '#20242b'
  element.style.color = '#ffffff'
  element.style.fontSize = '11px'
  element.style.lineHeight = '18px'
  element.style.textAlign = 'center'
  element.style.border = '1px solid #ffffff'
  element.style.cursor = 'pointer'
  element.style.zIndex = '2500'
  return element
}

/**
 * Points proches du clic, regroupés par **passage** (suite d'index
 * consécutifs). Une trace qui revient sur elle-même expose ainsi plusieurs
 * candidats distincts ; pour chaque passage, le point le plus proche du clic
 * est retenu.
 */
function editorAnchorCandidates(event: mapboxgl.MapMouseEvent): number[] {
  const instance = map.value
  if (!instance) return []
  const projected = auditStore.working.map((point) =>
    instance.project([point.lon, point.lat]),
  )
  const radius = 40
  const hits: number[] = []
  projected.forEach((point, index) => {
    if (Math.hypot(point.x - event.point.x, point.y - event.point.y) <= radius) {
      hits.push(index)
    }
  })
  if (hits.length === 0) return []

  const groups: number[][] = []
  let current: number[] = []
  for (const index of hits) {
    const last = current[current.length - 1]
    if (last === undefined || index - last <= 3) current.push(index)
    else {
      groups.push(current)
      current = [index]
    }
  }
  if (current.length > 0) groups.push(current)

  const candidates: number[] = []
  for (const group of groups) {
    let best = group[0]
    if (best === undefined) continue
    let bestDistance = Math.hypot(
      projected[best].x - event.point.x,
      projected[best].y - event.point.y,
    )
    for (const index of group) {
      const point = projected[index]
      const distance = Math.hypot(
        point.x - event.point.x,
        point.y - event.point.y,
      )
      if (distance < bestDistance) {
        best = index
        bestDistance = distance
      }
    }
    if (!candidates.includes(best)) candidates.push(best)
  }
  return candidates
}

/** Affiche les numéros des points d'ancrage candidats, cliquables. */
function showAnchorCandidates(indices: number[]): void {
  clearAnchorCandidates()
  const instance = map.value
  if (!instance) return
  indices.forEach((index, rank) => {
    const point = auditStore.working[index]
    if (!point) return
    const element = anchorCandidateElement(index)
    element.addEventListener('click', (clickEvent) => {
      clickEvent.stopPropagation()
      suppressMapClick = true
      window.setTimeout(() => {
        suppressMapClick = false
      }, 0)
      clearAnchorCandidates()
      auditStore.editorAddAnchor(index)
    })
    const marker = new mapboxgl.Marker({
      element,
      anchor: 'bottom',
      // Les étiquettes se décalent vers le haut pour ne pas se recouvrir.
      offset: [0, -10 - rank * 16],
    })
      .setLngLat([point.lon, point.lat])
      .addTo(instance)
    anchorCandidateMarkers.push(marker)
  })
}

/**
 * Clic de l'éditeur :
 * - déport : le premier clic pose l'ancre, les suivants sont libres ;
 * - portion : le premier clic pose le début, les clics loin de la trace
 *   ajoutent des points intermédiaires, et un clic **près de la trace**
 *   referme la portion sur son point de fin.
 */
function onEditorMapClick(event: mapboxgl.MapMouseEvent): void {
  if (suppressMapClick) {
    suppressMapClick = false
    return
  }
  const mode = auditStore.editorMode
  if (!mode) return
  // Un clic hors des étiquettes relance la recherche de points d'ancrage.
  clearAnchorCandidates()
  // Un segment est en cours de calcul : on attend son résultat avant d'en
  // ajouter un autre (les index du panneau restent stables).
  if (auditStore.editorStatus.includes('pending')) return
  const instance = map.value
  if (!instance || auditStore.working.length === 0) return

  const nodes = auditStore.editorNodes
  const last = nodes[nodes.length - 1]
  const firstAnchorPending = nodes.length === 0
  const portionClosed =
    mode === 'portion' && nodes.length > 1 && last?.anchorId !== null
  // Une portion est ouverte du premier clic jusqu'à la borne de fin : un clic
  // près de la trace la referme, un clic libre ajoute un point intermédiaire.
  const portionOpen = mode === 'portion' && nodes.length > 0 && !portionClosed

  const mayAnchor = firstAnchorPending || portionOpen
  if (mayAnchor) {
    const candidates = editorAnchorCandidates(event)
    if (candidates.length === 0) {
      if (firstAnchorPending) {
        auditStore.setEditorMessage(
          'Cliquez plus près de la trace pour poser ce point.',
        )
        return
      }
      // Portion ouverte et clic loin de la trace : point intermédiaire.
      auditStore.editorAddFree(event.lngLat.lat, event.lngLat.lng)
      return
    }
    if (candidates.length === 1) {
      auditStore.editorAddAnchor(candidates[0] as number)
      return
    }
    // Plusieurs passages proches : l'opérateur choisit le numéro du point.
    showAnchorCandidates(candidates)
    auditStore.setEditorMessage(
      'Plusieurs points proches : cliquez le numéro du point d\'ancrage sur la carte.',
    )
    return
  }

  auditStore.editorAddFree(event.lngLat.lat, event.lngLat.lng)
}

/** Échap annule la création en cours (touche globale à la carte). */
function onEditorKeyDown(event: KeyboardEvent): void {
  // Une alerte ouverte est modale : Échap la ferme, pas l'éditeur.
  if (
    event.key === 'Escape' &&
    auditStore.editorMode &&
    !auditStore.alertOpen
  ) {
    auditStore.cancelEdit()
  }
}

function destroyMap(): void {
  if (currentPopup) {
    currentPopup.remove()
    currentPopup = null
  }
  for (const it of labelMarkers) it.marker.remove()
  labelMarkers = []
  labelLeaderFeatures = []
  for (const m of crossMarkers) m.remove()
  crossMarkers = []
  clearDeleteHandles()
  clearRouteHandles()
  clearEditorMarkers()
  clearExtremityMarkers()
  clearMidpoints()
  clearAnchorCandidates()
  handleDrag = null
  handleProjected = []
  handleDomain = null
  routeFitFor = null
  detachRegistries(regs)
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

// ─── Trace de base ────────────────────────────────────────────────────

/** Collection d'une polyligne avec sa couleur, son épaisseur et son opacité. */
function fcLine(
  coords: [number, number][],
  color: string,
  width: number,
  opacity: number,
): GeoJSON.FeatureCollection {
  return fcLines([coords], color, width, opacity)
}

/** Collection de plusieurs polylignes, dans le même style. */
function fcLines(
  lines: [number, number][][],
  color: string,
  width: number,
  opacity: number,
): GeoJSON.FeatureCollection {
  return {
    type: 'FeatureCollection',
    features: lines
      .filter((coords) => coords.length >= 2)
      .map((coords) => ({
        type: 'Feature' as const,
        properties: { color, width, opacity },
        geometry: { type: 'LineString' as const, coordinates: coords },
      })),
  }
}

/** Pins des extrémités de la trace (départ vert, arrivée rouge). */
let extremityMarkers: mapboxgl.Marker[] = []

/** Retire les pins des extrémités. */
function clearExtremityMarkers(): void {
  for (const marker of extremityMarkers) marker.remove()
  extremityMarkers = []
}

/**
 * Affiche les pins des extrémités : vert et rouge ordinaires, ou leurs
 * variantes darken-3 quand l'extrémité a été déportée.
 */
function renderExtremityPins(): void {
  clearExtremityMarkers()
  const instance = map.value
  const points = auditStore.working
  if (!instance || points.length < 2) return
  const deportedStart = auditStore.edits.some((edit) => edit.kind === 'start')
  const deportedEnd = auditStore.edits.some((edit) => edit.kind === 'end')
  // Mode alternative : les pins marquent les extrémités de l'alternative (la
  // trace de travail), en teintes claires, pour les distinguer de la
  // principale affichée en fond.
  const alternative = auditStore.alternativeMode
  const start = points[0]
  const end = points[points.length - 1]
  const pins = [
    {
      lat: start.lat,
      lon: start.lon,
      color: alternative
        ? PIN_COLORS.startLight
        : deportedStart
          ? '#2E7D32'
          : PIN_COLORS.start,
      title: alternative
        ? 'Départ de la trace alternative'
        : deportedStart
          ? 'Départ déporté'
          : 'Départ',
    },
    {
      lat: end.lat,
      lon: end.lon,
      color: alternative
        ? PIN_COLORS.endLight
        : deportedEnd
          ? '#C62828'
          : PIN_COLORS.end,
      title: alternative
        ? "Arrivée de la trace alternative"
        : deportedEnd
          ? 'Arrivée déportée'
          : 'Arrivée',
    },
  ]
  for (const pin of pins) {
    const element = createPinElement(pin.color, pin.title)
    if (!element) continue
    element.style.zIndex = '2300'
    const marker = new mapboxgl.Marker({ element, anchor: 'bottom' })
      .setLngLat([pin.lon, pin.lat])
      .addTo(instance)
    extremityMarkers.push(marker)
  }
}

function renderBaseTrace(fit = false): void {
  whenMapReady(() => {
    // En mode alternative, le fond reste la trace **principale** : l'overlay
    // bleu ciel ne porte que les modifications de l'alternative. Le repli sur
    // la trace de travail couvre l'instant où l'instantané n'est pas encore posé.
    const mainPoints = auditStore.mainWorking ?? []
    const points =
      auditStore.alternativeMode && mainPoints.length >= 2
        ? mainPoints
        : auditStore.working
    if (points.length < 2) {
      regs.trace.update(LAYER_IDS.trace, emptyFC())
      regs.trace.update(LAYER_IDS.traceEnds, emptyFC())
      clearExtremityMarkers()
      return
    }

    const coords: [number, number][] = points.map((p) => [p.lon, p.lat])
    regs.trace.update(
      LAYER_IDS.trace,
      fcLine(coords, AUDIT_COLORS.trace, MAP_WIDTHS.trace, 0.95),
    )

    renderExtremityPins()
    const start = coords[0]
    const end = coords[coords.length - 1]
    regs.trace.update(LAYER_IDS.traceEnds, {
      type: 'FeatureCollection',
      features: [
        {
          type: 'Feature',
          properties: {
            kind: 'start',
            popupHtml: '<div><strong>Départ</strong></div>',
          },
          geometry: { type: 'Point', coordinates: start },
        },
        {
          type: 'Feature',
          properties: {
            kind: 'end',
            popupHtml: '<div><strong>Arrivée</strong></div>',
          },
          geometry: { type: 'Point', coordinates: end },
        },
      ],
    })

    if (fit && map.value) {
      const b = new mapboxgl.LngLatBounds(coords[0], coords[0])
      for (const c of coords) b.extend(c)
      map.value.fitBounds(b, {
        padding: framePadding(map.value.getContainer()),
        duration: 0,
      })
    }
  })
}

// ─── Anomalies ────────────────────────────────────────────────────────

/** Retire les croix Kåsa et vide les couches d'anomalies. */
function clearAnalysis(): void {
  for (const m of crossMarkers) m.remove()
  crossMarkers = []
  clearDeleteHandles()
  if (map.value) {
    regs.anomaly.update(LAYER_IDS.anomalyLines, emptyFC())
    regs.anomaly.update(LAYER_IDS.anomalyPoints, emptyFC())
    regs.anomaly.update(LAYER_IDS.fpHalos, emptyFC())
    regs.applied.update(LAYER_IDS.applied, emptyFC())
    regs.applied.update(LAYER_IDS.origRoute, emptyFC())
  }
  regs.del.update(LAYER_IDS.delJoin, emptyFC())
  regs.del.update(LAYER_IDS.delRemoved, emptyFC())
  regs.del.update(LAYER_IDS.delVector, emptyFC())
  if (currentPopup) {
    currentPopup.remove()
    currentPopup = null
  }
}

/** Crée la croix Kåsa d'une boucle (centre du cercle ajusté). */
function createKasaCross(finding: Finding, center: { lat: number; lon: number }, radiusM: number | null): void {
  if (!map.value) return
  const el = document.createElement('div')
  el.textContent = '✕'
  el.style.font = '700 16px/1 monospace'
  el.style.color = AUDIT_COLORS.kasasCross
  el.style.textShadow = '0 0 3px #000, 0 1px 2px #000'
  el.style.whiteSpace = 'nowrap'
  el.style.userSelect = 'none'
  el.style.cursor = 'pointer'

  const marker = new mapboxgl.Marker({ element: el, anchor: 'center' })
    .setLngLat([center.lon, center.lat])
    .addTo(map.value)
  marker.setPopup(
    new mapboxgl.Popup({ offset: 10 }).setHTML(
      `<div><strong>${finding.label}</strong></div>` +
        `<div>Centre de l'anneau (ajustement de cercle)</div>` +
        `<div>rayon médian ≈ <strong>${
          radiusM !== null ? radiusM.toFixed(0) : '?'
        } m</strong></div>` +
        `<div>lat/lon : <strong>${center.lat.toFixed(5)}, ${center.lon.toFixed(
          5,
        )}</strong></div>`,
    ),
  )
  crossMarkers.push(marker)
}

function renderAnalysis(): void {
  whenMapReady(() => {
    clearAnalysis()
    const points = auditStore.working
    if (points.length === 0) return

    const lineFeatures: GeoJSON.Feature[] = []
    const fpLineFeatures: GeoJSON.Feature[] = []
    const appliedFeatures: GeoJSON.Feature[] = []
    const origRouteFeatures: GeoJSON.Feature[] = []
    boundsListByFinding.clear()
    basePointsByFinding.clear()

    for (const finding of auditStore.findings) {
      const overlay = auditStore.overlayOf(finding.id)
      const render = buildFindingRender(
        finding,
        points,
        overlay,
        auditStore.selectedFindingId,
        appStore.isDebug,
      )

      lineFeatures.push(...render.lines)
      fpLineFeatures.push(...render.fpLines)
      basePointsByFinding.set(finding.id, render.points)
      boundsListByFinding.set(finding.id, render.bounds)

      // Tracé appliqué : les routages des anomalies corrigées sont **cumulés**
      // (IHM §5.1 — chaque anomalie routée porte son tracé). La référence
      // écrasait la source à chaque passage, ce qui faisait disparaître le
      // tracé d'un routage dès qu'une suppression corrigée suivait dans la
      // liste : l'ordre des anomalies décidait de l'affichage.
      appliedFeatures.push(...render.applied.features)
      // Ancienne route des routages appliqués — gris épais, sous la trace.
      origRouteFeatures.push(...render.origRoute.features)

      const anchors = overlay?.anchors
      if (
        finding.kind === 'rp' &&
        finding.status !== 'corrected' &&
        anchors?.center
      ) {
        createKasaCross(finding, anchors.center, anchors.radiusM)
      }
    }

    // La sélection est déjà arbitrée dans les features (teal ou couleur
    // d'état, épaisseur de sélection).
    regs.anomaly.update(LAYER_IDS.anomalyLines, {
      type: 'FeatureCollection',
      features: lineFeatures,
    })
    regs.anomaly.update(LAYER_IDS.fpHalos, {
      type: 'FeatureCollection',
      features: fpLineFeatures,
    })
    regs.applied.update(LAYER_IDS.applied, {
      type: 'FeatureCollection',
      features: appliedFeatures,
    })
    regs.applied.update(LAYER_IDS.origRoute, {
      type: 'FeatureCollection',
      features: origRouteFeatures,
    })
    publishAnomalyPoints()
    // L'aperçu en cours est rejoué : un re-rendu ne doit pas l'effacer.
    renderDeletePreview()
  })
}

/**
 * Publie la couche des points d'anomalies.
 *
 * En aperçu de suppression, les points de l'emprise réglée sont restylés — bleu
 * « sera conservé », gris clair « sera supprimé » — et les ancres de routage
 * d'une boucle sont **destylisées** (IHM §8.2, §9.2). Les features brutes ne
 * sont jamais mutées : sortir de l'aperçu restaure l'état par simple recalcul.
 */
function publishAnomalyPoints(): void {
  const preview = auditStore.deletePreview
  const finding = auditStore.selectedFinding
  const selectedId = auditStore.selectedFindingId
  const features: GeoJSON.Feature[] = []

  for (const [id, base] of basePointsByFinding) {
    if (!preview || !finding || id !== selectedId) {
      features.push(...base)
      continue
    }
    for (const feature of base) {
      features.push(applyPreviewStyle(feature, preview, finding))
    }
  }

  // La plage réglée peut déborder l'emprise : les points hors emprise n'ont pas
  // de feature de base, on les ajoute pour qu'ils se lisent eux aussi.
  if (preview && finding && selectedId === finding.id) {
    const covered = new Set<number>()
    for (const feature of basePointsByFinding.get(finding.id) ?? []) {
      const idx = feature.properties?._idx
      if (typeof idx === 'number') covered.add(idx)
    }
    for (const style of preview.points) {
      if (covered.has(style.index)) continue
      const p = auditStore.working[style.index]
      if (!p) continue
      features.push({
        type: 'Feature',
        properties: {
          _idx: style.index,
          radius: 2.5,
          fill: style.kept ? AUDIT_COLORS.delKeep : AUDIT_COLORS.delDrop,
          stroke: '#ffffff',
          strokeWidth: 1,
          popupHtml:
            `<div><strong>${finding.label}</strong></div>` +
            summaryRow(finding) +
            `<div>pt <strong>${style.index + 1}</strong> · ${
              style.kept ? 'conservé' : 'à supprimer'
            }</div>`,
        },
        geometry: { type: 'Point', coordinates: [p.lon, p.lat] },
      })
    }
  }

  regs.anomaly.update(LAYER_IDS.anomalyPoints, {
    type: 'FeatureCollection',
    features,
  })
}

/**
 * Ligne de résumé de l'anomalie dans un popup : information de diagnostic,
 * publiée seulement en mode debug.
 */
function summaryRow(finding: Finding): string {
  return appStore.isDebug && finding.summary
    ? `<div>${finding.summary}</div>`
    : ''
}

/** Dérive d'une feature de point sa version « en aperçu » (copie). */
function applyPreviewStyle(
  feature: GeoJSON.Feature,
  preview: DeletePreview,
  finding: Finding,
): GeoJSON.Feature {
  const index = feature.properties?._idx as number | undefined
  if (index === undefined) return feature
  const style = preview.points.find((p) => p.index === index)
  if (!style) return feature

  const properties: Record<string, unknown> = {
    ...feature.properties,
    fill: style.kept ? AUDIT_COLORS.delKeep : AUDIT_COLORS.delDrop,
  }
  if (style.isAnchor) {
    // Pendant la vue, les ancres perdent leur style : le tableau visuel devient
    // exactement gris = supprimé, bleu = conservé, vert = sain.
    properties.radius = 2.5
    properties.strokeWidth = 1
    properties.popupHtml =
      `<div><strong>${finding.label}</strong></div>` +
      summaryRow(finding) +
      `<div>pt <strong>${index + 1}</strong> · ${
        style.kept ? 'conservé' : 'à supprimer'
      }</div>`
  }
  return { ...feature, properties }
}

/** Retire une liste de poignées. */
function removeHandleMarkers(handles: mapboxgl.Marker[]): void {
  for (const marker of handles) marker.remove()
}

/** Retire les poignées de l'aperçu de suppression. */
function clearDeleteHandles(): void {
  removeHandleMarkers(deleteHandles)
  deleteHandles = []
}

/** Retire les poignées de la vue de routage. */
function clearRouteHandles(): void {
  removeHandleMarkers(routeHandles)
  routeHandles = []
}

/**
 * Crée une poignée draggable, accrochée aux points de la trace.
 *
 * Même repère que les bornes de la vue Altimétrie : un pin vert pour le début,
 * rouge pour la fin, pointe sur le point. Le glissement est celui de la carte :
 * `dragstart` fige les projections et le domaine, `drag` accroche au point de
 * trace le plus proche, `dragend` rend le panoramique.
 */
function createHandle(
  kind: 'delete' | 'route',
  role: 0 | 1,
  lat: number,
  lon: number,
  color: string,
  title: string,
): mapboxgl.Marker | null {
  const instance = map.value
  if (!instance) return null

  const el = createPinElement(color, title)
  if (!el) return null
  // Au-dessus des étiquettes : ce sont elles qu'on doit saisir, pas le point.
  el.style.zIndex = '2400'

  const marker = new mapboxgl.Marker({
    element: el,
    anchor: 'bottom',
    draggable: true,
  })
    .setLngLat([lon, lat])
    .addTo(instance)

  // Le panoramique de la carte écouterait le même geste : on le coupe dès
  // l'appui, et on le rétablit au relâcher — même sans glissement.
  el.addEventListener('mousedown', () => {
    instance.dragPan.disable()
    window.addEventListener(
      'mouseup',
      () => {
        if (map.value === instance) instance.dragPan.enable()
      },
      { once: true },
    )
  })

  marker.on('dragstart', () => beginHandleDrag(kind, role))
  marker.on('drag', () => onHandleDrag(kind, role, marker))
  marker.on('dragend', () => endHandleDrag(kind))
  return marker
}

/** Début de glissement : projections et domaine figés, panoramique coupé. */
function beginHandleDrag(kind: 'delete' | 'route', role: 0 | 1): void {
  const instance = map.value
  const finding = auditStore.selectedFinding
  if (!instance || !finding) return
  handleDrag = { kind, role }
  handleKind = finding.kind === 'rp' ? 'rp' : 'ar'
  handleDomain = correctionDomain(
    finding,
    auditStore.findings,
    auditStore.working.length,
  )
  // La carte ne bouge pas pendant le geste : projeter une fois suffit.
  handleProjected = auditStore.working.map(p =>
    instance.project([p.lon, p.lat]),
  )
  lastPreviewRange = null
  instance.dragPan.disable()
}

/** Accroche la poignée au point de trace le plus proche, borne la plage. */
function onHandleDrag(
  kind: 'delete' | 'route',
  role: 0 | 1,
  marker: mapboxgl.Marker,
): void {
  const instance = map.value
  const domain = handleDomain
  if (!instance || !handleDrag || !domain) return

  const range =
    kind === 'delete' ? auditStore.deleteRange : auditStore.routeRange
  if (!range) return

  const target = instance.project(marker.getLngLat())
  const index = snapToPoint(handleProjected, target, {
    currentIndex: range[role],
    // Une poignée glissée revient toujours sur la trace, même loin d'elle.
    maxDistancePx: Number.POSITIVE_INFINITY,
  })
  if (index === null) return

  const next: [number, number] =
    role === 0 ? [index, range[1]] : [range[0], index]
  const clamped = clampCorrectionRange(
    kind === 'delete' ? handleKind : 'route',
    next,
    domain,
  )

  if (kind === 'delete') {
    auditStore.setDeleteRange(clamped)
    positionDeleteHandles(clamped)
    // L'aperçu est recalculé au **pas de point**, pas à chaque pixel.
    if (
      !lastPreviewRange ||
      lastPreviewRange[0] !== clamped[0] ||
      lastPreviewRange[1] !== clamped[1]
    ) {
      lastPreviewRange = [clamped[0], clamped[1]]
      void refreshDeletePreview(clamped)
    }
  } else {
    auditStore.setRouteRange(clamped)
    positionRouteHandles(clamped)
  }
}

/** Relâchement : panoramique rendu, aperçu final. */
function endHandleDrag(kind: 'delete' | 'route'): void {
  map.value?.dragPan.enable()
  handleDrag = null
  handleProjected = []
  handleDomain = null
  // Au relâchement, la poignée est replacée sur le point de trace retenu :
  // Mapbox l'aurait laissée à la position du pointeur.
  if (kind === 'delete') {
    const range = auditStore.deleteRange
    if (range) {
      positionDeleteHandles(range)
      lastPreviewRange = [range[0], range[1]]
      void refreshDeletePreview(range)
    }
  } else {
    const range = auditStore.routeRange
    if (range) positionRouteHandles(range)
  }
}

/** Recalcule l'aperçu de suppression et réécrit les bornes effectives. */
async function refreshDeletePreview(range: [number, number]): Promise<void> {
  try {
    await auditStore.previewDelete(range[0], range[1])
    const applied = auditStore.deletePreview
    if (applied) auditStore.setDeleteRange([applied.start, applied.end])
  } catch (error) {
    console.warn('[Audit] aperçu de suppression impossible :', error)
  }
}

/**
 * Positionne les poignées de suppression sur les bornes.
 *
 * Les deux sont replacées, y compris celle qui glisse : la plage retenue peut
 * différer de la position du curseur (bornage du domaine, écart minimal), et la
 * poignée doit montrer la borne réelle. Mapbox recalcule la position depuis le
 * pointeur à chaque mouvement : replacer pendant le glissement est sans effet
 * cumulé.
 */
function positionDeleteHandles(range: [number, number]): void {
  const specs: Array<[0 | 1, number]> = [
    [0, range[0]],
    [1, range[1]],
  ]
  for (const [role, index] of specs) {
    const marker = deleteHandles[role]
    if (!marker) continue
    const p = auditStore.working[index]
    if (p) marker.setLngLat([p.lon, p.lat])
  }
}

/** Positionne les poignées de routage sur les ancres (même règle). */
function positionRouteHandles(range: [number, number]): void {
  const specs: Array<[0 | 1, number]> = [
    [0, range[0]],
    [1, range[1]],
  ]
  for (const [role, index] of specs) {
    const marker = routeHandles[role]
    if (!marker) continue
    const p = auditStore.working[index]
    if (p) marker.setLngLat([p.lon, p.lat])
  }
}

/**
 * (Re)pose les deux poignées de la plage de suppression : **verte** pour le
 * début, **rouge** pour la fin, comme les autres vues.
 *
 * Elles sont créées dès que la plage est publiée (ouverture de la vue), sans
 * attendre l'aperçu : l'opérateur voit immédiatement ce qu'il peut déplacer.
 */
function ensureDeleteHandles(range: [number, number]): void {
  const specs: Array<[0 | 1, number, string, string]> = [
    [0, range[0], PIN_COLORS.start, 'Début'],
    [1, range[1], PIN_COLORS.end, 'Fin'],
  ]
  for (const [role, index, color, label] of specs) {
    const p = auditStore.working[index]
    if (!p) continue
    const title = `${label} · pt ${index + 1}`
    const existing = deleteHandles[role]
    if (!existing) {
      const created = createHandle('delete', role, p.lat, p.lon, color, title)
      if (created) deleteHandles[role] = created
      continue
    }
    existing.getElement().title = title
  }
  positionDeleteHandles(range)
}

/**
 * (Re)pose les poignées Début/Fin de la vue de routage (IHM §6).
 *
 * Jaune pour l'ancre amont, orange pour l'ancre aval — les deux points
 * **mobiles** de la zone remplacée par le tracé routier.
 */
function renderRouteSliders(): void {
  const range = auditStore.routeRange
  if (!range) {
    clearRouteHandles()
    return
  }

  const specs: Array<[0 | 1, number, string, string]> = [
    [0, range[0], PIN_COLORS.start, 'Début'],
    [1, range[1], PIN_COLORS.end, 'Fin'],
  ]
  for (const [role, index, color, label] of specs) {
    const p = auditStore.working[index]
    if (!p) continue
    const title = `${label} · pt ${index + 1}`
    const existing = routeHandles[role]
    if (!existing) {
      const created = createHandle('route', role, p.lat, p.lon, color, title)
      if (created) routeHandles[role] = created
      continue
    }
    existing.getElement().title = title
  }
  positionRouteHandles(range)
}

/** Vide les quatre couches d'aperçu de routage. */
function clearRoutePreviewLayers(): void {
  for (const id of [
    LAYER_IDS.previewCasing,
    LAYER_IDS.previewCar,
    LAYER_IDS.previewCarPts,
    LAYER_IDS.previewSelectionCasing,
    LAYER_IDS.previewBike,
    LAYER_IDS.previewBikePts,
  ]) {
    regs.preview.update(id, emptyFC())
  }
}

/**
 * Publie l'aperçu de routage (IHM §7.5).
 *
 * Quand les deux tracés sont identiques, un seul tracé **violet** est dessiné à
 * la **largeur de la trace**, sur un **liseré blanc** ; sinon la voiture (violet
 * clair, plus large) passe **sous** le vélo de route (violet foncé) et le
 * **tracé retenu** dans le panneau porte un liseré blanc. L'aperçu est empilé
 * au-dessus des traits d'anomalie : il reste lisible.
 */
function renderRoutePreview(): void {
  whenMapReady(() => {
    const preview = auditStore.routePreview
    if (!preview) {
      clearRoutePreviewLayers()
      return
    }

    let bounds: mapboxgl.LngLatBounds | null = null
    const extend = (coords: [number, number][]) => {
      if (coords.length === 0) return
      if (!bounds) bounds = new mapboxgl.LngLatBounds(coords[0], coords[0])
      for (const c of coords) bounds?.extend(c)
    }
    const putLine = (
      id: string,
      route: { coords: [number, number][] } | null,
      color: string,
      width: number,
    ) => {
      const coords = route?.coords ?? []
      regs.preview.update(id, fcLine(coords, color, width, 0.9))
      extend(coords)
    }
    const putPoints = (
      id: string,
      route: { coords: [number, number][] } | null,
      color: string,
      radius: number,
    ) => {
      // Seuls les points intermédiaires sont marqués (les extrémités sont les
      // ancres, déjà matérialisées par les curseurs).
      const inner = (route?.coords ?? []).slice(1, -1)
      regs.preview.update(id, fcPoints(inner, color, radius))
    }

    const asCoords = (route: { coords: Array<{ lat: number; lon: number }> } | null) =>
      route
        ? {
            coords: route.coords.map(
              (p) => [p.lon, p.lat] as [number, number],
            ),
          }
        : null

    const car = asCoords(preview.car)
    const bike = asCoords(preview.bike)

    /** Épaisseurs des deux tracés : la voiture, plus large, passe dessous. */
    const CAR_WIDTH = 20
    const BIKE_WIDTH = 12

    if (preview.identical) {
      // Tracé commun : largeur de la trace + liseré blanc.
      putLine(LAYER_IDS.previewCasing, car, '#ffffff', 9)
      putLine(LAYER_IDS.previewSelectionCasing, null, '#ffffff', 0)
      putLine(LAYER_IDS.previewCar, car, AUDIT_COLORS.route, 5)
      putPoints(LAYER_IDS.previewCarPts, car, AUDIT_COLORS.route, 4)
      putLine(LAYER_IDS.previewBike, null, AUDIT_COLORS.routeBike, 2)
      putPoints(LAYER_IDS.previewBikePts, null, AUDIT_COLORS.routeBike, 3)
    } else {
      // Deux tracés : la voiture, plus large, passe **sous** le vélo. Le tracé
      // retenu dans le panneau porte le liseré blanc.
      const bikeSelected = preview.profile === 'cycling-road'
      putLine(
        LAYER_IDS.previewCasing,
        bikeSelected ? null : car,
        '#ffffff',
        CAR_WIDTH + 4,
      )
      putLine(LAYER_IDS.previewCar, car, AUDIT_COLORS.routeCar, CAR_WIDTH)
      putPoints(LAYER_IDS.previewCarPts, car, AUDIT_COLORS.routeCar, 4)
      putLine(
        LAYER_IDS.previewSelectionCasing,
        bikeSelected ? bike : null,
        '#ffffff',
        BIKE_WIDTH + 4,
      )
      putLine(LAYER_IDS.previewBike, bike, AUDIT_COLORS.routeBike, BIKE_WIDTH)
      putPoints(LAYER_IDS.previewBikePts, bike, AUDIT_COLORS.routeBike, 3)
    }

    // Recadrage sur l'union des tracés **et du segment détecté** : la route
    // proposée entre les ancres peut être plus courte que l'aller-retour, qui
    // doit rester entièrement visible. Une seule fois par anomalie, pour ne pas
    // déplacer la carte pendant le réglage des ancres.
    const findingId = auditStore.selectedFindingId
    const anomalyBounds = findingId
      ? boundsListByFinding.get(findingId)
      : undefined
    if (anomalyBounds) extend(anomalyBounds)

    if (bounds && map.value && findingId && routeFitFor !== findingId) {
      routeFitFor = findingId
      map.value.fitBounds(bounds, {
        padding: framePadding(map.value.getContainer(), {
          left: ACTION_PANEL_RESERVE,
        }),
        duration: 600,
      })
    }
  })
}

/**
 * Collection de points intermédiaires d'un aperçu de routage.
 */
function fcPoints(
  coords: [number, number][],
  color: string,
  radius: number,
): GeoJSON.FeatureCollection {
  return {
    type: 'FeatureCollection',
    features: coords.map((c) => ({
      type: 'Feature' as const,
      properties: {
        radius,
        fill: color,
        stroke: '#ffffff',
        strokeWidth: 1.2,
      },
      geometry: { type: 'Point' as const, coordinates: c },
    })),
  }
}

/**
 * Publie l'aperçu de suppression : pièces bleues des points conservés, tracé
 * gris de la partie supprimée et vecteur jaune du substituant (IHM §8.2, §9.2).
 */
function renderDeletePreview(): void {
  whenMapReady(() => {
    const preview = auditStore.deletePreview
    if (!preview) {
      clearDeleteHandles()
      regs.del.update(LAYER_IDS.delJoin, emptyFC())
      regs.del.update(LAYER_IDS.delRemoved, emptyFC())
      regs.del.update(LAYER_IDS.delVector, emptyFC())
      return
    }

    const toXY = (p: { lon: number; lat: number }) =>
      [p.lon, p.lat] as [number, number]
    const join = preview.join.map((seg) => seg.map(toXY))
    const removed = preview.removed.map(toXY)
    const vector = preview.vector.map(toXY)

    regs.del.update(
      LAYER_IDS.delJoin,
      fcLines(join, AUDIT_COLORS.delJoin, 6, 0.95),
    )
    regs.del.update(
      LAYER_IDS.delRemoved,
      fcLine(removed, AUDIT_COLORS.delRemoved, 14, 0.95),
    )
    regs.del.update(
      LAYER_IDS.delVector,
      fcLine(vector, AUDIT_COLORS.delVector, 6, 0.95),
    )

    const range = auditStore.deleteRange ?? ([preview.start, preview.end] as [number, number])
    ensureDeleteHandles(range)
  })
}

// ─── Étiquettes ───────────────────────────────────────────────────────

/** Couleur du trait de liaison selon la classe d'étiquette (IHM §5.4). */
function leaderColor(cls: string): string {
  switch (cls) {
    case 'pk':
      return AUDIT_COLORS.warn
    case 'ctx':
      return AUDIT_COLORS.ctx
    case 'del':
      return AUDIT_COLORS.orig
    case 'keep':
      return AUDIT_COLORS.delKeep
    case 'fpl':
      return AUDIT_COLORS.fpGrey
    default:
      return AUDIT_COLORS.labelLeader
  }
}

/**
 * Applique le style d'une étiquette selon sa classe (IHM §5.4).
 *
 * Les styles sont posés en ligne, depuis la table chromatique : la vue n'a pas
 * de feuille de style propre pour ces marqueurs.
 */
function applyLabelStyle(span: HTMLElement, cls: string): void {
  span.style.display = 'inline-block'
  span.style.whiteSpace = 'nowrap'
  span.style.background = '#10131a'
  span.style.border = '1px solid #323a46'
  span.style.color = '#e6e9ee'
  span.style.font = '600 10px/1.6 monospace'
  span.style.padding = '0 5px'
  span.style.borderRadius = '4px'
  span.style.boxShadow = '0 2px 8px rgba(0,0,0,.45)'
  span.style.cursor = 'grab'
  span.style.touchAction = 'none'
  span.style.userSelect = 'none'

  switch (cls) {
    case 'pk':
      span.style.borderColor = AUDIT_COLORS.warn
      span.style.color = '#ffb3ad'
      span.style.font = '600 11px/1.6 monospace'
      break
    case 'ctx':
      span.style.borderColor = AUDIT_COLORS.ctx
      span.style.color = '#7fe0b4'
      break
    case 'del':
      span.style.background = '#3a414d'
      span.style.borderColor = '#565f6d'
      span.style.color = '#d6dbe3'
      break
    case 'fpl':
      span.style.background = '#33383f'
      span.style.borderColor = '#6b7280'
      span.style.color = '#d6dbe3'
      break
    case 'keep':
      span.style.borderColor = AUDIT_COLORS.delKeep
      span.style.color = '#cfe6ff'
      break
    default:
      break
  }
}

/** Positionne l'étiquette à son point, décalée de son offset courant. */
function applyLabelOffset(it: LabelMarker): void {
  it.span.style.transform =
    `translate(calc(-50% + ${it.dx}px), calc(-50% + ${it.dy}px))`
}

/** Recalcule le trait de liaison d'une étiquette (projection écran). */
function updateLabelLine(it: LabelMarker): void {
  const m = map.value
  if (!m || !it.lineRef) return
  const p0 = m.project(it.lngLat)
  const end = m.unproject(
    new mapboxgl.Point(p0.x + it.dx, p0.y + it.dy),
  )
  const geometry = it.lineRef.geometry as GeoJSON.LineString
  geometry.coordinates = [it.lngLat, [end.lng, end.lat]]
}

/** Recalcule tous les traits de liaison puis republie la source. */
function updateLabelLines(): void {
  if (!mapReady.value) return
  for (const it of labelMarkers) updateLabelLine(it)
  publishLabelLeaders(map.value, labelLeaderFeatures)
}

/** Rend une étiquette déplaçable ; le double-clic restaure son offset. */
function makeLabelDraggable(it: LabelMarker): void {
  let pointerId: number | null = null
  let startX = 0
  let startY = 0
  let dx0 = 0
  let dy0 = 0

  it.el.addEventListener('pointerdown', (e: PointerEvent) => {
    if (e.pointerType === 'mouse' && e.button !== 0) return
    e.preventDefault()
    e.stopPropagation()
    pointerId = e.pointerId
    try {
      it.el.setPointerCapture(pointerId)
    } catch {
      /* capture best-effort */
    }
    startX = e.clientX
    startY = e.clientY
    dx0 = it.dx
    dy0 = it.dy
    it.el.style.zIndex = '2000'
    it.span.style.cursor = 'grabbing'
    // Le déplacement de carte est suspendu pendant le drag de l'étiquette.
    map.value?.dragPan.disable()
  })

  it.el.addEventListener('pointermove', (e: PointerEvent) => {
    if (pointerId === null || e.pointerId !== pointerId) return
    e.preventDefault()
    it.dx = dx0 + (e.clientX - startX)
    it.dy = dy0 + (e.clientY - startY)
    applyLabelOffset(it)
    updateLabelLine(it)
    publishLabelLeaders(map.value, labelLeaderFeatures)
  })

  const end = () => {
    if (pointerId === null) return
    pointerId = null
    it.span.style.cursor = 'grab'
    map.value?.dragPan.enable()
  }
  it.el.addEventListener('pointerup', end)
  it.el.addEventListener('pointercancel', end)
  it.el.addEventListener('lostpointercapture', end)

  it.el.addEventListener('dblclick', (e: MouseEvent) => {
    e.stopPropagation()
    it.dx = it.baseDx
    it.dy = it.baseDy
    applyLabelOffset(it)
    updateLabelLine(it)
    publishLabelLeaders(map.value, labelLeaderFeatures)
  })
}

/** Retire les étiquettes et vide la source des traits de liaison. */
function clearLabels(): void {
  for (const it of labelMarkers) it.marker.remove()
  labelMarkers = []
  labelLeaderFeatures = []
  publishLabelLeaders(map.value, labelLeaderFeatures)
}

/** Affiche les étiquettes de l'anomalie sélectionnée. */
function renderLabels(): void {
  clearLabels()
  if (!mapReady.value || !map.value) return

  const finding = auditStore.selectedFinding
  const preview = auditStore.deletePreview

  // Aperçu RP : les étiquettes des points conservés remplacent les standards.
  if (preview && finding?.kind === 'rp') {
    for (const item of preview.labels) createLabel(item)
    updateLabelLines()
    return
  }

  const overlay = auditStore.selectedOverlay
  if (!overlay) return

  for (const item of overlay.labels) {
    createLabel(item)
  }
  // Aperçu AR : les étiquettes de la plage supprimée sont masquées.
  if (preview && finding?.kind === 'ar') {
    hideLabelsInRange(preview.start, preview.end)
  }
  updateLabelLines()
}

/** Masque les étiquettes de la plage supprimée et leurs traits de liaison. */
function hideLabelsInRange(start: number, end: number): void {
  for (const it of labelMarkers) {
    const hidden = it.index >= start && it.index <= end
    it.el.style.display = hidden ? 'none' : ''
    if (it.lineRef) {
      it.lineRef.properties = {
        ...it.lineRef.properties,
        opacity: hidden ? 0 : 0.9,
      }
    }
  }
}

/** Crée une étiquette (marqueur HTML) et son trait de liaison. */
function createLabel(item: LabelItem): void {
  const m = map.value
  if (!m) return

  const color = leaderColor(item.cls)
  const lineRef: GeoJSON.Feature = {
    type: 'Feature',
    properties: { color, opacity: 0.9 },
    geometry: {
      type: 'LineString',
      coordinates: [
        [item.lon, item.lat],
        [item.lon, item.lat],
      ],
    },
  }
  labelLeaderFeatures.push(lineRef)

  const wrap = document.createElement('div')
  // Le marqueur mesure la taille de l'étiquette et la centre sur le point : sa
  // boîte recouvrirait la poignée posée au même endroit. Seul le libellé visible
  // (décalé par `applyLabelOffset`) doit rester saisissable.
  wrap.style.pointerEvents = 'none'
  const span = document.createElement('span')
  span.textContent = String(item.no)
  span.style.pointerEvents = 'auto'
  applyLabelStyle(span, item.cls)
  wrap.appendChild(span)

  const lngLat: [number, number] = [item.lon, item.lat]
  const marker = new mapboxgl.Marker({ element: wrap, anchor: 'center' })
    .setLngLat(lngLat)
    .addTo(m)

  const entry: LabelMarker = {
    marker,
    el: wrap,
    span,
    index: item.index,
    lngLat,
    dx: item.dx,
    dy: item.dy,
    baseDx: item.dx,
    baseDy: item.dy,
    color,
    lineRef,
  }
  applyLabelOffset(entry)
  makeLabelDraggable(entry)
  labelMarkers.push(entry)
}

// ─── Centrage ─────────────────────────────────────────────────────────

/** Cadre la carte sur l'emprise de l'anomalie sélectionnée. */
function centerOnSelected(): void {
  const id = auditStore.selectedFindingId
  const m = map.value
  if (!id || !m) return
  const coords = boundsListByFinding.get(id)
  if (!coords || coords.length === 0) return

  const b = new mapboxgl.LngLatBounds(coords[0], coords[0])
  for (const c of coords) b.extend(c)
  // 80 % de l'espace utile (panneau d'action réservé), sans plafond de zoom :
  // une anomalie courte doit occuper la même part de la carte qu'une longue.
  m.fitBounds(b, {
    padding: framePadding(m.getContainer(), { left: ACTION_PANEL_RESERVE }),
    duration: 600,
  })
}

// ─── Réactivité ───────────────────────────────────────────────────────

// La trace de travail est remplacée en bloc par chaque commande : un watch
// superficiel suffit et évite de parcourir la trace à chaque frappe.
watch(
  () => auditStore.working,
  () => {
    renderBaseTrace(false)
    // Les segments d'édition lisent leur géométrie dans la trace de travail :
    // toute mutation de celle-ci les reconstruit.
    renderEdits()
    renderManualHandles()
    renderAnalysis()
    renderLabels()
  },
)

// Mode alternative : le fond devient la trace principale (instantané) et les
// segments d'édition passent en bleu ciel — les trois couches sont refaites.
watch(
  () => [auditStore.alternativeMode, auditStore.mainWorking],
  () => {
    renderBaseTrace(false)
    renderEdits()
    renderExtremityPins()
  },
)

watch(
  () => auditStore.findings,
  () => {
    renderAnalysis()
    renderLabels()
  },
)

// Éditions et segment sélectionné : les traits et les pins d'extrémité
// dépendent de la présence d'un déport du départ ou de l'arrivée.
watch(
  () => auditStore.edits,
  () => {
    renderEdits()
    renderExtremityPins()
    // Les sommets d'un tracé manuel changent avec l'édition.
    renderManualHandles()
  },
)

watch(
  () => auditStore.selectedEditSegment,
  (selection) => {
    renderEdits()
    renderManualHandles()
    // Un segment sélectionné (liste ou carte) est cadré à 80 % de l'espace.
    if (selection) fitEditSegment(selection)
  },
)

// Éditeur de trace : le chemin, ses géométries et ses statuts changent à
// chaque clic ou réponse ORS.
watch(
  () => [
    auditStore.editorMode,
    auditStore.editorNodes,
    auditStore.editorProfiles,
    auditStore.editorCoords,
    auditStore.editorStatus,
  ] as const,
  () => {
    renderEditorDraft()
  },
)

// Curseur en croix pendant une édition et cadrage de l'extrémité à déporter.
watch(
  () => auditStore.editorMode,
  (mode) => {
    // Changement de mode (ou annulation) : les étiquettes de candidats ne
    // valent plus.
    clearAnchorCandidates()
    const instance = map.value
    if (instance) instance.getCanvas().style.cursor = mode ? 'crosshair' : ''
    if (mode) focusEditExtremity(mode)
  },
)

// Le résumé des popups suit le mode debug : un basculement reconstruit les
// features pour les popups déjà publiés.
watch(
  () => appStore.isDebug,
  () => {
    renderAnalysis()
  },
)

// Les ancres de routage arrivent avec le rendu : elles colorent les points
// d'ancre des boucles, donc un nouveau passage est nécessaire.
watch(
  () => auditStore.overlays,
  () => {
    renderAnalysis()
    renderLabels()
  },
)

watch(
  () => auditStore.selectedFindingId,
  () => {
    // Nouvelle anomalie : son premier aperçu de routage pourra recadrer.
    routeFitFor = null
    // La sélection change la couleur et l'épaisseur de la ligne de l'anomalie :
    // les traits sont reconstruits avant le recentrage.
    renderAnalysis()
    renderLabels()
    centerOnSelected()
  },
)

// Aperçu de routage : les quatre couches d'aperçu et le cadrage d'union.
watch(
  () => auditStore.routePreview,
  () => {
    renderRoutePreview()
  },
)

// Curseurs Début/Fin de la vue de routage.
watch(
  () => auditStore.routeRange,
  () => {
    renderRouteSliders()
  },
)

// Plage de suppression publiée : les poignées apparaissent immédiatement, sans
// attendre l'aperçu (elles disparaissent avec la plage).
watch(
  () => auditStore.deleteRange,
  range => {
    whenMapReady(() => {
      if (!range) clearDeleteHandles()
      else ensureDeleteHandles(range)
    })
  },
)

// Aperçu de suppression : les couches de suppression, les points restylés et,
// en RP, les étiquettes des points conservés.
watch(
  () => auditStore.deletePreview,
  () => {
    renderDeletePreview()
    publishAnomalyPoints()
    renderLabels()
  },
)

// ─── Montage ──────────────────────────────────────────────────────────

onMounted(async () => {
  window.addEventListener('keydown', onEditorKeyDown)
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
})

onUnmounted(() => {
  window.removeEventListener('keydown', onEditorKeyDown)
  resizeObserver?.disconnect()
  resizeObserver = null
  destroyMap()
})

// Cycle de vie de la clé (IHM §3.7) : la carte est créée dès qu'une clé est
// disponible, détruite si la clé est vidée. La vue courante n'est pas
// mémorisée/restaurée (le cas ne se présente qu'en saisie manuelle).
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
      replayCurrentState()
    }
  },
)

const placeholderVisible = computed(() => !hasMapboxKey.value)

// Style et relief de la carte : le widget écrit les réglages de la vue, la
// carte les suit. Les deux observateurs ne se déclenchent que sur un vrai
// changement de valeur (le rechargement des réglages remplace la liste, pas les
// valeurs).
watch(
  () => settingsStore.getParamDef('Carte.Style.audit.style')?.value,
  () => whenMapReady(() => applyBaseStyle()),
)

watch(
  () => settingsStore.getParamDef('Carte.Style.audit.mode3D')?.value,
  value => {
    whenMapReady(() => {
      if (map.value) applyMapRelief(map.value, value === true)
    })
  },
)
</script>

<template>
  <div class="audit-map-wrapper">
    <div ref="mapContainer" class="audit-map-canvas" />

    <MapStyleWidget v-if="!placeholderVisible" view="audit" />

    <v-empty-state
      v-if="placeholderVisible"
      class="audit-map-placeholder"
      icon="mdi-map-outline"
      title="Clé Mapbox requise"
      text="Renseignez la clé dans les paramètres (Systeme.Key.mapBox) pour afficher la carte."
    />
  </div>
</template>

<style scoped>
.audit-map-wrapper {
  position: relative;
  width: 100%;
  height: 100%;
}

.audit-map-canvas {
  width: 100%;
  height: 100%;
}

.audit-map-placeholder {
  position: absolute;
  inset: 0;
  background: #dfe3e8;
}
</style>
