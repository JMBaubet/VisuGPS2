/**
 * Store Pinia des traces GPX importées.
 *
 * Pattern Setup Store (cf. app.ts, settings.ts).
 * Toute communication avec le disque passe par les commandes Tauri `get_traces`
 * et `import_gpx_file`, car seul le backend connaît le mode d'exécution actif
 * et donc le dossier de stockage approprié.
 */

import { defineStore } from 'pinia'
import { ref, computed } from 'vue'
import { invoke } from '@tauri-apps/api/core'
import { haversineMeters } from '../utils/geo'
// Import croisé avec `communes.ts` : chaque store n'appelle l'autre qu'à
// l'intérieur de ses actions, jamais au chargement du module.
import { useCommunesStore } from './communes'
import { useTunnelsStore } from './tunnels'

// --- Types (miroir exact des structs Rust import_gpx.rs, snake_case) ---

/** Coordonnées géographiques d'un point (latitude, longitude, altitude). */
export interface Point3D {
  lat: number
  lon: number
  alt: number | null
}

/** Statistiques calculées à partir des points de la trace. */
export interface TraceStats {
  start_point: Point3D
  end_point: Point3D
  distance_m: number
  positive_elevation_m: number
  negative_elevation_m: number
  alt_min_m: number | null
  alt_max_m: number | null
  points_count: number
  duration_s: number | null
}

/** Point de trace enrichi (lat, lon, altitude, distance cumulée). */
export interface TracePoint {
  lat: number
  lon: number
  alt: number | null
  distance_m: number
}

/**
 * État de la détection des communes : aucune description, description
 * **partielle** (plus de 5 % de la trace hors de toute commune du dataset) ou
 * **complète**. Miroir du champ `communes_status` du registre.
 */
export type CommunesStatus = 'none' | 'partial' | 'complete'

/**
 * Source d'une trace : la principale, ou sa **trace alternative** dérivée et
 * stockée dans `traces/{trace_id}/alternative/`.
 */
export type TraceVariant = 'main' | 'alternative'

/**
 * Méta de la trace alternative, miroir de `AlternativeMeta` (Rust). Absente
 * (`null`) tant qu'aucune alternative n'existe.
 */
export interface AlternativeMeta {
  /** Distance 3D du GPX alternatif publié (m). */
  distance_m: number
  /** Empreinte SHA256 du GPX alternatif publié. */
  gpx_hash: string | null
  /** D+ lissé de l'altimétrie alternative, `null` tant qu'elle n'existe pas. */
  dplus_m: number | null
  /** Date de publication du GPX alternatif, `null` tant qu'il n'est pas publié. */
  published_at: string | null
  updated_at: string
  altimetrie_validated: boolean
  altimetrie_climb_count: number | null
  altimetrie_validated_climb_count: number | null
  tunnels_status: string | null
  tunnels_count: number | null
  tunnels_validated_count: number | null
  communes_status: string | null
  multiride_status: string | null
  multiride_complete: boolean | null
}

/** Métadonnées complètes d'une trace importée. */
export interface TraceMetadata {
  /** Identifiant unique (UUID v4). */
  id: string
  /** Nom de la trace. */
  name: string
  /** Éditeur / plateforme source (Strava, Garmin Connect, etc.). */
  source: string
  /** URL source si détectée. */
  source_url: string | null
  /** Type d'activité (running, cycling, hiking…). */
  activity_type: string | null
  /** Nom du fichier stocké dans le dossier gpx/. */
  filename: string
  /** Date et heure d'import (ISO 8601 UTC). */
  import_date: string
  /** Statistiques calculées. */
  stats: TraceStats
  /** Empreinte SHA256 du fichier original, préfixée "sha256:". */
  hash: string
  /** Trace marquée comme favorite. */
  favorite: boolean
  /** Trace affichée sur la carte. */
  is_displayed: boolean
  /**
   * Statut d'audit de la trace (module Audit GPX) :
   * `"clean"` (auditée sans anomalie, ou corrections appliquées),
   * `"needs_review"` (anomalies détectées à l'import).
   * Une trace non « clean » ne peut pas entrer en édition caméra : elle est
   * redirigée vers `/audit`.
   */
  audit_status: string
  /**
   * Un audit **appliqué** est archivé dans le dossier de la trace
   * (`audit.json`) : les anomalies détectées et leurs traitements sont
   * consultables depuis la carte du circuit (bouton « Voir les anomalies de la
   * source »). `false` pour les traces sans audit appliqué — y compris celles
   * auditées avant l'archivage.
   */
  audit_archived: boolean
  /**
   * Statut de la détection des passages multiples (module Multiride) :
   * `"none"` (aucun passage détecté), `"pending"` (au moins un passage reste à
   * valider — l'édition caméra est fermée) ou `"validated"` (passages validés
   * par l'utilisateur). `null` pour une trace dont la détection n'a pas encore
   * été jouée : valeur **permissive** — la détection des passages multiples
   * suit l'audit, une trace jamais détectée ne doit pas être bloquée.
   */
  multiride_status: string | null
  /**
   * Tous les **segments** de la détection des passages multiples ont reçu un
   * verdict — approuvé ou écarté. Distinct de `multiride_status` : une
   * validation globale peut être posée alors que des segments restent à
   * examiner.
   *
   * `null` pour un registre antérieur au champ : `get_traces` calcule et
   * persiste la valeur au premier chargement (rattrapage). La carte du circuit
   * colore l'icône `mdi-repeat` en vert seulement quand ce drapeau est `true`.
   */
  multiride_complete: boolean | null
  /**
   * État de la détection des communes traversées (module Communes) : `true`
   * quand une description couvre **toute** la trace.
   *
   * Booléen hérité, aligné sur `communes_status === 'complete'`. Une détection
   * partielle le laisse à `false`.
   */
  communes_completed: boolean
  /**
   * État **tri-état** de la détection des communes :
   * - `none` : aucune description ;
   * - `partial` : une description existe, mais une part significative de la
   *   trace (plus de 5 %) n'est dans aucune commune — trace hors couverture du
   *   dataset, ou communes absentes de son artefact ;
   * - `complete` : toute la trace est couverte.
   *
   * Source de vérité de l'icône `mdi-city` (jaune si partielle, verte si
   * complète). Dérivé de `communes_completed` par le backend pour un registre
   * antérieur au tri-état.
   */
  communes_status: CommunesStatus
  /**
   * L'opérateur a **validé** l'analyse altimétrique : une sauvegarde utilisateur
   * a été effectuée depuis la vue `/altimetrie`.
   *
   * La génération automatique du fichier n'est qu'une proposition — elle ne
   * vaut pas validation. Ce drapeau, lu par la carte du circuit sans lecture de
   * fichier, colore l'icône `mdi-terrain` : jaune tant que l'analyse reste à
   * valider, verte ensuite.
   *
   * Absent des registres antérieurs → `false`.
   */
  altimetrie_validated: boolean
  /**
   * Nombre de montées de l'analyse altimétrique. Permet à la carte de rendre
   * l'icône `mdi-terrain` **blanche** quand l'analyse est validée mais ne
   * contient aucune montée, sans relire `altimetrie.json`.
   *
   * `null` sur un registre antérieur au champ : `get_traces` calcule et
   * persiste la valeur pour les analyses validées (rattrapage).
   */
  altimetrie_climb_count: number | null
  /**
   * Montées dont le marqueur d'examen est posé. L'icône combinée compare ce
   * compteur à `altimetrie_climb_count` : la phase « montées » n'est terminée
   * que lorsque les deux sont égaux.
   *
   * `null` sur un registre antérieur au champ, ou tant qu'aucune analyse
   * n'existe ; `get_traces` le rattrape dès qu'`altimetrie.json` existe.
   */
  altimetrie_validated_climb_count: number | null
  /**
   * « D+ lissé » de l'analyse altimétrique, en mètres : la carte du circuit
   * l'affiche tel quel. `null` quand aucune analyse n'existe — la carte
   * n'affiche alors aucun D+, jamais les stats brutes d'import.
   */
  altimetrie_dplus_m: number | null
  /**
   * Statut de la détection des tunnels (module Tunnels) : `waiting_validate`
   * (fichier avec tunnels, pas encore validé), `success` (validation opérateur
   * ou détection sans tunnel), `outside_coverage` (trace hors du dataset servi,
   * résultat vide non concluant), `error`, `not_configured`, `missing_pbf`.
   *
   * `null` sur un registre antérieur ; `get_traces` rattrape les fichiers
   * `tunnels.json` déjà présents.
   */
  tunnels_status: string | null
  /**
   * Nombre de tunnels **logiques** (un groupe fusionné compte une fois), pour
   * l'infobulle de l'icône combinée.
   */
  tunnels_count: number | null
  /**
   * Groupes de tunnels dont tous les tronçons sont validés. La phase
   * « tunnels » de l'icône combinée n'est terminée que lorsque ce compteur
   * égale `tunnels_count`.
   *
   * `null` sur un registre antérieur ; `get_traces` le rattrape dès que
   * `tunnels.json` existe.
   */
  tunnels_validated_count: number | null
  /**
   * Trace alternative dérivée de celle-ci, ou `null`. Elle vit dans son
   * sous-dossier et n'a pas d'entrée de registre propre : la supprimer avec la
   * principale est une cascade du dossier.
   */
  alternative: AlternativeMeta | null
  /**
   * Date de la dernière récupération météo réussie pour ce circuit
   * (ISO 8601 UTC), ou `null` quand aucune donnée n'a encore été récupérée.
   * Résumé écrit dans le registre par le module `weather` pour colorer
   * l'icône météo sans relire `weather.json`.
   */
  weather_updated_at: string | null
}

// --- Store ---

export const useTracesStore = defineStore('traces', () => {
  // État réactif
  const traces = ref<TraceMetadata[]>([])
  const loading = ref(false)
  /** Centre courant de la carte (mis à jour par Map.vue sur moveend). */
  const mapCenter = ref<{ lat: number; lon: number }>({ lat: 43.7, lon: 2.0 })
  /**
   * id de la trace « focus » temporaire (clic sur Info dans Circuit.vue), ou null.
   * État UI éphémère observé par Map.vue pour isoler et cadrer la trace.
   */
  const focusedTraceId = ref<string | null>(null)
  /**
   * id de la trace à **cadrer** sur la carte (import récent) — signal
   * transitoire **one-shot**, posé par `importerGpx` et consommé (remis à null)
   * par `Map.vue` dès qu'un cadrage est tenté. Un signal posé avant que la
   * carte soit prête reste armé jusqu'au `load`, qui le reprend : il est donc
   * toujours soit honoré, soit en attente — jamais oublié.
   */
  const traceToFrameId = ref<string | null>(null)
  /**
   * Identifiants des traces actuellement visibles dans le viewport de la carte
   * (feuilles des clusters rendus + points individuels non clusterises).
   * Mis a jour par Map.vue via `setVisibleTraceIds` sur moveend / sourcedata.
   */
  const visibleTraceIds = ref<Set<string>>(new Set())
  /** Cache des géométries (LineString) déjà chargées depuis le backend, keyé par id. */
  const geometryCache = new Map<string, GeoJSON.Feature>()

  /** Clé de cache d'une source : l'identifiant seul pour la principale. */
  function geometryKey(traceId: string, variant: TraceVariant = 'main'): string {
    return variant === 'alternative' ? `${traceId}:alternative` : traceId
  }

  // Getters
  const traceCount = computed(() => traces.value.length)

  /** Traces triées par distance croissante au centre courant de la carte. */
  const sortedTracesByDistance = computed(() =>
    [...traces.value]
      .map(t => ({
        trace: t,
        distance: haversineMeters(
          mapCenter.value.lat,
          mapCenter.value.lon,
          t.stats.start_point.lat,
          t.stats.start_point.lon,
        ),
      }))
      .sort((a, b) => a.distance - b.distance)
      .map(entry => entry.trace),
  )

  /**
   * Traces visibles dans le viewport courant de la carte, triees par distance
   * croissante au centre. Seules les traces dont l'identifiant figure dans
   * `visibleTraceIds` (mis a jour par Map.vue) sont retenues.
   */
  const visibleTracesByDistance = computed(() =>
    sortedTracesByDistance.value.filter(t => visibleTraceIds.value.has(t.id)),
  )

  /**
   * Charge la liste des traces depuis le backend.
   * Le backend lit le registre traces.json du mode d'exécution actif.
   * Invalide au passage le cache de géométrie des traces dont le GPX a été
   * réécrit (empreinte SHA256 modifiée) — cf. commentaire ci-dessous.
   */
  async function loadTraces() {
    loading.value = true
    try {
      const next = await invoke<TraceMetadata[]>('get_traces')
      // Le GPX d'une trace peut avoir été réécrit depuis le dernier chargement
      // (audit, lissage d'altitude des tunnels) : son empreinte SHA256 change et
      // `trace.geojson` est régénéré, mais le cache mémoire détient encore
      // l'ancienne LineString. On l'invalide avant de publier la liste, sinon la
      // carte continuerait d'afficher la trace d'avant la réécriture.
      const previousHashes = new Map<string, string>()
      for (const trace of traces.value) {
        previousHashes.set(trace.id, trace.hash)
        if (trace.alternative?.gpx_hash) {
          previousHashes.set(
            geometryKey(trace.id, 'alternative'),
            trace.alternative.gpx_hash,
          )
        }
      }
      for (const trace of next) {
        const previous = previousHashes.get(trace.id)
        if (previous !== undefined && previous !== trace.hash) {
          geometryCache.delete(trace.id)
        }

        const altKey = geometryKey(trace.id, 'alternative')
        const previousAlt = previousHashes.get(altKey)
        const nextAlt = trace.alternative?.gpx_hash ?? undefined
        if (previousAlt !== nextAlt) {
          // Alternative apparue, disparue ou republiée : la géométrie en cache
          // ne décrit plus le fichier.
          geometryCache.delete(altKey)
        }
      }
      traces.value = next
    } catch (error) {
      console.error('Impossible de charger les traces :', error)
      traces.value = []
    } finally {
      loading.value = false
    }
  }

  /**
   * Importe un fichier GPX via la commande Tauri.
   * Le backend ouvre un sélecteur natif, parse le fichier, copie le GPX dans
   * le dossier du mode actif, et met à jour le registre.
   *
   * Lève une erreur (string) en cas de doublon, fichier invalide, ou annulation.
   */
  async function importerGpx(): Promise<TraceMetadata> {
    loading.value = true
    try {
      const result = await invoke<TraceMetadata>('import_gpx_file')
      // Recharger la liste depuis le backend (source de vérité)
      await loadTraces()
      // La nouvelle trace est **forcée en affichage** et demandée en cadrage
      // (signal one-shot consommé par Map.vue). Best-effort : un échec
      // d'affichage/cadrage ne doit pas faire échouer l'import.
      try {
        await updateTrace(result.id, { is_displayed: true })
        traceToFrameId.value = result.id
      } catch (error) {
        console.error(`Impossible d'afficher/cadrer la trace ${result.id} :`, error)
      }
      // Trace déjà propre : la détection de ses communes et de ses tunnels suit
      // immédiatement l'import. Une trace à auditer suivra la validation de son
      // audit (`auditStore.validateAndRewrite`).
      if (result.audit_status === 'clean') {
        useCommunesStore().request(result.id)
        useTunnelsStore().request(result.id)
      }
      return result
    } finally {
      loading.value = false
    }
  }

  /**
   * Supprime une trace par son identifiant.
   * Le backend supprime le fichier GPX et l'entrée du registre.
   * Après suppression, recharge la liste depuis le backend.
   */
  async function supprimerTrace(traceId: string): Promise<void> {
    loading.value = true
    try {
      await invoke('delete_trace', { traceId })   // camelCase TS → trace_id Rust
      geometryCache.delete(traceId)               // invalider le cache de géométrie
      geometryCache.delete(geometryKey(traceId, 'alternative'))
      await loadTraces()                           // recharger (source de vérité = backend)
    } finally {
      loading.value = false
    }
  }

  /**
   * Met à jour partiellement une trace (favorite, affichage).
   * Seuls les champs fournis dans le patch sont modifiés.
   * Après mise à jour, recharge la liste depuis le backend.
   */
  async function updateTrace(
    traceId: string,
    patch: { favorite?: boolean; is_displayed?: boolean },
  ): Promise<void> {
    loading.value = true
    try {
      await invoke('update_trace', {
        traceId,                                   // camelCase TS → trace_id Rust
        favorite: patch.favorite ?? null,           // Option<bool> Rust → null si absent
        isDisplayed: patch.is_displayed ?? null,    // camelCase TS → is_displayed Rust
      })
      await loadTraces()
    } finally {
      loading.value = false
    }
  }

  /**
   * Récupère la géométrie (LineString) d'une trace depuis le backend.
   *
   * Utilise un cache interne (`geometryCache`) pour éviter de relire le backend
   * à chaque bascule d'affichage d'une même trace. Le cache est vidé à la
   * suppression d'une trace, et `loadTraces` invalide les entrées dont le GPX a
   * été réécrit (empreinte modifiée).
   */
  async function getTraceGeometry(
    traceId: string,
    variant: TraceVariant = 'main',
  ): Promise<GeoJSON.Feature> {
    const key = geometryKey(traceId, variant)
    const cached = geometryCache.get(key)
    if (cached) return cached

    const result = await invoke<{ id: string; geometry: GeoJSON.Feature }>(
      'get_trace_geometry',
      variant === 'alternative' ? { traceId, variant } : { traceId },
    )
    geometryCache.set(key, result.geometry)
    return result.geometry
  }

  /**
   * Récupère les points enrichis d'une trace (altitude + distance cumulée).
   *
   * Le backend re-parse le GPX original à la demande et calcule la distance
   * 3D cumulée (Haversine + delta_alt). Pas de cache côté frontend (les
   * points ne sont chargés qu'une fois à l'entrée en édition).
   */
  async function getTracePoints(
    traceId: string,
    variant: TraceVariant = 'main',
  ): Promise<TracePoint[]> {
    const result = await invoke<{ id: string; points: TracePoint[] }>(
      'get_trace_points',
      variant === 'alternative' ? { traceId, variant } : { traceId },
    )
    return result.points
  }

  /**
   * Invalide la géométrie mise en cache d'une trace (à appeler quand le GPX
   * source change, ex. après une finalisation de nettoyage) afin que la
   * prochaine lecture relise le backend.
   */
  function invalidateGeometry(
    traceId: string,
    variant: TraceVariant = 'main',
  ) {
    geometryCache.delete(geometryKey(traceId, variant))
  }

  /**
   * Reflète en mémoire l'état de détection des communes d'une trace, **sans
   * relire le registre** : le backend vient d'écrire le statut (détection
   * aboutie ou partielle, réinitialisation de diagnostic), l'entrée en mémoire
   * doit simplement le suivre — les cartes de circuit s'y adossent.
   *
   * Le booléen hérité `communes_completed` est maintenu en cohérence :
   * `true` seulement pour `complete`.
   */
  function setCommunesStatus(traceId: string, status: CommunesStatus): void {
    const trace = traces.value.find(t => t.id === traceId)
    if (!trace) return
    trace.communes_status = status
    trace.communes_completed = status === 'complete'
  }

  /**
   * Met à jour le centre de la carte.
   * Appelé par Map.vue sur moveend pour synchroniser le tri par distance.
   */
  function updateMapCenter(lat: number, lon: number) {
    mapCenter.value = { lat, lon }
  }

  /**
   * Met à jour l'ensemble des identifiants de traces visibles dans le viewport.
   * Appelé par Map.vue apres un moveend ou un evenement sourcedata.
   * Un nouveau Set est créé pour garantir la réactivité de Vue.
   */
  function setVisibleTraceIds(ids: Iterable<string>) {
    visibleTraceIds.value = new Set(ids)
  }

  // Exposition publique
  return {
    // État
    traces,
    loading,
    mapCenter,
    focusedTraceId,
    traceToFrameId,
    visibleTraceIds,
    // Getters
    traceCount,
    sortedTracesByDistance,
    visibleTracesByDistance,
    // Actions
    loadTraces,
    importerGpx,
    supprimerTrace,
    updateTrace,
    getTraceGeometry,
    getTracePoints,
    invalidateGeometry,
    setCommunesStatus,
    updateMapCenter,
    setVisibleTraceIds,
  }
})
