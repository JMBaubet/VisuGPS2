<script setup lang="ts">
/**
 * Panneau d'action contextuel de l'anomalie sélectionnée (IHM §6).
 *
 * La vue principale est la **demande de routage** : dès qu'une anomalie `pending`
 * est sélectionnée, les deux ancres sont posées sur la carte et la requête
 * OpenRouteService part automatiquement. Elle est relancée à chaque déplacement
 * d'une ancre sur un nouveau point (anti-rebond court), et le panneau affiche :
 * - un tracé commun voiture/vélo → bouton « Appliquer le routage » ;
 * - deux tracés différents → radios Voiture / Vélo de route et bouton
 *   « Appliquer ».
 *
 * Un séparateur ferme la section avec les actions secondaires : faux positif,
 * suppression de points (dont le comportement sera revu plus tard), annuler.
 *
 * Les vues `delSel`, `fpMode` et `undoMode` conservent leur fonctionnement. En
 * **consultation** (`readonly`), le panneau décrit l'anomalie sans ancrage ni
 * requête ni action.
 */
import { ref, computed, watch, onUnmounted } from 'vue'
import { useAuditStore, type Finding, type LatLon } from '../../stores/audit'
import { useUiStore } from '../../stores/ui'
import { useAuditOrs, type OrsProfile } from '../../composables/useAuditOrs'
import { AUDIT_COLORS } from './auditMapLayers'
import {
  clampCorrectionRange,
  correctionDomain,
  type CorrectionKind,
} from '../../utils/auditRanges'

const props = defineProps<{
  finding: Finding
  /**
   * Consultation d'un audit validé : le panneau décrit l'anomalie et son
   * traitement, mais n'offre plus aucune action (ni correction, ni annulation).
   */
  readonly?: boolean
}>()
const emit = defineEmits<{ close: [] }>()

const auditStore = useAuditStore()
const ui = useUiStore()
const ors = useAuditOrs()

type PanelView = 'route' | 'delSel' | 'fpMode' | 'undoMode'

/** Délai laissé à l'utilisateur entre deux points d'une même ancre. */
const ROUTE_DEBOUNCE_MS = 300
/** Couleurs des tracés ORS, identiques à celles de la carte. */
const CAR_COLOR = AUDIT_COLORS.routeCar
const BIKE_COLOR = AUDIT_COLORS.routeBike

const currentView = ref<PanelView>('route')
/** Profil retenu quand les deux tracés diffèrent (défaut : voiture). */
const selectedProfile = ref<OrsProfile>('driving-car')
/** Calcul en cours (anti-rebond compris) — pilote l'indicateur du panneau. */
const requestPending = ref(false)
/** Échec du dernier calcul (les requêtes remplacées, elles, sont muettes). */
const routeError = ref<string | null>(null)

let debounceTimer: number | null = null
/** Numéro de la requête courante : un résultat dépassé est ignoré. */
let requestSeq = 0

/**
 * Bornes de la vue de routage : les ancres conservées. Comme la plage de
 * suppression, la source est le store — le panneau et la carte partagent la
 * même plage.
 */
const routeRange = computed<[number, number]>(
  () => auditStore.routeRange ?? [zoneStart.value, zoneEnd.value],
)

/** Emprise détectée de l'anomalie — le point de départ du réglage. */
const zoneStart = computed(() => props.finding.parts[0]?.s ?? 0)
const zoneEnd = computed(() => props.finding.parts[0]?.e ?? 0)

/**
 * Domaine des deux corrections : l'écart entre les anomalies voisines non
 * corrigées. La plage peut ainsi **déborder l'emprise** détectée ; la règle est
 * partagée avec la carte par `utils/auditRanges`.
 */
const correctionBounds = computed(() =>
  correctionDomain(props.finding, auditStore.findings, auditStore.working.length),
)

/** Nature du réglage de suppression : AR (plage) ou RP (curseurs épargnants). */
const deleteKind = computed<CorrectionKind>(() =>
  props.finding.kind === 'rp' ? 'rp' : 'ar',
)

/**
 * Bornes de la plage de suppression.
 *
 * La source est le store, partagée avec la carte : les curseurs du panneau et
 * les poignées de la carte désignent la même plage. Les deux curseurs
 * **restent** dans la trace ; seuls les points entre eux sont supprimés.
 */
const delRange = computed<[number, number]>(
  () => auditStore.deleteRange ?? [zoneStart.value, zoneEnd.value],
)

/**
 * Suppression impossible : les curseurs sont collés, il n'y a aucun point entre
 * eux. Vrai pour l'aller-retour comme pour la boucle.
 */
const deleteBlocked = computed(
  () => delRange.value[1] - delRange.value[0] < 2,
)

/** Titre : « label · pts s → e » (à traiter) ou label seul (corrigée). */
const title = computed(() => {
  const f = props.finding
  const part = f.parts[0]
  if (f.status === 'corrected' || !part) return f.label
  return `${f.label} · pts ${part.s + 1} → ${part.e + 1}`
})

/**
 * Note d'aide de la vue de suppression.
 *
 * Les deux curseurs sont conservés : quelle que soit l'anomalie, la plage
 * supprimée est l'intérieur de la plage réglée.
 */
const deleteNote = computed(() =>
  "Les poignées de début (verte) et de fin (rouge) sont conservées dans la trace : seuls les points entre elles seront supprimés. Les points bleus restent, les points gris disparaissent, le tracé gris suit la partie supprimée et le vecteur jaune la relie de bout en bout. Elles peuvent déborder l'emprise, jusqu'aux anomalies voisines sans les mordre.",
)

/** Note de la vue d'annulation, selon le type de correction. */
const undoNote = computed(() => {
  const kind =
    props.finding.correction === 'delete'
      ? 'points supprimés'
      : props.finding.correction === 'route-car'
        ? 'routage voiture'
        : 'routage vélo'
  return `Anomalie corrigée (${kind}). L'annulation restaure les points d'origine et remet le statut à « À traiter ».`
})

// ─── Cycle de vue ─────────────────────────────────────────────────────

/** Place la vue selon le statut de l'anomalie. */
function syncView(): void {
  const f = props.finding
  if (f.status === 'pending') currentView.value = 'route'
  else if (f.status === 'fp') currentView.value = 'fpMode'
  else currentView.value = 'undoMode'
}

// ─── Routage OpenRouteService (IHM §7) ────────────────────────────────

/** Coordonnée d'ancrage : la trace de travail, jamais un point snapé (§18.2). */
function anchorAt(index: number): LatLon {
  const p = auditStore.working[index]
  return { lat: p?.lat ?? 0, lon: p?.lon ?? 0 }
}

/**
 * Ancres par défaut : les points de contexte sain (AR) ou les ancres radiales
 * (RP), bornées par les anomalies voisines.
 */
function defaultAnchors(): [number, number] {
  const f = props.finding
  const domain = correctionBounds.value
  let u = f.parts[0]?.s ?? domain.startMin
  let v = f.parts[0]?.e ?? domain.endMax
  if (f.kind === 'rp') {
    const anchors = auditStore.overlayOf(f.id)?.anchors
    if (anchors) {
      u = anchors.up
      v = anchors.dn
    }
  } else {
    u = f.ctx.up ?? u
    v = f.ctx.dn ?? v
  }
  return clampCorrectionRange('route', [u, v], domain)
}

/** Arrête le minuteur et invalide la requête éventuellement en vol. */
function cancelPending(): void {
  if (debounceTimer !== null) {
    window.clearTimeout(debounceTimer)
    debounceTimer = null
  }
  requestSeq++
  requestPending.value = false
  ors.cancel()
}

/**
 * Demande l'itinéraire après un court délai : un glissement d'ancre traverse
 * plusieurs points, on ne lance la requête qu'une fois le curseur reposé.
 */
function scheduleRequest(): void {
  requestSeq++
  requestPending.value = true
  routeError.value = null
  auditStore.clearRoutePreview()
  if (debounceTimer !== null) window.clearTimeout(debounceTimer)
  debounceTimer = window.setTimeout(() => {
    debounceTimer = null
    void runRequest()
  }, ROUTE_DEBOUNCE_MS)
}

/** Lance (ou relance) la requête pour les ancres courantes. */
async function runRequest(): Promise<void> {
  if (currentView.value !== 'route' || props.readonly) return
  const range = auditStore.routeRange
  if (!range) return

  const seq = ++requestSeq
  const [start, end] = range
  requestPending.value = true
  routeError.value = null

  const result = await ors.requestRoutes(anchorAt(start), anchorAt(end))
  if (seq !== requestSeq) return // remplacée : la nouvelle requête gère l'état

  requestPending.value = false
  if (!result) {
    routeError.value =
      'Routage indisponible : vérifiez la connexion ou les clés OpenRouteService, puis réessayez.'
    return
  }

  // Conserve le choix de l'utilisateur tant que son profil reste disponible.
  if (!result.car) selectedProfile.value = 'cycling-road'
  else if (!result.bike) selectedProfile.value = 'driving-car'

  auditStore.setRoutePreview({
    car: result.car,
    bike: result.bike,
    identical: result.identical,
    profile: result.identical ? 'driving-car' : selectedProfile.value,
    start,
    end,
  })
}

/** Ouvre la vue de routage : pose les ancres ; la requête suit d'elle-même. */
function beginRouting(): void {
  if (props.readonly || props.finding.status !== 'pending') return
  cancelPending()
  auditStore.clearRoutePreview()
  auditStore.setRouteRange(defaultAnchors())
  scheduleRequest()
}

// Les changements d'ancres (glissement sur la carte) relancent la requête.
watch(
  () => auditStore.routeRange,
  range => {
    if (currentView.value !== 'route' || props.readonly) return
    if (!range) return
    scheduleRequest()
  },
)

// Changement d'anomalie ou de statut : on repositionne la vue et les ancres.
watch(
  () => [props.finding.id, props.finding.status] as const,
  () => {
    syncView()
    if (currentView.value === 'route') {
      beginRouting()
    } else {
      cancelPending()
      auditStore.clearRoutePreview()
      auditStore.setRouteRange(null)
    }
  },
  { immediate: true },
)

// Toute sortie d'une vue abandonne son état transitoire.
watch(currentView, view => {
  if (view !== 'delSel') {
    auditStore.clearDeletePreview()
    auditStore.setDeleteRange(null)
  }
  if (view !== 'route') {
    cancelPending()
    auditStore.clearRoutePreview()
    auditStore.setRouteRange(null)
  }
})

onUnmounted(() => {
  cancelPending()
  clearPreviews()
})

/** Abandonne tous les aperçus en cours (suppression et routage). */
function clearPreviews(): void {
  auditStore.clearDeletePreview()
  auditStore.clearRoutePreview()
  auditStore.setRouteRange(null)
  auditStore.setDeleteRange(null)
}

// ─── Suppression de points ────────────────────────────────────────────

/** Ouvre le réglage de la plage ; l'ouverture supprime tout l'intérieur. */
async function openDeleteSel(): Promise<void> {
  const f = props.finding
  if (f.status !== 'pending') return
  if (zoneEnd.value - zoneStart.value < 2) {
    ui.showError('Emprise trop courte pour une suppression de points.')
    return
  }
  cancelPending()
  auditStore.clearRoutePreview()
  auditStore.setRouteRange(null)
  auditStore.setDeleteRange(
    clampCorrectionRange(
      deleteKind.value,
      [zoneStart.value, zoneEnd.value],
      correctionBounds.value,
    ),
  )
  currentView.value = 'delSel'
  await refreshPreview()
}

/**
 * Recalcule l'aperçu puis réécrit les bornes effectives dans le store.
 *
 * Le clampage final (traversée, bords de trace) est fait côté Rust ; la plage
 * réglée peut déborder l'emprise, seule la garde d'imbrication du backend
 * protège les anomalies voisines en attente.
 */
async function refreshPreview(): Promise<void> {
  const [start, end] = delRange.value
  try {
    await auditStore.previewDelete(start, end)
    const applied = auditStore.deletePreview
    if (applied) {
      const current = auditStore.deleteRange
      if (
        !current ||
        current[0] !== applied.start ||
        current[1] !== applied.end
      ) {
        auditStore.setDeleteRange([applied.start, applied.end])
      }
    }
  } catch (error) {
    const msg = typeof error === 'string' ? error : "Aperçu impossible."
    ui.showError(msg)
  }
}

/**
 * Validation : applique la suppression et ferme le panneau.
 *
 * Les deux curseurs **restent** dans la trace, quel que soit le type
 * d'anomalie : la plage envoyée au backend est l'intérieur de la plage réglée
 * (`début+1 … fin−1`). Sans quoi l'aperçu et le résultat différeraient de deux
 * points.
 */
async function doDelete(): Promise<void> {
  const f = props.finding
  const [start, end] = delRange.value
  const ds = start + 1
  const de = end - 1
  try {
    await auditStore.applyDelete(f.id, ds, de)
    emit('close')
  } catch (error) {
    const msg = typeof error === 'string' ? error : 'Suppression refusée.'
    ui.showError(msg)
  }
}

/** Revient au routage : les ancres sont reposées, la requête repart. */
function cancelDelSel(): void {
  auditStore.clearDeletePreview()
  auditStore.setDeleteRange(null)
  currentView.value = 'route'
  beginRouting()
}

// ─── Faux positif ─────────────────────────────────────────────────────

async function markFp(): Promise<void> {
  try {
    await auditStore.markFp(props.finding.id)
  } catch (error) {
    const msg = typeof error === 'string' ? error : 'Marquage impossible.'
    ui.showError(msg)
  }
}

async function unmarkFp(): Promise<void> {
  try {
    await auditStore.unmarkFp(props.finding.id)
    currentView.value = 'route'
  } catch (error) {
    const msg = typeof error === 'string' ? error : 'Retrait impossible.'
    ui.showError(msg)
  }
}

// ─── Annulation ───────────────────────────────────────────────────────

async function undo(): Promise<void> {
  try {
    await auditStore.undoCorrection(props.finding.id)
    currentView.value = 'route'
  } catch (error) {
    const msg = typeof error === 'string' ? error : 'Annulation impossible.'
    ui.showError(msg)
  }
}

// ─── Résultat du routage ──────────────────────────────────────────────

/** Aperçu de routage courant, s'il porte sur l'anomalie affichée. */
const routePreview = computed(() =>
  auditStore.routePreview && auditStore.selectedFindingId === props.finding.id
    ? auditStore.routePreview
    : null,
)

// Le profil coché commande le liseré blanc de l'aperçu sur la carte : le choix
// du radio est reporté dans l'aperçu partagé.
watch(selectedProfile, profile => {
  const preview = routePreview.value
  if (!preview || preview.identical || preview.profile === profile) return
  auditStore.setRoutePreview({ ...preview, profile })
})

/** Trace d'un profil : `null` si le profil est indisponible. */
function routeOf(profile: OrsProfile) {
  const preview = routePreview.value
  if (!preview) return null
  return profile === 'driving-car' ? preview.car : preview.bike
}

/** Métriques d'un profil : « X,XX km · 12 min », ou « indisponible ». */
function routeInfo(profile: OrsProfile): string {
  const route = routeOf(profile)
  if (!route) return 'indisponible'
  return `${formatKm(route.distance)} · ${formatOrsDuration(route.duration)}`
}

/** Distance en kilomètres, deux décimales, virgule française. */
function formatKm(meters: number): string {
  return `${(meters / 1000).toFixed(2).replace('.', ',')} km`
}

/** Durée au format de la référence : « 45 s », « 12 min », « 1,5 h ». */
function formatOrsDuration(seconds: number): string {
  if (seconds < 90) return `${Math.round(seconds)} s`
  if (seconds < 5400) return `${Math.round(seconds / 60)} min`
  return `${(seconds / 3600).toFixed(1).replace('.', ',')} h`
}

/** Note de la vue de choix lorsque les deux tracés sont identiques (§7.3). */
const identicalNote = computed(() => {
  const preview = routePreview.value
  if (!preview?.identical || !preview.car) return ''
  return `Tracé unique — voiture et vélo de route identiques (${formatKm(preview.car.distance)}).`
})

/** Relance manuelle après un échec. */
function retry(): void {
  void runRequest()
}

/**
 * Applique le tracé retenu et ferme le panneau (IHM §7.4).
 *
 * Le profil est imposé à la voiture quand les deux tracés sont identiques : les
 * radios sont alors masqués.
 */
async function applyRoute(): Promise<void> {
  const preview = routePreview.value
  const finding = props.finding
  if (!preview || finding.status !== 'pending') return

  const profile: OrsProfile = preview.identical ? 'driving-car' : selectedProfile.value
  const route = routeOf(profile)
  if (!route) {
    ui.showError('Ce tracé est indisponible.')
    return
  }

  try {
    await auditStore.applyRoute(
      finding.id,
      preview.start,
      preview.end,
      route.coords,
      profile,
    )
    cancelPending()
    auditStore.clearRoutePreview()
    auditStore.setRouteRange(null)
    emit('close')
  } catch (error) {
    const msg = typeof error === 'string' ? error : 'Routage refusé.'
    ui.showError(msg)
  }
}
</script>

<template>
  <v-card class="audit-action-panel" variant="elevated" elevation="8">
    <v-card-title class="d-flex justify-space-between align-center text-body-2">
      <span>{{ title }}</span>
      <v-btn
        icon="mdi-close"
        size="small"
        variant="text"
        title="Fermer"
        @click="emit('close')"
      />
    </v-card-title>

    <!-- Vue routage — vue principale d'une anomalie à traiter -->
    <v-card-text v-if="currentView === 'route'">
      <p v-if="readonly" class="text-caption mb-0">
        Consultation : les corrections ne peuvent plus être modifiées.
      </p>

      <template v-else>
        <div class="d-flex flex-wrap ga-2 mb-2">
          <v-chip size="small" color="success" variant="tonal" label>
            Début · pt {{ routeRange[0] + 1 }}
          </v-chip>
          <v-chip size="small" color="error" variant="tonal" label>
            Fin · pt {{ routeRange[1] + 1 }}
          </v-chip>
        </div>
        <p class="text-caption text-medium-emphasis mb-3">
          Déplacez les poignées <b class="text-success">verte</b> (début) et
          <b class="text-error">rouge</b> (fin) : l'itinéraire est recalculé
          automatiquement.
        </p>

        <div v-if="requestPending" class="d-flex align-center ga-3 py-2">
          <v-progress-circular indeterminate size="20" width="2" color="primary" />
          <span class="text-caption">Calcul de l'itinéraire…</span>
        </div>

        <v-alert
          v-else-if="routeError"
          density="compact"
          variant="tonal"
          type="error"
          class="mb-2"
        >
          <div>{{ routeError }}</div>
          <v-btn size="small" variant="text" class="px-0" @click="retry">
            Réessayer
          </v-btn>
        </v-alert>

        <template v-else-if="routePreview">
          <v-alert
            v-if="routePreview.identical"
            density="compact"
            variant="tonal"
            type="info"
            class="mb-2"
          >
            {{ identicalNote }}
          </v-alert>

          <v-btn
            v-if="routePreview.identical"
            block
            color="success"
            @click="applyRoute"
          >
            Appliquer le routage
          </v-btn>

          <template v-else>
            <v-radio-group v-model="selectedProfile" hide-details class="mb-2">
              <v-radio value="driving-car" :disabled="!routePreview.car">
                <template #label>
                  <span class="route-option">
                    <span class="route-dot" :style="{ background: CAR_COLOR }" />
                    <span :style="{ color: CAR_COLOR }">Voiture</span>
                    <span class="text-caption ml-2">
                      {{ routeInfo('driving-car') }}
                    </span>
                  </span>
                </template>
              </v-radio>
              <v-radio value="cycling-road" :disabled="!routePreview.bike">
                <template #label>
                  <span class="route-option">
                    <span class="route-dot" :style="{ background: BIKE_COLOR }" />
                    <span :style="{ color: BIKE_COLOR }">Vélo de route</span>
                    <span class="text-caption ml-2">
                      {{ routeInfo('cycling-road') }}
                    </span>
                  </span>
                </template>
              </v-radio>
            </v-radio-group>

            <v-btn block color="success" @click="applyRoute">Appliquer</v-btn>
          </template>
        </template>

        <p v-else class="text-caption text-medium-emphasis mb-0">
          En attente de l'itinéraire…
        </p>
      </template>
    </v-card-text>

    <!-- Actions secondaires, après le séparateur -->
    <template v-if="currentView === 'route' && !readonly">
      <v-divider />
      <v-card-actions class="flex-column align-stretch">
        <v-btn block color="info" prepend-icon="mdi-cancel" @click="markFp">
          Faux positif
        </v-btn>
        <v-btn
          block
          color="warning"
          prepend-icon="mdi-content-cut"
          @click="openDeleteSel"
        >
          Suppression de points
        </v-btn>
        <v-btn block variant="text" @click="emit('close')">Annuler</v-btn>
      </v-card-actions>
    </template>

    <!-- Vue suppression -->
    <v-card-text v-if="currentView === 'delSel'">
      <v-alert density="compact" variant="tonal" type="warning" class="mb-4">
        {{ deleteNote }}
      </v-alert>

      <div class="d-flex flex-wrap ga-2 mb-2">
        <v-chip size="small" color="success" variant="tonal" label>
          Début · pt {{ delRange[0] + 1 }}
        </v-chip>
        <v-chip size="small" color="error" variant="tonal" label>
          Fin · pt {{ delRange[1] + 1 }}
        </v-chip>
      </div>
      <p class="text-caption text-medium-emphasis mb-0">
        Déplacez la poignée <b class="text-success">verte</b> (début) ou
        <b class="text-error">rouge</b> (fin) sur la carte.
      </p>

      <v-row class="mt-3">
        <v-col>
          <v-btn block color="error" :disabled="deleteBlocked" @click="doDelete">
            Supprimer
          </v-btn>
        </v-col>
        <v-col>
          <v-btn block variant="text" @click="cancelDelSel">Annuler</v-btn>
        </v-col>
      </v-row>
    </v-card-text>

    <!-- Vue faux positif -->
    <v-card-text v-if="currentView === 'fpMode'">
      <p class="text-body-2 mb-3">
        Cette anomalie est marquée <b>faux positif</b> : elle sera laissée telle
        quelle dans le GPX généré.
      </p>
      <template v-if="readonly">
        <p class="text-caption">Consultation : les corrections ne peuvent plus être modifiées.</p>
      </template>
      <v-btn v-else block variant="tonal" prepend-icon="mdi-undo" @click="unmarkFp">
        Retirer le marqueur
      </v-btn>
    </v-card-text>

    <!-- Vue annulation -->
    <v-card-text v-if="currentView === 'undoMode'">
      <p class="text-body-2 mb-3">{{ undoNote }}</p>
      <template v-if="readonly">
        <p class="text-caption">Consultation : les corrections ne peuvent plus être modifiées.</p>
      </template>
      <v-btn v-else block color="warning" prepend-icon="mdi-undo" @click="undo">
        Annuler la correction
      </v-btn>
    </v-card-text>
  </v-card>
</template>

<style scoped>
.audit-action-panel {
  position: absolute;
  top: 16px;
  left: 16px;
  width: 320px;
  z-index: 10;
}

.route-option {
  display: inline-flex;
  align-items: center;
}

.route-dot {
  display: inline-block;
  width: 10px;
  height: 10px;
  border-radius: 50%;
  margin-right: 6px;
  vertical-align: middle;
}
</style>
