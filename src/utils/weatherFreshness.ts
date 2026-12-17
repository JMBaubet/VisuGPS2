/**
 * Fraîcheur des données météo.
 *
 * L'âge est calculé depuis la date de récupération (`fetchedAt`) et non depuis
 * la date cible. Les seuils sont ceux de l'interface : une heure, trois heures,
 * six heures et vingt-quatre heures.
 */

const HOUR_MS = 3_600_000

export type WeatherFreshnessLevel =
  | 'none'
  | 'fresh'
  | 'recent'
  | 'aging'
  | 'stale'
  | 'obsolete'

export interface WeatherFreshness {
  level: WeatherFreshnessLevel
  /** Couleur CSS, utilisable par Vuetify comme par un style DOM. */
  color: string
  label: string
  ageMs: number | null
  ageLabel: string
}

const NONE_COLOR = '#9E9E9E'

/** Durée lisible : `à l'instant`, `il y a 42 min`, `il y a 2 h 10`, `il y a 3 j`. */
export function formatWeatherAge(ageMs: number | null): string {
  if (ageMs === null) return ''
  const minutes = Math.floor(Math.max(0, ageMs) / 60_000)
  if (minutes < 1) return "à l'instant"
  if (minutes < 60) return `il y a ${minutes} min`
  const hours = Math.floor(minutes / 60)
  if (hours < 24) {
    const rest = minutes % 60
    return rest > 0 ? `il y a ${hours} h ${rest} min` : `il y a ${hours} h`
  }
  const days = Math.floor(hours / 24)
  return `il y a ${days} j`
}

/** État de fraîcheur d'une date de récupération, à l'instant `nowMs`. */
export function weatherFreshness(
  updatedAt: string | null | undefined,
  nowMs: number,
): WeatherFreshness {
  if (!updatedAt) {
    return {
      level: 'none',
      color: NONE_COLOR,
      label: 'Aucune donnée',
      ageMs: null,
      ageLabel: '',
    }
  }
  const timestamp = Date.parse(updatedAt)
  if (Number.isNaN(timestamp)) {
    return {
      level: 'none',
      color: NONE_COLOR,
      label: 'Aucune donnée',
      ageMs: null,
      ageLabel: '',
    }
  }
  const ageMs = Math.max(0, nowMs - timestamp)
  const ageLabel = formatWeatherAge(ageMs)
  if (ageMs <= HOUR_MS) {
    return {
      level: 'fresh',
      color: '#4CAF50',
      label: 'Données fraîches',
      ageMs,
      ageLabel,
    }
  }
  if (ageMs <= 3 * HOUR_MS) {
    return {
      level: 'recent',
      color: '#8BC34A',
      label: 'Données récentes',
      ageMs,
      ageLabel,
    }
  }
  if (ageMs <= 6 * HOUR_MS) {
    return {
      level: 'aging',
      color: '#FB8C00',
      label: 'À rafraîchir',
      ageMs,
      ageLabel,
    }
  }
  if (ageMs <= 24 * HOUR_MS) {
    return {
      level: 'stale',
      color: '#E53935',
      label: 'Données anciennes',
      ageMs,
      ageLabel,
    }
  }
  return {
    level: 'obsolete',
    color: '#757575',
    label: 'Données obsolètes',
    ageMs,
    ageLabel,
  }
}
