<template>
  <!-- Tant que la vue n'est pas prête (éditionViewReady), la carte est masquée
       (opacity 0 + pointer-events none) : les tuiles se chargent en arrière-plan
       et la vue est révélée d'un coup, sans apparition progressive. -->
  <div
    ref="mapContainer"
    class="edition-map-container"
    :class="{ 'map-loading': !editionStore.editionViewReady }"
  ></div>
</template>

<script setup lang="ts">
/**
 * Carte Mapbox GL dédiée à la vue d'édition caméra.
 *
 * Contrairement à `Accueil/Map.vue` (carte de navigation avec clustering),
 * ce composant instancie une carte autonome orientée « rendu cinematic » :
 *   - style satellite (`mapbox://styles/mapbox/standard-satellite`)
 *   - activation du terrain/élévation (source raster-dem `mapbox-terrain-rgb`)
 *   - tracé de la trace sélectionnée (LineString)
 *   - curseur jaune (cercle GL, couche CircleLayer synchronisée avec le terrain)
 *
 * Le curseur est un **cercle rendu en WebGL** (CircleLayer) et non un Marker DOM.
 * Cela garantit qu'il est parfaitement synchronisé avec le terrain et la trace
 * pendant les transitions de caméra rapides (lacets, virages serrés).
 * Un Marker DOM 2D peut flotter au-dessus de la trace pendant les mouvements
 * de caméra car sa projection et le rendu du terrain WebGL sont désynchronisés.
 *
 * Après chargement de la trace, ce composant génère un jeu de keyframes
 * (`generateKeyframes`) et le pousse dans `editionStore`. Il assure ensuite
 * le rendu frame-by-frame piloté par l'état de lecture du store :
 *   - en lecture : une boucle `requestAnimationFrame` déclenche `tick()`
 *     puis applique l'état interpolé (caméra via `jumpTo`, curseur via
 *     mise à jour de la source GeoJSON) ;
 *   - en pause : l'état interpolé est appliqué uniquement sur changement
 *     du temps courant (l'utilisateur garde la main sur la carte).
 *
 * Conventions reprises de Accueil/Map.vue :
 * - <script setup lang="ts">, imports relatifs
 * - Token Mapbox depuis settingsStore (Systeme.Key.mapBox)
 * - Données depuis les stores (pas de fetch direct)
 * - ResizeObserver pour resynchroniser le canvas au redimensionnement
 */
import { ref, computed, watch, onMounted, onUnmounted } from 'vue'
import { useEditionMap } from '../../composables/useEditionMap'
import mapboxgl from 'mapbox-gl'
import 'mapbox-gl/dist/mapbox-gl.css'
import { useSettingsStore } from '../../stores/settings'
import { useTracesStore } from '../../stores/traces'
import { useEditionStore } from '../../stores/edition'
import { useKeyframesStore } from '../../stores/keyframes'
import { usePausesStore } from '../../stores/pauses'
import { useLabelsStore } from '../../stores/labels'
import {
  generateKeyframes,
  KEYFRAME_STEP_M,
  VIEWPORTS_BY_ASPECT,
  type KeyframeSet,
  type ViewportAspect,
} from '../../algorithms/keyframeGenerator'
import {
  parseLabelGeometry,
  labelMarkerOffset,
  labelRenderedSize,
} from '../../algorithms/labelGeometry'
import type { TraceLabel } from '../../algorithms/labels'
import { hexToRgbaString } from '../../utils/materialColors'

// --- Stores ---

const settingsStore = useSettingsStore()
const tracesStore = useTracesStore()
const editionStore = useEditionStore()
const keyframesStore = useKeyframesStore()
const pausesStore = usePausesStore()
const labelsStore = useLabelsStore()

// Instance Mapbox partagée avec les widgets d'édition (CameraEditor).
const { map: mapRef } = useEditionMap()

/** Demande le détachement confirmé d'un segment hérité (géré par EditionCamera). */
const emit = defineEmits<{
  (e: 'request-inherited-unlock', fromDistanceM: number): void
}>()

// --- Références ---

const mapContainer = ref<HTMLDivElement | null>(null)
let map: mapboxgl.Map | null = null
/** Observer du redimensionnement du conteneur. */
let resizeObserver: ResizeObserver | null = null
/** Position courante du curseur [lng, lat], pour mise à jour source GeoJSON. */
let markerCoords: [number, number] = [0, 0]

// Géométrie et points riches de la trace chargée, mémorisés pour permettre
// la régénération des keyframes quand l'algorithme ou le gap min change.
let loadedFeature: GeoJSON.Feature | null = null
let loadedTracePoints: Awaited<ReturnType<typeof tracesStore.getTracePoints>> | null = null

// --- Échantillonnage du terrain (DEM Mapbox) pour l'occlusion par le relief ---

/**
 * Cache des altitudes terrain interrogées via `queryTerrainElevation` (avant
 * que la grille fine soit construite). Les lignes de visée de l'algorithme se
 * chevauchent fortement : le cache évite de re-interroger Mapbox pour des
 * points déjà demandés. Clé arrondie à ~11 m.
 */
const terrainElevCache = new Map<string, number | null>()

/**
 * Grille d'altitude terrain **fine** (~100 m) couvrant l'emprise de la trace.
 * La carte est à zoom ~10 (fitBounds) au moment de la génération :
 * `queryTerrainElevation` y renvoie un terrain ~60 m/px, trop grossier pour les
 * buttes côtières étroites qui masquent le curseur. On construit donc une
 * grille fine une seule fois en téléchargeant les tuiles `mapbox.terrain-rgb`
 * à zoom 13 (~7 m/px), puis on la restaure — elle persiste en mémoire et est
 * indépendante du zoom courant.
 */
const TERRAIN_GRID_STEP_DEG = 0.001 // ~100 m à ces latitudes
/** Zoom de téléchargement des tuiles terrain-rgb (≈7 m/px, nb de tuiles réduit). */
const TERRAIN_TILE_ZOOM = 13
const terrainGrid = new Map<string, number>()
let terrainGridReady = false

/** Clé de cellule de la grille fine pour un point (lng, lat). */
function gridKey(lng: number, lat: number): string {
  const step = TERRAIN_GRID_STEP_DEG
  return `${Math.round(lng / step)},${Math.round(lat / step)}`
}

/**
 * Renvoie l'altitude du terrain (m, exagération appliquée pour coller au
 * rendu) au point (lng, lat), ou `null` si indisponible. Fourni à
 * `generateKeyframes` comme `terrainSampler`. Utilise la grille fine dès
 * qu'elle est prête, sinon interroge Mapbox directement.
 */
function sampleTerrain(lng: number, lat: number): number | null {
  if (terrainGridReady) return terrainGrid.get(gridKey(lng, lat)) ?? null
  if (!map) return null
  const key = `${lng.toFixed(4)},${lat.toFixed(4)}`
  const cached = terrainElevCache.get(key)
  if (cached != null) return cached
  let value: number | null = null
  try {
    value = map.queryTerrainElevation([lng, lat], { exaggerated: true }) ?? null
  } catch {
    value = null
  }
  if (value != null) terrainElevCache.set(key, value)
  return value
}

/** Latitude (degrés) → radians. */
function toRad(deg: number): number {
  return (deg * Math.PI) / 180
}

/** Web Mercator : index X de la tuile contenant une longitude. */
function lngToTileX(lng: number, z: number): number {
  return Math.floor(((lng + 180) / 360) * Math.pow(2, z))
}

/** Web Mercator : index Y de la tuile contenant une latitude. */
function latToTileY(lat: number, z: number): number {
  const r = toRad(lat)
  return Math.floor(
    ((1 - Math.log(Math.tan(r) + 1 / Math.cos(r)) / Math.PI) / 2) * Math.pow(2, z),
  )
}

/**
 * Construit la grille fine du terrain sur l'emprise de la trace (pad ~2,5 km
 * pour couvrir la ligne de visée, la caméra étant jusqu'à ~2,4 km en arrière du
 * centre).
 *
 * On **télécharge les tuiles `mapbox.terrain-rgb` à zoom 13** (~7 m/px) et on
 * décode l'altitude RGB→m : cela contourne la limite de `queryTerrainElevation`,
 * qui ne lit que les tuiles chargées pour la caméra courante (zoom ~10 = ~60
 * m/px au moment de la génération, trop grossier pour les buttes côtières).
 * Le résultat est stocké dans `terrainGrid` (clé = cellule ~100 m), indépendant
 * du zoom de la carte. `onDone` est appelé une fois la grille complète.
 */
async function buildTerrainGrid(onDone: () => void): Promise<void> {
  if (!map || !loadedFeature) { onDone(); return }
  const coords = (loadedFeature.geometry as GeoJSON.LineString)?.coordinates
  if (!coords || coords.length === 0) { onDone(); return }

  let minLng = 180, maxLng = -180, minLat = 90, maxLat = -90
  for (const c of coords) {
    const [lng, lat] = c as [number, number]
    if (lng < minLng) minLng = lng
    if (lng > maxLng) maxLng = lng
    if (lat < minLat) minLat = lat
    if (lat > maxLat) maxLat = lat
  }
  const pad = 0.025 // ~2,5 km
  minLng -= pad; maxLng += pad; minLat -= pad; maxLat += pad

  const token = mapboxgl.accessToken
  if (!token) {
    console.warn('[EditionMap] pas de token Mapbox pour la grille terrain')
    onDone()
    return
  }

  const z = TERRAIN_TILE_ZOOM
  const x0 = lngToTileX(minLng, z)
  const x1 = lngToTileX(maxLng, z)
  const y0 = latToTileY(maxLat, z)
  const y1 = latToTileY(minLat, z)

  // 1. Télécharger et décoder toutes les tuiles DEM en parallèle.
  const tileImages = new Map<string, ImageData>()
  const requests: Promise<void>[] = []
  for (let x = x0; x <= x1; x++) {
    for (let y = y0; y <= y1; y++) {
      const key = `${z}/${x}/${y}`
      requests.push(
        (async () => {
          try {
            const resp = await fetch(
              `https://api.mapbox.com/v4/mapbox.terrain-rgb/${key}@2x.pngraw?access_token=${token}`,
            )
            if (!resp.ok) return
            const bmp = await createImageBitmap(await resp.blob())
            const canvas = document.createElement('canvas')
            canvas.width = bmp.width
            canvas.height = bmp.height
            const ctx = canvas.getContext('2d', { willReadFrequently: true })
            if (!ctx) { bmp.close(); return }
            ctx.drawImage(bmp, 0, 0)
            bmp.close()
            tileImages.set(key, ctx.getImageData(0, 0, canvas.width, canvas.height))
          } catch {
            // tuile indisponible → simplement ignorée
          }
        })(),
      )
    }
  }
  await Promise.all(requests)
  if (tileImages.size === 0) {
    console.warn('[EditionMap] aucune tuile terrain téléchargée')
    onDone()
    return
  }

  // 2. Échantillonner la grille (~100 m) depuis les tuiles décodées.
  terrainGrid.clear()
  const n = Math.pow(2, z)
  for (let lat = minLat; lat <= maxLat; lat += TERRAIN_GRID_STEP_DEG) {
    for (let lng = minLng; lng <= maxLng; lng += TERRAIN_GRID_STEP_DEG) {
      const x = lngToTileX(lng, z)
      const y = latToTileY(lat, z)
      const img = tileImages.get(`${z}/${x}/${y}`)
      if (!img) continue
      const worldX = ((lng + 180) / 360) * n - x
      const r = toRad(lat)
      const worldY =
        ((1 - Math.log(Math.tan(r) + 1 / Math.cos(r)) / Math.PI) / 2) * n - y
      const px = Math.min(img.width - 1, Math.floor(worldX * img.width))
      const py = Math.min(img.height - 1, Math.floor(worldY * img.height))
      const i = (py * img.width + px) * 4
      const red = img.data[i]
      const green = img.data[i + 1]
      const blue = img.data[i + 2]
      const elev = -10000 + ((red * 256 * 256 + green * 256 + blue) * 0.1)
      if (elev > -5000) terrainGrid.set(gridKey(lng, lat), elev * 1.5)
    }
  }
  if (terrainGrid.size > 0) {
    terrainGridReady = true
  } else {
    console.warn('[EditionMap] grille terrain vide — occlusion par relief désactivée')
  }
  onDone()
}

/** Ratios dont une **génération effectuée pendant la session courante** n'a pas
 * bénéficié du DEM (grille fine indisponible à ce moment). Ils sont régénérés
 * dès que la grille est prête. Un fichier **existant chargé du disque n'y est
 * jamais ajouté** : s'il existe, on ne le régénère pas. */
const aspectsPendingTerrain = new Set<ViewportAspect>()

/** Retourne le ratio « autre » (16:9 ↔ 4:3). */
function otherAspect(aspect: ViewportAspect): ViewportAspect {
  return aspect === '16:9' ? '4:3' : '16:9'
}

/** `true` pendant le téléchargement/décodage de la grille fine (évite de
 * lancer plusieurs constructions concurrentes). */
let terrainGridBuilding = false

/**
 * Distance de raccord (m) entre la principale et l'alternative, lue dans les
 * paramètres de la vue. Défaut 1000 m, bornée comme le schéma.
 */
function alternativeRaccordM(): number {
  const raw = settingsStore.settings.find(
    setting => setting.path === 'Edition.Alternative.raccordM',
  )?.value
  const value = Number(raw ?? 1000)
  if (!Number.isFinite(value)) return 1000
  return Math.min(5000, Math.max(200, Math.round(value)))
}

/**
 * Aligne les keyframes de l'alternative sur ceux de la principale (hors zones
 * de raccord) et recharge le ratio actif si le fichier a changé.
 *
 * La synchronisation lit les fichiers sur disque : le jeu courant est d'abord
 * enregistré pour ne pas perdre une modification en attente. Sans alternative
 * (source principale) ou en cas d'échec, l'appel ne fait rien de visible.
 */
async function syncAlternativeInheritance(): Promise<void> {
  if (editionStore.selectedVariant !== 'alternative') return
  const traceId = editionStore.selectedTraceId
  if (!traceId) return

  // La synchronisation lit les fichiers sur disque : on vide d'abord les
  // sauvegardes en attente (y compris un ancien ratio), puis on enregistre le
  // jeu courant pour ne pas perdre une modification récente.
  await editionStore.flushPendingSave()
  const current = editionStore.keyframeSet
  if (current) {
    try {
      await keyframesStore.saveKeyframes(current, 'alternative')
    } catch (error) {
      console.warn('[EditionMap] Sauvegarde avant héritage échouée :', error)
    }
  }

  try {
    const report = await keyframesStore.syncInheritedKeyframes(
      traceId,
      alternativeRaccordM(),
    )
    const active = report.aspects.find(
      aspect => aspect.aspect === editionStore.viewportAspect,
    )
    if (active?.changed) {
      await ensureAspectKeyframes(editionStore.viewportAspect, { active: true })
    }
  } catch (error) {
    console.warn("[EditionMap] Héritage des keyframes de l'alternative échoué :", error)
  }
}

/**
 * S'assure que la grille fine du terrain est (ou sera) construite, puis régénère
 * les ratios dont la génération de session n'a pas pu en bénéficier.
 *
 * La grille est construite une seule fois (téléchargement des tuiles
 * `terrain-rgb`, indépendant du zoom de la carte) ; les régénérations suivantes
 * (changement d'algorithme / gap / ratio) l'utilisent en mémoire.
 */
function scheduleTerrainRegeneration(): void {
  if (!map || !loadedFeature || editionStore.keyframeAlgorithm !== 'frustum') return
  if (terrainGridReady) {
    void regeneratePendingAspects()
    return
  }
  if (terrainGridBuilding) return // déjà en cours — le callback purgera les attentes
  terrainGridBuilding = true
  void buildTerrainGrid(() => {
    terrainGridBuilding = false
    if (editionStore.keyframeAlgorithm === 'frustum') {
      void regeneratePendingAspects()
    }
  })
}

/** (Re)génère les ratios en attente de la grille fine, puis les purge. */
async function regeneratePendingAspects(): Promise<void> {
  const pending = [...aspectsPendingTerrain]
  aspectsPendingTerrain.clear()
  if (pending.length === 0) return
  for (const aspect of pending) {
    await ensureAspectKeyframes(aspect, {
      active: aspect === editionStore.viewportAspect,
      force: true,
    })
  }
  // La régénération remplace le fichier alternatif : l'héritage doit être
  // réappliqué (les copies de la principale ne survivent pas à une génération).
  await syncAlternativeInheritance()
}

// --- Animation (lecture) ---

/** Identifiant de la boucle requestAnimationFrame, ou null si inactive. */
let rafId: number | null = null
/** Horodatage de la frame précédente (ms), pour calculer le delta. */
let lastFrameTs: number | null = null
/**
 * `true` une fois la carte initialisée et la trace chargée. Garantit que
 * les watchers d'application caméra/marker ne s'exécutent pas avant que
 * la carte et le marker soient prêts.
 */
let editionReady = false

// --- Identifiants de couches / sources ---

const TRACE_SOURCE_ID = 'edition-trace'
const TRACE_LINE_LAYER_ID = 'edition-trace-line'
const MARKER_SOURCE_ID = 'edition-marker'
const MARKER_LAYER_ID = 'edition-marker-dot'
const TERRAIN_SOURCE_ID = 'edition-terrain'

// --- Initialisation ---

/**
 * Crée la carte, configure le style satellite + terrain, puis charge la
 * trace sélectionnée (LineString + marker + cadrage).
 */
async function initializeMap(token: string) {
  if (!mapContainer.value) return

  mapboxgl.accessToken = token || ''

  map = new mapboxgl.Map({
    container: mapContainer.value,
    style: 'mapbox://styles/mapbox/standard-satellite',
    zoom: 5,
    center: [2.0, 43.7], // [lon, lat] — France, recentré sur la trace ensuite
    pitch: 60, // pitch par défaut de la spec (§7)
    attributionControl: false, // ajouté manuellement plus bas (position top-left)
  })
  // Copyright Mapbox repositionné en haut à gauche (au lieu du bas droit).
  map.addControl(new mapboxgl.AttributionControl({ compact: true }), 'top-left')
  // Les flèches clavier sont réservées à la navigation entre RdV (vue) :
  // on désactive le pan clavier natif de Mapbox pour éviter le conflit.
  map.keyboard.disable()
  // Partager l'instance pour les widgets d'édition (CameraEditor).
  mapRef.value = map

  // Mode validation : un clic sur la carte (ou la touche Entrée dans
  // EditionCamera) signale un « problème » sur le segment courant (il reste
  // déverrouillé). Inactif hors validation. Sur un segment hérité, le clic
  // demande une confirmation de détachement au lieu de le déverrouiller.
  map.on('click', () => {
    if (!editionStore.validationMode) return
    const from = editionStore.currentSegmentFromDistance
    if (from !== null && editionStore.isSegmentInherited(from)) {
      emit('request-inherited-unlock', from)
      return
    }
    editionStore.markValidationClick()
  })

  map.on('load', async () => {
    if (!map) return

    // 1. Activer le terrain/élévation (source raster-dem Mapbox).
    //    exaggeration 1.5 pour souligner le relief (cohérent avec une
    //    visualisation « cinematic » de la trace).
    if (!map.getSource(TERRAIN_SOURCE_ID)) {
      map.addSource(TERRAIN_SOURCE_ID, {
        type: 'raster-dem',
        url: 'mapbox://mapbox.terrain-rgb',
        tileSize: 512,
        maxzoom: 14,
      })
    }
    map.setTerrain({ source: TERRAIN_SOURCE_ID, exaggeration: 1.5 })

    // 2. Source + couche de la trace (LineString blanche épaisse pour
    //    rester lisible sur fond satellite).
    if (!map.getSource(TRACE_SOURCE_ID)) {
      map.addSource(TRACE_SOURCE_ID, {
        type: 'geojson',
        data: { type: 'FeatureCollection', features: [] },
      })
    }
      if (!map.getLayer(TRACE_LINE_LAYER_ID)) {
      map.addLayer({
        id: TRACE_LINE_LAYER_ID,
        type: 'line',
        source: TRACE_SOURCE_ID,
        layout: {
          'line-cap': 'round',
          'line-join': 'round',
        },
        paint: {
          // Couleur et épaisseur de la trace pilotées par les paramètres
          // Edition.Couleurs.trace / Edition.Couleurs.epaisseurTrace.
          'line-color': hexToRgbaString(editionStore.traceColor) || '#FF0000',
          'line-width': editionStore.traceWidth,
          'line-opacity': 0.9,
        },
      })
    }

    // 2bis. Curseur (cercle jaune bordé de blanc, rendu WebGL).
    // Rendu via CircleLayer au lieu d'un Marker DOM pour rester synchronisé
    // avec le terrain et la trace pendant les transitions rapides de caméra.
    if (!map.getSource(MARKER_SOURCE_ID)) {
      map.addSource(MARKER_SOURCE_ID, {
        type: 'geojson',
        data: {
          type: 'Feature',
          geometry: { type: 'Point', coordinates: [0, 0] },
          properties: {},
        },
      })
    }
    if (!map.getLayer(MARKER_LAYER_ID)) {
      map.addLayer({
        id: MARKER_LAYER_ID,
        type: 'circle',
        source: MARKER_SOURCE_ID,
        paint: {
          'circle-radius': 9,
          // Couleur du curseur d'avancement pilotée par Edition.Couleurs.curseur.
          'circle-color': hexToRgbaString(editionStore.cursorColor) || '#FFD600',
          'circle-stroke-width': 2,
          'circle-stroke-color': '#FFFFFF',
          'circle-opacity': 1,
        },
      })
    }

    // 3. Charger la géométrie de la trace sélectionnée, positionner la caméra
    //    au départ (km 0), puis révéler la vue quand toutes les tuiles visibles
    //    sont chargées (pas d'apparition progressive).
    await loadSelectedTrace()
    scheduleReveal()
  })
}

/**
 * Charge la géométrie de la trace sélectionnée depuis le store, l'affiche
 * dans la couche LineString et **positionne directement la caméra au départ
 * (km 0)** — pas de vue globale intermédiaire (le zoom bas initial et le
 * `fitBounds` d'emprise ont été supprimés).
 *
 * Tente de charger les keyframes persistés sur disque ; si absents ou
 * invalides, les génère puis les sauvegarde pour les entrées futures
 * (spec §3.1 : déclenchement Phase 1).
 */
async function loadSelectedTrace() {
  const traceId = editionStore.selectedTraceId
  if (!map || !traceId) return

  // Une édition de pauses en attente concerne la source précédente : l'écrire
  // avant de charger l'autre source, puis repartir d'un état vide.
  await pausesStore.flushPendingSave()
  pausesStore.clearPauseSet()
  await labelsStore.flushPendingSave()
  labelsStore.clearLabelSet()

  // Réinitialiser l'état terrain : la grille fine est propre à chaque trace.
  terrainGrid.clear()
  terrainGridReady = false
  terrainGridBuilding = false
  aspectsPendingTerrain.clear()

  let feature: GeoJSON.Feature
  try {
    feature = await tracesStore.getTraceGeometry(
      traceId,
      editionStore.selectedVariant,
    )
  } catch (error) {
    console.error(`Géométrie introuvable pour la trace ${traceId} :`, error)
    return
  }
  if (!map) return // démontage pendant l'attente asynchrone
  loadedFeature = feature

  const source = map.getSource(TRACE_SOURCE_ID) as mapboxgl.GeoJSONSource | undefined
  if (source) {
    source.setData({ type: 'FeatureCollection', features: [feature] })
  }

  // Charger les points riches du backend (altitude + distance 3D).
  // Fait avant la génération des keyframes pour que l'altitude soit
  // disponible dans les TraceurPoint.
  loadedTracePoints = null
  try {
    loadedTracePoints = await tracesStore.getTracePoints(
      traceId,
      editionStore.selectedVariant,
    )
  } catch (e) {
    console.warn(`[EditionMap] Chargement des points riches échoué :`, e)
  }

  // Pauses caméra de la source (indépendantes du ratio) : fichier absent →
  // jeu vide, l'édition peut commencer.
  const pauseSet = await pausesStore.loadPauses(
    traceId,
    editionStore.selectedVariant,
  )
  pausesStore.setPauseSet(
    pauseSet ?? { trace_id: traceId, pauses: [] },
    editionStore.selectedVariant,
  )

  // Étiquettes de la source (indépendantes du ratio) : fichier absent → jeu
  // vide, l'édition peut commencer. Le catalogue des SVG est chargé une fois.
  const labelSet = await labelsStore.loadLabels(
    traceId,
    editionStore.selectedVariant,
  )
  labelsStore.setLabelSet(
    labelSet ?? { trace_id: traceId, labels: [] },
    editionStore.selectedVariant,
  )
  void labelsStore.loadCatalog()

  // Charger les keyframes persistés du ratio actif ; sinon générer + sauvegarder.
  // L'autre ratio est garanti en arrière-plan (les deux fichiers existent).
  const activeAspect = editionStore.viewportAspect
  const kf = await ensureAspectKeyframes(activeAspect, { active: true })
  if (!kf) return
  if (editionStore.selectedVariant === 'alternative') {
    // L'héritage a besoin des deux ratios sur disque : on attend le second,
    // puis on aligne l'alternative sur la principale.
    await ensureAspectKeyframes(otherAspect(activeAspect), { active: false })
    await syncAlternativeInheritance()
  } else {
    void ensureAspectKeyframes(otherAspect(activeAspect), { active: false })
  }

  // Curseur jaune (cercle GL). Position initiale au premier keyframe.
  // Le jeu est relu dans le store : l'héritage a pu le remplacer.
  const activeSet = editionStore.keyframeSet
  if (activeSet && activeSet.keyframes.length > 0) {
    const start = activeSet.keyframes[0].traceur
    markerCoords = [start.lng, start.lat]
    updateMarkerSource()
    editionReady = true
    applyInterpolatedState()
    syncLabelMarkers()
  }

  // L'occlusion par le relief (frustum) dépend du DEM Mapbox : régénérer les
  // ratios dont la génération n'a pas encore bénéficié du terrain.
  scheduleTerrainRegeneration()
}

/**
 * Génère les keyframes pour un ratio d'écran donné, les sauvegarde sur disque
 * (best-effort) — **sans toucher au store** (le jeu n'est poussé dans
 * `editionStore` que par `ensureAspectKeyframes`, uniquement pour le ratio
 * actif).
 *
 * Réutilise la géométrie et les points riches déjà chargés par
 * `loadSelectedTrace` (`loadedFeature` / `loadedTracePoints`).
 *
 * @returns Le jeu généré, ou `null` en cas d'échec.
 */
async function generateKeyframesFor(aspect: ViewportAspect): Promise<KeyframeSet | null> {
  const traceId = editionStore.selectedTraceId
  if (!map || !traceId || !loadedFeature) return null

  // Ne fournir le sampler terrain que si la grille fine est prête : sinon
  // l'algorithme retombe sur les points de trace, et `scheduleTerrainRegeneration`
  // régénèrera ce ratio avec la grille dès qu'elle sera construite.
  const sampler = terrainGridReady ? sampleTerrain : null

  const generated = generateKeyframes(
    traceId,
    loadedFeature,
    KEYFRAME_STEP_M,
    loadedTracePoints ?? null,
    editionStore.keyframeAlgorithm,
    editionStore.minKeyframeGapM,
    sampler,
    VIEWPORTS_BY_ASPECT[aspect],
    editionStore.defaultZoom,
    editionStore.defaultPitch,
  )
  if (!generated) {
    console.error(`[EditionMap] Impossible de générer les keyframes pour ${traceId} (${aspect})`)
    return null
  }

  // Généré sans le relief : le ratio sera régénéré quand la grille sera prête.
  if (!terrainGridReady && editionStore.keyframeAlgorithm === 'frustum') {
    aspectsPendingTerrain.add(aspect)
  }

  // Sauvegarder pour les entrées futures (best-effort, ne bloque pas).
  try {
    await keyframesStore.saveKeyframes(
      generated,
      editionStore.selectedVariant,
    )
  } catch (e) {
    console.warn(`[EditionMap] Sauvegarde des keyframes échouée :`, e)
  }

  return generated
}

/**
 * Garantit l'existence d'un jeu de keyframes pour un ratio : charge le fichier
 * persisté si présent, sinon le génère et le sauvegarde. Ne pousse le jeu dans
 * `editionStore` que pour le **ratio actif** (`active`).
 *
 * @param force - Vrai pour régénérer même si un fichier persisté existe
 *                (changement d'algorithme / gap, ou rattrapage du relief).
 */
async function ensureAspectKeyframes(
  aspect: ViewportAspect,
  opts: { active: boolean; force?: boolean },
): Promise<KeyframeSet | null> {
  const traceId = editionStore.selectedTraceId
  if (!map || !traceId || !loadedFeature) return null

  if (!opts.force) {
    const existing = await keyframesStore.loadKeyframes(
      traceId,
      aspect,
      editionStore.selectedVariant,
    )
    if (existing) {
      // Fichier existant : on l'utilise tel quel, on ne le régénère jamais.
      // (Seule une génération effectuée pendant la session sans le relief est
      // rattrapée via `aspectsPendingTerrain`.)
      if (opts.active) {
        editionStore.setKeyframeSet(existing, loadedFeature, loadedTracePoints ?? null)
      }
      return existing
    }
  }

  const generated = await generateKeyframesFor(aspect)
  if (generated && opts.active) {
    editionStore.setKeyframeSet(generated, loadedFeature, loadedTracePoints ?? null)
  }
  return generated
}

/**
 * Régénère les keyframes quand l'algorithme ou la distance minimale change
 * (sélecteur « Algorithme » / « Gap min » de la toolbar) — **pour les deux
 * ratios** : les fichiers persistés sont désormais périmés.
 */
watch(
  [() => editionStore.keyframeAlgorithm, () => editionStore.minKeyframeGapM],
  async () => {
    if (!editionReady || !loadedFeature) return
    const active = editionStore.viewportAspect
    await ensureAspectKeyframes(active, { active: true, force: true })
    await ensureAspectKeyframes(otherAspect(active), { active: false, force: true })
    // Une régénération efface les copies héritées : les réappliquer.
    await syncAlternativeInheritance()
    // Si la grille fine n'est pas (encore) prête, ces régénérations auront eu
    // lieu sans le relief : les rattraper quand elle le sera.
    scheduleTerrainRegeneration()
  },
)

/**
 * Change de fichier keyframes quand le ratio d'écran est modifié dans la
 * toolbar : charge le jeu du ratio sélectionné (s'il existe), sinon le génère,
 * et garantit l'existence de l'autre ratio en arrière-plan.
 */
watch(
  () => editionStore.viewportAspect,
  async (aspect, previous) => {
    if (!editionReady || !loadedFeature || aspect === previous) return
    await ensureAspectKeyframes(aspect, { active: true })
    await ensureAspectKeyframes(otherAspect(aspect), { active: false })
    // Le ratio qui vient d'être chargé/généré reçoit son héritage.
    await syncAlternativeInheritance()
    scheduleTerrainRegeneration()
  },
)

/**
 * Bascule de source décidée depuis la toolbar (principale ↔ alternative) :
 * recharge la géométrie, les points et les keyframes de la nouvelle source,
 * remet la vue en écran vierge, puis la révèle une fois la carte au départ.
 * La géométrie du store est déjà invalidée par la publication ; les keyframes
 * de chaque source vivent dans leurs fichiers respectifs.
 */
let variantLoadId = 0

watch(
  () => editionStore.selectedVariant,
  async () => {
    if (!editionReady || !map) return
    const loadId = ++variantLoadId
    editionReady = false
    editionStore.editionViewReady = false
    stopAnimation()
    cancelSeekAnimation()
    await loadSelectedTrace()
    // Une bascule intervient pendant le chargement : sa propre passe révèlera.
    if (loadId !== variantLoadId) return
    scheduleReveal()
  },
)

/**
 * Couleur de la trace (LineString) : appliquée en direct sur la couche Mapbox
 * quand le paramètre Edition.Couleurs.trace change.
 */
watch(
  () => editionStore.traceColor,
  color => {
    const rgba = hexToRgbaString(color)
    if (rgba) map?.setPaintProperty(TRACE_LINE_LAYER_ID, 'line-color', rgba)
  },
)

/**
 * Épaisseur de la trace (LineString) : appliquée en direct sur la couche
 * Mapbox quand le paramètre Edition.Couleurs.epaisseurTrace change.
 */
watch(
  () => editionStore.traceWidth,
  width => {
    map?.setPaintProperty(TRACE_LINE_LAYER_ID, 'line-width', width)
  },
)

/**
 * Couleur du curseur d'avancement (marqueur carte) : appliquée en direct sur la
 * couche CircleLayer quand le paramètre Edition.Couleurs.curseur change.
 */
watch(
  () => editionStore.cursorColor,
  color => {
    const rgba = hexToRgbaString(color)
    if (rgba) map?.setPaintProperty(MARKER_LAYER_ID, 'circle-color', rgba)
  },
)

// --- Application de l'état interpolé (caméra + marker) ---

/**
 * Applique l'état caméra/curseur interpolé à l'instant courant du store.
 *
 * En lecture, appelée à chaque frame par la boucle rAF ; en pause, appelée
 * par le watcher sur `currentTimeMs`. On utilise `jumpTo` (instantané) pour
 * la caméra et mise à jour de la source GeoJSON pour le curseur.
 */
function applyInterpolatedState() {
  if (!map || !editionReady) return
  const cam = editionStore.interpolatedCam
  const tr = editionStore.interpolatedTraceur
  if (cam) {
    map.jumpTo({
      center: [cam.lng, cam.lat],
      zoom: cam.zoom,
      bearing: cam.bearing,
      pitch: cam.pitch,
    })
  }
  if (tr) {
    markerCoords = [tr.lng, tr.lat]
    updateMarkerSource()
  }
}

/** Met à jour la position du curseur via la source GeoJSON. */
function updateMarkerSource() {
  if (!map) return
  const source = map.getSource(MARKER_SOURCE_ID) as mapboxgl.GeoJSONSource | undefined
  if (source) {
    source.setData({
      type: 'Feature',
      geometry: { type: 'Point', coordinates: markerCoords },
      properties: {},
    })
  }
}

// --- Étiquettes SVG : marqueurs DOM ancrés à la pointe ---

/** Un marqueur d'étiquette et son élément (registre par identifiant). */
interface LabelMarkerEntry {
  marker: mapboxgl.Marker
  el: HTMLDivElement
  renderedKey: string
  labelId: string
}

/** Marqueurs d'étiquettes visibles, par identifiant. */
const labelMarkers = new Map<string, LabelMarkerEntry>()

/** Étiquette en cours de glisser (maintenue visible pendant le geste). */
const draggingLabelId = ref<string | null>(null)

/** Clé de rendu d'une étiquette (SVG / taille / pointe) — hors position. */
function labelMarkerKey(label: TraceLabel): string {
  return [label.folder, label.base, label.orientation, label.zoom_pct].join('|')
}

/**
 * Injecte le SVG dans l'élément du marqueur, le redimensionne vectoriellement
 * (`width`/`height`, `viewBox` inchangé) et recalcule l'offset de la pointe.
 */
function applyLabelElement(
  entry: LabelMarkerEntry,
  label: TraceLabel,
  svg: string,
): void {
  entry.el.innerHTML = svg
  const svgEl = entry.el.querySelector('svg')
  const geometry = parseLabelGeometry(svg, label.orientation)
  if (svgEl && geometry) {
    const size = labelRenderedSize(geometry, label.zoom_pct)
    svgEl.setAttribute('width', String(size.width))
    svgEl.setAttribute('height', String(size.height))
    svgEl.style.overflow = 'visible'
    svgEl.style.display = 'block'
    entry.marker.setOffset(labelMarkerOffset(geometry, label.zoom_pct))
  }
  entry.renderedKey = labelMarkerKey(label)
}

/** Crée un marqueur d'étiquette (clic = sélection ; glisser = déplacement 2D). */
function createLabelMarker(
  label: TraceLabel,
  svg: string,
  position: { lng: number; lat: number },
): LabelMarkerEntry {
  const el = document.createElement('div')
  el.className = 'edition-label-marker'
  el.style.lineHeight = '0'
  el.style.pointerEvents = 'none'

  const marker = new mapboxgl.Marker({ element: el, anchor: 'bottom', offset: [0, 0] })
    .setLngLat([position.lng, position.lat])
    .addTo(map!)

  const entry: LabelMarkerEntry = {
    marker,
    el,
    renderedKey: '',
    labelId: label.id,
  }
  applyLabelElement(entry, label, svg)

  el.addEventListener('click', event => {
    event.stopPropagation()
    if (!editionStore.labelMode) return
    if (editionStore.isPlaying) editionStore.pause()
    editionStore.seekToDistance(label.distance_from_start_m)
  })

  // Glisser : la carte passe en vue 2D (dessus) pour positionner la pointe.
  marker.on('dragstart', () => {
    draggingLabelId.value = label.id
    map?.jumpTo({ pitch: 0, bearing: 0 })
  })
  marker.on('drag', () => {
    // Seule la coordonnée géographique suit le geste : la distance (position
    // sur la timeline) et la fenêtre pré/post ne bougent pas.
    const { lng, lat } = marker.getLngLat()
    labelsStore.setLabelCoordinates(label.id, lng, lat)
  })
  marker.on('dragend', () => {
    draggingLabelId.value = null
    // La pointe reste à la coordonnée déposée (éventuellement hors de la trace).
    applyInterpolatedState()
    syncLabelMarkers()
  })

  return entry
}

/**
 * Étiquettes à rendre : celles dont la fenêtre pré/post contient la distance
 * courante, **en édition comme en lecture**. Pendant un glisser, l'étiquette
 * déplacée reste affichée même si elle sort de sa fenêtre (le geste ne doit
 * pas être interrompu) ; la pointe conserve la coordonnée déposée.
 */
const shownLabels = computed<TraceLabel[]>(() => {
  const visible = editionStore.visibleLabels
  const draggedId = draggingLabelId.value
  if (!draggedId || visible.some(label => label.id === draggedId)) return visible
  const dragged = editionStore.activeLabels.find(label => label.id === draggedId)
  return dragged ? [...visible, dragged] : visible
})

/**
 * Synchronise les marqueurs avec les étiquettes à rendre, en édition comme en
 * lecture.
 *
 * Diff par identifiant : création, mise à jour (SVG, taille, offset) et
 * suppression. Les SVG inconnus sont demandés au store, dont le cache
 * déclenche une nouvelle synchronisation.
 */
function syncLabelMarkers(): void {
  if (!map || !editionReady) return

  const shown = shownLabels.value
  const wanted = new Set(shown.map(label => label.id))

  for (const [id, entry] of labelMarkers) {
    if (!wanted.has(id)) {
      entry.marker.remove()
      labelMarkers.delete(id)
    }
  }

  for (const label of shown) {
    // Coordonnée géographique propre (hors trace) ou position sur le parcours.
    const position =
      label.lng != null && label.lat != null
        ? { lng: label.lng, lat: label.lat }
        : editionStore.positionAtDistance(label.distance_from_start_m)
    if (!position) continue
    const svg = labelsStore.cachedSvg(label.folder, label.base, label.orientation)
    if (!svg) {
      void labelsStore.loadEtiquetteSvg(label.folder, label.base, label.orientation)
      continue
    }

    let entry = labelMarkers.get(label.id)
    if (!entry) {
      entry = createLabelMarker(label, svg, position)
      labelMarkers.set(label.id, entry)
    } else {
      if (entry.renderedKey !== labelMarkerKey(label)) {
        applyLabelElement(entry, label, svg)
      }
      if (draggingLabelId.value !== label.id) {
        entry.marker.setLngLat([position.lng, position.lat])
      }
    }
    entry.el.style.pointerEvents = editionStore.labelMode ? 'auto' : 'none'
    entry.el.style.cursor = editionStore.labelMode ? 'grab' : 'default'
    // Les étiquettes automatiques découlent du paramétrage : non déplaçables.
    entry.marker.setDraggable(editionStore.labelMode && !label.auto)
  }
}

/** Signature des étiquettes rendues : déclenche les mises à jour de marqueurs. */
const visibleLabelSignature = computed(() =>
  shownLabels.value
    .map(
      label =>
        `${label.id}|${labelMarkerKey(label)}|${Math.round(label.distance_from_start_m)}`,
    )
    .join(';'),
)

watch(visibleLabelSignature, () => syncLabelMarkers())
watch(() => editionStore.labelMode, () => syncLabelMarkers())
watch(() => labelsStore.svgCache, () => syncLabelMarkers())

// --- Seek animé (déplacement caméra vers le curseur) ---

/**
 * Easing entrée-sortie cubique : départ et arrivée en douceur, pour un
 * déplacement « fly » agréable plutôt qu'un saut brutal.
 */
function easeInOutCubic(t: number): number {
  return t < 0.5 ? 4 * t * t * t : 1 - Math.pow(-2 * t + 2, 3) / 2
}

/**
 * `true` quand l'animation de seek pose elle-même `currentTimeMs` : le watcher
 * de `currentTimeMs` doit alors consommer le signal sans relancer d'animation.
 */
let suppressSeekWatch = false
/** Identifiant rAF de l'animation de seek en cours (ou null). */
let seekRafId: number | null = null

/** Annule l'animation de seek en cours, le cas échéant. */
function cancelSeekAnimation() {
  if (seekRafId !== null) {
    cancelAnimationFrame(seekRafId)
    seekRafId = null
  }
  suppressSeekWatch = false
}

/**
 * Anime le déplacement du curseur d'avancement (caméra + marqueur + timeline)
 * de `fromMs` vers `toMs` sur la durée paramétrable `Edition.Camera.dureeFlyTo`
 * (`flyToDurationMs`). Pose `currentTimeMs` à chaque frame avec un easing
 * cubique : l'état interpolé (caméra, marqueur) est appliqué frame par frame,
 * au lieu d'un `jumpTo` instantané.
 */
function startSeekAnimation(fromMs: number, toMs: number) {
  cancelSeekAnimation()
  const duration = Math.max(1, editionStore.flyToDurationMs)
  if (fromMs === toMs || duration <= 1) {
    applyInterpolatedState()
    return
  }
  const start = performance.now()
  const step = (now: number) => {
    const t = Math.min(1, (now - start) / duration)
    const eased = easeInOutCubic(t)
    const target = fromMs + (toMs - fromMs) * eased
    suppressSeekWatch = true
    if (editionStore.currentTimeMs !== target) {
      editionStore.currentTimeMs = target
    }
    applyInterpolatedState()
    if (t >= 1) {
      seekRafId = null
      return
    }
    seekRafId = requestAnimationFrame(step)
  }
  seekRafId = requestAnimationFrame(step)
}

// --- Révélation de la vue (écran vierge → affichage) ---

/** Délai maximal (ms) avant de révéler la vue, même si `idle` ne survient pas. */
const REVEAL_MAX_WAIT_MS = 10_000

/** `true` si la révélation attend un événement `idle` de la carte. */
let revealPending = false
/** Timer de sécurité forçant la révélation au bout de `REVEAL_MAX_WAIT_MS`. */
let revealFallbackTimer: ReturnType<typeof setTimeout> | null = null

/**
 * Révèle la vue d'édition (carte + composants) dès que **toutes les tuiles
 * visibles** sont chargées : on attend le premier événement `idle` de Mapbox
 * (aucune tuile en attente) après avoir positionné la caméra au point de
 * départ. Un timer de sécurité garantit de ne jamais laisser l'écran vierge.
 */
function scheduleReveal() {
  if (revealPending || !map) return
  revealPending = true

  const onIdle = () => {
    if (revealFallbackTimer) {
      clearTimeout(revealFallbackTimer)
      revealFallbackTimer = null
    }
    map?.off('idle', onIdle)
    revealPending = false
    revealView()
  }

  map.on('idle', onIdle)
  revealFallbackTimer = setTimeout(onIdle, REVEAL_MAX_WAIT_MS)
}

/**
 * Force Mapbox à **recalculer l'altitude de la caméra** par rapport au relief
 * chargé. Le setter `center` de Mapbox v3 ne recalcule que si le centre
 * **change** : re-positionner au même point est un no-op. On fait donc un
 * premier saut vers un point légèrement décalé (sub-centimétrique, invisible),
 * puis le saut vers le vrai centre — `_updateCameraOnTerrain` recalcule alors
 * l'altitude avec le DEM désormais chargé, et le curseur est correctement
 * centré au lieu d'apparaître décalé vers le bas.
 */
function repositionCameraForTerrain() {
  if (!map || !editionReady) return
  const cam = editionStore.interpolatedCam
  if (!cam) return
  const opts = { zoom: cam.zoom, bearing: cam.bearing, pitch: cam.pitch } as const
  map.jumpTo({ center: [cam.lng + 1e-7, cam.lat], ...opts })
  map.jumpTo({ center: [cam.lng, cam.lat], ...opts })
}

/**
 * Révèle la vue : positionne la caméra au km 0, **force le recalcul de
 * l'altitude caméra** avec le relief désormais chargé (le curseur serait sinon
 * décalé vers le bas), puis affiche la vue.
 */
function revealView() {
  applyInterpolatedState()
  repositionCameraForTerrain()
  editionStore.editionViewReady = true
}

// --- Boucle d'animation (lecture) ---

/** Callback d'une frame : calcule le delta, déclenche `tick`, applique l'état. */
function onAnimationFrame(ts: number) {
  if (!editionStore.isPlaying) {
    stopAnimation()
    return
  }
  const delta = lastFrameTs === null ? 0 : ts - lastFrameTs
  lastFrameTs = ts

  editionStore.tick(delta)
  applyInterpolatedState()

  if (editionStore.isPlaying) {
    rafId = requestAnimationFrame(onAnimationFrame)
  } else {
    // La lecture s'est terminée pendant le tick (pause auto en fin de course).
    stopAnimation()
  }
}

/** Démarre la boucle d'animation. */
function startAnimation() {
  if (rafId !== null) return
  lastFrameTs = null
  rafId = requestAnimationFrame(onAnimationFrame)
}

/** Arrête la boucle d'animation. */
function stopAnimation() {
  if (rafId !== null) {
    cancelAnimationFrame(rafId)
    rafId = null
  }
  lastFrameTs = null
}

// Démarrage / arrêt de la boucle selon l'état de lecture du store. Au démarrage
// de la lecture, une éventuelle animation de seek en cours est annulée (la
// boucle rAF reprend le mouvement frame par frame).
watch(
  () => editionStore.isPlaying,
  (playing) => {
    if (playing) {
      cancelSeekAnimation()
      startAnimation()
    } else {
      stopAnimation()
    }
  },
)

// En pause : quand la position change (seek via timeline, navigation RdV,
// clic sur un virage…), animer le déplacement caméra/marqueur sur la durée
// paramétrable (flyTo). Le watcher relance l'animation depuis la position
// courante vers la nouvelle cible ; les frames de l'animation posent
// `currentTimeMs` en court-circuitant ce watcher (`suppressSeekWatch`).
watch(
  () => editionStore.currentTimeMs,
  (newMs, oldMs) => {
    if (editionStore.isPlaying) return
    if (suppressSeekWatch) {
      suppressSeekWatch = false
      return
    }
    startSeekAnimation(oldMs ?? newMs, newMs)
  },
)

// --- Cycle de vie ---

onMounted(async () => {
  // Remettre la vue en « écran vierge » : elle ne sera révélée (éditionViewReady)
  // qu'une fois la carte positionnée au départ et les tuiles chargées.
  editionStore.editionViewReady = false

  // Token Mapbox depuis les paramètres (cf. Accueil/Map.vue).
  let token = ''
  try {
    token = await settingsStore.getSettingValue('Systeme.Key.mapBox')
  } catch (error) {
    console.error('Failed to retrieve MapBox token from settings:', error)
  }

  // Charger et appliquer les paramètres d'édition (algo/gap/zoom/pitch/
  // viewport/couleurs) AVANT la génération des keyframes : celle-ci les lit
  // dans le store édition au chargement de la trace.
  await settingsStore.loadSettings()
  editionStore.applySettings(true)

  await initializeMap(token)

  // Surveiller le redimensionnement du conteneur pour resynchroniser le canvas.
  if (mapContainer.value) {
    resizeObserver = new ResizeObserver(() => {
      map?.resize()
    })
    resizeObserver.observe(mapContainer.value)
  }
})

onUnmounted(() => {
  stopAnimation()
  cancelSeekAnimation()
  editionReady = false
  for (const entry of labelMarkers.values()) entry.marker.remove()
  labelMarkers.clear()
  // Écrire les pauses et étiquettes en attente puis libérer les jeux locaux :
  // la vue peut être quittée dans les 300 ms suivant une modification.
  void pausesStore.flushPendingSave()
  pausesStore.clearPauseSet()
  void labelsStore.flushPendingSave()
  labelsStore.clearLabelSet()
  // Annuler une éventuelle attente de révélation et masquer la vue à nouveau.
  if (revealFallbackTimer) {
    clearTimeout(revealFallbackTimer)
    revealFallbackTimer = null
  }
  revealPending = false
  editionStore.editionViewReady = false
  if (resizeObserver) {
    resizeObserver.disconnect()
    resizeObserver = null
  }
  if (map) {
    map.remove()
    map = null
    mapRef.value = null
  }
})
</script>

<style>
/* Le conteneur de carte remplit son parent (v-main). */
.edition-map-container {
  width: 100%;
  height: 100%;
}

/* Tant que la vue n'est pas prête : carte invisible (les tuiles se chargent en
   arrière-plan) — la révélation se fait d'un bloc à l'arrivée des tuiles. */
.edition-map-container.map-loading {
  opacity: 0;
  pointer-events: none;
}
</style>
