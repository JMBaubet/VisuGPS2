<script setup lang="ts">
/**
 * Panneau d'action contextuel de l'anomalie sélectionnée (IHM §6).
 *
 * Six vues exclusives, déterminées par le statut de l'anomalie :
 * - `main` (à traiter) : routage, suppression de points, faux positif ;
 * - `routeSel` / `choice` : correction par routage OpenRouteService —
 *   intégrées à la sous-étape 4.4 (message d'attente en attendant) ;
 * - `delSel` : réglage de la plage à supprimer, avec **aperçu** sur la carte ;
 * - `fpMode` : retrait du marqueur faux positif ;
 * - `undoMode` : annulation de la correction.
 *
 * L'aperçu de suppression est **prospectif** : il ne modifie jamais la trace de
 * travail et est abandonné à toute sortie de vue (`delClose` de la référence).
 *
 * En **consultation** (`readonly`), le panneau conserve les descriptions — ce
 * qui a été corrigé et comment — mais masque toutes les actions : une
 * correction archivée n'est plus annulable.
 */
import { ref, computed, watch, onUnmounted } from 'vue'
import { useAuditStore, type Finding, type LatLon } from '../../stores/audit'
import { useUiStore } from '../../stores/ui'
import { useAuditOrs, type OrsProfile } from '../../composables/useAuditOrs'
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

type PanelView =
  | 'main'
  | 'routeSel'
  | 'choice'
  | 'delSel'
  | 'fpMode'
  | 'undoMode'

const currentView = ref<PanelView>('main')

/**
 * Bornes de la vue de routage : les ancres conservées. Comme la plage de
 * suppression, la source est le store — le panneau et la carte partagent la
 * même plage.
 */
const routeRange = computed<[number, number]>(
  () => auditStore.routeRange ?? [zoneStart.value, zoneEnd.value],
)
/** Profil retenu dans la vue de choix (défaut : voiture). */
const selectedProfile = ref<OrsProfile>('driving-car')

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
 * les poignées de la carte désignent la même plage.
 */
const delRange = computed<[number, number]>(
  () => auditStore.deleteRange ?? [zoneStart.value, zoneEnd.value],
)

/** Suppression impossible : une boucle sans point supprimable entre les curseurs. */
const deleteBlocked = computed(
  () => deleteKind.value === 'rp' && delRange.value[1] - delRange.value[0] < 2,
)

/** Titre : « label · pts s → e » (à traiter) ou label seul (corrigée). */
const title = computed(() => {
  const f = props.finding
  const part = f.parts[0]
  if (f.status === 'corrected' || !part) return f.label
  return `${f.label} · pts ${part.s + 1} → ${part.e + 1}`
})

/** Note d'aide de la vue de suppression, selon le modèle AR ou RP. */
const deleteNote = computed(() =>
  props.finding.kind === 'rp'
    ? "Les poignées de début (verte) et de fin (rouge) épargnent : les points bleus seront conservés, les points gris supprimés. Le tracé gris suit la partie supprimée, le vecteur jaune la relie de bout en bout. Elles peuvent déborder l'emprise, jusqu'aux anomalies voisines sans les mordre."
    : "Les points grisés et le tracé gris seront supprimés, les points bleus conservés ; le vecteur jaune relie le premier et le dernier point supprimés. Les poignées de début (verte) et de fin (rouge) peuvent déborder l'emprise, jusqu'aux anomalies voisines.",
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

/** Place la vue et le réglage selon le statut de l'anomalie. */
function syncView(): void {
  const f = props.finding
  if (f.status === 'pending') {
    currentView.value = 'main'
  } else if (f.status === 'fp') {
    currentView.value = 'fpMode'
  } else {
    currentView.value = 'undoMode'
  }
}

watch(() => [props.finding.id, props.finding.status], syncView, {
  immediate: true,
})

// Toute sortie de la vue de suppression abandonne l'aperçu et la plage (delClose).
watch(currentView, (view) => {
  if (view !== 'delSel') {
    auditStore.clearDeletePreview()
    auditStore.setDeleteRange(null)
  }
})

/** Abandonne tous les aperçus en cours (suppression et routage). */
function clearPreviews(): void {
  auditStore.clearDeletePreview()
  auditStore.clearRoutePreview()
  auditStore.setRouteRange(null)
  auditStore.setDeleteRange(null)
}

onUnmounted(() => {
  clearPreviews()
})

// ─── Suppression de points ────────────────────────────────────────────

/** Ouvre le réglage de la plage ; l'ouverture supprime tout l'intérieur. */
async function openDeleteSel(): Promise<void> {
  const f = props.finding
  if (f.status !== 'pending') return
  if (f.kind === 'rp' && zoneEnd.value - zoneStart.value < 2) {
    ui.showError('Emprise trop courte pour une suppression de points.')
    return
  }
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
 * Les curseurs d'une boucle **épargnent** : la plage envoyée au backend est
 * celle réellement supprimée, l'intérieur (`début+1 … fin−1`). Sans quoi
 * l'aperçu et le résultat différeraient de deux points.
 */
async function doDelete(): Promise<void> {
  const f = props.finding
  const [start, end] = delRange.value
  const ds = f.kind === 'rp' ? start + 1 : start
  const de = f.kind === 'rp' ? end - 1 : end
  try {
    await auditStore.applyDelete(f.id, ds, de)
    emit('close')
  } catch (error) {
    const msg = typeof error === 'string' ? error : 'Suppression refusée.'
    ui.showError(msg)
  }
}

function cancelDelSel(): void {
  auditStore.clearDeletePreview()
  auditStore.setDeleteRange(null)
  currentView.value = 'main'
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
    currentView.value = 'main'
  } catch (error) {
    const msg = typeof error === 'string' ? error : 'Retrait impossible.'
    ui.showError(msg)
  }
}

// ─── Annulation ───────────────────────────────────────────────────────

async function undo(): Promise<void> {
  try {
    await auditStore.undoCorrection(props.finding.id)
    currentView.value = 'main'
  } catch (error) {
    const msg = typeof error === 'string' ? error : 'Annulation impossible.'
    ui.showError(msg)
  }
}

// ─── Routage OpenRouteService (IHM §7) ────────────────────────────────

/** Note d'aide de la vue de sélection des ancres. */
const ROUTE_NOTE =
  "La zone sélectionnée sera remplacée par le tracé routier entre les points Début et Fin (conservés). Points proposés par défaut : les ancres de l'anomalie. La plage peut déborder l'emprise, jusqu'aux anomalies voisines sans les mordre. Une zone plus courte donne une réponse plus rapide."

/** Aperçu de routage courant, s'il porte sur l'anomalie affichée. */
const routePreview = computed(() =>
  auditStore.routePreview && auditStore.selectedFindingId === props.finding.id
    ? auditStore.routePreview
    : null,
)

/**
 * Ouvre la vue de sélection des ancres (IHM §7.1).
 *
 * Le domaine des curseurs est borné par les anomalies voisines **non
 * corrigées** : impossible de mordre leur emprise. Les ancres par défaut sont
 * les points de contexte sain (AR) ou les ancres radiales (RP).
 */
function openRouteSel(): void {
  const f = props.finding
  if (f.status !== 'pending') return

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

  auditStore.setRouteRange(clampCorrectionRange('route', [u, v], domain))
  currentView.value = 'routeSel'
}

/** Coordonnée d'ancrage : la trace de travail, jamais un point snapé (§18.2). */
function anchorAt(index: number): LatLon {
  const p = auditStore.working[index]
  return { lat: p?.lat ?? 0, lon: p?.lon ?? 0 }
}

/** Demande les deux tracés, ou annule la demande en cours (§18.4). */
async function requestRoute(): Promise<void> {
  const [start, end] = routeRange.value
  const result = await ors.requestRoutes(anchorAt(start), anchorAt(end))
  if (!result) return

  auditStore.setRoutePreview({
    car: result.car,
    bike: result.bike,
    identical: result.identical,
    start,
    end,
  })
  // Profil par défaut : la voiture, ou le profil effectivement disponible.
  selectedProfile.value = result.car ? 'driving-car' : 'cycling-road'
  currentView.value = 'choice'
}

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

function cancelRouteSel(): void {
  clearPreviews()
  currentView.value = 'main'
}

function cancelRouteChoice(): void {
  clearPreviews()
  currentView.value = 'main'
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

    <!-- Vue 1 — Main -->
    <v-card-actions
      v-if="currentView === 'main' && !readonly"
      class="flex-column align-stretch"
    >
      <v-btn
        block
        color="primary"
        prepend-icon="mdi-compass-outline"
        @click="openRouteSel"
      >
        Demande de routage
      </v-btn>
      <v-btn
        block
        color="warning"
        prepend-icon="mdi-content-cut"
        @click="openDeleteSel"
      >
        Suppression de points
      </v-btn>
      <v-btn
        block
        color="info"
        prepend-icon="mdi-cancel"
        @click="markFp"
      >
        Faux positif
      </v-btn>
    </v-card-actions>

    <!-- Vue 2 — RouteSel -->
    <v-card-text v-if="currentView === 'routeSel'">
      <v-alert density="compact" variant="tonal" type="info" class="mb-4">
        {{ ROUTE_NOTE }}
      </v-alert>

      <div class="d-flex flex-wrap ga-2 mb-2">
        <v-chip size="small" color="success" variant="tonal" label>
          Début · pt {{ routeRange[0] + 1 }}
        </v-chip>
        <v-chip size="small" color="error" variant="tonal" label>
          Fin · pt {{ routeRange[1] + 1 }}
        </v-chip>
      </div>
      <p class="text-caption text-medium-emphasis mb-0">
        Déplacez les poignées <b class="text-success">verte</b> (début) et
        <b class="text-error">rouge</b> (fin) sur la carte : le tracé routier
        remplacera la zone entre elles.
      </p>

      <v-row class="mt-3">
        <v-col>
          <v-btn block color="primary" :loading="ors.isLoading.value" @click="requestRoute">
            {{ ors.isLoading.value ? 'ORS… (cliquer pour annuler)' : 'Demander le routage' }}
          </v-btn>
        </v-col>
        <v-col>
          <v-btn block variant="text" @click="cancelRouteSel">Annuler</v-btn>
        </v-col>
      </v-row>
    </v-card-text>

    <!-- Vue 3 — Choice -->
    <v-card-text v-if="currentView === 'choice'">
      <v-alert
        v-if="routePreview?.identical"
        density="compact"
        variant="tonal"
        type="info"
        class="mb-3"
      >
        {{ identicalNote }}
      </v-alert>

      <v-radio-group v-else v-model="selectedProfile" hide-details>
        <v-radio value="driving-car" :disabled="!routePreview?.car">
          <template #label>
            <span>
              Voiture
              <span class="text-caption ml-2">{{ routeInfo('driving-car') }}</span>
            </span>
          </template>
        </v-radio>
        <v-radio value="cycling-road" :disabled="!routePreview?.bike">
          <template #label>
            <span>
              Vélo de route
              <span class="text-caption ml-2">{{ routeInfo('cycling-road') }}</span>
            </span>
          </template>
        </v-radio>
      </v-radio-group>

      <v-row class="mt-3">
        <v-col>
          <v-btn block color="success" @click="applyRoute">Appliquer</v-btn>
        </v-col>
        <v-col>
          <v-btn block variant="text" @click="cancelRouteChoice">Annuler</v-btn>
        </v-col>
      </v-row>
    </v-card-text>

    <!-- Vue 4 — DelSel -->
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

    <!-- Vue 5 — FpMode -->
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

    <!-- Vue 6 — UndoMode -->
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
</style>
