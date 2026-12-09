/**
 * Machine à états de l'icône `mdi-remote` de la toolbar Accueil.
 *
 * Priorité (de haut en bas) :
 *  1. gris   — Tailscale n'est pas installé/démarré ;
 *  2. rouge  — aucune adresse autorisée (le serveur refuse tout) ;
 *  3. orange — serveur indisponible, ou dernière télécommande muette
 *              (plus de 3 heartbeats manqués) ;
 *  4. vert   — au moins un device connecté et heartbeat frais ;
 *  5. bleu   — serveur prêt, liste blanche renseignée, aucun device connecté
 *              (état de repos, y compris après une déconnexion explicite).
 */

import { computed } from 'vue'
import { useRemoteStore } from '../stores/remote'
import { useTailscaleStore } from '../stores/tailscale'

export type RemoteIconState = 'grey' | 'red' | 'orange' | 'green' | 'blue'

export interface RemoteIconDisplay {
  state: RemoteIconState
  /** Couleur CSS de l'icône. */
  color: string
  /** Libellé court affiché dans le dialogue. */
  label: string
  /** Infobulle de l'icône. */
  tooltip: string
}

const COLORS: Record<RemoteIconState, string> = {
  grey: '#9E9E9E',
  red: '#F44336',
  orange: '#FF9800',
  green: '#4CAF50',
  blue: '#2196F3',
}

const LABELS: Record<RemoteIconState, string> = {
  grey: 'Tailscale non démarré',
  red: 'Aucune adresse autorisée',
  orange: 'Télécommande muette',
  green: 'Télécommande connectée',
  blue: 'Serveur prêt',
}

/** Nombre de heartbeats manqués avant de passer en orange. */
const MISSED_HEARTBEATS = 3

export function useRemoteStatusIcon() {
  const remote = useRemoteStore()
  const tailscale = useTailscaleStore()

  return computed<RemoteIconDisplay>(() => {
    const display = (state: RemoteIconState, detail?: string): RemoteIconDisplay => ({
      state,
      color: COLORS[state],
      label: LABELS[state],
      tooltip: detail
        ? `Télécommande — ${LABELS[state]} (${detail})`
        : `Télécommande — ${LABELS[state]}`,
    })

    if (!tailscale.installed || !tailscale.running) {
      return display('grey', 'démarrez Tailscale pour la liaison')
    }

    const status = remote.status
    if (!status) {
      return display('blue', 'initialisation')
    }
    if (status.authorizedIps.length === 0) {
      return display('red', 'ajoutez une adresse dans la fenêtre Télécommande')
    }
    if (!status.running) {
      return display('orange', `serveur arrêté sur le port ${status.port}`)
    }

    const interval = status.heartbeatIntervalMs || 2000
    const threshold = interval * MISSED_HEARTBEATS
    const silent = status.devices.some(
      device => (device.lastHeartbeatAgoMs ?? 0) > threshold,
    )
    if (silent) {
      return display('orange', `${MISSED_HEARTBEATS} heartbeats manqués`)
    }

    const healthy = status.devices.some(
      device =>
        device.connected && (device.lastHeartbeatAgoMs ?? 0) <= threshold,
    )
    if (healthy) {
      return display('green')
    }

    return display('blue')
  })
}
