// Registres de couches Mapbox de la vue Audit (IHM §3.4 et §3.5).
//
// Mapbox GL n'a pas de « panes » nommés : l'empilement est déterminé par
// l'**ordre d'ajout** des couches (bas → haut). Toutes les couches sont donc
// créées une seule fois au `load`, et leur donnée est ensuite mise à jour par
// `source.setData()`.
//
// Charte commune aux trois cartes (`utils/mapTheme`) : la trace de travail est
// en indigo ; une portion d'anomalie non sélectionnée est en teal **sans
// liseré** ; la portion sélectionnée reprend la couleur d'état de l'anomalie et
// s'épaissit de 4 px. Les **points** gardent les couleurs d'état : le statut
// (en attente, faux positif, corrigé) reste lisible même quand la ligne repasse
// en teal.
//
// Ordre d'empilement (bas → haut) :
//   ancienne route des routages, halos des faux positifs, trace de travail,
//   routage appliqué, bornes Départ/Arrivée, traits des anomalies, aperçu de
//   suppression, points des anomalies, aperçu de routage (liseré, voiture,
//   vélo), traits de liaison.
//
// Les cinq registres remplacent les `layerGroup` du HTML de référence ; le
// contrat de `remove()` (retirer le layer **avant** la source, sinon Mapbox
// refuse) et l'idempotence de `add()` sont conservés tels quels.

import type {
  FilterSpecification,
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
  /**
   * Portions de la trace alternative — bleu ciel, posées sur la trace
   * principale affichée en fond. Les déports gardent les teintes claires des
   * bornes (vert clair au départ, rouge clair à l'arrivée).
   */
  alternative: '#4FC3F7',
  /** Portion d'anomalie non sélectionnée — teal 500 de la charte partagée. */
  segment: MAP_COLORS.segment,
  warn: '#dd3327',
  ctx: '#3ecf8e',
  fp: '#6ea8ff',
  /** Faux positif sur la carte : gris, comme la trace de fond. */
  fpGrey: '#9E9E9E',
  /** Ancienne route d'une correction par routage — gris, sous la trace. */
  oldRoute: '#9E9E9E',
  orig: '#8a919c',
  /** Routage appliqué (anomalie corrigée) — vert de validation. */
  applied: MAP_COLORS.validated,
  selA: '#f0d24a',
  selB: '#ec9c11',
  anchorA: '#c084fc',
  anchorB: '#7e22ce',
  /** Tracé ORS commun voiture/vélo — violet 500. */
  route: '#9C27B0',
  /** Tracé ORS voiture — violet clair (purple-lighten-2). */
  routeCar: '#BA68C8',
  /** Tracé ORS vélo de route — violet foncé (purple-darken-2). */
  routeBike: '#7B1FA2',
  /** Segment manuel d'une édition de trace — gris, en pointillés. */
  editManual: '#9E9E9E',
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

/** Vue de repli (IHM §19.6) : le style, lui, vient des réglages `Carte.Style`. */
export const AUDIT_MAP_CENTER: [number, number] = [2.6, 46.6]
export const AUDIT_MAP_ZOOM = 6

/** Identifiants des couches, dans l'ordre d'empilement (bas → haut). */
export const LAYER_IDS = {
  origRoute: 'lyr-orig-route',
  fpHalos: 'lyr-fp-halos',
  applied: 'lyr-applied',
  trace: 'lyr-trace',
  editCasing: 'lyr-edit-casing',
  editStart: 'lyr-edit-start',
  editStartManual: 'lyr-edit-start-manual',
  editPortion: 'lyr-edit-portion',
  editPortionManual: 'lyr-edit-portion-manual',
  editEnd: 'lyr-edit-end',
  editEndManual: 'lyr-edit-end-manual',
  editDraft: 'lyr-edit-draft',
  editDraftManual: 'lyr-edit-draft-manual',
  traceEnds: 'lyr-trace-ends',
  previewCasing: 'lyr-preview-casing',
  previewCar: 'lyr-preview-car',
  previewCarPts: 'lyr-preview-car-pts',
  previewSelectionCasing: 'lyr-preview-selection-casing',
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

/** Les six registres fonctionnels de la vue Audit (IHM §3.5). */
export interface AuditRegistries {
  trace: LayerRegistry
  applied: LayerRegistry
  /** Segments des éditions manuelles de la trace (mini éditeur). */
  edits: LayerRegistry
  preview: LayerRegistry
  anomaly: LayerRegistry
  del: LayerRegistry
}

/** Crée un jeu de registres neuf (détaché de toute carte). */
export function createRegistries(): AuditRegistries {
  return {
    trace: new LayerRegistry(),
    applied: new LayerRegistry(),
    edits: new LayerRegistry(),
    preview: new LayerRegistry(),
    anomaly: new LayerRegistry(),
    del: new LayerRegistry(),
  }
}

/** Attache les six registres à la carte. */
export function attachRegistries(regs: AuditRegistries, map: Map): void {
  regs.trace.attach(map)
  regs.applied.attach(map)
  regs.edits.attach(map)
  regs.preview.attach(map)
  regs.anomaly.attach(map)
  regs.del.attach(map)
}

/** Détache les six registres (destruction de la carte). */
export function detachRegistries(regs: AuditRegistries): void {
  regs.trace.attach(null)
  regs.applied.attach(null)
  regs.edits.attach(null)
  regs.preview.attach(null)
  regs.anomaly.attach(null)
  regs.del.attach(null)
}

/** Affiche les couches cliquables et gère le curseur `pointer` au survol. */
const CLICKABLE_IDS: string[] = [
  LAYER_IDS.applied,
  LAYER_IDS.traceEnds,
  LAYER_IDS.editStart,
  LAYER_IDS.editStartManual,
  LAYER_IDS.editPortion,
  LAYER_IDS.editPortionManual,
  LAYER_IDS.editEnd,
  LAYER_IDS.editEndManual,
  LAYER_IDS.anomalyLines,
  LAYER_IDS.anomalyPoints,
]

/**
 * Crée les sources et couches de la carte, dans l'ordre d'empilement de l'IHM
 * §3.4 (1 = le plus bas). À appeler au `load` de la carte.
 *
 * `showPopupAt` reçoit le HTML porté par la feature cliquée (`popupHtml`) : un
 * seul popup est actif à la fois, aucune feature ne porte de popup en propre.
 *
 * `bindHandlers` est faux lors d'une **reconstruction après changement de
 * style** : les écouteurs Mapbox sont indexés par identifiant de couche et
 * survivent à `setStyle`, les réattacher les dupliquerait.
 */
export function initAuditLayers(
  map: Map,
  regs: AuditRegistries,
  showPopupAt: (e: MapLayerMouseEvent) => void,
  onEditSegmentClick?: (e: MapLayerMouseEvent) => void,
  bindHandlers = true,
): void {
  const clickHandler = bindHandlers ? showPopupAt : undefined
  const editClickHandler = bindHandlers ? onEditSegmentClick : undefined

  // 1. Ancienne route d'une correction par routage — gris épais, **sous** la
  // trace : le tracé d'origine reste lisible là où il diverge du nouveau, et
  // cliquable (popup du résumé de l'anomalie corrigée).
  regs.applied.add(
    LAYER_IDS.origRoute,
    emptyFC(),
    {
      type: 'line',
      paint: {
        'line-color': AUDIT_COLORS.oldRoute,
        'line-width': 10,
        'line-opacity': 0.85,
      },
      layout: { 'line-cap': 'round', 'line-join': 'round' },
    },
    clickHandler,
  )

  // 2. Halos des faux positifs — gris, **plus larges que la trace** et dessous :
  // la trace reste visible au centre, le halo montre l'emprise détectée.
  regs.anomaly.add(
    LAYER_IDS.fpHalos,
    emptyFC(),
    {
      type: 'line',
      paint: {
        'line-color': AUDIT_COLORS.fpGrey,
        'line-width': ['get', 'width'],
        'line-opacity': 0.8,
      },
      layout: { 'line-cap': 'round', 'line-join': 'round' },
    },
    clickHandler,
  )

  // 3. Trace de base — indigo de la charte, sans liseré.
  regs.trace.add(LAYER_IDS.trace, emptyFC(), {
    type: 'line',
    paint: {
      'line-color': AUDIT_COLORS.trace,
      'line-width': 5,
      'line-opacity': 0.95,
    },
    layout: { 'line-cap': 'round', 'line-join': 'round' },
  })

  // 4. Routage appliqué — **au-dessus de la trace** : le tracé corrigé suit la
  // trace de travail, il doit la recouvrir pour rester visible.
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
    clickHandler,
  )

  // 5. Segments des éditions manuelles — au-dessus de la trace. L'ordre des
  // couches fixe l'empilement : départ (le plus large) sous les portions, elles
  // mêmes sous l'arrivée (le plus fin). Deux couches par famille pour le style
  // plein ou pointillé (tracé manuel).
  regs.edits.add(LAYER_IDS.editCasing, emptyFC(), {
    type: 'line',
    filter: ['==', ['get', 'selected'], true] as unknown as FilterSpecification,
    paint: {
      'line-color': '#ffffff',
      'line-width': ['get', 'casingWidth'],
      'line-opacity': 0.95,
    },
    layout: { 'line-cap': 'round', 'line-join': 'round' },
  })
  const editFamily = (
    solidId: string,
    dashedId: string,
    kind: string,
  ): void => {
    regs.edits.add(
      solidId,
      emptyFC(),
      {
        type: 'line',
        filter: ['all', ['==', ['get', 'kind'], kind], ['==', ['get', 'dashed'], false]] as unknown as FilterSpecification,
        paint: {
          'line-color': ['get', 'color'],
          'line-width': ['get', 'width'],
          'line-opacity': 0.95,
        },
        layout: { 'line-cap': 'round', 'line-join': 'round' },
      },
      editClickHandler,
    )
    regs.edits.add(
      dashedId,
      emptyFC(),
      {
        type: 'line',
        filter: ['all', ['==', ['get', 'kind'], kind], ['==', ['get', 'dashed'], true]] as unknown as FilterSpecification,
        paint: {
          'line-color': ['get', 'color'],
          'line-width': ['get', 'width'],
          'line-opacity': 0.95,
          'line-dasharray': [1.5, 1.5],
        },
        layout: { 'line-cap': 'butt', 'line-join': 'round' },
      },
      editClickHandler,
    )
  }
  editFamily(LAYER_IDS.editStart, LAYER_IDS.editStartManual, 'start')
  editFamily(LAYER_IDS.editPortion, LAYER_IDS.editPortionManual, 'portion')
  editFamily(LAYER_IDS.editEnd, LAYER_IDS.editEndManual, 'end')

  // 6. Chemin en cours d'édition : au-dessus des segments appliqués, sans
  // clic (c'est un aperçu). Les segments manuels et la portion remplacée sont
  // en pointillés.
  regs.edits.add(LAYER_IDS.editDraft, emptyFC(), {
    type: 'line',
    filter: ['==', ['get', 'dashed'], false] as unknown as FilterSpecification,
    paint: {
      'line-color': ['get', 'color'],
      'line-width': ['get', 'width'],
      'line-opacity': 0.95,
    },
    layout: { 'line-cap': 'round', 'line-join': 'round' },
  })
  regs.edits.add(LAYER_IDS.editDraftManual, emptyFC(), {
    type: 'line',
    filter: ['==', ['get', 'dashed'], true] as unknown as FilterSpecification,
    paint: {
      'line-color': ['get', 'color'],
      'line-width': ['get', 'width'],
      'line-opacity': 0.75,
      'line-dasharray': [2, 1.4],
    },
    layout: { 'line-cap': 'butt', 'line-join': 'round' },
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
    clickHandler,
  )

  // 4. Traits des anomalies — data-driven : un layer unique porte des features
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
    clickHandler,
  )

  // 5-7. Prévisualisation de suppression — tracé gris des points supprimés,
  // pièces bleues des points conservés, vecteur jaune du substituant au-dessus.
  // Le tracé gris est plus large que la portion sélectionnée (épaissie de 4 px)
  // pour la recouvrir entièrement ; les **points** sont posés après lui (8),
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

  // 8. Points des anomalies — au-dessus de l'aperçu de suppression.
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
    clickHandler,
  )

  // 9-13. Aperçu de routage — **au-dessus** des traits d'anomalie : c'est la
  // proposition qui doit rester lisible. Le liseré blanc n'est servi qu'au
  // tracé commun (largeur de la trace) ; quand les deux tracés diffèrent, la
  // voiture est plus large et passe **sous** le vélo.
  regs.preview.add(LAYER_IDS.previewCasing, emptyFC(), {
    type: 'line',
    paint: {
      'line-color': ['get', 'color'],
      'line-width': ['get', 'width'],
      'line-opacity': ['get', 'opacity'],
    },
    layout: { 'line-cap': 'round', 'line-join': 'round' },
  })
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
  // Liseré du tracé **vélo** retenu : il doit passer au-dessus de la voiture
  // (plus large, dessous) et sous le trait vélo. Vide quand c'est la voiture
  // qui porte le liseré — celle-ci a le sien sous elle (`previewCasing`).
  regs.preview.add(LAYER_IDS.previewSelectionCasing, emptyFC(), {
    type: 'line',
    paint: {
      'line-color': ['get', 'color'],
      'line-width': ['get', 'width'],
      'line-opacity': ['get', 'opacity'],
    },
    layout: { 'line-cap': 'round', 'line-join': 'round' },
  })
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
  if (bindHandlers) {
    for (const id of CLICKABLE_IDS) {
      map.on('mouseenter', id, setPointer)
      map.on('mouseleave', id, clearPointer)
    }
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
