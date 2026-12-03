/**
 * Helpers purs du pilotage Tailscale (aucune dépendance UI).
 *
 * Les commandes `tailscale_*` rendent `Result<T, String>` et préfixent leurs
 * erreurs par un code machine (`TAILSCALE_LOGIN_REQUIRED: …`), sur le modèle des
 * erreurs hermes. Ce module les décode pour l'affichage.
 */

/** Code machine d'une erreur Tailscale, ou `TAILSCALE_UNKNOWN`. */
export interface TailscaleErrorInfo {
  code: string
  message: string
}

/**
 * Décode une erreur remontée par une commande `tailscale_*`.
 *
 * Une chaîne sans code connu est conservée telle quelle : les messages du CLI
 * (Tailscale) sont déjà destinés à l'utilisateur.
 */
export function parseTailscaleError(error: unknown): TailscaleErrorInfo {
  const raw = error instanceof Error ? error.message : String(error)
  const trimmed = raw.trim()
  const match = /^(TAILSCALE_[A-Z_]+):\s*(.+)$/s.exec(trimmed)
  if (match) {
    return { code: match[1], message: match[2] }
  }
  return {
    code: 'TAILSCALE_UNKNOWN',
    message: trimmed || 'Erreur Tailscale inconnue.',
  }
}
