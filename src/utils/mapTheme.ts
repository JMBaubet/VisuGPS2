// Charte de rendu commune aux cartes des vues Audit, Multiride et Altimétrie.
//
// Une même lecture d'une vue à l'autre : la **trace GPX de fond** est en
// indigo ; les **portions en examen** (anomalie, emprunt, montée, tunnel) sont
// en teal **sans liseré** ; la portion **en édition** reprend la couleur de son
// édition, s'épaissit de 4 px et reçoit un **liseré blanc** qui la détache du
// fond, dessinée au-dessus.
//
// Exception assumée à la règle des utilitaires purs : `applyMapRelief` manipule
// la carte Mapbox qui lui est passée, comme `mapPins.ts` fabrique un canvas.
// Aucun état global ni accès réseau n'y est lu.

import type { Map, PaddingOptions } from 'mapbox-gl'

/** Palette de la charte (Material Design, nuances 500). */
export const MAP_COLORS = {
  /** Trace GPX de fond — indigo 500. */
  trace: '#3F51B5',
  /** Portion en examen non sélectionnée — teal 500. */
  segment: '#009688',
  /** Édition Multiride — emprunt de référence (vert 500). */
  reference: '#4CAF50',
  /** Validation d'un segment (routage appliqué, tunnel/montée examinée). */
  validated: '#4CAF50',
  /** Édition Multiride — emprunt de même sens (jaune ambre, lisible en libellé). */
  aller: '#F9A825',
  /** Édition Multiride — emprunt en sens inverse (rouge 500). */
  retour: '#F44336',
  /** Édition Altimétrie — tunnel sélectionné (violet 500). */
  edition: '#9C27B0',
} as const

/** Épaisseurs de la charte. */
export const MAP_WIDTHS = {
  /** Trace GPX de fond. */
  trace: 5,
  /** Épaississement d'une portion en édition. */
  selectionExtra: 4,
  /** Débord du liseré blanc de la portion en édition, en pixels. */
  casingExtra: 4,
} as const

/** Épaisseur d'une portion en édition, de cette épaisseur nominale. */
export function selectionWidth(width: number): number {
  return width + MAP_WIDTHS.selectionExtra
}

/** Épaisseur du liseré blanc de la portion en édition (trait + 4 px). */
export function casingWidth(width: number): number {
  return width + MAP_WIDTHS.casingExtra
}

/** Marge laissée de chaque côté : 10 % → la sélection occupe 80 % du cadre. */
export const FRAME_MARGIN_RATIO = 0.1

/** Zones du cadre occupées par un panneau fixe (pixels). */
export interface FrameInsets {
  top?: number
  right?: number
  bottom?: number
  left?: number
}

/**
 * Paddings de `fitBounds` pour qu'une emprise occupe **80 %** de l'espace
 * utile de la carte.
 *
 * Les réserves fixes (panneau d'action, widget de profil) sont retirées du
 * cadre avant calcul : la marge de 10 % porte sur ce qui reste réellement
 * visible, puis la réserve est reversée dans le padding du côté concerné.
 */
export function framePadding(
  container: { clientWidth: number; clientHeight: number },
  insets: FrameInsets = {},
): PaddingOptions {
  const top = insets.top ?? 0
  const right = insets.right ?? 0
  const bottom = insets.bottom ?? 0
  const left = insets.left ?? 0

  const usableWidth = Math.max(0, container.clientWidth - left - right)
  const usableHeight = Math.max(0, container.clientHeight - top - bottom)

  return {
    top: Math.round(top + usableHeight * FRAME_MARGIN_RATIO),
    right: Math.round(right + usableWidth * FRAME_MARGIN_RATIO),
    bottom: Math.round(bottom + usableHeight * FRAME_MARGIN_RATIO),
    left: Math.round(left + usableWidth * FRAME_MARGIN_RATIO),
  }
}

/** Source raster-dem du relief, partagée par les trois cartes. */
export const MAP_TERRAIN_SOURCE = 'map-terrain'
/** Tuiles de relief Mapbox. */
export const MAP_TERRAIN_TILES = 'mapbox://mapbox.terrain-rgb'
/** Inclinaison appliquée en mode 3D. */
export const MAP_3D_PITCH = 60
/** Exagération du relief. */
export const MAP_TERRAIN_EXAGGERATION = 1.5

/**
 * Active ou coupe le relief 3D : source DEM, terrain et inclinaison.
 *
 * À appeler après le chargement du style, et de nouveau après chaque
 * `setStyle` (Mapbox efface la source et le terrain avec le style). La durée
 * vaut 0 au montage pour ne pas animer l'ouverture de la vue.
 */
export function applyMapRelief(map: Map, enabled: boolean, duration = 600): void {
  if (enabled) {
    if (!map.getSource(MAP_TERRAIN_SOURCE)) {
      map.addSource(MAP_TERRAIN_SOURCE, {
        type: 'raster-dem',
        url: MAP_TERRAIN_TILES,
        tileSize: 512,
        maxzoom: 14,
      })
    }
    map.setTerrain({
      source: MAP_TERRAIN_SOURCE,
      exaggeration: MAP_TERRAIN_EXAGGERATION,
    })
    map.easeTo({ pitch: MAP_3D_PITCH, duration })
    return
  }

  map.setTerrain(null)
  map.easeTo({ pitch: 0, duration })
}
