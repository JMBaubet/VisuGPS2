/**
 * Avancement de l'édition caméra d'une trace, mesuré sur les keyframes.
 *
 * Un segment est validé quand le keyframe dont il part porte `locked`. Le taux
 * d'une édition est donc `verrouillés / (keyframes − 1)` : le dernier keyframe
 * ne porte pas de segment. Les deux ratios d'écran disposent de fichiers
 * distincts (`*_169.json`, `*_43.json`) et d'éditions indépendantes ; les
 * appelants qui doivent protéger l'ensemble du travail retiennent le maximum
 * des deux (voir la vue Audit).
 */

import { useKeyframesStore } from '../stores/keyframes'
import type { ViewportAspect } from '../algorithms/keyframeGenerator'
import type { TraceVariant } from '../stores/traces'

/** Ratios persistés de l'édition caméra, dans l'ordre de lecture. */
export const EDITION_ASPECTS: ViewportAspect[] = ['16:9', '4:3']

/**
 * Taux de segments verrouillés (0..1) sur un ou plusieurs ratios.
 *
 * Tolérant : un fichier absent, illisible ou trop court compte pour 0. Sans
 * aspect fourni, mesure les deux ratios et renvoie le maximum. Le store
 * `loadKeyframes` absorbe déjà les erreurs d'E/S et renvoie `null`.
 */
export async function loadEditionRatio(
  traceId: string,
  aspects: ViewportAspect[] = EDITION_ASPECTS,
  variant: TraceVariant = 'main',
): Promise<number> {
  const keyframesStore = useKeyframesStore()
  let max = 0
  for (const aspect of aspects) {
    const set = await keyframesStore.loadKeyframes(traceId, aspect, variant)
    if (!set || set.keyframes.length < 2) continue
    const locked = set.keyframes.filter((keyframe) => keyframe.locked).length
    const ratio = locked / (set.keyframes.length - 1)
    if (ratio > max) max = ratio
  }
  return max
}
