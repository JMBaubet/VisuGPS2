// Contrat de rendu de la vue Multiride : palette, épaisseurs et couches Mapbox.
//
// Ce fichier est partagé par la **carte** et par le **panneau des segments** :
// la couleur d'un emprunt ne dit pas seulement quelque chose sur la carte, elle
// identifie le même emprunt dans le ruban et la liste. La palette est donc
// définie ici une fois pour les deux.
//
// Charte commune aux trois cartes (`utils/mapTheme`) : la trace de fond est en
// indigo, sans liseré ; un emprunt **non sélectionné** est en **teal** avec un
// liseré blanc ; le segment **en édition** reprend les couleurs de sens de son
// édition — vert pour la référence, jaune pour l'aller, rouge pour le retour —
// et s'épaissit de 4 px. C'est aussi la palette du ruban et des libellés du
// panneau, qui annoncent donc ce que l'on verra en sélectionnant.
//
// Mapbox GL n'a pas de « panes » nommés : l'empilement est déterminé par
// l'**ordre d'ajout** des couches (bas → haut). C'est ce qui impose **trois
// couches** pour les emprunts — une par sens — plutôt qu'une couche unique aux
// couleurs pilotées par les données : la référence doit rester **sous** les
// emprunts qui la recouvrent, et Mapbox ne sait ordonner qu'entre couches.

import type {
  CircleLayerSpecification,
  ExpressionSpecification,
  FilterSpecification,
  GeoJSONSource,
  LineLayerSpecification,
  Map,
  MapLayerMouseEvent,
} from 'mapbox-gl'
import type { MultirideSens } from '../../stores/multiride'
import { MAP_COLORS, MAP_WIDTHS } from '../../utils/mapTheme'

/** Collection de features vide (source neutre avant tout rendu). */
export function emptyFC(): GeoJSON.FeatureCollection {
  return { type: 'FeatureCollection', features: [] }
}

/** Palette des emprunts et de la trace de fond. */
export const MULTIRIDE_COLORS = {
  /** Trace de fond — indigo de la charte partagée. */
  trace: MAP_COLORS.trace,
  /** Emprunt non sélectionné — teal de la charte partagée. */
  segment: MAP_COLORS.segment,
  /** Liseré des emprunts — blanc de la charte partagée. */
  casing: MAP_COLORS.casing,
  /** Édition — emprunt de référence (vert 500). */
  reference: MAP_COLORS.reference,
  /** Édition — emprunt de même sens (jaune 500). */
  aller: MAP_COLORS.aller,
  /** Édition — emprunt en sens inverse (rouge 500). */
  retour: MAP_COLORS.retour,
  /** Départ — blanc. */
  start: '#FFFFFF',
  /** Arrivée — `grey 900` (la palette Material n'a pas de noir absolu). */
  end: '#212121',
} as const

/**
 * Épaisseurs et opacités de la spécification (§F-11) : la référence est le
 * trait le plus épais, et l'épaisseur décroissante distingue les sens même sur
 * une capture sans légende. Toutes dépassent la trace de fond (5 px) pour
 * rester visibles par-dessus.
 */
export const MULTIRIDE_STYLE = {
  traceWidth: MAP_WIDTHS.trace,
  referenceWidth: 9,
  allerWidth: 7,
  retourWidth: 6,
  referenceOpacity: 0.85,
  passageOpacity: 0.95,
  /** Opacité d'un segment écarté par l'utilisateur (faux positif). */
  falsePositiveOpacity: 0.15,
} as const

/** Sources de la carte. */
export const SOURCE_IDS = {
  trace: 'mrl-trace',
  passages: 'mrl-passages',
} as const

/** Identifiants des couches, dans l'ordre d'empilement (bas → haut). */
export const LAYER_IDS = {
  trace: 'mrl-trace-line',
  passagesCasing: 'mrl-passages-casing',
  reference: 'mrl-passage-reference',
  aller: 'mrl-passage-aller',
  retour: 'mrl-passage-retour',
  traceEnds: 'mrl-trace-ends',
} as const

/** Les trois couches d'emprunts, dans leur ordre d'empilement. */
export const PASSAGE_LAYER_IDS: string[] = [
  LAYER_IDS.reference,
  LAYER_IDS.aller,
  LAYER_IDS.retour,
]

/** Style de carte et vue de repli (comme les autres cartes de l'application). */
export const MULTIRIDE_MAP_STYLE = 'mapbox://styles/mapbox/outdoors-v12'
export const MULTIRIDE_MAP_CENTER: [number, number] = [2.6, 46.6]
export const MULTIRIDE_MAP_ZOOM = 6

/** Couleur d'un emprunt selon son sens. */
export function sensColor(sens: MultirideSens): string {
  if (sens === 'reference') return MULTIRIDE_COLORS.reference
  return sens === 'aller' ? MULTIRIDE_COLORS.aller : MULTIRIDE_COLORS.retour
}

/** Libellé utilisateur d'un sens. */
export function sensLabel(sens: MultirideSens): string {
  if (sens === 'reference') return 'Référence'
  return sens === 'aller' ? 'Aller' : 'Retour'
}

/** Épaisseur de trait d'un emprunt selon son sens. */
export function sensWidth(sens: MultirideSens): number {
  if (sens === 'reference') return MULTIRIDE_STYLE.referenceWidth
  return sens === 'aller' ? MULTIRIDE_STYLE.allerWidth : MULTIRIDE_STYLE.retourWidth
}

/**
 * Filtre d'une couche d'emprunts : une couche par sens, pour que la référence
 * reste sous les emprunts qui la recouvrent.
 */
function sensFilter(sens: MultirideSens): FilterSpecification {
  return ['==', ['get', 'sens'], sens] as unknown as FilterSpecification
}

/**
 * Opacité de la couche : réduite pour un emprunt appartenant à un segment que
 * l'utilisateur a écarté.
 */
function opacityExpression(defaultOpacity: number): ExpressionSpecification {
  return [
    'case',
    ['boolean', ['get', 'fauxPositif'], false],
    MULTIRIDE_STYLE.falsePositiveOpacity,
    defaultOpacity,
  ] as unknown as ExpressionSpecification
}

/**
 * Couleur d'une couche d'emprunts : teal tant que le segment n'est pas
 * sélectionné, couleur de sens de son édition quand il l'est.
 */
function paintColorExpression(sens: MultirideSens): ExpressionSpecification {
  return [
    'case',
    ['boolean', ['get', 'selected'], false],
    sensColor(sens),
    MULTIRIDE_COLORS.segment,
  ] as unknown as ExpressionSpecification
}

/**
 * Épaisseur réactive de la couche : la portion sélectionnée s'épaissit de 4 px,
 * et le survol ajoute 3 px de plus (spécification §F-13), via l'état de feature
 * — la donnée n'est pas retouchée.
 */
function paintWidthExpression(): ExpressionSpecification {
  const selected = ['get', 'selectedWidth']
  const nominal = ['get', 'width']
  return [
    '+',
    ['case', ['boolean', ['get', 'selected'], false], selected, nominal],
    ['case', ['boolean', ['feature-state', 'hover'], false], 3, 0],
  ] as unknown as ExpressionSpecification
}

/** Épaisseur du liseré : il suit la largeur de la portion, sélection comprise. */
function casingWidthExpression(): ExpressionSpecification {
  return [
    'case',
    ['boolean', ['get', 'selected'], false],
    ['get', 'selectedCasingWidth'],
    ['get', 'casingWidth'],
  ] as unknown as ExpressionSpecification
}

/** Traits ronds aux extrémités : une trace n'a pas d'angle vif. */
const LINE_LAYOUT = { 'line-cap': 'round', 'line-join': 'round' } as const

/** Poignées d'interaction posées sur les couches d'emprunts. */
export interface MultirideMapHandlers {
  /** Clic sur un emprunt : popup et sélection du segment. */
  onClick: (e: MapLayerMouseEvent) => void
  /** Entrée du pointeur : épaississement. */
  onEnter: (e: MapLayerMouseEvent) => void
  /** Sortie du pointeur : retour au trait nominal. */
  onLeave: (e: MapLayerMouseEvent) => void
}

/**
 * Crée les sources et les couches de la carte, dans l'ordre d'empilement :
 * trace de fond, puis référence, aller et retour, puis les bornes de la trace.
 *
 * Idempotente : un second appel après un `load` sans destruction préalable est
 * sans effet.
 */
export function initMultirideLayers(map: Map, handlers: MultirideMapHandlers): void {
  if (map.getSource(SOURCE_IDS.trace)) return

  map.addSource(SOURCE_IDS.trace, { type: 'geojson', data: emptyFC() })
  map.addSource(SOURCE_IDS.passages, { type: 'geojson', data: emptyFC() })

  const traceLayer: LineLayerSpecification = {
    id: LAYER_IDS.trace,
    type: 'line',
    source: SOURCE_IDS.trace,
    filter: ['==', ['get', 'kind'], 'trace'] as unknown as FilterSpecification,
    layout: LINE_LAYOUT,
    paint: {
      'line-color': MULTIRIDE_COLORS.trace,
      'line-width': MULTIRIDE_STYLE.traceWidth,
      'line-opacity': 0.9,
    },
  }
  map.addLayer(traceLayer)

  // Liseré blanc commun aux emprunts : **une seule couche**, sous les trois
  // couches de sens, dont l'épaisseur suit chaque portion (sélection comprise)
  // et l'opacité celle du segment — un faux positif est estompé, liseré compris.
  const casingLayer: LineLayerSpecification = {
    id: LAYER_IDS.passagesCasing,
    type: 'line',
    source: SOURCE_IDS.passages,
    layout: LINE_LAYOUT,
    paint: {
      'line-color': MULTIRIDE_COLORS.casing,
      'line-width': casingWidthExpression(),
      'line-opacity': opacityExpression(0.9),
    },
  }
  map.addLayer(casingLayer)

  // Les emprunts, du plus épais au plus fin : la référence passe **sous** les
  // emprunts qui la recouvrent.
  for (const layerId of PASSAGE_LAYER_IDS) {
    const sens: MultirideSens =
      layerId === LAYER_IDS.reference
        ? 'reference'
        : layerId === LAYER_IDS.aller
          ? 'aller'
          : 'retour'
    const layer: LineLayerSpecification = {
      id: layerId,
      type: 'line',
      source: SOURCE_IDS.passages,
      filter: sensFilter(sens),
      layout: LINE_LAYOUT,
      paint: {
        'line-color': paintColorExpression(sens),
        'line-width': paintWidthExpression(),
        'line-opacity': opacityExpression(
          sens === 'reference'
            ? MULTIRIDE_STYLE.referenceOpacity
            : MULTIRIDE_STYLE.passageOpacity,
        ),
      },
    }
    map.addLayer(layer)
  }

  // Bornes de la trace : dessus, elles ne doivent pas être recouvertes.
  // Filtre explicite obligatoire : Mapbox dessine un cercle à chaque coordonnée
  // de la source, donc sans ce filtre chaque sommet de la trace en reçoit un.
  const endsLayer: CircleLayerSpecification = {
    id: LAYER_IDS.traceEnds,
    type: 'circle',
    source: SOURCE_IDS.trace,
    // Ne dessiner QUE le départ et l'arrivée : la source mêle la trace complète
    // (LineString) et ses deux bornes (Point).
    filter: ['in', ['get', 'kind'], ['literal', ['start', 'end']]] as unknown as FilterSpecification,
    paint: {
      'circle-radius': 6,
      'circle-color': [
        'case',
        ['==', ['get', 'kind'], 'start'],
        MULTIRIDE_COLORS.start,
        MULTIRIDE_COLORS.end,
      ] as unknown as ExpressionSpecification,
      'circle-stroke-color': '#FFFFFF',
      'circle-stroke-width': 2,
    },
  }
  map.addLayer(endsLayer)

  for (const layerId of PASSAGE_LAYER_IDS) {
    map.on('click', layerId, handlers.onClick)
    map.on('mouseenter', layerId, handlers.onEnter)
    map.on('mouseleave', layerId, handlers.onLeave)
  }
}

/** Met à jour la trace de fond et ses bornes. */
export function setTraceData(
  map: Map,
  trace: GeoJSON.FeatureCollection,
  ends: GeoJSON.FeatureCollection,
): void {
  const source = map.getSource(SOURCE_IDS.trace) as GeoJSONSource | undefined
  if (!source) return
  // Une seule source porte la trace et ses bornes : les deux rendus sont
  // fusionnés, chaque feature portant son `kind`.
  source.setData({
    type: 'FeatureCollection',
    features: [...trace.features, ...ends.features],
  })
}

/** Met à jour les emprunts rendus. */
export function setPassageData(map: Map, passages: GeoJSON.FeatureCollection): void {
  const source = map.getSource(SOURCE_IDS.passages) as GeoJSONSource | undefined
  if (source) source.setData(passages)
}
