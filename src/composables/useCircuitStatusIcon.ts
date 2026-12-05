/**
 * Icône combinée `mdi-tunnel` / `mdi-terrain` du composant Circuit.vue.
 *
 * Fonction pure, sans dépendance Vue : le composant construit les états de la
 * trace principale et de son alternative, et reçoit l'affichage à rendre.
 *
 * L'avancement suit les **validations individuelles**, jamais la validation
 * globale des analyses. Il faut valider tous les tunnels — principale puis
 * alternative — pour passer à l'icône montée, puis toutes les montées pour
 * atteindre l'état final.
 *
 * Ordre de priorité :
 *
 * 1. altitude verrouillée (trace non nettoyée) ;
 * 2. détection des tunnels en cours ;
 * 3. erreur de détection des tunnels ;
 * 4. tunnels de la principale incomplets → orange foncé ;
 * 5. tunnels de l'alternative incomplets → orange clair ;
 * 6. trace hors de la couverture du dataset servi, ou support local absent ;
 * 7. aucune analyse altimétrique → jaune (analyse requise) ;
 * 8. montées de la principale incomplètes → orange foncé ;
 * 9. montées de l'alternative incomplètes → orange clair ;
 * 10. tout validé : vert s'il existe des montées, blanc sinon.
 */

export type AltitudeState = 'locked' | 'pending' | 'validated'

export type TunnelStatusState =
  | 'hidden'
  | 'disabled'
  | 'pending'
  | 'error'
  | 'waiting_validate'
  | 'success'
  | 'not_configured'
  | 'missing_pbf'
  | 'outside_coverage'

export type CircuitStatusAction =
  | 'none'
  | 'warning-altitude'
  | 'altimetrie-climbs'
  | 'altimetrie-climbs-alt'
  | 'altimetrie-tunnels'
  | 'altimetrie-tunnels-alt'
  | 'relaunch-tunnels'
  | 'settings'

export interface CircuitAltitudeStatus {
  state: AltitudeState
  /** Montées analysées ; `null` tant qu'aucune analyse n'existe. */
  climbCount: number | null
  /** Montées dont le marqueur d'examen est posé. */
  validatedClimbCount: number | null
}

export interface CircuitTunnelStatus {
  state: TunnelStatusState
  /** `tunnels.json` existe et porte un statut waiting_validate/success. */
  hasFile: boolean
  /** Tunnels logiques (un groupe fusionné compte une fois). */
  count?: number | null
  /** Groupes dont tous les tronçons sont validés. */
  validatedCount?: number | null
  message?: string | null
}

/** État de l'analyse alternative, quand la trace en possède une. */
export interface CircuitAlternativeStatus {
  altitude: CircuitAltitudeStatus
  tunnel: CircuitTunnelStatus | null
}

export interface CircuitStatusDisplay {
  icon: 'mdi-tunnel' | 'mdi-terrain'
  color: string
  visibility: 'hover' | 'always'
  tooltip: string
  action: CircuitStatusAction
  loading: boolean
}

/** Reste-t-il un tunnel logique à valider ? */
function tunnelIncomplete(tunnel: CircuitTunnelStatus): boolean {
  if (tunnel.state === 'waiting_validate') {
    if (tunnel.count == null) return true
    return (tunnel.validatedCount ?? 0) < tunnel.count
  }
  if (tunnel.state === 'success') {
    // Un statut success sans compteur vient d'un registre antérieur : la
    // validation globale tenait lieu d'avancement.
    if (tunnel.count == null) return false
    return (tunnel.validatedCount ?? 0) < tunnel.count
  }
  return false
}

/** Reste-t-il une montée à valider ? */
function climbIncomplete(altitude: CircuitAltitudeStatus): boolean {
  if (altitude.climbCount == null) return false
  return (altitude.validatedClimbCount ?? 0) < altitude.climbCount
}

function remaining(
  total: number | null | undefined,
  validated: number | null | undefined,
): number | null {
  if (total == null) return null
  return Math.max(total - (validated ?? 0), 0)
}

function tunnelTooltip(tunnel: CircuitTunnelStatus, where: string): string {
  const left = remaining(tunnel.count, tunnel.validatedCount)
  const prefix =
    left == null
      ? 'Tunnels à valider'
      : `${left} tunnel${left > 1 ? 's' : ''} sur ${tunnel.count} à valider`
  return `${prefix} sur ${where}. Cliquez pour ouvrir l'Altimétrie.`
}

function climbTooltip(
  altitude: CircuitAltitudeStatus,
  where: string,
): string {
  const left = remaining(altitude.climbCount, altitude.validatedClimbCount)
  const prefix =
    left == null
      ? 'Montées à valider'
      : `${left} montée${left > 1 ? 's' : ''} sur ${altitude.climbCount} à valider`
  return `${prefix} sur ${where}. Cliquez pour ouvrir l'Altimétrie.`
}

export function computeCircuitStatusDisplay(
  altitude: CircuitAltitudeStatus,
  tunnel: CircuitTunnelStatus | null,
  alternative?: CircuitAlternativeStatus | null,
): CircuitStatusDisplay {
  if (altitude.state === 'locked') {
    return {
      icon: 'mdi-terrain',
      color: 'grey',
      visibility: 'hover',
      tooltip: "L'altimétrie n'est disponible qu'après le nettoyage de la trace.",
      action: 'warning-altitude',
      loading: false,
    }
  }

  const candidate =
    tunnel && tunnel.state !== 'hidden' && tunnel.state !== 'disabled'
      ? tunnel
      : null

  if (candidate?.state === 'pending') {
    return {
      icon: 'mdi-tunnel',
      color: 'orange',
      visibility: 'always',
      tooltip: 'Détection des tunnels en cours…',
      action: 'altimetrie-tunnels',
      loading: true,
    }
  }

  if (candidate?.state === 'error') {
    const detail = candidate.message ? ` : ${candidate.message}` : ''
    return {
      icon: 'mdi-tunnel',
      color: 'red',
      visibility: 'always',
      tooltip: `Erreur de détection des tunnels${detail}. Cliquez pour relancer.`,
      action: 'relaunch-tunnels',
      loading: false,
    }
  }

  if (candidate && tunnelIncomplete(candidate)) {
    return {
      icon: 'mdi-tunnel',
      color: 'orange-darken-2',
      visibility: 'always',
      tooltip: tunnelTooltip(candidate, 'la trace principale'),
      action: 'altimetrie-tunnels',
      loading: false,
    }
  }

  const alternativeTunnel = alternative?.tunnel ?? null
  if (alternativeTunnel && tunnelIncomplete(alternativeTunnel)) {
    return {
      icon: 'mdi-tunnel',
      color: 'orange-lighten-2',
      visibility: 'always',
      tooltip: `Tunnels de la trace principale validés — ${tunnelTooltip(
        alternativeTunnel,
        "l'alternative",
      )}`,
      action: 'altimetrie-tunnels-alt',
      loading: false,
    }
  }

  if (candidate?.state === 'outside_coverage') {
    return {
      icon: 'mdi-tunnel',
      color: 'grey',
      visibility: 'hover',
      tooltip:
        'Trace hors de la couverture du dataset servi — aucun tunnel ne peut être détecté. Cliquez pour ouvrir l’onglet Tunnels.',
      action: 'altimetrie-tunnels',
      loading: false,
    }
  }

  if (
    candidate &&
    !candidate.hasFile &&
    (candidate.state === 'not_configured' || candidate.state === 'missing_pbf')
  ) {
    if (candidate.state === 'missing_pbf') {
      return {
        icon: 'mdi-tunnel',
        color: 'grey',
        visibility: 'hover',
        tooltip:
          "Données OSM manquantes ou en cours de téléchargement. Cliquez pour ouvrir l'onglet Tunnels.",
        action: 'altimetrie-tunnels',
        loading: false,
      }
    }
    return {
      icon: 'mdi-tunnel',
      color: 'grey',
      visibility: 'hover',
      tooltip:
        "Support OSM non configuré. Cliquez pour ouvrir l'onglet Tunnels et ses paramètres.",
      action: 'altimetrie-tunnels',
      loading: false,
    }
  }

  if (altitude.climbCount == null) {
    return {
      icon: 'mdi-terrain',
      color: 'yellow-darken-2',
      visibility: 'always',
      tooltip: "Analyser l'altimétrie — validation requise.",
      action: 'altimetrie-climbs',
      loading: false,
    }
  }

  if (climbIncomplete(altitude)) {
    return {
      icon: 'mdi-terrain',
      color: 'orange-darken-2',
      visibility: 'always',
      tooltip: climbTooltip(altitude, 'la trace principale'),
      action: 'altimetrie-climbs',
      loading: false,
    }
  }

  const alternativeAltitude = alternative?.altitude ?? null
  if (alternativeAltitude && climbIncomplete(alternativeAltitude)) {
    return {
      icon: 'mdi-terrain',
      color: 'orange-lighten-2',
      visibility: 'always',
      tooltip: `Montées de la trace principale validées — ${climbTooltip(
        alternativeAltitude,
        "l'alternative",
      )}`,
      action: 'altimetrie-climbs-alt',
      loading: false,
    }
  }

  const totalClimbs =
    (altitude.climbCount ?? 0) + (alternativeAltitude?.climbCount ?? 0)
  if (totalClimbs > 0) {
    return {
      icon: 'mdi-terrain',
      color: 'green',
      visibility: 'hover',
      tooltip: 'Tunnels et montées validés — consulter l’analyse.',
      action: 'altimetrie-climbs',
      loading: false,
    }
  }

  return {
    icon: 'mdi-terrain',
    color: 'white',
    visibility: 'hover',
    tooltip: 'Tunnels et montées validés — aucune montée détectée.',
    action: 'altimetrie-climbs',
    loading: false,
  }
}
