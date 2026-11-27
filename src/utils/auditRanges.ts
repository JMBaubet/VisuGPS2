/**
 * Domaine et bornes des plages de correction de l'audit.
 *
 * Une correction — suppression de points ou routage — porte sur une plage de la
 * trace de travail. Cette plage peut **dépasser l'emprise détectée** de
 * l'anomalie : le moteur backend ne la compare jamais à `parts[0]`, il ne refuse
 * que l'imbrication avec une anomalie encore à traiter. Ce module exprime cette
 * règle **une seule fois**, pour le panneau (curseurs) et la carte (poignées),
 * deux surfaces qui doivent proposer exactement le même domaine.
 *
 * Fonctions pures, sans dépendance UI.
 */

import type { Finding } from '../stores/audit'

/** Type de correction : aller-retour, ronde-point, ou routage. */
export type CorrectionKind = 'ar' | 'rp' | 'route'

/** Bornes du domaine, dans l'espace des index de la trace de travail. */
export interface CorrectionDomain {
  startMin: number
  startMax: number
  endMin: number
  endMax: number
}

/**
 * Écart minimal entre les deux bornes, selon la correction.
 *
 * - AR : la plage supprimée peut être un seul point (`start === end`) ;
 * - RP : les curseurs **épargnent**, il faut au moins un point supprimé entre
 *   eux (`fin >= début + 2`) ;
 * - routage : deux ancres distinctes.
 */
function minimumSpan(kind: CorrectionKind): number {
  if (kind === 'rp') return 2
  return kind === 'route' ? 1 : 0
}

/**
 * Domaine de la plage de correction d'une anomalie.
 *
 * `lo` est le premier point libre après l'anomalie voisine **précédente**, `hi`
 * le dernier avant la **suivante**. Les anomalies corrigées sont ignorées — leur
 * emprise est figée, elles ne bloquent plus rien —, les faux positifs comptent :
 * la correction les absorbe (et l'annulation les restitue), mais on ne les
 * traverse pas à l'aveugle. Une anomalie sans emprise, ou une trace vide, laisse
 * le domaine sur la trace entière.
 */
export function correctionDomain(
  finding: Finding,
  findings: Finding[],
  totalPoints: number,
): CorrectionDomain {
  const last = Math.max(0, totalPoints - 1)
  const mine = finding.parts[0]
  if (!mine || totalPoints <= 0) {
    return { startMin: 0, startMax: last, endMin: 0, endMax: last }
  }

  let lo = 0
  let hi = last
  for (const other of findings) {
    if (other.id === finding.id || other.status === 'corrected') continue
    const part = other.parts[0]
    if (!part) continue
    if (part.e < mine.s) lo = Math.max(lo, part.e + 1)
    if (part.s > mine.e) hi = Math.min(hi, part.s - 1)
  }
  return { startMin: lo, startMax: hi, endMin: lo, endMax: hi }
}

/**
 * Ramène une plage dans son domaine, en respectant l'écart minimal.
 *
 * Quand le domaine est plus court que l'écart minimal — deux anomalies
 * voisines collées —, la plage est réduite à ce que le domaine permet :
 * l'appelant doit alors refuser le geste (le backend le refuserait aussi).
 */
export function clampCorrectionRange(
  kind: CorrectionKind,
  range: [number, number],
  domain: CorrectionDomain,
): [number, number] {
  const span = minimumSpan(kind)
  let start = Math.min(Math.max(range[0], domain.startMin), domain.startMax)
  let end = Math.min(Math.max(range[1], domain.endMin), domain.endMax)

  if (end < start + span) {
    end = start + span
    if (end > domain.endMax) {
      end = domain.endMax
      start = Math.max(domain.startMin, end - span)
    }
  }
  return [start, end]
}
