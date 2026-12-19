/**
 * Dates locales du module météo.
 *
 * Le calendrier ne raisonne qu'en dates locales `YYYY-MM-DD` : les jours sont
 * construits à midi pour éviter les décalages de changement d'heure, et aucune
 * conversion UTC n'intervient dans le choix des 15 jours.
 */

function pad2(value: number): string {
  return String(value).padStart(2, '0')
}

/** Date locale d'un objet `Date`, au format `YYYY-MM-DD`. */
export function localDateString(date: Date): string {
  return `${date.getFullYear()}-${pad2(date.getMonth() + 1)}-${pad2(date.getDate())}`
}

/** Fuseau IANA du poste, transmis à Open-Meteo et stocké avec les données. */
export function browserTimeZone(): string {
  try {
    return Intl.DateTimeFormat().resolvedOptions().timeZone || 'UTC'
  } catch {
    return 'UTC'
  }
}

/**
 * Les `count` prochains jours locaux, aujourd'hui inclus.
 * Chaque date est construite à midi pour rester stable autour des changements
 * d'heure.
 */
export function weatherDateRange(today: Date, count = 15): string[] {
  const dates: string[] = []
  for (let offset = 0; offset < count; offset++) {
    const current = new Date(
      today.getFullYear(),
      today.getMonth(),
      today.getDate() + offset,
      12,
    )
    dates.push(localDateString(current))
  }
  return dates
}

/** Interprète une date `YYYY-MM-DD` comme date locale, ou `null` si invalide. */
export function parseWeatherDate(value: string): Date | null {
  const match = /^(\d{4})-(\d{2})-(\d{2})$/.exec(value)
  if (!match) return null
  const year = Number(match[1])
  const month = Number(match[2])
  const day = Number(match[3])
  const date = new Date(year, month - 1, day, 12)
  if (
    date.getFullYear() !== year ||
    date.getMonth() !== month - 1 ||
    date.getDate() !== day
  ) {
    return null
  }
  return date
}

/** Libellé court français d'une date météo : `18/12/2026`. */
export function formatWeatherDateShort(value: string): string {
  const date = parseWeatherDate(value)
  if (!date) return value
  return new Intl.DateTimeFormat('fr-FR', {
    day: '2-digit',
    month: '2-digit',
    year: 'numeric',
  }).format(date)
}

/** Libellé long du calendrier : `ven. 18 décembre`. */
export function formatWeatherDateLong(value: string): string {
  const date = parseWeatherDate(value)
  if (!date) return value
  return new Intl.DateTimeFormat('fr-FR', {
    weekday: 'short',
    day: 'numeric',
    month: 'long',
  }).format(date)
}

/** Libellé compact de la toolbar : `sam. 19 déc.`. */
export function formatWeatherDateToolbar(value: string): string {
  const date = parseWeatherDate(value)
  if (!date) return value
  return new Intl.DateTimeFormat('fr-FR', {
    weekday: 'short',
    day: 'numeric',
    month: 'short',
  }).format(date)
}
