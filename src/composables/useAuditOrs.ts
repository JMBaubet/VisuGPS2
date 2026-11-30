/**
 * Échanges avec OpenRouteService (IHM §7.2 et §18).
 *
 * Encapsule le **contrat réseau** : deux profils interrogés en parallèle, un
 * délai maximal de 12 s, le **remplacement** d'une requête par la suivante
 * (déplacement d'ancre) et la bascule automatique sur la clé de secours en cas
 * de refus de quota (403/429).
 *
 * Les clés proviennent du système de paramètres, chiffrées (`Systeme.Key.*`,
 * groupe système saisi depuis la vue Accueil) — là où le HTML de référence les
 * stockait en clair dans `localStorage`.
 *
 * Le test d'identité des deux tracés est métrique : il est délégué à Rust
 * (`audit_routes_identical`).
 */

import { ref } from 'vue'
import { invoke } from '@tauri-apps/api/core'
import { useSettingsStore } from '../stores/settings'
import { useUiStore } from '../stores/ui'
import type { LatLon, OrsRoute } from '../stores/audit'

/** Délai maximal d'une requête (`ORS_TIMEOUT_MS`). */
export const ORS_TIMEOUT_MS = 12000

// Nouvelle URL HeiGIT unifiée (l'ancienne api.openrouteservice.org a été définitivement coupée le 24/11/2026 avec un 410 GONE)
const ORS_BASE = 'https://api.heigit.org/openrouteservice/v2/directions'
/** Service d'aimantation sur le réseau routier (même famille d'API). */
const ORS_SNAP_BASE = 'https://api.heigit.org/openrouteservice/v2/snap'
/** Délai maximal d'une aimantation : au-delà, le clic est conservé. */
const SNAP_TIMEOUT_MS = 5000

/** Profils interrogés, dans l'ordre du HTML de référence. */
export type OrsProfile = 'driving-car' | 'cycling-road'

/** Résultat d'une demande : les tracés disponibles et leur identité. */
export interface OrsResult {
  car: OrsRoute | null
  bike: OrsRoute | null
  identical: boolean
}

/** Erreur HTTP portant le code de statut (pour la bascule 403/429). */
interface OrsHttpError extends Error {
  status?: number
}

/** Clés disponibles, telles que saisies dans les paramètres. */
export interface OrsKeys {
  primary: string
  secondary: string
}

export function useAuditOrs() {
  const settingsStore = useSettingsStore()
  const ui = useUiStore()

  /** Vraie pendant qu'une demande est en vol (le bouton sert d'annulation). */
  const isLoading = ref(false)
  /**
   * Clé active : n°1 par défaut, n°2 après une bascule de quota.
   * État de session (la référence le persistait ; les clés, elles, sont
   * persistées et chiffrées par le système de paramètres).
   */
  const activeKey = ref<'primary' | 'secondary'>('primary')

  let controller: AbortController | null = null
  /**
   * Compteur de requêtes : un résultat dont la génération n'est plus courante a
   * été **remplacé** et doit être ignoré, sans notification.
   */
  let generation = 0

  /** Lit les deux clés ORS (déchiffrées) depuis les paramètres. */
  async function readKeys(): Promise<OrsKeys> {
    const read = async (path: string): Promise<string> => {
      try {
        const value = await settingsStore.getSettingValue(path)
        return typeof value === 'string' ? value.trim() : ''
      } catch {
        return ''
      }
    }
    return {
      primary: await read('Systeme.Key.openRouteServiceClePrimaire'),
      secondary: await read('Systeme.Key.openRouteServiceCleSecondaire'),
    }
  }

  /** Clé active d'après l'état courant. */
  async function currentKey(): Promise<string> {
    const keys = await readKeys()
    return activeKey.value === 'primary' ? keys.primary : keys.secondary
  }

  /** Clé de secours (celle qui n'est pas active), ou chaîne vide. */
  async function otherKey(): Promise<string> {
    const keys = await readKeys()
    return activeKey.value === 'primary' ? keys.secondary : keys.primary
  }

  /** Bascule sur l'autre clé et retourne son rang (1 ou 2). */
  function switchKey(): number {
    activeKey.value = activeKey.value === 'primary' ? 'secondary' : 'primary'
    return activeKey.value === 'secondary' ? 2 : 1
  }

  /**
   * Parse la réponse GeoJSON commune à HeiGIT et Hermes ORS.
   */
  function parseOrsFeature(body: any): OrsRoute {
    const feature = body?.features?.[0]
    const raw = feature?.geometry?.coordinates
    if (!Array.isArray(raw) || raw.length === 0) {
      throw new Error('aucun itinéraire')
    }

    const coords: LatLon[] = raw.map((c: number[]) => ({
      lat: c[1],
      lon: c[0],
      // ORS (`elevation: true`) renvoie l'altitude en troisième coordonnée.
      ele: Number.isFinite(c[2]) ? c[2] : null,
    }))
    const summary = feature?.properties?.summary ?? {}
    return {
      coords,
      distance: summary.distance ?? 0,
      duration: summary.duration ?? 0,
    }
  }

  /**
   * Interroge le moteur ORS local hébergé sur le serveur Hermes.
   */
  async function fetchRouteFromHermes(
    profile: OrsProfile,
    a: LatLon,
    b: LatLon,
  ): Promise<OrsRoute> {
    const body = await invoke<any>('hermes_ors_directions', {
      profile,
      coordinates: [
        [a.lon, a.lat],
        [b.lon, b.lat],
      ],
    })
    return parseOrsFeature(body)
  }

  /**
   * Interroge un profil ORS public (HeiGIT).
   *
   * Le contrat d'appel reçoit des objets `{ lat, lon }` et sérialise lui-même
   * au format ORS `[lon, lat]` — c'est l'inversion la plus fréquente lors d'une
   * réimplémentation (§18.2).
   */
  async function fetchRoute(
    profile: OrsProfile,
    a: LatLon,
    b: LatLon,
    key: string,
    signal: AbortSignal,
  ): Promise<OrsRoute> {
    const res = await fetch(`${ORS_BASE}/${profile}/geojson`, {
      method: 'POST',
      headers: {
        Authorization: key,
        'Content-Type': 'application/json',
      },
      body: JSON.stringify({
        coordinates: [
          [a.lon, a.lat],
          [b.lon, b.lat],
        ],
        elevation: true,
      }),
      signal,
    })

    if (!res.ok) {
      let message = `HTTP ${res.status}`
      try {
        const body = await res.json()
        message = body?.error?.message ?? message
      } catch {
        /* corps illisible : le code HTTP fait foi */
      }
      const err: OrsHttpError = new Error(message)
      err.status = res.status
      throw err
    }

    const body = await res.json()
    return parseOrsFeature(body)
  }

  /** Cause d'un rejet, telle qu'affichée à l'utilisateur (§18.4). */
  function reasonOf(result: PromiseSettledResult<OrsRoute>): string | null {
    if (result.status !== 'rejected') return null
    const reason = result.reason as OrsHttpError | undefined
    if (reason?.name === 'AbortError') {
      return `délai dépassé (${Math.round(ORS_TIMEOUT_MS / 1000)} s)`
    }
    return reason?.message ?? 'service injoignable'
  }

  /**
   * Demande les deux tracés (voiture et vélo de route).
   *
   * Chaque appel **remplace** la requête en cours : la précédente est annulée
   * et son résultat est ignoré, sans notification — c'est le régime des
   * requêtes automatiques déclenchées par le déplacement d'une ancre. Seule la
   * dernière requête met à jour `isLoading` et peut rendre un résultat.
   */
  async function requestRoutes(a: LatLon, b: LatLon): Promise<OrsResult | null> {
    const gen = ++generation
    controller?.abort()
    const local = new AbortController()
    controller = local
    isLoading.value = true
    let timer = window.setTimeout(() => local.abort(), ORS_TIMEOUT_MS)

    /** Vrai si une demande plus récente a pris la main : résultat à ignorer. */
    const replaced = (): boolean => gen !== generation

    try {
      // 1. Tentative prioritaire sur l'instance ORS locale Hermes (si prête)
      try {
        const health = await invoke<{ status: string }>('hermes_ors_health').catch(() => null)
        if (replaced()) return null
        if (health && health.status === 'ready') {
          const [carRes, bikeRes] = await Promise.allSettled([
            fetchRouteFromHermes('driving-car', a, b),
            fetchRouteFromHermes('cycling-road', a, b),
          ])

          if (replaced()) return null

          const car = carRes.status === 'fulfilled' ? carRes.value : null
          const bike = bikeRes.status === 'fulfilled' ? bikeRes.value : null

          if (car || bike) {
            const identical = await invoke<boolean>('audit_routes_identical', {
              car: car?.coords ?? [],
              carDistance: car?.distance ?? 0,
              bike: bike?.coords ?? [],
              bikeDistance: bike?.distance ?? 0,
            })
            if (replaced()) return null
            ui.showSuccess('Itinéraire calculé via Hermes ORS.')
            return { car, bike, identical }
          }
        }
      } catch {
        // Hors couverture ou indisponibilité : repli transparent sur HeiGIT
      }

      if (replaced()) return null

      // 2. Repli sur l'API publique HeiGIT (nécessite une clé)
      if (!(await currentKey())) {
        if (replaced()) return null
        if (await otherKey()) {
          switchKey()
        } else {
          ui.showError('Hermes indisponible : renseignez au moins une clé API OpenRouteService.')
          return null
        }
      }

      let car: OrsRoute | null = null
      let bike: OrsRoute | null = null

      for (let attempt = 1; ; attempt++) {
        if (replaced()) return null
        const key = await currentKey()
        if (replaced()) return null
        const signal = local.signal
        const [carRes, bikeRes] = await Promise.allSettled([
          fetchRoute('driving-car', a, b, key, signal),
          fetchRoute('cycling-road', a, b, key, signal),
        ])
        window.clearTimeout(timer)

        // Une requête remplacée s'achève en silence : ni bascule, ni relance.
        if (replaced()) return null

        car = carRes.status === 'fulfilled' ? carRes.value : null
        bike = bikeRes.status === 'fulfilled' ? bikeRes.value : null
        if (car || bike) break

        const quotaFail = [carRes, bikeRes].some(
          (r) =>
            r.status === 'rejected' &&
            (r.reason?.status === 403 || r.reason?.status === 429),
        )

        // Bascule : réservée à la 1ʳᵉ tentative, à un échec total, et à la
        // présence d'une clé de secours (§18.4).
        if (attempt === 1 && quotaFail && (await otherKey())) {
          if (replaced()) return null
          const previous = activeKey.value === 'primary' ? 1 : 2
          const next = switchKey()
          ui.showInfo(
            `Clé ${previous} refusée (quota ?) — nouvelle tentative avec la clé ${next}.`,
          )
          timer = window.setTimeout(() => local.abort(), ORS_TIMEOUT_MS)
          continue
        }

        if (attempt === 2 && quotaFail) {
          ui.showError(
            'Routage impossible : les deux clés sont refusées (403) — quota épuisé ou clés invalides.',
          )
        } else {
          const why = [reasonOf(carRes), reasonOf(bikeRes)]
            .filter(Boolean)
            .join(' · ')
          ui.showError(
            `Routage impossible : ${why || 'service injoignable.'} — relancez, ou réduisez la zone avec les curseurs.`,
          )
        }
        return null
      }

      const identical = await invoke<boolean>('audit_routes_identical', {
        car: car?.coords ?? [],
        carDistance: car?.distance ?? 0,
        bike: bike?.coords ?? [],
        bikeDistance: bike?.distance ?? 0,
      })
      if (replaced()) return null

      return { car, bike, identical }
    } catch (error) {
      if (replaced()) return null
      const reason = error as OrsHttpError | undefined
      ui.showError(`Routage impossible : ${reason?.message ?? 'erreur inattendue.'}`)
      return null
    } finally {
      window.clearTimeout(timer)
      if (!replaced()) {
        controller = null
        isLoading.value = false
      }
    }
  }

  /** Annule la demande en cours (sortie de vue) : son résultat sera ignoré. */
  function cancel(): void {
    generation++
    controller?.abort()
    controller = null
    isLoading.value = false
  }

  /**
   * Aimante un point sur le réseau routier : Hermes ORS d'abord, puis l'API
   * publique. Retourne `null` si les deux échouent — l'appelant garde alors la
   * coordonnée cliquée.
   */
  async function snapPoint(
    profile: OrsProfile,
    point: LatLon,
  ): Promise<LatLon | null> {
    // 1. Instance ORS de hermes (`POST {orsBaseUrl}/snap/{profile}`).
    try {
      const snapped = await invoke<{
        lat: number
        lon: number
        snappedDistance: number
      } | null>('hermes_ors_snap', {
        profile,
        lon: point.lon,
        lat: point.lat,
      })
      if (snapped) return { lat: snapped.lat, lon: snapped.lon }
    } catch {
      /* repli sur l'API publique */
    }

    // 2. API publique HeiGIT (nécessite une clé).
    try {
      const key = await currentKey()
      if (!key) return null
      const controller = new AbortController()
      const timer = window.setTimeout(() => controller.abort(), SNAP_TIMEOUT_MS)
      const response = await fetch(`${ORS_SNAP_BASE}/${profile}`, {
        method: 'POST',
        headers: {
          Authorization: key,
          'Content-Type': 'application/json',
        },
        body: JSON.stringify({
          locations: [[point.lon, point.lat]],
        }),
        signal: controller.signal,
      })
      window.clearTimeout(timer)
      if (!response.ok) return null
      const body = await response.json()
      const coords = body?.locations?.[0]?.location
      if (!Array.isArray(coords) || coords.length < 2) return null
      return { lat: coords[1], lon: coords[0] }
    } catch {
      return null
    }
  }

  return { isLoading, activeKey, requestRoutes, snapPoint, cancel, readKeys }
}
