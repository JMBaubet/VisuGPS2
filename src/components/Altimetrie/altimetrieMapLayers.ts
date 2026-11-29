// Contrat de rendu de la carte Altimétrie : sources, couches et découpage du
// profil en segments colorés.
//
// La carte affiche :
// - les segments de pente colorés (ou d'un aplat indigo si
//   `Altimetrie.Visualisation.colorerPentes` est coupé), découpés sur la
//   géométrie d'origine de la trace nettoyée (`trace.geojson`) ;
// - les montées **non sélectionnées** en teal, sans liseré ;
// - les bornes vallée/sommet de chaque montée ;
// - la montée sélectionnée : ses segments de pente **redessinés au-dessus**,
//   épaissis de 4 px, sur un liseré blanc ;
// - en mode Tunnels, les tunnels en **teal**, le groupe sélectionné en
//   **violet** épaissi, sur un liseré blanc. Un groupe fusionné est peint comme
//   une seule bande continue : l'écart n'est pas dessiné comme du tunnel dans
//   `tunnels.json`, mais il l'est à l'écran pour donner une représentation
//   unique de la fusion.
//
// La charte (indigo, teal, +4 px de sélection, sans liseré) vient de
// `utils/mapTheme`. Les couleurs de pente viennent de `altimetrieCategories` :
// elles sont identiques dans la liste, le graphe et la carte.

import type {
  CircleLayerSpecification,
  ExpressionSpecification,
  GeoJSONSource,
  LineLayerSpecification,
  Map,
  SymbolLayerSpecification,
} from 'mapbox-gl'
import type {
  AltimetrieFile,
  AltimetrieProfilePoint,
} from '../../stores/altimetrie'
import type { Tunnel } from '../../stores/tunnels'
import { groupTunnels } from '../../utils/altimetrieTunnels'
import { colorForCategoryId } from '../../utils/altimetrieCategories'
import { haversineMeters } from '../../utils/geo'
import { PIN_COLORS, createPinImage } from '../../utils/mapPins'
import { MAP_COLORS } from '../../utils/mapTheme'

export const ALTIMETRIE_SOURCE_IDS = {
  segments: 'altimetrie-segments',
  climbs: 'altimetrie-climbs',
  validatedClimbs: 'altimetrie-validated-climbs',
  markers: 'altimetrie-markers',
  selected: 'altimetrie-selected',
  tunnels: 'altimetrie-tunnels',
  tunnelEndpoints: 'altimetrie-tunnel-endpoints',
  creationPick: 'altimetrie-creation-pick',
} as const

export const ALTIMETRIE_LAYER_IDS = {
  validatedClimbCasing: 'altimetrie-validated-climbs-casing',
  segments: 'altimetrie-segments-line',
  climbs: 'altimetrie-climbs-line',
  selectedCasing: 'altimetrie-selected-casing',
  selected: 'altimetrie-selected-line',
  tunnels: 'altimetrie-tunnels-line',
  selectedTunnelsCasing: 'altimetrie-tunnels-selected-casing',
  selectedTunnels: 'altimetrie-tunnels-selected',
  markers: 'altimetrie-climb-markers',
  climbPins: 'altimetrie-climb-pins',
  tunnelEndpointCircles: 'altimetrie-tunnel-endpoint-circles',
  tunnelEndpointPins: 'altimetrie-tunnel-endpoint-pins',
  creationPick: 'altimetrie-creation-pick',
} as const

const GREEN_PIN_IMAGE = 'altimetrie-green-pin'
const RED_PIN_IMAGE = 'altimetrie-red-pin'

export function emptyFC(): GeoJSON.FeatureCollection {
  return { type: 'FeatureCollection', features: [] }
}

/** Ajoute les images des pins d'entrée et de sortie, une seule fois. */
function addPinImages(map: Map): void {
  const entry = createPinImage(PIN_COLORS.start)
  const exit = createPinImage(PIN_COLORS.end)

  if (entry && !map.hasImage(GREEN_PIN_IMAGE)) {
    map.addImage(GREEN_PIN_IMAGE, entry, { pixelRatio: 2 })
  }
  if (exit && !map.hasImage(RED_PIN_IMAGE)) {
    map.addImage(RED_PIN_IMAGE, exit, { pixelRatio: 2 })
  }
}

/** Ajoute les sources et les couches, une seule fois, après le `load`. */
export function addAltimetrieLayers(map: Map): void {
  const empty = emptyFC()

  map.addSource(ALTIMETRIE_SOURCE_IDS.segments, { type: 'geojson', data: empty })
  map.addSource(ALTIMETRIE_SOURCE_IDS.climbs, { type: 'geojson', data: empty })
  map.addSource(ALTIMETRIE_SOURCE_IDS.validatedClimbs, {
    type: 'geojson',
    data: empty,
  })
  map.addSource(ALTIMETRIE_SOURCE_IDS.markers, { type: 'geojson', data: empty })
  map.addSource(ALTIMETRIE_SOURCE_IDS.selected, { type: 'geojson', data: empty })
  map.addSource(ALTIMETRIE_SOURCE_IDS.tunnels, { type: 'geojson', data: empty })
  map.addSource(ALTIMETRIE_SOURCE_IDS.tunnelEndpoints, {
    type: 'geojson',
    data: empty,
  })
  map.addSource(ALTIMETRIE_SOURCE_IDS.creationPick, {
    type: 'geojson',
    data: empty,
  })

  addPinImages(map)

  // Ordre d'empilement (bas → haut) : liseré vert des montées validées, segments
  // de trace, montées non sélectionnées (teal ou vert), montée sélectionnée (ses
  // pentes, épaissie), puis tunnels et tunnel sélectionné, enfin bornes,
  // portails et repère de création.
  const validatedClimbCasing: LineLayerSpecification = {
    id: ALTIMETRIE_LAYER_IDS.validatedClimbCasing,
    type: 'line',
    source: ALTIMETRIE_SOURCE_IDS.validatedClimbs,
    layout: { 'line-cap': 'round', 'line-join': 'round' },
    paint: {
      'line-color': MAP_COLORS.validated,
      'line-width': 9,
      'line-opacity': 1,
    },
  }
  map.addLayer(validatedClimbCasing)

  const segments: LineLayerSpecification = {
    id: ALTIMETRIE_LAYER_IDS.segments,
    type: 'line',
    source: ALTIMETRIE_SOURCE_IDS.segments,
    layout: { 'line-cap': 'round', 'line-join': 'round' },
    paint: {
      // Couleur par catégorie de pente ; `AltimetrieMap` la remplace par
      // l'aplat indigo quand `colorerPentes` est coupé.
      'line-color': ['get', 'color'] as unknown as ExpressionSpecification,
      'line-width': 5,
      'line-opacity': 0.95,
    },
  }
  map.addLayer(segments)

  // Montées non sélectionnées : trait teal sur la trace, sans liseré. Il est
  // plus large que la trace pour la recouvrir franchement. La sélection est
  // dessinée à part, avec ses couleurs de pente.
  const climbs: LineLayerSpecification = {
    id: ALTIMETRIE_LAYER_IDS.climbs,
    type: 'line',
    source: ALTIMETRIE_SOURCE_IDS.climbs,
    layout: { 'line-cap': 'round', 'line-join': 'round' },
    paint: {
      'line-color': MAP_COLORS.segment,
      'line-width': 7,
      'line-opacity': 0.95,
    },
  }
  map.addLayer(climbs)

  // Montée sélectionnée : mêmes segments de pente, redessinés **au-dessus** à
  // la **largeur de la trace**, sur un **liseré blanc** — seule la portion en
  // édition en porte un. `AltimetrieMap` applique la largeur après le `load`
  // (réglage `Altimetrie.Visualisation.largeurTrace`).
  const selectedCasing: LineLayerSpecification = {
    id: ALTIMETRIE_LAYER_IDS.selectedCasing,
    type: 'line',
    source: ALTIMETRIE_SOURCE_IDS.selected,
    layout: { 'line-cap': 'round', 'line-join': 'round' },
    paint: {
      'line-color': '#ffffff',
      'line-width': 9,
      'line-opacity': 0.9,
    },
  }
  map.addLayer(selectedCasing)

  const selected: LineLayerSpecification = {
    id: ALTIMETRIE_LAYER_IDS.selected,
    type: 'line',
    source: ALTIMETRIE_SOURCE_IDS.selected,
    layout: { 'line-cap': 'round', 'line-join': 'round' },
    paint: {
      'line-color': ['get', 'color'] as unknown as ExpressionSpecification,
      'line-width': 5,
      'line-opacity': 0.95,
    },
  }
  map.addLayer(selected)

  // Tunnels : trait teal de la charte, sans liseré. Ils sont au-dessus des
  // segments de pente et sous les bornes de montée (vides en mode Tunnels). Les
  // tronçons d'un groupe fusionné restent des LineString distinctes : l'écart
  // n'est jamais peint.
  const tunnels: LineLayerSpecification = {
    id: ALTIMETRIE_LAYER_IDS.tunnels,
    type: 'line',
    source: ALTIMETRIE_SOURCE_IDS.tunnels,
    layout: { 'line-cap': 'round', 'line-join': 'round' },
    paint: {
      // Un tunnel validé passe en vert ; les autres restent en teal.
      'line-color': [
        'case',
        ['boolean', ['get', 'validated'], false],
        MAP_COLORS.validated,
        MAP_COLORS.segment,
      ] as unknown as ExpressionSpecification,
      'line-width': 6,
      'line-opacity': 1,
    },
  }
  map.addLayer(tunnels)

  // Tunnel sélectionné : **violet** de la charte, à la largeur de la trace, sur
  // un liseré blanc ; un tunnel **validé** reste vert, même sélectionné.
  const selectedTunnelsCasing: LineLayerSpecification = {
    id: ALTIMETRIE_LAYER_IDS.selectedTunnelsCasing,
    type: 'line',
    source: ALTIMETRIE_SOURCE_IDS.tunnels,
    filter: ['==', ['get', 'selected'], true] as unknown as ExpressionSpecification,
    layout: { 'line-cap': 'round', 'line-join': 'round' },
    paint: {
      'line-color': [
        'case',
        ['boolean', ['get', 'validated'], false],
        MAP_COLORS.validated,
        '#ffffff',
      ] as unknown as ExpressionSpecification,
      'line-width': 9,
      'line-opacity': 0.9,
    },
  }
  map.addLayer(selectedTunnelsCasing)

  const selectedTunnels: LineLayerSpecification = {
    id: ALTIMETRIE_LAYER_IDS.selectedTunnels,
    type: 'line',
    source: ALTIMETRIE_SOURCE_IDS.tunnels,
    filter: ['==', ['get', 'selected'], true] as unknown as ExpressionSpecification,
    layout: { 'line-cap': 'round', 'line-join': 'round' },
    paint: {
      'line-color': [
        'case',
        ['boolean', ['get', 'validated'], false],
        MAP_COLORS.validated,
        MAP_COLORS.edition,
      ] as unknown as ExpressionSpecification,
      'line-width': 5,
      'line-opacity': 1,
    },
  }
  map.addLayer(selectedTunnels)

  const markers: CircleLayerSpecification = {
    id: ALTIMETRIE_LAYER_IDS.markers,
    type: 'circle',
    source: ALTIMETRIE_SOURCE_IDS.markers,
    filter: [
      '==',
      ['get', 'selected'],
      false,
    ] as unknown as ExpressionSpecification,
    paint: {
      'circle-pitch-alignment': 'map',
      'circle-pitch-scale': 'map',
      'circle-radius': [
        'case',
        ['get', 'selected'],
        6,
        4,
      ] as unknown as ExpressionSpecification,
      'circle-color': [
        'match',
        ['get', 'role'],
        'valley',
        '#16a34a',
        '#dc2626',
      ] as unknown as ExpressionSpecification,
      'circle-stroke-color': '#ffffff',
      'circle-stroke-width': 2,
      'circle-opacity': 0.95,
    },
  }
  map.addLayer(markers)

  // Montée sélectionnée : mêmes pins que les portails de tunnel. Les autres
  // montées conservent leurs cercles.
  const climbPins: SymbolLayerSpecification = {
    id: ALTIMETRIE_LAYER_IDS.climbPins,
    type: 'symbol',
    source: ALTIMETRIE_SOURCE_IDS.markers,
    filter: [
      '==',
      ['get', 'selected'],
      true,
    ] as unknown as ExpressionSpecification,
    layout: {
      'icon-image': [
        'match',
        ['get', 'role'],
        'valley',
        GREEN_PIN_IMAGE,
        RED_PIN_IMAGE,
      ] as unknown as ExpressionSpecification,
      'icon-size': 1,
      'icon-anchor': 'bottom',
      'icon-allow-overlap': true,
      'icon-ignore-placement': true,
      'icon-pitch-alignment': 'viewport',
      'icon-rotation-alignment': 'viewport',
    },
  }
  map.addLayer(climbPins)

  // Portails non sélectionnés : cercles blanc (entrée) / noir (sortie), au
  // même diamètre que les bornes de montée (4 px, 6 px lorsque sélectionnée).
  const tunnelEndpointCircles: CircleLayerSpecification = {
    id: ALTIMETRIE_LAYER_IDS.tunnelEndpointCircles,
    type: 'circle',
    source: ALTIMETRIE_SOURCE_IDS.tunnelEndpoints,
    filter: [
      '==',
      ['get', 'selected'],
      false,
    ] as unknown as ExpressionSpecification,
    paint: {
      'circle-radius': [
        'case',
        ['get', 'selected'],
        6,
        4,
      ] as unknown as ExpressionSpecification,
      'circle-color': [
        'match',
        ['get', 'role'],
        'entry',
        '#FFFFFF',
        '#000000',
      ] as unknown as ExpressionSpecification,
      'circle-stroke-color': [
        'match',
        ['get', 'role'],
        'entry',
        '#000000',
        '#FFFFFF',
      ] as unknown as ExpressionSpecification,
      'circle-stroke-width': 2,
      'circle-opacity': 1,
    },
  }
  map.addLayer(tunnelEndpointCircles)

  // Portails du groupe sélectionné : pins Material Design, ancrés au portail.
  const tunnelEndpointPins: SymbolLayerSpecification = {
    id: ALTIMETRIE_LAYER_IDS.tunnelEndpointPins,
    type: 'symbol',
    source: ALTIMETRIE_SOURCE_IDS.tunnelEndpoints,
    filter: [
      '==',
      ['get', 'selected'],
      true,
    ] as unknown as ExpressionSpecification,
    layout: {
      'icon-image': [
        'match',
        ['get', 'role'],
        'entry',
        GREEN_PIN_IMAGE,
        RED_PIN_IMAGE,
      ] as unknown as ExpressionSpecification,
      'icon-size': 1,
      'icon-anchor': 'bottom',
      'icon-allow-overlap': true,
      'icon-ignore-placement': true,
      'icon-pitch-alignment': 'viewport',
      'icon-rotation-alignment': 'viewport',
    },
  }
  map.addLayer(tunnelEndpointPins)

  // Premier point de la création en cours : simple repère bleu, au-dessus des
  // couches de données pour rester visible pendant la sélection.
  const creationPick: CircleLayerSpecification = {
    id: ALTIMETRIE_LAYER_IDS.creationPick,
    type: 'circle',
    source: ALTIMETRIE_SOURCE_IDS.creationPick,
    paint: {
      'circle-radius': 6,
      'circle-color': '#1976D2',
      'circle-stroke-color': '#FFFFFF',
      'circle-stroke-width': 2,
      'circle-opacity': 1,
    },
  }
  map.addLayer(creationPick)
}

/** Géométrie d'origine d'une trace et distances cumulées 2D. */
export interface TracePath {
  coordinates: [number, number][]
  cumulative: number[]
  totalM: number
}

/**
 * Construit le chemin d'origine de la trace (`trace.geojson`).
 *
 * Les distances suivent la même Haversine 2D que le pipeline Rust, ce qui
 * permet de découper les segments de pente sur les points exacts du GPX
 * nettoyé plutôt que sur le profil rééchantillonné.
 */
export function buildTracePath(
  geometry: GeoJSON.Feature | null,
): TracePath | null {
  const coordinates = geometryCoordinates(geometry)
  if (coordinates.length < 2) return null

  const cumulative: number[] = [0]
  let total = 0
  for (let i = 1; i < coordinates.length; i++) {
    const previous = coordinates[i - 1]
    const current = coordinates[i]
    total += haversineMeters(previous[1], previous[0], current[1], current[0])
    cumulative.push(total)
  }

  if (!(total > 0)) return null
  return { coordinates, cumulative, totalM: total }
}

/** Découpe le chemin d'origine entre deux distances (m), bornes interpolées. */
export function slicePathCoordinates(
  path: TracePath,
  startM: number,
  endM: number,
): [number, number][] {
  const start = Math.max(0, Math.min(path.totalM, startM))
  const end = Math.max(0, Math.min(path.totalM, endM))
  if (!(end > start)) return []

  const coordinates: [number, number][] = [coordinateAtDistance(path, start)]
  let index = lowerBoundNumbers(path.cumulative, start)

  // Évite de répéter le sommet exactement sur la borne de départ.
  if (
    index < path.cumulative.length &&
    path.cumulative[index] <= start + 1e-9
  ) {
    index++
  }

  for (; index < path.coordinates.length; index++) {
    if (path.cumulative[index] >= end - 1e-9) break
    const point = path.coordinates[index]
    coordinates.push([point[0], point[1]])
  }

  coordinates.push(coordinateAtDistance(path, end))
  return coordinates.length >= 2 ? coordinates : []
}

/** Coordonnée interpolée du chemin à une distance donnée (m). */
export function coordinateAtDistance(
  path: TracePath,
  targetM: number,
): [number, number] {
  const last = path.coordinates.length - 1
  if (targetM <= 0) return path.coordinates[0]
  if (targetM >= path.totalM) return path.coordinates[last]

  const index = lowerBoundNumbers(path.cumulative, targetM)
  const previous = Math.max(0, index - 1)
  const next = Math.min(last, index)
  const d1 = path.cumulative[previous]
  const d2 = path.cumulative[next]
  const ratio = d2 > d1 ? (targetM - d1) / (d2 - d1) : 0
  const from = path.coordinates[previous]
  const to = path.coordinates[next]

  return [
    from[0] + (to[0] - from[0]) * ratio,
    from[1] + (to[1] - from[1]) * ratio,
  ]
}

/** Points du profil compris entre deux distances (m). Repli sans géométrie. */
export function sliceProfileCoordinates(
  profile: AltimetrieProfilePoint[],
  startM: number,
  endM: number,
): [number, number][] {
  if (profile.length < 2 || endM < startM) return []

  const startIdx = lowerBound(profile, startM)
  const endIdx = lowerBound(profile, endM)
  const from = Math.max(0, startIdx)
  const to = Math.min(profile.length - 1, endIdx)
  if (to - from < 1) return []

  return profile.slice(from, to + 1).map(point => [point.lon, point.lat])
}

/** Premier point du profil dont la distance est ≥ `targetM`. */
export function profilePointAt(
  profile: AltimetrieProfilePoint[],
  targetM: number,
): AltimetrieProfilePoint | null {
  if (profile.length === 0) return null
  const index = lowerBound(profile, targetM)
  return profile[Math.min(index, profile.length - 1)] ?? null
}

/**
 * Segments de pente colorés, prêts pour la source GeoJSON.
 *
 * `path` porte la géométrie d'origine de la trace nettoyée ; sans lui (migration
 * ou géométrie indisponible), le découpage retombe sur le profil échantillonné.
 */
export function buildSegmentFeatures(
  file: AltimetrieFile,
  path: TracePath | null = null,
): GeoJSON.FeatureCollection {
  const features: GeoJSON.Feature<GeoJSON.LineString>[] = []

  for (const segment of file.segments) {
    const coordinates = sliceCoordinates(
      file,
      path,
      segment.startKm * 1000,
      segment.endKm * 1000,
    )
    if (coordinates.length < 2) continue

    features.push({
      type: 'Feature',
      properties: { color: colorForCategoryId(segment.categoryId) },
      geometry: { type: 'LineString', coordinates },
    })
  }

  return { type: 'FeatureCollection', features }
}

/**
 * Traits des montées **non sélectionnées** : la portion de trace de chaque
 * montée, dessinée en teal au-dessus des segments de pente. La montée
 * sélectionnée est exclue — elle est dessinée à part, avec ses couleurs de
 * pente et son épaisseur de sélection.
 */
export function buildClimbFeatures(
  file: AltimetrieFile,
  selectedClimbId: number | null,
  path: TracePath | null = null,
): GeoJSON.FeatureCollection {
  const features: GeoJSON.Feature<GeoJSON.LineString>[] = []

  for (const climb of file.climbs) {
    if (climb.id === selectedClimbId) continue
    const coordinates = sliceCoordinates(
      file,
      path,
      climb.startKm * 1000,
      climb.endKm * 1000,
    )
    if (coordinates.length < 2) continue

    features.push({
      type: 'Feature',
      properties: { climbId: climb.id, validated: climb.valide },
      geometry: { type: 'LineString', coordinates },
    })
  }

  return { type: 'FeatureCollection', features }
}

/**
 * Portions des montées **validées** (sélection comprise) : le liseré vert est
 * tracé sous les segments de pente, en mode « pentes » uniquement.
 */
export function buildValidatedClimbFeatures(
  file: AltimetrieFile,
  path: TracePath | null = null,
): GeoJSON.FeatureCollection {
  const features: GeoJSON.Feature<GeoJSON.LineString>[] = []

  for (const climb of file.climbs) {
    if (!climb.valide) continue
    const coordinates = sliceCoordinates(
      file,
      path,
      climb.startKm * 1000,
      climb.endKm * 1000,
    )
    if (coordinates.length < 2) continue

    features.push({
      type: 'Feature',
      properties: { climbId: climb.id },
      geometry: { type: 'LineString', coordinates },
    })
  }

  return { type: 'FeatureCollection', features }
}

/** Bornes vallée/sommet de chaque montée. */
export function buildMarkerFeatures(
  file: AltimetrieFile,
  selectedClimbId: number | null,
  path: TracePath | null = null,
): GeoJSON.FeatureCollection {
  const features: GeoJSON.Feature<GeoJSON.Point>[] = []

  for (const climb of file.climbs) {
    const valley = coordinateAt(
      file,
      path,
      climb.startKm * 1000,
    )
    const summit = coordinateAt(
      file,
      path,
      climb.endKm * 1000,
    )
    const selected = climb.id === selectedClimbId
    // Une montée validée est gelée : ses bornes ne se déplacent qu'après
    // invalidation — la carte porte cette règle par la propriété `draggable`.
    const draggable = selected && !climb.valide

    if (valley) {
      features.push({
        type: 'Feature',
        properties: { role: 'valley', climbId: climb.id, selected, draggable },
        geometry: { type: 'Point', coordinates: valley },
      })
    }
    if (summit) {
      features.push({
        type: 'Feature',
        properties: { role: 'summit', climbId: climb.id, selected, draggable },
        geometry: { type: 'Point', coordinates: summit },
      })
    }
  }

  return { type: 'FeatureCollection', features }
}

/**
 * Segments de pente de la montée sélectionnée, redessinés au-dessus de la trace.
 *
 * Chaque segment du fichier qui intersecte l'emprise de la montée est découpé à
 * cette emprise et conserve sa couleur de catégorie : la montée sélectionnée
 * garde donc la lecture par pente, simplement épaissie et posée au-dessus.
 */
export function buildSelectedClimbSegments(
  file: AltimetrieFile,
  selectedClimbId: number | null,
  path: TracePath | null = null,
): GeoJSON.FeatureCollection {
  if (selectedClimbId === null) return emptyFC()

  const climb = file.climbs.find(entry => entry.id === selectedClimbId)
  if (!climb) return emptyFC()

  const features: GeoJSON.Feature<GeoJSON.LineString>[] = []
  for (const segment of file.segments) {
    const fromKm = Math.max(segment.startKm, climb.startKm)
    const toKm = Math.min(segment.endKm, climb.endKm)
    if (!(toKm > fromKm)) continue

    const coordinates = sliceCoordinates(file, path, fromKm * 1000, toKm * 1000)
    if (coordinates.length < 2) continue

    features.push({
      type: 'Feature',
      properties: {
        color: colorForCategoryId(segment.categoryId),
        validated: climb.valide,
      },
      geometry: { type: 'LineString', coordinates },
    })
  }

  return { type: 'FeatureCollection', features }
}

/**
 * Tunnels, prêts pour la source GeoJSON.
 *
 * Un tunnel isolé est une LineString découpée sur la géométrie d'origine. Un
 * groupe fusionné est peint comme **une seule bande continue** du début du
 * premier tronçon à la fin du dernier : l'écart est visuellement absorbé pour
 * donner une représentation unique de la fusion. Les tronçons individuels
 * restent dans `tunnels.json`, seule source de vérité pour la séparation.
 */
export function buildTunnelFeatures(
  file: AltimetrieFile,
  tunnels: Tunnel[],
  selectedIds: string[],
  path: TracePath | null = null,
): GeoJSON.FeatureCollection {
  const selected = new Set(selectedIds)
  const features: GeoJSON.Feature<GeoJSON.LineString>[] = []

  for (const group of groupTunnels(tunnels)) {
    const coordinates = sliceCoordinates(
      file,
      path,
      group.startKm * 1000,
      group.endKm * 1000,
    )
    if (coordinates.length < 2) continue

    features.push({
      type: 'Feature',
      properties: {
        tunnelId: group.id,
        groupId: group.groupId,
        selected: group.tunnels.some(tunnel => selected.has(tunnel.id)),
        validated: group.tunnels.every(tunnel => tunnel.valide),
      },
      geometry: { type: 'LineString', coordinates },
    })
  }

  return { type: 'FeatureCollection', features }
}

/**
 * Portails des tunnels : une entrée et une sortie par tunnel logique.
 *
 * Un groupe fusionné ne produit qu'une paire, placée aux bornes extérieures
 * (`group.startKm` / `group.endKm`). `selected` porte sur le groupe entier.
 */
export function buildTunnelEndpointFeatures(
  file: AltimetrieFile,
  tunnels: Tunnel[],
  selectedIds: string[],
  path: TracePath | null = null,
): GeoJSON.FeatureCollection {
  const selected = new Set(selectedIds)
  const features: GeoJSON.Feature<GeoJSON.Point>[] = []

  for (const group of groupTunnels(tunnels)) {
    const isSelected = group.tunnels.some(tunnel => selected.has(tunnel.id))
    // Un groupe fusionné s'édite par son **enveloppe** — le premier tronçon
    // commence, le dernier finit. Le gel, lui, porte sur le groupe entier.
    const locked = group.tunnels.every(tunnel => tunnel.valide)
    const endpoints: Array<{
      role: 'entry' | 'exit'
      km: number
      tunnelId: string
    }> = [
      {
        role: 'entry',
        km: group.startKm,
        tunnelId: group.tunnels[0]?.id ?? group.id,
      },
      {
        role: 'exit',
        km: group.endKm,
        tunnelId: group.tunnels[group.tunnels.length - 1]?.id ?? group.id,
      },
    ]

    for (const endpoint of endpoints) {
      const coordinates = coordinateAt(file, path, endpoint.km * 1000)
      if (!coordinates) continue

      features.push({
        type: 'Feature',
        properties: {
          role: endpoint.role,
          groupId: group.groupId,
          tunnelId: endpoint.tunnelId,
          selected: isSelected,
          draggable: !locked,
        },
        geometry: { type: 'Point', coordinates },
      })
    }
  }

  return { type: 'FeatureCollection', features }
}

/** Repère du premier point d'une création en cours, ou collection vide. */
export function buildCreationPickFeature(
  file: AltimetrieFile,
  km: number | null,
  path: TracePath | null = null,
): GeoJSON.FeatureCollection {
  if (km === null) return emptyFC()
  const coordinate = coordinateAt(file, path, km * 1000)
  if (!coordinate) return emptyFC()

  return {
    type: 'FeatureCollection',
    features: [
      {
        type: 'Feature',
        properties: {},
        geometry: { type: 'Point', coordinates: coordinate },
      },
    ],
  }
}

/** Découpe sur la géométrie d'origine, avec repli sur le profil échantillonné. */
function sliceCoordinates(
  file: AltimetrieFile,
  path: TracePath | null,
  startM: number,
  endM: number,
): [number, number][] {
  return path
    ? slicePathCoordinates(path, startM, endM)
    : sliceProfileCoordinates(file.profile, startM, endM)
}

/** Coordonnée d'une borne, sur la géométrie d'origine ou le profil. */
function coordinateAt(
  file: AltimetrieFile,
  path: TracePath | null,
  targetM: number,
): [number, number] | null {
  if (path) return coordinateAtDistance(path, targetM)
  const point = profilePointAt(file.profile, targetM)
  return point ? [point.lon, point.lat] : null
}

/** Coordonnées d'une feature LineString ou MultiLineString. */
function geometryCoordinates(
  geometry: GeoJSON.Feature | null,
): [number, number][] {
  const shape = geometry?.geometry
  if (!shape) return []

  if (shape.type === 'LineString') {
    return shape.coordinates.map(
      position => [position[0], position[1]] as [number, number],
    )
  }
  if (shape.type === 'MultiLineString') {
    return shape.coordinates.flatMap(line =>
      line.map(position => [position[0], position[1]] as [number, number]),
    )
  }
  return []
}

/** Premier index dont la valeur est ≥ `target`. */
function lowerBoundNumbers(values: number[], target: number): number {
  let lo = 0
  let hi = values.length - 1
  while (lo < hi) {
    const mid = (lo + hi) >> 1
    if (values[mid] < target) lo = mid + 1
    else hi = mid
  }
  return lo
}

/** Résout une source GeoJSON de la carte. */
export function geojsonSource(
  map: Map,
  sourceId: string,
): GeoJSONSource | undefined {
  return map.getSource(sourceId) as GeoJSONSource | undefined
}

function lowerBound(profile: AltimetrieProfilePoint[], targetM: number): number {
  let lo = 0
  let hi = profile.length - 1
  while (lo < hi) {
    const mid = (lo + hi) >> 1
    if (profile[mid].d < targetM) lo = mid + 1
    else hi = mid
  }
  return lo
}
