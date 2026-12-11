/**
 * Modèle et helpers purs des **pauses caméra** (vue d'édition).
 *
 * Une pause est un arrêt du parcours à une distance donnée, avec une durée
 * (0 = infinie) et un état caméra propre. Ce module ne dépend d'aucune API UI
 * (Vue, Vuetify, Mapbox) : il peut être consommé par les stores, les
 * composants et la machine de lecture.
 *
 * Les helpers supposent la liste **triée par distance croissante** (le store
 * `pauses` garantit ce tri au chargement et à l'insertion).
 */

import type { CamState } from './keyframeGenerator'

/** Durée maximale d'une pause (s). */
export const PAUSE_MAX_DURATION_S = 60

/** Durée par défaut d'une nouvelle pause (s). */
export const DEFAULT_PAUSE_DURATION_S = 5

/** Tolérance (m) pour considérer le curseur « sur » une pause. */
export const PAUSE_EPSILON_M = 1

/** Tolérance (m) de la navigation précédent / suivant. */
export const PAUSE_NAV_EPSILON_M = 0.5

/** Pause caméra persistée dans `pauses.json`. */
export interface TracePause {
  /** Distance cumulée de l'arrêt le long de la trace (m). */
  distance_from_start_m: number
  /** Durée de l'arrêt en secondes entières, 0 = pause infinie. */
  duration_s: number
  /** Point de vue de la caméra pendant l'arrêt. */
  cam: CamState
}

/** Contenu du fichier `pauses.json` d'une source de trace. */
export interface PauseSet {
  trace_id: string
  pauses: TracePause[]
}

/** Borne une durée au domaine 0..60 s, arrondie à la seconde. */
export function clampPauseDuration(value: number): number {
  if (!Number.isFinite(value)) return DEFAULT_PAUSE_DURATION_S
  return Math.min(PAUSE_MAX_DURATION_S, Math.max(0, Math.round(value)))
}

/** Pause située à `distanceM` (tolérance `epsilonM`), ou `null`. */
export function findPauseAt(
  pauses: TracePause[],
  distanceM: number,
  epsilonM = PAUSE_EPSILON_M,
): TracePause | null {
  return (
    pauses.find(
      p => Math.abs(p.distance_from_start_m - distanceM) <= epsilonM,
    ) ?? null
  )
}

/** Première pause strictement après `distanceM` (tolérance), ou `null`. */
export function findNextPause(
  pauses: TracePause[],
  distanceM: number,
  epsilonM = PAUSE_NAV_EPSILON_M,
): TracePause | null {
  return (
    pauses.find(p => p.distance_from_start_m > distanceM + epsilonM) ?? null
  )
}

/**
 * Première pause **strictement après** `distanceM`, sans tolérance de
 * navigation. Sert à la détection de franchissement pendant la lecture : une
 * pause située juste devant le curseur doit être franchie, pas sautée.
 */
export function findPauseAhead(
  pauses: TracePause[],
  distanceM: number,
): TracePause | null {
  return pauses.find(p => p.distance_from_start_m > distanceM) ?? null
}

/** Dernière pause strictement avant `distanceM` (tolérance), ou `null`. */
export function findPrevPause(
  pauses: TracePause[],
  distanceM: number,
  epsilonM = PAUSE_NAV_EPSILON_M,
): TracePause | null {
  let previous: TracePause | null = null
  for (const pause of pauses) {
    if (pause.distance_from_start_m < distanceM - epsilonM) previous = pause
    else break
  }
  return previous
}

/**
 * Easing entrée-sortie cubique (0 → 1) des transitions de pause : départ et
 * arrivée en douceur, sans saut de vitesse.
 */
export function easeInOutCubic(t: number): number {
  return t < 0.5 ? 4 * t * t * t : 1 - Math.pow(-2 * t + 2, 3) / 2
}
