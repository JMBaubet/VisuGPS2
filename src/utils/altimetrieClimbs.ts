/**
 * Helpers purs de manipulation des montées.
 *
 * - `constrainClimbBound` applique les contraintes de déplacement du prototype :
 *   pas de chevauchement (1 m entre montées) et longueur minimale de 50 m. Une
 *   montée **fusionnée** est bornée en outre par ses sous-montées : l'enveloppe
 *   ne peut pas empiéter sur la première ni sur la dernière.
 * - `applyClimbEnvelope` applique l'enveloppe à une montée : ses bornes, et
 *   celles des sous-montées d'une montée fusionnée, qui ne sont que son union.
 * - `nearestDistanceKm` accroche une borne aux **points de la trace** — le même
 *   espace de distances cumulées que le backend, jamais le profil (50 m).
 * - `climbToEdit` projette l'état persisté vers la forme envoyée à
 *   `altimetrie_preview` / `altimetrie_save` ; le backend recalcule toutes les
 *   métriques et ne fait jamais confiance aux valeurs dérivées.
 */

import type {
  AltimetrieClimb,
  AltimetrieClimbEdit,
  AltimetrieProfilePoint,
} from '../stores/altimetrie'

export type ClimbHandle = 'valley' | 'summit'

/** Distance minimale entre deux montées (km) — 1 m. */
const MIN_GAP_KM = 0.001
/** Longueur minimale d'une montée (km) — 50 m. */
export const MIN_CLIMB_LENGTH_KM = 0.05

/**
 * Contraint une borne de montée.
 *
 * La montée est repérée par son identifiant dans la liste **triée par
 * `startKm`** ; ses voisines immédiates bornent le déplacement. Une borne de
 * vallée ne peut pas dépasser le sommet moins 50 m ; une borne de sommet ne
 * peut pas précéder la vallée plus 50 m.
 *
 * Pour une montée **fusionnée**, l'enveloppe ne peut pas non plus dépasser la
 * première sous-montée (vallée) ni précéder la dernière (sommet) : c'est leur
 * union, et l'enveloppe ne doit pas la contredire.
 */
export function constrainClimbBound(
  climbs: AltimetrieClimb[],
  climbId: number,
  handle: ClimbHandle,
  km: number,
  totalKm: number,
): number {
  const sorted = [...climbs].sort((a, b) => a.startKm - b.startKm)
  const index = sorted.findIndex(climb => climb.id === climbId)
  if (index === -1) return km

  const climb = sorted[index]
  const previous = index > 0 ? sorted[index - 1] : null
  const next = index < sorted.length - 1 ? sorted[index + 1] : null
  const minKm = previous ? previous.endKm + MIN_GAP_KM : 0
  const maxKm = next ? next.startKm - MIN_GAP_KM : totalKm

  if (handle === 'valley') {
    const firstPart = climb.mergedParts?.[0] ?? null
    const limit = Math.min(
      climb.endKm - MIN_CLIMB_LENGTH_KM,
      firstPart ? firstPart.endKm - MIN_CLIMB_LENGTH_KM : Infinity,
    )
    return Math.max(minKm, Math.min(limit, km))
  }

  const parts = climb.mergedParts
  const lastPart = parts && parts.length > 0 ? parts[parts.length - 1] : null
  const limit = Math.max(
    climb.startKm + MIN_CLIMB_LENGTH_KM,
    lastPart ? lastPart.startKm + MIN_CLIMB_LENGTH_KM : -Infinity,
  )
  return Math.max(limit, Math.min(maxKm, km))
}

/**
 * Applique une enveloppe à une montée : ses bornes, **et** pour une montée
 * fusionnée la première sous-montée (qui suit la vallée) et la dernière (qui
 * suit le sommet).
 *
 * Les bornes de la montée elle-même font partie du contrat : c'est ce que
 * l'édition envoie au backend. Les oublier — ne déplacer que les sous-montées —
 * rendrait l'ancienne enveloppe à l'aperçu, et la borne reviendrait à son point
 * d'origine au relâchement.
 */
export function applyClimbEnvelope(
  climb: AltimetrieClimb,
  startKm: number,
  endKm: number,
): AltimetrieClimb {
  const parts = climb.mergedParts
  if (!climb.isMerged || !parts || parts.length === 0) {
    return { ...climb, startKm, endKm }
  }
  const lastIndex = parts.length - 1
  return {
    ...climb,
    startKm,
    endKm,
    mergedParts: parts.map((part, index) => {
      if (index === 0) return { ...part, startKm }
      if (index === lastIndex) return { ...part, endKm }
      return part
    }),
  }
}

/**
 * Applique une borne déplacée à une montée, pour l'aperçu pendant le glissement.
 *
 * Les métriques sont recalculées depuis le profil affiché : longueur, D+
 * (somme des dénivelées positives), pentes et altitudes de début/fin. Le
 * backend revalide et arrondit les bornes au relâchement ; cet aperçu ne sert
 * qu'à faire réagir la carte et la liste en temps réel.
 */
export function applyClimbBounds(
  climb: AltimetrieClimb,
  startKm: number,
  endKm: number,
  profile: AltimetrieProfilePoint[],
  totalDistanceM: number,
): AltimetrieClimb {
  const first = profile[0]
  const last = profile[profile.length - 1]
  if (!first || !last) return climb

  const minKm = first.d / 1000
  const maxKm = last.d / 1000
  const start = Math.max(minKm, Math.min(maxKm, Math.min(startKm, endKm)))
  const end = Math.max(minKm, Math.min(maxKm, Math.max(startKm, endKm)))
  const lengthM = (end - start) * 1000
  if (lengthM <= 0) return climb

  const startM = start * 1000
  const endM = end * 1000
  const dPlus = positiveElevationGain(profile, startM, endM)
  const totalM = totalDistanceM > 0 ? totalDistanceM : last.d

  return {
    ...applyClimbEnvelope(climb, start, end),
    startKm: round(start, 4),
    endKm: round(end, 4),
    startProgress: round(startM / totalM, 5),
    endProgress: round(endM / totalM, 5),
    dPlusM: Math.round(dPlus),
    avgSlopePct: round((dPlus / lengthM) * 100, 2),
    altStartM: round(elevationAt(profile, startM), 1),
    altEndM: round(elevationAt(profile, endM), 1),
  }
}

/**
 * Distance cumulée la plus proche d'une distance demandée, bornée à
 * `[minKm, maxKm]`.
 *
 * C'est l'accrochage « au point » des montées : la borne retenue est la
 * distance d'un **point de la trace** — le même espace de distances que le
 * backend (`find_idx_at_dist`), donc une borne renvoyée telle quelle par
 * l'aperçu. Surtout pas le profil : il n'est échantillonné que tous les 50 m,
 * et un petit glissement reviendrait au point d'origine.
 *
 * La plage est celle des contraintes de déplacement : l'accrochage ne doit pas
 * les franchir. Sans point dans la plage, la valeur demandée est rendue telle
 * quelle.
 */
export function nearestDistanceKm(
  distances: readonly number[],
  km: number,
  minKm = 0,
  maxKm = Number.POSITIVE_INFINITY,
): number {
  const count = distances.length
  if (count === 0) return km

  const targetM = km * 1000
  const floorM = Math.max(minKm * 1000, distances[0])
  const ceilM = Math.min(maxKm * 1000, distances[count - 1])
  if (ceilM < floorM) return km

  // Indices des points contenus dans la plage.
  const first = lowerBoundDistances(distances, floorM)
  if (first >= count || distances[first] > ceilM) return km
  const afterCeil = lowerBoundDistances(distances, ceilM)
  let last =
    afterCeil < count && distances[afterCeil] <= ceilM ? afterCeil : afterCeil - 1
  if (last < first) return km

  // Candidats : le point immédiatement sous la cible et celui immédiatement
  // au-dessus, chacun ramené dans la plage.
  const above = lowerBoundDistances(distances, targetM)
  const belowIndex = Math.max(first, Math.min(last, above - 1))
  const aboveIndex = Math.max(first, Math.min(last, above))
  const candidates =
    belowIndex === aboveIndex ? [belowIndex] : [belowIndex, aboveIndex]

  let best = candidates[0]
  for (const index of candidates) {
    if (
      Math.abs(distances[index] - targetM) <
      Math.abs(distances[best] - targetM)
    ) {
      best = index
    }
  }
  return distances[best] / 1000
}

/** Premier indice dont la distance cumulée atteint `targetM`. */
function lowerBoundDistances(distances: readonly number[], targetM: number): number {
  let lo = 0
  let hi = distances.length - 1
  while (lo < hi) {
    const mid = (lo + hi) >> 1
    if (distances[mid] < targetM) lo = mid + 1
    else hi = mid
  }
  return lo
}

/** Métriques du segment minimal contenant une distance. */
export interface MinimalSegmentMetrics {
  distanceM: number
  slopePct: number
  altitudeM: number
}

/**
 * Pente et altitude du segment minimal contenant une distance.
 *
 * Le segment minimal est l'intervalle entre deux points consécutifs du profil
 * affiché. La pente est calculée entre ses deux extrémités ; l'altitude
 * retournée est la moyenne des altitudes de ces deux extrémités.
 */
export function minimalSegmentAt(
  profile: AltimetrieProfilePoint[],
  distanceM: number,
): MinimalSegmentMetrics | null {
  const first = profile[0]
  const last = profile[profile.length - 1]
  if (!first || !last || profile.length < 2) return null

  const target = Math.max(first.d, Math.min(last.d, distanceM))
  let index = lowerBound(profile, target)
  if (index <= 0) index = 1

  const previous = profile[index - 1]
  const next = profile[index] ?? last
  if (!previous || !next || next.d <= previous.d) return null

  return {
    distanceM: target,
    slopePct: ((next.ele - previous.ele) / (next.d - previous.d)) * 100,
    altitudeM: (previous.ele + next.ele) / 2,
  }
}

/**
 * Fenêtre minimale du calcul de la pente maximale (m).
 *
 * Une pente calculée entre deux points consécutifs du profil dépend du pas
 * d'échantillonnage : à 25 m, un écart d'altitude de 0,1 m (précision du profil)
 * vaut 0,4 %, contre 0,2 % à 50 m. La fenêtre de 50 m stabilise la valeur quand
 * le pas change.
 */
export const MAX_SLOPE_WINDOW_M = 50

/**
 * Pente maximale d'une montée, calculée sur des fenêtres d'au moins 50 m.
 *
 * Les bornes de la montée sont interpolées pour inclure les intervalles
 * partiels ; seules les pentes positives sont retenues. Une montée plus courte
 * que 50 m est évaluée sur sa longueur entière.
 */
export function maxMinimalSlopeForClimb(
  climb: AltimetrieClimb,
  profile: AltimetrieProfilePoint[],
): number {
  const first = profile[0]
  const last = profile[profile.length - 1]
  if (!first || !last || profile.length < 2) return 0

  const startM = Math.max(first.d, climb.startKm * 1000)
  const endM = Math.min(last.d, climb.endKm * 1000)
  if (endM <= startM) return 0

  const points: { d: number; ele: number }[] = [
    { d: startM, ele: elevationAt(profile, startM) },
  ]
  const startIndex = lowerBound(profile, startM)
  const endIndex = lowerBound(profile, endM)

  for (let index = startIndex; index <= endIndex; index++) {
    const point = profile[index]
    if (!point || point.d <= startM || point.d >= endM) continue
    points.push({ d: point.d, ele: point.ele })
  }

  points.push({ d: endM, ele: elevationAt(profile, endM) })

  const span = endM - startM
  if (span <= 0) return 0

  const slopeBetween = (from: number, to: number): number => {
    const distance = to - from
    if (distance <= 0) return 0
    const slope =
      ((elevationAt(profile, to) - elevationAt(profile, from)) / distance) * 100
    return slope
  }

  // Montée plus courte que la fenêtre : la pente globale est la seule mesure
  // qui ne soit pas du bruit d'échantillonnage.
  if (span <= MAX_SLOPE_WINDOW_M) {
    return Math.max(0, slopeBetween(startM, endM))
  }

  let max = 0
  let cursor = 1
  for (let start = 0; start < points.length - 1; start++) {
    const from = points[start]
    if (!from || from.d + MAX_SLOPE_WINDOW_M > endM) break
    if (cursor <= start) cursor = start + 1
    while (
      cursor < points.length &&
      (points[cursor]?.d ?? endM) - from.d < MAX_SLOPE_WINDOW_M
    ) {
      cursor++
    }
    const to = points[Math.min(cursor, points.length - 1)]
    if (!to || to.d <= from.d) continue
    const slope = ((to.ele - from.ele) / (to.d - from.d)) * 100
    if (slope > max) max = slope
  }

  // Dernière fenêtre calée sur la fin de la montée : la boucle précédente
  // laisse de côté la queue plus courte que 50 m.
  const tailSlope = slopeBetween(endM - MAX_SLOPE_WINDOW_M, endM)
  if (tailSlope > max) max = tailSlope

  return Math.max(0, max)
}

/** Altitude interpolée du profil à une distance donnée (m). */
function elevationAt(
  profile: AltimetrieProfilePoint[],
  targetM: number,
): number {
  const first = profile[0]
  const last = profile[profile.length - 1]
  if (!first || !last) return 0
  if (targetM <= first.d) return first.ele
  if (targetM >= last.d) return last.ele

  const index = lowerBound(profile, targetM)
  const previous = profile[index - 1]
  const next = profile[index]
  if (!previous || !next) return last.ele
  const span = next.d - previous.d
  const ratio = span > 0 ? (targetM - previous.d) / span : 0
  return previous.ele + (next.ele - previous.ele) * ratio
}

/** Somme des dénivelées positives du profil entre deux distances (m). */
function positiveElevationGain(
  profile: AltimetrieProfilePoint[],
  startM: number,
  endM: number,
): number {
  if (endM <= startM) return 0

  let total = 0
  let previous = elevationAt(profile, startM)
  let index = lowerBound(profile, startM)

  while (index < profile.length && profile[index].d < endM) {
    const elevation = profile[index].ele
    if (elevation > previous) total += elevation - previous
    previous = elevation
    index++
  }

  const final = elevationAt(profile, endM)
  if (final > previous) total += final - previous
  return total
}

/** Premier point du profil dont la distance est ≥ `targetM`. */
function lowerBound(
  profile: AltimetrieProfilePoint[],
  targetM: number,
): number {
  let lo = 0
  let hi = profile.length - 1
  while (lo < hi) {
    const mid = (lo + hi) >> 1
    if (profile[mid].d < targetM) lo = mid + 1
    else hi = mid
  }
  return lo
}

function round(value: number, decimals: number): number {
  const factor = 10 ** decimals
  return Math.round(value * factor) / factor
}

/** Projette une montée persistée vers la forme éditable attendue par le backend. */
export function climbToEdit(climb: AltimetrieClimb): AltimetrieClimbEdit {
  return {
    id: climb.id,
    startKm: climb.startKm,
    endKm: climb.endKm,
    isMerged: climb.isMerged,
    isSeparated: climb.isSeparated,
    groupId: climb.groupId ?? null,
    mergedParts:
      climb.mergedParts?.map(part => ({
        startKm: part.startKm,
        endKm: part.endKm,
        originKey: part.originKey ?? null,
      })) ?? null,
    fallback: climb.fallback,
    valide: climb.valide,
    originKey: climb.originKey ?? null,
  }
}
