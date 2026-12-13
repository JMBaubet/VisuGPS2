/**
 * Modèle des **étiquettes SVG** de la vue d'édition caméra.
 *
 * Une étiquette est un panneau posé à une distance du parcours, affiché de
 * `pre_m` avant son ancre à `post_m` après. Contrairement aux keyframes et aux
 * pauses, **plusieurs étiquettes peuvent partager une même distance** :
 * l'identité est donc un `id` (UUID), pas la distance.
 *
 * Ce module est pur (aucune dépendance UI) : types, bornes et recherches
 * utilisées par le store `labels` et les composants de la vue.
 */

import type { LabelOrientation } from './labelGeometry'

export type { LabelOrientation }

/** Fenêtre de pré/post-visualisation maximale (m). */
export const LABEL_PREPOST_MAX_M = 5000
/** Pas de réglage des fenêtres pré/post (m). */
export const LABEL_PREPOST_STEP_M = 100
/** Zoom de rendu minimal (%). */
export const LABEL_ZOOM_MIN_PCT = 50
/** Zoom de rendu maximal (%). */
export const LABEL_ZOOM_MAX_PCT = 250
/** Pas de réglage du zoom (%). */
export const LABEL_ZOOM_STEP_PCT = 10
/** Zoom de rendu par défaut (%). */
export const LABEL_ZOOM_DEFAULT_PCT = 100
/** Tolérance (m) pour considérer le curseur « sur » une ancre. */
export const LABEL_ANCHOR_EPSILON_M = 1
/** Tolérance (m) de la navigation entre ancres. */
export const LABEL_NAV_EPSILON_M = 0.5

/** Origine d'une étiquette générée automatiquement. */
export type LabelAutoKind = 'start' | 'end' | 'distance'

/** Une étiquette posée sur la trace. */
export interface TraceLabel {
  /** Identifiant unique (plusieurs étiquettes par distance sont permises). */
  id: string
  /**
   * Origine automatique (`start`, `end`, `distance`), ou absente pour une
   * étiquette posée manuellement. Une étiquette automatique est régénérée par
   * le paramétrage et n'est pas éditable dans le widget.
   */
  auto?: LabelAutoKind
  /** Distance cumulée de l'ancre depuis le départ (m). */
  distance_from_start_m: number
  /**
   * Coordonnée géographique de la pointe, quand l'étiquette est déplacée
   * **hors de la trace**. Absente : la pointe se pose sur le parcours à
   * `distance_from_start_m`.
   */
  lng?: number
  lat?: number
  /** Sous-dossier du catalogue fusionné ('' pour la racine). */
  folder: string
  /** Nom de fichier sans `__<orientation>.svg` (ex. `start__green__500`). */
  base: string
  /** Variante de la queue. */
  orientation: LabelOrientation
  /** Affichage `pre_m` mètres avant l'ancre. */
  pre_m: number
  /** Affichage `post_m` mètres après l'ancre. */
  post_m: number
  /** Zoom de rendu (%), 50..250 par pas de 10. */
  zoom_pct: number
}

/** Jeu d'étiquettes d'une source de trace. */
export interface LabelSet {
  trace_id: string
  labels: TraceLabel[]
}

/** Une entrée du catalogue SVG (variante `center` pour l'aperçu). */
export interface LabelCatalogEntry {
  folder: string
  base: string
  svg: string
}

/** Catalogue fusionné renvoyé par `get_etiquettes_catalog`. */
export interface LabelCatalog {
  /** Sous-dossiers relatifs (`''` = racine), triés. */
  folders: string[]
  labels: LabelCatalogEntry[]
}

/** Fenêtre de visibilité d'une étiquette (m). */
export function labelWindow(label: TraceLabel): { fromM: number; toM: number } {
  return {
    fromM: label.distance_from_start_m - label.pre_m,
    toM: label.distance_from_start_m + label.post_m,
  }
}

/** Borne une fenêtre pré/post à 0..5000 m, arrondie au pas de 100 m. */
export function clampPrePost(value: number, fallback = 0): number {
  if (!Number.isFinite(value)) return fallback
  const stepped = Math.round(value / LABEL_PREPOST_STEP_M) * LABEL_PREPOST_STEP_M
  return Math.min(LABEL_PREPOST_MAX_M, Math.max(0, stepped))
}

/** Borne un zoom de rendu à 50..250 %, arrondi au pas de 10 %. */
export function clampZoomPct(value: number, fallback = LABEL_ZOOM_DEFAULT_PCT): number {
  if (!Number.isFinite(value)) return fallback
  const stepped = Math.round(value / LABEL_ZOOM_STEP_PCT) * LABEL_ZOOM_STEP_PCT
  return Math.min(LABEL_ZOOM_MAX_PCT, Math.max(LABEL_ZOOM_MIN_PCT, stepped))
}

/** Étiquettes visibles à une distance donnée (fenêtres pré/post incluses). */
export function labelsVisibleAt(labels: TraceLabel[], distanceM: number): TraceLabel[] {
  return labels.filter(label => {
    const { fromM, toM } = labelWindow(label)
    return distanceM >= fromM && distanceM <= toM
  })
}

/**
 * Étiquette dont l'ancre est sous le curseur (tolérance `epsilonM`).
 *
 * En cas de superposition, la première du jeu (tri par distance) est retenue ;
 * l'éditeur cible les autres par leur `id`.
 */
export function findLabelAt(
  labels: TraceLabel[],
  distanceM: number,
  epsilonM: number = LABEL_ANCHOR_EPSILON_M,
): TraceLabel | null {
  return (
    labels.find(
      label => Math.abs(label.distance_from_start_m - distanceM) <= epsilonM,
    ) ?? null
  )
}

/** Étiquette dont l'ancre suit strictement le curseur, ou null. */
export function findNextLabel(
  labels: TraceLabel[],
  distanceM: number,
): TraceLabel | null {
  let best: TraceLabel | null = null
  for (const label of labels) {
    if (label.distance_from_start_m <= distanceM + LABEL_NAV_EPSILON_M) continue
    if (!best || label.distance_from_start_m < best.distance_from_start_m) {
      best = label
    }
  }
  return best
}

/** Étiquette dont l'ancre précède strictement le curseur, ou null. */
export function findPrevLabel(
  labels: TraceLabel[],
  distanceM: number,
): TraceLabel | null {
  let best: TraceLabel | null = null
  for (const label of labels) {
    if (label.distance_from_start_m >= distanceM - LABEL_NAV_EPSILON_M) continue
    if (!best || label.distance_from_start_m > best.distance_from_start_m) {
      best = label
    }
  }
  return best
}

/** Identifiant d'étiquette (UUID si disponible). */
export function createLabelId(): string {
  if (typeof crypto !== 'undefined' && typeof crypto.randomUUID === 'function') {
    return crypto.randomUUID()
  }
  // Repli : identifiant aléatoire suffisamment unique pour une édition locale.
  return `lbl-${Date.now().toString(36)}-${Math.random().toString(36).slice(2, 10)}`
}
