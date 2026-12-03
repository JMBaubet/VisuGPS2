/**
 * Décision de sortie de la vue Audit.
 *
 * Deux responsabilités, toutes deux pures :
 * - `auditSignature` : empreinte de l'état de travail (points et statuts des
 *   findings) qui permet de savoir si le GPX sur disque décrit encore ce qui est
 *   affiché. Sans elle, une modification ajoutée puis supprimée déclencherait
 *   une réécriture destructrice (keyframes supprimés, analyses invalidées) ;
 * - `planAuditExit` : choix de l'action à mener à la sortie, selon l'état de la
 *   session et le statut de la trace.
 *
 * Les types sont structurels : l'utilitaire ne dépend ni du store ni de Vue.
 */

/** Point minimal d'une trace de travail (miroir structurel d'`AuditPoint`). */
export interface ExitSignaturePoint {
  id: number
  lat: number
  lon: number
  ele?: number | null
}

/** Finding minimal : statut et correction alimentent le `<desc>` du GPX. */
export interface ExitSignatureFinding {
  id: string
  status: string
  correction?: string | null
}

/** Action à mener à la sortie de la vue Audit. */
export type AuditExitAction =
  | 'none'
  | 'discard'
  | 'restore-validated'
  | 'apply'
  | 'revert'

/** État lu par `planAuditExit`. */
export interface AuditExitState {
  /** Audit appliqué verrouillé : aucune mutation possible. */
  isConsultation: boolean
  /** Anomalies encore à traiter. */
  pendingCount: number
  /** Modifications de trace appliquées dans la session. */
  editsCount: number
  /** Au moins une anomalie a reçu un verdict (corrigée ou faux positif). */
  hasWorkInProgress: boolean
  /** Statut du registre : `clean` (déjà validée) ou non. */
  traceIsClean: boolean
  /** L'état affiché diffère de celui que le GPX reflète. */
  gpNeedsRewrite: boolean
  /** Le GPX a été réécrit dans cette session. */
  gpWritten: boolean
  /** La session a démarré sur une archive existante. */
  sessionHadArchive: boolean
  /** L'archive de départ était validée (audit appliqué). */
  startedValidated: boolean
  /** L'archive a été écrite au moins une fois dans la session. */
  archivePersisted: boolean
}

const FNV_OFFSET = 0x811c9dc5
const FNV_PRIME = 0x01000193

/** Mélange un entier 32 bits dans l'empreinte (FNV-1a). */
function mix(hash: number, value: number): number {
  return Math.imul(hash ^ (value | 0), FNV_PRIME)
}

/** Mélange une chaîne dans l'empreinte, caractère par caractère. */
function mixString(hash: number, value: string): number {
  let result = hash
  for (let index = 0; index < value.length; index += 1) {
    result = mix(result, value.charCodeAt(index))
  }
  return result
}

/**
 * Empreinte stable de l'état de travail.
 *
 * Coordonnées au 1/10 de micromètre degré (≈ 1 cm) et altitudes au centimètre :
 * deux états identiques au sens de la réécriture produisent la même empreinte.
 * L'identifiant des points est inclus, car la réécriture du GPX le conserve.
 */
export function auditSignature(
  points: readonly ExitSignaturePoint[],
  findings: readonly ExitSignatureFinding[],
): string {
  let hash = FNV_OFFSET
  hash = mix(hash, points.length)
  for (const point of points) {
    hash = mix(hash, point.id)
    hash = mix(hash, Math.round(point.lat * 1e7))
    hash = mix(hash, Math.round(point.lon * 1e7))
    hash = mix(hash, Math.round((point.ele ?? 0) * 100))
  }
  hash = mix(hash, findings.length)
  for (const finding of findings) {
    hash = mixString(hash, finding.id)
    hash = mixString(hash, finding.status)
    hash = mixString(hash, finding.correction ?? '')
  }
  return (hash >>> 0).toString(16)
}

/**
 * Choisit l'action de sortie.
 *
 * Ordre de décision (voir la politique de la vue Audit) :
 * 1. consultation verrouillée → rien ;
 * 2. anomalies non traitées → retour à `needs_review` si la trace était propre,
 *    sinon simple sortie (l'archive reste la base de reprise) ;
 * 3. GPX à réécrire → écriture ;
 * 4. session sans archive qui a persisté une archive vide → suppression ;
 * 5. archive de consultation dégradée par une mutation annulée → réécriture
 *    en `validated = true` ;
 * 6. sinon rien.
 */
export function planAuditExit(state: AuditExitState): AuditExitAction {
  if (state.isConsultation) return 'none'

  if (state.pendingCount > 0) {
    return state.traceIsClean ? 'revert' : 'none'
  }

  if (state.gpNeedsRewrite) return 'apply'

  if (
    !state.sessionHadArchive &&
    state.archivePersisted &&
    !state.gpWritten &&
    !state.hasWorkInProgress &&
    state.editsCount === 0
  ) {
    return 'discard'
  }

  if (state.startedValidated && state.archivePersisted && !state.gpWritten) {
    return 'restore-validated'
  }

  return 'none'
}
