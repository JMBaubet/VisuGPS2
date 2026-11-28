// Registres de couches Mapbox de la vue Audit (IHM §3.4 et §3.5).
//
// Mapbox GL n'a pas de « panes » nommés : l'empilement est déterminé par
// l'**ordre d'ajout** des couches (bas → haut). Toutes les couches sont donc
// créées une seule fois au `load`, et leur donnée est ensuite mise à jour par
// `source.setData()`.
//
// Charte commune aux trois cartes (`utils/mapTheme`) : la trace de travail est
// en indigo sans liseré ; une portion d'anomalie non sélectionnée est en teal
// avec un liseré blanc ; la portion sélectionnée reprend la couleur d'état de
// l'anomalie, s'épaissit de 4 px et son liseré suit. Les **points** gardent les
// couleurs d'état : le statut (en attente, faux positif, corrigé) reste lisible
// même quand la ligne repasse en teal.
//
// Ordre d'empilement (bas → haut) :
//   routage appliqué, trace de travail, bornes Départ/Arrivée,
//   liseré des anomalies, aperçus de routage voiture/vélo, traits des
//   anomalies, aperçu de suppression, points des anomalies, traits de liaison.
//
// Les cinq registres remplacent les `layerGroup` du HTML de référence ; le
// contrat de `remove()` (retirer le layer **avant** la source, sinon Mapbox
// refuse) et l'idempotence de `add()` sont conservés tels quels.

import type {
  GeoJSONSource,
  LayerSpecification,
  Map,
  MapLayerMouseEvent,
} from 'mapbox-gl'
import { MAP_COLORS } from '../../utils/mapTheme'

/** Collection de features vide (source neutre avant tout rendu). */
export function emptyFC(): GeoJSON.FeatureCollection {
  return { type: 'FeatureCollection', features: [] }
}

/**
 * Palette du module Audit — table chromatique de l'IHM §15.
 *
 * Ces valeurs sont un **contrat de rendu** (elles identifient les éléments de
 * l'anomalie sur la carte), pas la palette d'interface de l'application : le
 * chrome de la vue reste en Vuetify.
 */
export const AUDIT_COLORS = {
  /** Trace de travail — indigo 500 de la charte partagée. */
  trace: MAP_COLORS.trace,
  /** Portion d'anomalie non sélectionnée — teal 500 de la charte partagée. */
  segment: MAP_COLORS.segment,
  /** Liseré des portions — blanc de la charte partagée. */
  casing: MAP_COLORS.casing,
  warn: '#dd3327',
  ctx: '#3ecf8e',
  fp: '#6ea8ff',
  orig: '#8a919c',
  applied: '#6ea8ff',
  selA: '#f0d24a',
  selB: '#ec9c11',
  anchorA: '#c084fc',
  anchorB: '#7e22ce',
  routeCar: '#f0d24a',
  routeBike: '#ec9c11',
  delDrop: '#d9dde3',
  delKeep: '#8fc1ff',
  delJoin: MAP_COLORS.trace,
  /** Tracé gris de la partie de trace qui sera supprimée. */
  delRemoved: '#8a919c',
  /** Vecteur jaune du substituant, du premier au dernier point supprimé. */
  delVector: '#f0d24a',
  labelLeader: '#9aa2af',
  kasasCross: '#f0d24a',
} as const

/** Style de carte et vue de repli (IHM §19.6). */
export const AUDIT_MAP_STYLE = 'mapbox://styles/mapbox/outdoors-v12'
export const AUDIT_MAP_CENTER: [number, number] = [2.6, 46.6]
export const AUDIT_MAP_ZOOM = 6

/** Identifiants des couches, dans l'ordre d'empilement (bas → haut). */
export const LAYER_IDS = {
  applied: 'lyr-applied',
  trace: 'lyr-trace',
  traceEnds: 'lyr-trace-ends',
  anomalyCasing: 'lyr-anomaly-casing',
  previewCar: 'lyr-preview-car',
  previewCarPts: 'lyr-preview-car-pts',
  previewBike: 'lyr-preview-bike',
  previewBikePts: 'lyr-preview-bike-pts',
  anomalyLines: 'lyr-anomaly-lines',
  anomalyPoints: 'lyr-anomaly-points',
  delRemoved: 'lyr-del-removed',
  delJoin: 'lyr-del-join',
  delVector: 'lyr-del-vector',
  labelLeaders: 'lyr-label-leaders',
} as const

/**
 * Registre de couches : une `Map` interne `id → { source, layer }` et une API
 * minimale (`add`, `update`, `remove`, `clear`).
 */
export class LayerRegistry {
  private map: Map | null = null
  private names = new Set<string>()

  /** Attache (ou détache avec `null`) la carte du registre. */
  attach(map: Map | null): void {
    if (map === null) this.names.clear()
    this.map = map
  }

  /** `true` si le registre contient une couche de cet identifiant. */
  has(id: string): boolean {
    return this.names.has(id)
  }

  /**
   * Crée la source et la couche, ou met à jour la donnée si l'identifiant est
   * déjà présent (idempotence : un double appel de rendu est sans effet de bord).
   */
  add(
    id: string,
    fc: GeoJSON.FeatureCollection,
    layerSpec: Omit<LayerSpecification, 'id' | 'source'>,
    onClick?: (e: MapLayerMouseEvent) => void,
  ): void {
    const map = this.map
    if (!map) return
    if (map.getSource(id)) {
      this.update(id, fc)
      return
    }
    map.addSource(id, { type: 'geojson', data: fc })
    map.addLayer({ id, source: id, ...layerSpec } as LayerSpecification)
    this.names.add(id)
    if (onClick) map.on('click', id, onClick)
  }

  /** Met à jour la donnée (no-op si la source est absente). */
  update(id: string, fc: GeoJSON.FeatureCollection): void {
    const src = this.map?.getSource(id) as GeoJSONSource | undefined
    if (src) src.setData(fc)
  }

  /** Retire la couche **puis** la source — cet ordre est obligatoire. */
  remove(id: string): void {
    const map = this.map
    if (!map) return
    if (map.getLayer(id)) map.removeLayer(id)
    if (map.getSource(id)) map.removeSource(id)
    this.names.delete(id)
  }

  /** Retire tous les éléments du registre. */
  clear(): void {
    for (const id of [...this.names]) this.remove(id)
  }
}

/** Les cinq registres fonctionnels de la vue Audit (IHM §3.5). */
export interface AuditRegistries {
  trace: LayerRegistry
  applied: LayerRegistry
  preview: LayerRegistry
  anomaly: LayerRegistry
  del: LayerRegistry
}

/** Crée un jeu de registres neuf (détaché de toute carte). */
export function createRegistries(): AuditRegistries {
  return {
    trace: new LayerRegistry(),
    applied: new LayerRegistry(),
    preview: new LayerRegistry(),
    anomaly: new LayerRegistry(),
    del: new LayerRegistry(),
  }
}

/** Attache les cinq registres à la carte. */
export function attachRegistries(regs: AuditRegistries, map: Map): void {
  regs.trace.attach(map)
  regs.applied.attach(map)
  regs.preview.attach(map)
  regs.anomaly.attach(map)
  regs.del.attach(map)
}

/** Détache les cinq registres (destruction de la carte). */
export function detachRegistries(regs: AuditRegistries): void {
  regs.trace.attach(null)
  regs.applied.attach(null)
  regs.preview.attach(null)
  regs.anomaly.attach(null)
  regs.del.attach(null)
}

/** Affiche les couches cliquables et gère le curseur `pointer` au survol. */
const CLICKABLE_IDS: string[] = [
  LAYER_IDS.applied,
  LAYER_IDS.traceEnds,
  LAYER_IDS.anomalyLines,
  LAYER_IDS.anomalyPoints,
]

/**
 * Crée les sources et couches de la carte, dans l'ordre d'empilement de l'IHM
 * §3.4 (1 = le plus bas). À appeler au `load` de la carte.
 *
 * `showPopupAt` reçoit le HTML porté par la feature cliquée (`popupHtml`) : un
 * seul popup est actif à la fois, aucune feature ne porte de popup en propre.
 */
export function initAuditLayers(
  map: Map,
  regs: AuditRegistries,
  showPopupAt: (e: MapLayerMouseEvent) => void,
): void {
  // 1. Routage appliqué — sous la trace.
  regs.applied.add(
    LAYER_IDS.applied,
    emptyFC(),
    {
      type: 'line',
      paint: {
        'line-color': AUDIT_COLORS.applied,
        'line-width': 8,
        'line-opacity': 0.9,
      },
      layout: { 'line-cap': 'round', 'line-join': 'round' },
    },
    showPopupAt,
  )

  // 2. Trace de base — indigo de la charte, sans liseré.
  regs.trace.add(LAYER_IDS.trace, emptyFC(), {
    type: 'line',
    paint: {
      'line-color': AUDIT_COLORS.trace,
      'line-width': 5,
      'line-opacity': 0.95,
    },
    layout: { 'line-cap': 'round', 'line-join': 'round' },
  })

  // 3. Marqueurs Départ / Arrivée.
  regs.trace.add(
    LAYER_IDS.traceEnds,
    emptyFC(),
    {
      type: 'circle',
      paint: {
        'circle-radius': 4.5,
        'circle-color': ['case', ['==', ['get', 'kind'], 'start'], '#ffffff', '#20242b'],
        'circle-stroke-color': '#20242b',
        'circle-stroke-width': 2,
      },
    },
    showPopupAt,
  )

  // 4. Liseré blanc des portions d'anomalie. Il est **sous les aperçus de
  // routage** : le tracé OpenRouteService reste visible au-dessus du liseré.
  // Son épaisseur suit celle de la portion, sélection comprise (`casingWidth`).
  regs.anomaly.add(LAYER_IDS.anomalyCasing, emptyFC(), {
    type: 'line',
    paint: {
      'line-color': AUDIT_COLORS.casing,
      'line-width': ['get', 'casingWidth'],
      'line-opacity': 0.9,
    },
    layout: { 'line-cap': 'round', 'line-join': 'round' },
  })

  // 5-6. Aperçu de routage voiture. Les traits sont data-driven : leur couleur
  // et leur largeur suivent la feature, pour rester plus larges que la portion
  // d'anomalie sélectionnée (qui s'épaissit de 4 px).
  regs.preview.add(LAYER_IDS.previewCar, emptyFC(), {
    type: 'line',
    paint: {
      'line-color': ['get', 'color'],
      'line-width': ['get', 'width'],
      'line-opacity': ['get', 'opacity'],
    },
    layout: { 'line-cap': 'round', 'line-join': 'round' },
  })
  regs.preview.add(LAYER_IDS.previewCarPts, emptyFC(), {
    type: 'circle',
    paint: {
      'circle-radius': 4,
      'circle-color': AUDIT_COLORS.routeCar,
      'circle-stroke-color': '#ffffff',
      'circle-stroke-width': 1.2,
    },
  })

  // 7-8. Aperçu de routage vélo de route (même rendu data-driven).
  regs.preview.add(LAYER_IDS.previewBike, emptyFC(), {
    type: 'line',
    paint: {
      'line-color': ['get', 'color'],
      'line-width': ['get', 'width'],
      'line-opacity': ['get', 'opacity'],
    },
    layout: { 'line-cap': 'round', 'line-join': 'round' },
  })
  regs.preview.add(LAYER_IDS.previewBikePts, emptyFC(), {
    type: 'circle',
    paint: {
      'circle-radius': 3,
      'circle-color': AUDIT_COLORS.routeBike,
      'circle-stroke-color': '#ffffff',
      'circle-stroke-width': 1.2,
    },
  })

  // 9. Traits des anomalies — data-driven : un layer unique porte des features
  // hétérogènes, chacune décrivant sa couleur et sa taille. La couleur de ligne
  // est déjà arbitrée par la feature (teal ou couleur d'état).
  regs.anomaly.add(
    LAYER_IDS.anomalyLines,
    emptyFC(),
    {
      type: 'line',
      paint: {
        'line-color': ['get', 'color'],
        'line-width': ['get', 'width'],
        'line-opacity': ['get', 'opacity'],
      },
      layout: { 'line-cap': 'round', 'line-join': 'round' },
    },
    showPopupAt,
  )

  // 10-12. Prévisualisation de suppression — tracé gris des points supprimés,
  // pièces bleues des points conservés, vecteur jaune du substituant au-dessus.
  // Le tracé gris est plus large que la portion sélectionnée (épaissie de 4 px)
  // pour la recouvrir entièrement ; les **points** sont posés après lui (13),
  // sinon la bande grise les masquerait.
  regs.del.add(LAYER_IDS.delRemoved, emptyFC(), {
    type: 'line',
    paint: {
      'line-color': AUDIT_COLORS.delRemoved,
      'line-width': 14,
      'line-opacity': 0.95,
    },
    layout: { 'line-cap': 'round', 'line-join': 'round' },
  })
  regs.del.add(LAYER_IDS.delJoin, emptyFC(), {
    type: 'line',
    paint: {
      'line-color': AUDIT_COLORS.delJoin,
      'line-width': 6,
      'line-opacity': 0.95,
    },
    layout: { 'line-cap': 'round', 'line-join': 'round' },
  })
  regs.del.add(LAYER_IDS.delVector, emptyFC(), {
    type: 'line',
    paint: {
      'line-color': AUDIT_COLORS.delVector,
      'line-width': 6,
      'line-opacity': 0.95,
    },
    layout: { 'line-cap': 'round', 'line-join': 'round' },
  })

  // 13. Points des anomalies — au-dessus de l'aperçu de suppression.
  regs.anomaly.add(
    LAYER_IDS.anomalyPoints,
    emptyFC(),
    {
      type: 'circle',
      paint: {
        'circle-radius': ['get', 'radius'],
        'circle-color': ['get', 'fill'],
        'circle-stroke-color': ['get', 'stroke'],
        'circle-stroke-width': ['get', 'strokeWidth'],
      },
    },
    showPopupAt,
  )

  // 14. Traits de liaison des étiquettes.
  map.addSource(LAYER_IDS.labelLeaders, { type: 'geojson', data: emptyFC() })
  map.addLayer({
    id: LAYER_IDS.labelLeaders,
    source: LAYER_IDS.labelLeaders,
    type: 'line',
    paint: {
      'line-color': ['get', 'color'],
      'line-width': 2,
      'line-opacity': 0.9,
    },
  })

  // Curseur main sur les couches interactives.
  const setPointer = () => {
    map.getCanvas().style.cursor = 'pointer'
  }
  const clearPointer = () => {
    map.getCanvas().style.cursor = ''
  }
  for (const id of CLICKABLE_IDS) {
    map.on('mouseenter', id, setPointer)
    map.on('mouseleave', id, clearPointer)
  }
}

/** Publie les traits de liaison (les étiquettes masquées sont filtrées). */
export function publishLabelLeaders(
  map: Map | null,
  features: GeoJSON.Feature[],
): void {
  const src = map?.getSource(LAYER_IDS.labelLeaders) as
    | GeoJSONSource
    | undefined
  if (!src) return
  src.setData({
    type: 'FeatureCollection',
    features: features.filter((f) => Number(f.properties?.opacity ?? 0) > 0),
  })
}
