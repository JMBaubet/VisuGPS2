/**
 * Étiquettes **automatiques** : Départ, Distance, Arrivée.
 *
 * Module pur (aucune dépendance UI) qui transforme le paramétrage
 * `Edition.Etiquettes.{Depart,Distance,Arrivee}.*` en une liste de
 * spécifications d'étiquettes, prêtes à être créées par le store.
 *
 * - Départ : une étiquette à la distance 0 ;
 * - Arrivée : une étiquette à la distance totale ;
 * - Distance : un palier tous les 10 km, **strictement avant l'arrivée**
 *   (marge `AUTO_END_MARGIN_M`). Le modèle choisi (`km-10__couleur__niveau`)
 *   fournit la couleur et le niveau ; seul le préfixe `km-<n>` est remplacé.
 */

import {
  clampPrePost,
  clampZoomPct,
  type LabelAutoKind,
  type LabelOrientation,
} from './labels'

/** Configuration d'un set automatique (issue des paramètres). */
export interface AutoLabelSettings {
  folder: string
  base: string
  orientation: LabelOrientation
  preM: number
  postM: number
  zoomPct: number
}

/** Spécification d'une étiquette à créer. */
export interface AutoLabelSpec {
  distance_from_start_m: number
  folder: string
  base: string
  orientation: LabelOrientation
  pre_m: number
  post_m: number
  zoom_pct: number
}

/** Pas des étiquettes de distance (m). */
export const AUTO_DISTANCE_STEP_M = 10_000
/** Premier palier de distance (km). */
export const AUTO_FIRST_DISTANCE_KM = 10
/** Marge (m) avant l'arrivée : pas de palier dans cette zone. */
export const AUTO_END_MARGIN_M = 50

/**
 * Dérive la base d'un palier à partir du modèle `km-<n>__…`.
 *
 * @returns La base `km-<km>__…`, ou `null` si le modèle n'est pas `km-*`.
 */
export function deriveDistanceBase(modelBase: string, km: number): string | null {
  if (!/^km-\d+/.test(modelBase)) return null
  return modelBase.replace(/^km-\d+/, `km-${km}`)
}

/**
 * Construit les spécifications d'un set automatique.
 *
 * @param kind            Origine (`start`, `end`, `distance`).
 * @param settings        Paramétrage du set (base vide = set inactif).
 * @param totalDistanceM  Longueur de la trace (m).
 */
export function buildAutoLabelSpecs(
  kind: LabelAutoKind,
  settings: AutoLabelSettings,
  totalDistanceM: number,
): AutoLabelSpec[] {
  if (!settings.base) return []

  const common = {
    folder: settings.folder,
    orientation: settings.orientation,
    pre_m: clampPrePost(settings.preM),
    post_m: clampPrePost(settings.postM),
    zoom_pct: clampZoomPct(settings.zoomPct),
  }

  if (kind === 'start') {
    // Le départ est au début de la trace : aucune pré-visualisation.
    return [{ distance_from_start_m: 0, base: settings.base, ...common, pre_m: 0 }]
  }

  if (kind === 'end') {
    if (totalDistanceM <= 0) return []
    // L'arrivée est à la fin de la trace : aucune post-visualisation.
    return [
      { distance_from_start_m: totalDistanceM, base: settings.base, ...common, post_m: 0 },
    ]
  }

  const specs: AutoLabelSpec[] = []
  const limit = totalDistanceM - AUTO_END_MARGIN_M
  const stepKm = AUTO_DISTANCE_STEP_M / 1000
  for (let km = AUTO_FIRST_DISTANCE_KM; km * 1000 <= limit; km += stepKm) {
    const base = deriveDistanceBase(settings.base, km)
    if (!base) break
    specs.push({ distance_from_start_m: km * 1000, base, ...common })
  }
  return specs
}
