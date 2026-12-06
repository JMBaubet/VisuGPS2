<template>
  <v-app :theme="appStore.theme" class="h-screen w-screen">
    <v-layout>
      <AltimetrieToolbar
        :mode="activeTab"
        :trace-name="traceName"
        :dirty="toolbarDirty"
        :saving="toolbarSaving"
        :validated="toolbarValidated"
        :ready="toolbarReady"
        :settings-status="toolbarSettingsStatus"
        :settings-causes="toolbarSettingsCauses"
        :params-outdated="toolbarParamsOutdated"
        :validated-count="toolbarValidatedCount"
        :total-count="toolbarTotalCount"
        @back="onBackClicked"
        @save="onSaveClicked"
        @recalculate="onRecalculateClicked"
        @open-settings="toggleSettings"
      />

      <AltimetrieClimbsPanel
        :active-tab="activeTab"
        :variant="variant"
        :alternative-published="alternativePublished"
        :climbs="altimetrieStore.climbs"
        :profile="profile"
        :alt-min="altBounds.min"
        :alt-max="altBounds.max"
        :total-distance-m="totalDistanceM"
        :selected-id="altimetrieStore.selectedClimbId"
        :creating="creating"
        :tunnels="tunnelGroups"
        :selected-tunnel-ids="selectedTunnelIds"
        :tunnel-count="tunnelCount"
        :tunnel-creating="creatingTunnel"
        :tunnel-pending="tunnelPending"
        :tunnel-loading="tunnelsStore.loading"
        :tunnel-preparing="tunnelPreparing"
        :tunnel-error="tunnelError"
        :tunnel-notice="tunnelNotice"
        :can-create-tunnel="tunnelCreationAvailable"
        :merge-gap-m="mergeGapM"
        :climb-merge-gap-m="climbMergeGapM"
        :shared-climb-ids="sharedClimbIds"
        :shared-tunnel-keys="sharedTunnelKeys"
        @update:active-tab="onTabChange"
        @update:variant="onVariantChange"
        @select="onSelectClimb"
        @delete="onDeleteClimb"
        @split="onSplitClimb"
        @merge="onMergeClimb"
        @merge-adjacent="onMergeAdjacentClimb"
        @validate="onValidateClimb"
        @create="onCreateRequested"
        @select-tunnel="onSelectTunnelFromList"
        @delete-tunnel="onDeleteTunnel"
        @merge-tunnel="onMergeTunnel"
        @split-tunnel="onSplitTunnel"
        @validate-tunnel="onValidateTunnel"
        @create-tunnel="onCreateTunnelRequested"
        @relaunch-tunnels="onRelaunchTunnels"
      />

      <v-main>
        <div class="altimetrie-center">
          <v-progress-circular
            v-if="isLoading"
            :size="60"
            :width="7"
            color="primary"
            indeterminate
          />

          <v-empty-state
            v-else-if="errorMessage"
            icon="mdi-alert-circle-outline"
            title="Analyse indisponible"
            :text="errorMessage"
          />

          <AltimetrieMap
            v-else
            ref="mapRef"
            :mode="activeTab"
            :file="altimetrieStore.displayFile"
            :trace-geometry="traceGeometry"
            :tunnels="tunnelsStore.tunnels"
            :selected-tunnel-ids="selectedTunnelIds"
            :selected-climb-id="
              activeTab === 'climbs' ? altimetrieStore.selectedClimbId : null
            "
            :creation-kind="creationKind"
            @create-climb="onCreateClimb"
            @create-tunnel="onCreateTunnel"
            @create-error="onCreateError"
            @create-tunnel-error="onTunnelCreateError"
            @draft-bounds="onDraftBounds"
            @edit-bounds="onEditBounds"
            @draft-tunnel-bounds="onDraftTunnelBounds"
            @edit-tunnel-bounds="onEditTunnelBounds"
          />

          <AltimetrieProfileWidget
            v-if="altimetrieStore.displayFile"
            ref="widgetRef"
            :mode="activeTab"
            :file="altimetrieStore.displayFile"
            :selected-climb-id="
              activeTab === 'climbs' ? altimetrieStore.selectedClimbId : null
            "
            :creating="creating"
            :tunnels="tunnelsStore.tunnels"
            :selected-tunnel-ids="selectedTunnelIds"
            :creating-tunnel="creatingTunnel"
            :locked-climb-ids="sharedClimbIds"
            :locked-tunnel-keys="sharedTunnelKeys"
            @select-climb="altimetrieStore.selectClimb"
            @recenter="onRecenter"
            @inspect="onInspect"
            @edit-bounds="onEditBounds"
            @draft-bounds="onDraftBounds"
            @cancel-bounds="altimetrieStore.clearClimbDraft"
            @create-climb="onCreateClimb"
            @cancel-create="onCancelCreation"
            @create-error="onCreateError"
            @select-tunnel="onSelectTunnel"
            @draft-tunnel-bounds="onDraftTunnelBounds"
            @edit-tunnel-bounds="onEditTunnelBounds"
            @cancel-tunnel-bounds="onCancelTunnelBounds"
            @create-tunnel="onCreateTunnel"
            @cancel-create-tunnel="onCancelTunnelCreation"
            @create-tunnel-error="onTunnelCreateError"
          />

          <div v-if="inspectPoint" class="altimetrie-inspect">
            <div class="altimetrie-inspect__row">
              <span class="altimetrie-inspect__label">Distance</span>
              <span class="altimetrie-inspect__value">
                {{ formatDistance(inspectPoint.distanceM) }}
              </span>
            </div>
            <div class="altimetrie-inspect__row">
              <span class="altimetrie-inspect__label">Pente</span>
              <span class="altimetrie-inspect__value">
                {{ inspectPoint.slopePct.toFixed(1) }} %
              </span>
            </div>
            <div class="altimetrie-inspect__row">
              <span class="altimetrie-inspect__label">Altitude</span>
              <span class="altimetrie-inspect__value">
                {{ formatAltitude(inspectPoint.altitudeM) }}
              </span>
            </div>
          </div>
        </div>
      </v-main>

      <!-- Panneau Paramètres (groupes Altimetrie.* de la vue active) -->
      <SettingsDrawer :show-system="false" />

      <ConfirmExitDialog
        v-model="dialogExitOpen"
        :climb-summary="climbExitSummary"
        :tunnel-summary="tunnelExitSummary"
        :saving="savingExit"
        @save="onExitSave"
        @confirm="onExitConfirmed"
        @cancel="dialogExitOpen = false"
      />

      <CreateClimbDialog
        v-model="createHelpOpen"
        @start="onStartCreation"
        @cancel="createHelpOpen = false"
      />

      <ConfirmRecalcDialog
        v-model="dialogRecalcOpen"
        :diffs="paramDiffs"
        :loses-edits="altimetrieStore.dirty"
        @confirm="runRecalculation"
        @cancel="dialogRecalcOpen = false"
      />

      <CreateTunnelDialog
        v-model="tunnelCreateHelpOpen"
        @start="onStartTunnelCreation"
        @cancel="tunnelCreateHelpOpen = false"
      />

      <ConfirmTunnelDetectionDialog
        v-model="dialogTunnelDetectOpen"
        :existing-count="tunnelGroups.length"
        :dirty="tunnelsStore.dirty"
        @confirm="runTunnelDetection"
        @cancel="dialogTunnelDetectOpen = false"
      />

      <!-- Bascule de source avec du travail non enregistré. -->
      <v-dialog v-model="dialogSwitchOpen" max-width="440">
        <v-card>
          <v-card-title>Changer de source ?</v-card-title>
          <v-card-text>
            Des modifications ne sont pas enregistrées sur la source courante.
            Enregistrez-les avant de basculer vers
            {{ pendingVariant === 'alternative' ? 'la trace alternative' : 'la trace principale' }},
            ou basculez sans les enregistrer.
          </v-card-text>
          <v-card-actions>
            <v-spacer />
            <v-btn
              variant="text"
              :disabled="savingSwitch"
              @click="dialogSwitchOpen = false"
            >
              Annuler
            </v-btn>
            <v-btn
              color="success"
              variant="tonal"
              prepend-icon="mdi-content-save"
              :loading="savingSwitch"
              :disabled="savingSwitch"
              @click="saveAndSwitch"
            >
              Enregistrer
            </v-btn>
            <v-btn
              color="warning"
              variant="tonal"
              :disabled="savingSwitch"
              @click="confirmSwitch"
            >
              Basculer
            </v-btn>
          </v-card-actions>
        </v-card>
      </v-dialog>
    </v-layout>
  </v-app>
</template>

<script setup lang="ts">
/**
 * Vue Altimétrie d'une trace propre (route `/altimetrie?traceId=…`).
 *
 * Elle charge l'analyse `altimetrie.json` — ou la génère si elle manque — et
 * présente les montées détectées dans un panneau latéral. La carte 3D et le
 * widget de profil seront branchés aux sous-étapes suivantes ; cette première
 * version pose le squelette de vue, le store et l'entrée depuis le circuit.
 *
 * La trace est désignée par la **query** de la route, comme Audit et Multiride.
 * À la sortie, le store est réinitialisé ; si des montées ont été éditées sans
 * être sauvegardées, un dialogue demande confirmation.
 */
import { computed, onMounted, onUnmounted, ref, watch } from 'vue'
import { onBeforeRouteLeave, useRoute, useRouter } from 'vue-router'
import { invoke } from '@tauri-apps/api/core'
import { useAppStore } from '../stores/app'
import { useAltimetrieStore, type AltimetrieParams } from '../stores/altimetrie'
import { useTunnelsStore } from '../stores/tunnels'
import { useSettingsStore } from '../stores/settings'
import { useTracesStore, type TraceVariant } from '../stores/traces'
import { useUiStore } from '../stores/ui'
import AltimetrieToolbar from '../components/Altimetrie/AltimetrieToolbar.vue'
import AltimetrieClimbsPanel from '../components/Altimetrie/AltimetrieClimbsPanel.vue'
import AltimetrieMap from '../components/Altimetrie/AltimetrieMap.vue'
import AltimetrieProfileWidget from '../components/Altimetrie/AltimetrieProfileWidget.vue'
import ConfirmExitDialog from '../components/Altimetrie/dialogs/ConfirmExitDialog.vue'
import CreateClimbDialog from '../components/Altimetrie/dialogs/CreateClimbDialog.vue'
import ConfirmRecalcDialog from '../components/Altimetrie/dialogs/ConfirmRecalcDialog.vue'
import CreateTunnelDialog from '../components/Altimetrie/dialogs/CreateTunnelDialog.vue'
import ConfirmTunnelDetectionDialog from '../components/Altimetrie/dialogs/ConfirmTunnelDetectionDialog.vue'
import SettingsDrawer from '../components/Accueil/SettingsDrawer.vue'
import {
  computeAltimetrieDiagnostics,
  type AltimetrieStatus,
} from '../utils/altimetrieDiagnostics'
import type { ClimbHandle } from '../utils/altimetrieClimbs'
import { formatAltitude, formatDistance, formatElevation } from '../utils/format'
import { buildTracePath } from '../components/Altimetrie/altimetrieMapLayers'

/** Valeurs du segment minimal affichées dans le tooltip de la carte. */
interface InspectPoint {
  distanceM: number
  slopePct: number
  altitudeM: number
}

const route = useRoute()
const router = useRouter()
const appStore = useAppStore()
const altimetrieStore = useAltimetrieStore()
const tunnelsStore = useTunnelsStore()
const settingsStore = useSettingsStore()
const tracesStore = useTracesStore()
const ui = useUiStore()

/** Chargement initial (réglages, traces, analyse). */
const initializing = ref(true)
/** Onglet actif du panneau gauche. */
const activeTab = ref<'climbs' | 'tunnels'>(
  route.query.tab === 'tunnels' ? 'tunnels' : 'climbs',
)
/** Message d'erreur de détection, affiché au centre. */
const errorMessage = ref<string | null>(null)
/** Confirmation de sortie avec des modifications non enregistrées. */
const dialogExitOpen = ref(false)
/** Session chargée : les gardes d'IHM sont armés. */
const sessionReady = ref(false)
/** Sortie décidée : le garde de route ne rejoue pas. */
const leaving = ref(false)
/** Enregistrement de sortie en cours. */
const savingExit = ref(false)
/** Création manuelle de montée en cours (deux clics dans le widget). */
const creating = ref(false)
/** Dialogue d'aide de création de montée ouvert. */
const createHelpOpen = ref(false)
/** Création manuelle de tunnel en cours (deux clics dans le widget). */
const creatingTunnel = ref(false)
/**
 * Le widget de profil accepte la création de tunnels (entrée puis sortie).
 */
const tunnelCreationAvailable = ref(true)
/** Dialogue d'aide de création de tunnel ouvert. */
const tunnelCreateHelpOpen = ref(false)
/** Confirmation du recalcul de l'altimétrie lorsque des éditions sont en cours. */
const dialogRecalcOpen = ref(false)
/** Confirmation de relance de la détection des tunnels. */
const dialogTunnelDetectOpen = ref(false)
/** Confirmation de bascule de source avec des modifications non enregistrées. */
const dialogSwitchOpen = ref(false)
/** Source visée par la bascule en attente de confirmation. */
const pendingVariant = ref<TraceVariant>('main')
/** Enregistrement puis bascule en cours. */
const savingSwitch = ref(false)
/** Montées de l'alternative identiques à la principale (validation héritée). */
const sharedClimbIds = ref<number[]>([])
/** Clés des groupes de tunnels alternatifs identiques à la principale. */
const sharedTunnelKeys = ref<string[]>([])
/** Géométrie complète de la trace, pour le trait neutre de la carte. */
const traceGeometry = ref<GeoJSON.Feature | null>(null)
/** Instance de la carte, exposée pour le widget de profil. */
const mapRef = ref<InstanceType<typeof AltimetrieMap> | null>(null)
/** Widget de profil, pour recentrer le graphe sur la sélection. */
const widgetRef = ref<InstanceType<typeof AltimetrieProfileWidget> | null>(null)
/** Valeurs du dernier clic sur le profil, affichées 5 s sur la carte. */
const inspectPoint = ref<InspectPoint | null>(null)
let inspectTimer: ReturnType<typeof setTimeout> | null = null

const traceId = computed(() => (route.query.traceId as string | null) ?? null)
/** Source analysée : portée par la query `?variant=alternative`. */
const variant = computed<TraceVariant>(() =>
  route.query.variant === 'alternative' ? 'alternative' : 'main',
)
const trace = computed(
  () => tracesStore.traces.find(entry => entry.id === traceId.value) ?? null,
)
/** Une trace alternative publiée existe : le sélecteur de source est proposé. */
const alternativePublished = computed(
  () => !!trace.value?.alternative?.published_at,
)
const traceName = computed(() => {
  const base = trace.value?.name ?? 'Trace'
  return variant.value === 'alternative' ? `${base} · alternative` : base
})
const profile = computed(() => altimetrieStore.file?.profile ?? [])
/**
 * Distances cumulées des **points de la trace** — grille d'accrochage des
 * montées.
 *
 * Même règle que la carte : la géométrie d'origine fait foi si sa longueur
 * reste à moins de 2 % de celle de l'analyse ; sinon on retombe sur le profil
 * échantillonné. Le backend résout les bornes sur ces mêmes distances, si bien
 * qu'une borne accrochée est renvoyée telle quelle par l'aperçu. Le profil seul
 * ne conviendrait pas : il n'est échantillonné que tous les 50 m.
 */
const traceGridDistances = computed(() => {
  const path = buildTracePath(traceGeometry.value)
  const expected = altimetrieStore.file?.trace.totalDistanceM ?? 0
  if (
    path &&
    (expected <= 0 || Math.abs(path.totalM - expected) / expected <= 0.02)
  ) {
    return path.cumulative
  }
  return profile.value.map(point => point.d)
})
const isLoading = computed(
  () => initializing.value || altimetrieStore.loading,
)

// ─── Onglet Tunnels ──────────────────────────────────────────────────

const tunnelGroups = computed(() => tunnelsStore.groups)
const selectedTunnelIds = computed(() => tunnelsStore.selectedTunnelIds)
const tunnelCount = computed(() => tunnelsStore.tunnelCount)

/** Ensemble des montées héritées de la principale, pour les compteurs. */
const sharedClimbSet = computed(() => new Set(sharedClimbIds.value))
const sharedTunnelSet = computed(() => new Set(sharedTunnelKeys.value))

/** Clé d'identité d'un groupe : `groupId`, ou id du tronçon isolé. */
function tunnelGroupKey(group: { groupId: string | null; id: string }): string {
  return group.groupId ?? group.id
}

/**
 * Éléments propres à la source analysée : les éléments identiques à la trace
 * principale sont exclus des compteurs d'examen — leur validation est héritée.
 */
const ownClimbs = computed(() =>
  altimetrieStore.climbs.filter(climb => !sharedClimbSet.value.has(climb.id)),
)
const ownTunnelGroups = computed(() =>
  tunnelGroups.value.filter(
    group => !sharedTunnelSet.value.has(tunnelGroupKey(group)),
  ),
)

/** Une montée est héritée de la principale : non éditable depuis l'alternative. */
function isSharedClimb(id: number): boolean {
  return sharedClimbSet.value.has(id)
}

/** Le tunnel appartient à un groupe hérité de la principale. */
function isSharedTunnel(tunnelId: string): boolean {
  const group = tunnelGroups.value.find(candidate =>
    candidate.tunnels.some(tunnel => tunnel.id === tunnelId),
  )
  return group ? sharedTunnelSet.value.has(tunnelGroupKey(group)) : false
}
/** Mode de création actif, transmis à la carte. */
const creationKind = computed<'climb' | 'tunnel' | null>(() =>
  creating.value ? 'climb' : creatingTunnel.value ? 'tunnel' : null,
)
const mergeGapM = computed(() =>
  settingNumber('Tunnels.Detection.mergeGap', 100),
)
/** Écart maximal pour proposer la fusion d'une montée avec la précédente. */
const climbMergeGapM = computed(() =>
  settingNumber('Altimetrie.Detection.ecartFusion', 250),
)
const tunnelPending = computed(() =>
  traceId.value ? tunnelsStore.isPending(traceId.value, variant.value) : false,
)
const tunnelPreparing = computed(() =>
  traceId.value ? tunnelsStore.isPreparing(traceId.value, variant.value) : false,
)
const tunnelError = computed(() => {
  if (
    tunnelsStore.lastErrorTraceId === traceId.value &&
    tunnelsStore.lastError
  ) {
    return tunnelsStore.lastError
  }
  return tunnelsStore.loadError
})
/**
 * Trace hors de la couverture du dataset servi : le nom du dataset n'est connu
 * que pour la session, le statut du registre survit seul au redémarrage.
 */
const tunnelNotice = computed(() => {
  const id = traceId.value
  if (!id) return null

  const outside = tunnelsStore.outsideCoverageDataset(id, variant.value)
  if (outside) {
    return `Trace hors de la couverture du dataset « ${outside} » : aucun tunnel ne peut être détecté. Sélectionnez un dataset qui couvre la trace, puis relancez la détection.`
  }

  const status =
    variant.value === 'alternative'
      ? trace.value?.alternative?.tunnels_status
      : trace.value?.tunnels_status
  if (status === 'outside_coverage') {
    return 'Trace hors de la couverture du dataset servi : aucun tunnel ne peut être détecté. Sélectionnez un dataset qui couvre la trace, puis relancez la détection.'
  }
  return null
})

/** Longueur minimale transmise à hermes (`minLengthM`). */
const currentTunnelMinLength = computed(() =>
  settingNumber('Tunnels.Detection.minLength', 25),
)

const tunnelParamsOutdated = computed(() => {
  const currentFile = tunnelsStore.file
  if (!currentFile || !tunnelsStore.fileExists) return false
  return currentFile.params.minLengthM !== currentTunnelMinLength.value
})

// ─── Toolbar adaptée à l'onglet ──────────────────────────────────────

const toolbarDirty = computed(() =>
  activeTab.value === 'tunnels'
    ? tunnelsStore.dirty
    : altimetrieStore.dirty,
)
const toolbarSaving = computed(() =>
  activeTab.value === 'tunnels'
    ? tunnelsStore.saving
    : altimetrieStore.saving,
)
const toolbarValidated = computed(() =>
  activeTab.value === 'tunnels'
    ? tunnelsStore.validated
    : altimetrieStore.validated,
)
const toolbarReady = computed(() =>
  activeTab.value === 'tunnels'
    ? !!altimetrieStore.file && !tunnelPending.value && !tunnelsStore.loading
    : !!altimetrieStore.file,
)
const toolbarSettingsStatus = computed<AltimetrieStatus>(() =>
  activeTab.value === 'tunnels'
    ? tunnelParamsOutdated.value
      ? 'warning'
      : 'success'
    : settingsStatus.value,
)
const toolbarSettingsCauses = computed(() =>
  activeTab.value === 'tunnels'
    ? tunnelParamsOutdated.value
      ? ['Paramètres de détection modifiés — relancez la détection']
      : []
    : settingsCauses.value,
)
const toolbarParamsOutdated = computed(
  () => activeTab.value === 'climbs' && paramsOutdated.value,
)
/**
 * Avancement de l'examen, par onglet : éléments propres à la source validés sur
 * le total des éléments propres. Les éléments hérités de la principale ne
 * comptent ni comme travail ni comme progression.
 */
const toolbarValidatedCount = computed(() =>
  activeTab.value === 'tunnels'
    ? tunnelExaminedCount.value
    : climbExaminedCount.value,
)
const toolbarTotalCount = computed(() =>
  activeTab.value === 'tunnels'
    ? ownTunnelGroups.value.length
    : ownClimbs.value.length,
)

// ─── Travail d'examen et sortie ──────────────────────────────────────

const climbExaminedCount = computed(
  () => ownClimbs.value.filter(climb => climb.valide).length,
)
const tunnelExaminedCount = computed(
  () =>
    ownTunnelGroups.value.filter(group =>
      group.tunnels.every(tunnel => tunnel.valide),
    ).length,
)

/**
 * Travail réellement non enregistré avant de quitter.
 *
 * Les marqueurs d'examen sont enregistrés à chaque bascule (montées et
 * tunnels) : une analyse entièrement examinée n'est donc plus un travail en
 * attente. Seules les modifications de géométrie (bornes, créations,
 * suppressions, fusions, séparations) restent à sauvegarder.
 */
const climbExitWork = computed(
  () => creating.value || altimetrieStore.dirty,
)

/** Tunnels à enregistrer avant de quitter. */
const tunnelExitWork = computed(
  () => creatingTunnel.value || tunnelsStore.dirty,
)

/** Travail en attente sur l'onglet Montées, ou `null`. */
const climbExitSummary = computed(() => {
  if (creating.value) return 'Montées : création en cours (non enregistrée).'
  if (!climbExitWork.value) return null
  return 'Montées : des modifications de bornes ou de liste ne sont pas enregistrées.'
})

/** Travail en attente sur l'onglet Tunnels, ou `null`. */
const tunnelExitSummary = computed(() => {
  if (creatingTunnel.value) {
    return 'Tunnels : création en cours (non enregistrée).'
  }
  if (!tunnelExitWork.value) return null
  return 'Tunnels : des bornes ou des créations ne sont pas enregistrées.'
})

/** Du travail serait perdu en quittant maintenant. */
const hasExitWork = computed(
  () => climbExitSummary.value !== null || tunnelExitSummary.value !== null,
)

const totalDistanceM = computed(() => {
  const points = profile.value
  if (points.length === 0) return 0
  return points[points.length - 1].d
})

const altBounds = computed(() => {
  const points = profile.value
  if (points.length === 0) return { min: 0, max: 0 }

  let min = Number.POSITIVE_INFINITY
  let max = Number.NEGATIVE_INFINITY
  for (const point of points) {
    if (point.ele < min) min = point.ele
    if (point.ele > max) max = point.ele
  }
  return { min, max }
})

/** Paramètres courants, recomposés à chaque changement du drawer. */
const currentParams = computed<AltimetrieParams>(() => buildParams())

/** Diagnostic de cohérence des paramètres courants. */
const diagnostics = computed(() =>
  computeAltimetrieDiagnostics(currentParams.value),
)

/** Le fichier a été généré avec d'autres paramètres que les réglages courants. */
const paramsOutdated = computed(() => {
  const file = altimetrieStore.file
  if (!file) return false
  return paramsKey(file.params) !== paramsKey(currentParams.value)
})

/** Statut global affiché dans la toolbar : un fichier périmé est au moins orange. */
const settingsStatus = computed<AltimetrieStatus>(() =>
  paramsOutdated.value && diagnostics.value.status === 'success'
    ? 'warning'
    : diagnostics.value.status,
)

/** Causes du statut, complétées par l'écart entre fichier et réglages. */
const settingsCauses = computed(() => {
  const causes = [...diagnostics.value.causes]
  if (paramsOutdated.value) {
    causes.push('Paramètres modifiés depuis la génération')
  }
  return causes
})

/** Valeur d'un paramètre numérique, avec repli sur la valeur par défaut. */
function settingNumber(path: string, fallback: number): number {
  const definition = settingsStore.settings.find(setting => setting.path === path)
  const value = definition?.value
  return typeof value === 'number' ? value : fallback
}

/** Valeur d'un paramètre booléen, avec repli sur la valeur par défaut. */
function settingBool(path: string, fallback: boolean): boolean {
  const definition = settingsStore.settings.find(setting => setting.path === path)
  const value = definition?.value
  return typeof value === 'boolean' ? value : fallback
}

/** Assemble les paramètres du pipeline depuis les réglages `Altimetrie.*`. */
function buildParams(): AltimetrieParams {
  return {
    pasEchantillonnage: settingNumber('Altimetrie.Preparation.pasEchantillonnage', 50),
    correctionPlateaux: settingNumber('Altimetrie.Preparation.correctionPlateaux', 6),
    fenetreAntiPic: settingNumber('Altimetrie.Preparation.fenetreAntiPic', 200),
    seuilAntiPic: settingNumber('Altimetrie.Preparation.seuilAntiPic', 15),
    fenetreAltitude: settingNumber('Altimetrie.Lissage.fenetreAltitude', 500),
    fenetrePente: settingNumber('Altimetrie.Lissage.fenetrePente', 150),
    sigmaGaussien: settingNumber('Altimetrie.Lissage.sigmaGaussien', 75),
    fenetreMediane: settingNumber('Altimetrie.Lissage.fenetreMediane', 0),
    lissageRenforce: settingBool('Altimetrie.Lissage.lissageRenforce', true),
    seuilMontee: settingNumber('Altimetrie.Detection.seuilMontee', 0.5),
    ecartFusion: settingNumber('Altimetrie.Detection.ecartFusion', 250),
    rechercheExtrema: settingNumber('Altimetrie.Detection.rechercheExtrema', 60),
    fenetreCalcul: settingNumber('Altimetrie.Segments.fenetreCalcul', 100),
    longueurMin: settingNumber('Altimetrie.Segments.longueurMin', 200),
  }
}

/** Correspondance entre les 14 champs du fichier et les réglages du drawer. */
const PARAM_SETTINGS: { key: keyof AltimetrieParams; path: string }[] = [
  { key: 'pasEchantillonnage', path: 'Altimetrie.Preparation.pasEchantillonnage' },
  { key: 'correctionPlateaux', path: 'Altimetrie.Preparation.correctionPlateaux' },
  { key: 'fenetreAntiPic', path: 'Altimetrie.Preparation.fenetreAntiPic' },
  { key: 'seuilAntiPic', path: 'Altimetrie.Preparation.seuilAntiPic' },
  { key: 'fenetreAltitude', path: 'Altimetrie.Lissage.fenetreAltitude' },
  { key: 'fenetrePente', path: 'Altimetrie.Lissage.fenetrePente' },
  { key: 'sigmaGaussien', path: 'Altimetrie.Lissage.sigmaGaussien' },
  { key: 'fenetreMediane', path: 'Altimetrie.Lissage.fenetreMediane' },
  { key: 'lissageRenforce', path: 'Altimetrie.Lissage.lissageRenforce' },
  { key: 'seuilMontee', path: 'Altimetrie.Detection.seuilMontee' },
  { key: 'ecartFusion', path: 'Altimetrie.Detection.ecartFusion' },
  { key: 'rechercheExtrema', path: 'Altimetrie.Detection.rechercheExtrema' },
  { key: 'fenetreCalcul', path: 'Altimetrie.Segments.fenetreCalcul' },
  { key: 'longueurMin', path: 'Altimetrie.Segments.longueurMin' },
]

/** Ligne de différence affichée par le dialogue de recalcul. */
interface ParamDiff {
  label: string
  before: string
  after: string
}

/** Formate une valeur de paramètre pour le dialogue. */
function formatParamValue(value: number | boolean, unit: string | null): string {
  if (typeof value === 'boolean') return value ? 'oui' : 'non'
  const text = value.toLocaleString('fr-FR', { maximumFractionDigits: 2 })
  return unit ? `${text} ${unit}` : text
}

/**
 * Réglages qui diffèrent de ceux qui ont produit le fichier courant.
 *
 * C'est l'explication du « Recalculer » : le dialogue énumère ces écarts avant
 * de rejouer la détection.
 */
const paramDiffs = computed<ParamDiff[]>(() => {
  const file = altimetrieStore.file
  if (!file) return []
  const diffs: ParamDiff[] = []
  for (const { key, path } of PARAM_SETTINGS) {
    const definition = settingsStore.settings.find(setting => setting.path === path)
    const after = definition?.value
    const before = file.params[key]
    if (typeof after !== 'number' && typeof after !== 'boolean') continue
    if (typeof before !== typeof after) continue
    if (before === after) continue
    diffs.push({
      label: definition?.description ?? path,
      before: formatParamValue(
        before as number | boolean,
        definition?.unit ?? null,
      ),
      after: formatParamValue(after, definition?.unit ?? null),
    })
  }
  return diffs
})

function toggleSettings(): void {
  appStore.isSettingsDrawerOpen = !appStore.isSettingsDrawerOpen
}

function onBackClicked(): void {
  router.push({ name: 'accueil' })
}

/** Recentre la carte sur un point du profil (clic dans le widget). */
function onRecenter(distanceM: number): void {
  mapRef.value?.centerOnDistance(distanceM)
}

/**
 * Affiche les valeurs du segment minimal cliqué, pendant 5 secondes.
 *
 * Chaque clic remplace le contenu précédent et relance le minuteur.
 */
function onInspect(payload: InspectPoint): void {
  inspectPoint.value = payload

  if (inspectTimer) clearTimeout(inspectTimer)
  inspectTimer = setTimeout(() => {
    inspectPoint.value = null
    inspectTimer = null
  }, 5000)
}

/** Projette la borne en cours de glissement, sans appel backend. */
function onDraftBounds(payload: {
  climbId: number
  handle: ClimbHandle
  km: number
}): void {
  if (isSharedClimb(payload.climbId)) return
  altimetrieStore.draftClimbBound(
    payload.climbId,
    payload.handle,
    payload.km,
  )
}

/** Applique une borne déplacée dans le widget, via un aperçu backend. */
async function onEditBounds(payload: {
  climbId: number
  handle: ClimbHandle
  km: number
}): Promise<void> {
  if (!traceId.value || isSharedClimb(payload.climbId)) return
  try {
    await altimetrieStore.updateClimbBound(
      traceId.value,
      payload.climbId,
      payload.handle,
      payload.km,
    )
  } catch (error) {
    const message =
      typeof error === 'string'
        ? error
        : "Modification de la montée impossible."
    ui.showError(message)
  }
}

/**
 * Enregistre l'analyse. La première sauvegarde vaut **validation** de
 * l'altimétrie par l'opérateur, qu'elle passe par « Valider » ou par
 * « Sauvegarder » après une modification.
 */
async function onSaveClicked(): Promise<void> {
  if (activeTab.value === 'tunnels') {
    await saveTunnels()
    return
  }
  if (!traceId.value) return
  const wasValidated = altimetrieStore.validated
  try {
    await altimetrieStore.save(traceId.value)
    ui.showSuccess(
      wasValidated ? 'Altimétrie enregistrée.' : 'Altimétrie validée.',
    )
    await reloadRegistry()
    await refreshSharedElements()
  } catch (error) {
    const message =
      typeof error === 'string'
        ? error
        : "Enregistrement de l'altimétrie impossible."
    ui.showError(message)
  }
}

/** Persiste les tunnels édités ; la sauvegarde vaut validation. */
async function saveTunnels(): Promise<void> {
  if (!traceId.value) return
  const wasValidated = tunnelsStore.validated
  try {
    await tunnelsStore.save(traceId.value)
    ui.showSuccess(
      wasValidated ? 'Tunnels enregistrés.' : 'Tunnels validés.',
    )
    await reloadRegistry()
    await refreshSharedElements()
  } catch (error) {
    const message =
      typeof error === 'string'
        ? error
        : "Enregistrement des tunnels impossible."
    ui.showError(message)
  }
}

/**
 * Relit le registre après une sauvegarde : la carte du circuit, le D+ et les
 * statuts de validation suivent sans attendre un retour à l'accueil.
 */
async function reloadRegistry(): Promise<void> {
  try {
    await tracesStore.loadTraces()
  } catch (error) {
    console.warn('[Altimetrie] registre non rechargé :', error)
  }
}

/** Clé comparable des 14 paramètres, dans un ordre stable. */
function paramsKey(params: AltimetrieParams): string {
  return [
    params.pasEchantillonnage,
    params.correctionPlateaux,
    params.fenetreAntiPic,
    params.seuilAntiPic,
    params.fenetreAltitude,
    params.fenetrePente,
    params.sigmaGaussien,
    params.fenetreMediane,
    params.lissageRenforce ? 1 : 0,
    params.seuilMontee,
    params.ecartFusion,
    params.rechercheExtrema,
    params.fenetreCalcul,
    params.longueurMin,
  ].join('|')
}

/**
 * Ouvre la confirmation de recalcul.
 *
 * Le dialogue est désormais systématique : il énumère les réglages qui diffèrent
 * de ceux du fichier et rappelle que montées, segments, pente max et D+ seront
 * recalculés — c'est l'explication de l'écart constaté après recalcul.
 */
function onRecalculateClicked(): void {
  if (creating.value) {
    ui.showWarning(
      "Terminez ou annulez la création de montée avant de recalculer.",
    )
    return
  }
  dialogRecalcOpen.value = true
}

/**
 * Rejoue la détection avec les paramètres courants (action explicite).
 *
 * Le D+ du registre est réécrit par la détection ; le message final compare
 * l'ancienne et la nouvelle valeur pour rendre le changement explicite.
 */
async function runRecalculation(): Promise<void> {
  if (!traceId.value) return
  dialogRecalcOpen.value = false
  const dplusOf = (): number | null =>
    variant.value === 'alternative'
      ? trace.value?.alternative?.dplus_m ?? null
      : trace.value?.altimetrie_dplus_m ?? null
  const beforeDplus = dplusOf()
  try {
    await altimetrieStore.detect(traceId.value, currentParams.value)
    await tracesStore.loadTraces()
    await refreshSharedElements()
    const afterDplus = dplusOf()
    if (beforeDplus !== null && afterDplus !== null) {
      ui.showInfo(
        `Détection recalculée — D+ : ${formatElevation(beforeDplus)} → ${formatElevation(afterDplus)}.`,
      )
    } else {
      ui.showSuccess('Détection altimétrique recalculée.')
    }
  } catch (error) {
    const message =
      typeof error === 'string'
        ? error
        : 'Recalcul de la détection impossible.'
    ui.showError(message)
  }
}

function onCreateRequested(): void {
  createHelpOpen.value = true
}

function onStartCreation(): void {
  createHelpOpen.value = false
  creating.value = true
}

function onCancelCreation(): void {
  creating.value = false
}

function onCreateError(message: string): void {
  ui.showWarning(message)
}

async function onCreateClimb(payload: {
  startKm: number
  endKm: number
}): Promise<void> {
  if (!traceId.value) return
  try {
    await altimetrieStore.createClimb(
      traceId.value,
      payload.startKm,
      payload.endKm,
    )
    creating.value = false
    ui.showSuccess("Montée ajoutée. Sauvegardez pour l'enregistrer.")
  } catch (error) {
    const message =
      typeof error === 'string'
        ? error
        : 'Création de la montée impossible.'
    ui.showError(message)
  }
}

// ─── Actions de l'onglet Tunnels ─────────────────────────────────────

/** Bascule d'onglet : annule les créations et vide les sélections croisées. */
function onTabChange(tab: 'climbs' | 'tunnels'): void {
  if (tab === activeTab.value) return
  creating.value = false
  creatingTunnel.value = false
  createHelpOpen.value = false
  tunnelCreateHelpOpen.value = false
  altimetrieStore.selectClimb(null)
  altimetrieStore.clearClimbDraft()
  tunnelsStore.selectTunnel(null)
  tunnelsStore.clearTunnelDraft()
  activeTab.value = tab
  void router.replace({ query: { ...route.query, tab } })
}

function onCreateTunnelRequested(): void {
  if (!tunnelCreationAvailable.value) return
  if (tunnelPending.value) {
    ui.showWarning('La préparation des tunnels est déjà en cours.')
    return
  }
  tunnelCreateHelpOpen.value = true
}

function onStartTunnelCreation(): void {
  tunnelCreateHelpOpen.value = false
  creating.value = false
  creatingTunnel.value = true
}

/** Sélectionne une montée et recentre le graphe sur ses bornes. */
function onSelectClimb(id: number | null): void {
  altimetrieStore.selectClimb(id)
  if (id === null) return

  const climb = altimetrieStore.climbs.find(candidate => candidate.id === id)
  if (climb) {
    widgetRef.value?.scrollToRange(climb.startKm, climb.endKm)
  }
}

/** Sélection depuis la liste : recentre aussi le graphe. */
function onSelectTunnelFromList(id: string): void {
  tunnelsStore.selectTunnel(id)

  const group = tunnelsStore.groups.find(candidate =>
    candidate.tunnels.some(tunnel => tunnel.id === id),
  )
  if (group) {
    widgetRef.value?.scrollToRange(group.startKm, group.endKm)
  }
}

/** Sélection depuis le widget : le segment est déjà à l'écran. */
function onSelectTunnel(id: string): void {
  tunnelsStore.selectTunnel(id)
}

function onDraftTunnelBounds(payload: {
  tunnelId: string
  handle: 'entrance' | 'exit'
  km: number
}): void {
  tunnelsStore.draftTunnelBound(
    payload.tunnelId,
    payload.handle,
    payload.km,
    totalDistanceM.value / 1000,
  )
}

function onEditTunnelBounds(payload: {
  tunnelId: string
  handle: 'entrance' | 'exit'
  km: number
}): void {
  try {
    tunnelsStore.updateTunnelBound(
      payload.tunnelId,
      payload.handle,
      payload.km,
      totalDistanceM.value / 1000,
    )
  } catch (error) {
    const message =
      typeof error === 'string'
        ? error
        : 'Modification du tunnel impossible.'
    ui.showError(message)
  }
}

function onCancelTunnelBounds(): void {
  tunnelsStore.clearTunnelDraft()
}

function onCreateTunnel(payload: { startKm: number; endKm: number }): void {
  if (!traceId.value) return
  try {
    tunnelsStore.createTunnel(payload.startKm, payload.endKm)
    creatingTunnel.value = false
    ui.showSuccess("Tunnel ajouté. Sauvegardez pour l'enregistrer.")
  } catch (error) {
    const message =
      error instanceof Error ? error.message : 'Création du tunnel impossible.'
    ui.showError(message)
  }
}

function onCancelTunnelCreation(): void {
  creatingTunnel.value = false
}

function onTunnelCreateError(message: string): void {
  ui.showWarning(message)
}

async function onDeleteTunnel(id: string): Promise<void> {
  if (isSharedTunnel(id)) {
    ui.showInfo(
      'Tunnel identique à la trace principale : il ne se supprime pas depuis l’alternative.',
    )
    return
  }
  if (creatingTunnel.value) {
    ui.showWarning(
      'Terminez ou annulez la création de tunnel avant de modifier la liste.',
    )
    return
  }
  try {
    await tunnelsStore.deleteGroup(id)
  } catch (error) {
    reportTunnelError(error, 'Suppression du tunnel impossible.')
  }
}

async function onMergeTunnel(id: string): Promise<void> {
  if (isSharedTunnel(id)) {
    ui.showInfo(
      'Tunnel identique à la trace principale : il ne se modifie pas depuis l’alternative.',
    )
    return
  }
  if (creatingTunnel.value) {
    ui.showWarning(
      'Terminez ou annulez la création de tunnel avant de modifier la liste.',
    )
    return
  }
  try {
    const merged = await tunnelsStore.mergeWithPrevious(id, mergeGapM.value)
    if (!merged) {
      ui.showWarning(
        "Fusion impossible : écart trop grand ou tunnel sans précédent.",
      )
      return
    }
    ui.showSuccess('Tunnels fusionnés.')
  } catch (error) {
    reportTunnelError(error, 'Fusion des tunnels impossible.')
  }
}

async function onSplitTunnel(id: string): Promise<void> {
  if (isSharedTunnel(id)) {
    ui.showInfo(
      'Tunnel identique à la trace principale : il ne se modifie pas depuis l’alternative.',
    )
    return
  }
  if (creatingTunnel.value) {
    ui.showWarning(
      'Terminez ou annulez la création de tunnel avant de modifier la liste.',
    )
    return
  }
  try {
    const split = await tunnelsStore.splitGroup(id)
    if (split) ui.showSuccess('Tunnels séparés.')
    else ui.showWarning('Séparation impossible : le tunnel est déjà isolé.')
  } catch (error) {
    reportTunnelError(error, 'Séparation des tunnels impossible.')
  }
}

/** Relance explicite : confirmation si des tunnels ou des éditions existent. */
function onRelaunchTunnels(): void {
  if (tunnelPending.value) {
    ui.showWarning('La préparation des tunnels est déjà en cours.')
    return
  }
  if (tunnelsStore.dirty || tunnelGroups.value.length > 0) {
    dialogTunnelDetectOpen.value = true
    return
  }
  runTunnelDetection()
}

/** Enfile la préparation silencieuse de la trace courante. */
function runTunnelDetection(): void {
  dialogTunnelDetectOpen.value = false
  if (!traceId.value) return
  tunnelsStore.request(traceId.value, variant.value)
}

async function onDeleteClimb(id: number): Promise<void> {
  if (!traceId.value) return
  if (isSharedClimb(id)) {
    ui.showInfo(
      'Montée identique à la trace principale : elle ne se supprime pas depuis l’alternative.',
    )
    return
  }
  if (creating.value) {
    ui.showWarning(
      "Terminez ou annulez la création de montée avant de modifier la liste.",
    )
    return
  }
  try {
    await altimetrieStore.deleteClimb(traceId.value, id)
  } catch (error) {
    const message =
      typeof error === 'string'
        ? error
        : 'Suppression de la montée impossible.'
    ui.showError(message)
  }
}

async function onSplitClimb(id: number): Promise<void> {
  if (!traceId.value) return
  if (isSharedClimb(id)) {
    ui.showInfo(
      'Montée identique à la trace principale : elle ne se modifie pas depuis l’alternative.',
    )
    return
  }
  if (creating.value) {
    ui.showWarning(
      "Terminez ou annulez la création de montée avant de modifier la liste.",
    )
    return
  }
  try {
    await altimetrieStore.splitClimb(traceId.value, id)
  } catch (error) {
    const message =
      typeof error === 'string' ? error : 'Séparation de la montée impossible.'
    ui.showError(message)
  }
}

/**
 * Bascule le marqueur d'examen d'une montée et l'enregistre immédiatement.
 *
 * Le marqueur est persisté sans attendre « Valider » : l'icône du circuit suit
 * chaque validation individuelle. Seules les bornes en attente de sauvegarde
 * partent en même temps, comme pour un enregistrement ordinaire.
 */
async function onValidateClimb(id: number): Promise<void> {
  if (isSharedClimb(id)) {
    ui.showInfo(
      'Montée identique à la trace principale : sa validation est héritée.',
    )
    return
  }
  if (!traceId.value) return
  try {
    await altimetrieStore.toggleClimbValidated(traceId.value, id)
    await reloadRegistry()
  } catch (error) {
    const message =
      typeof error === 'string'
        ? error
        : "Enregistrement du marqueur d'examen de la montée impossible."
    ui.showError(message)
  }
}

/**
 * Bascule le marqueur d'examen d'un groupe de tunnels (tous ses tronçons).
 *
 * Le geste écrit immédiatement : le backend rétablit ou applique le lissage
 * d'altitude du groupe dans le GPX, puis régénère l'analyse altimétrique.
 */
async function onValidateTunnel(id: string): Promise<void> {
  if (isSharedTunnel(id)) {
    ui.showInfo(
      'Tunnel identique à la trace principale : sa validation est héritée.',
    )
    return
  }
  try {
    await tunnelsStore.toggleGroupValidated(id)
    await reloadRegistry()
  } catch (error) {
    reportTunnelError(
      error,
      "Enregistrement du marqueur d'examen du tunnel impossible.",
    )
  }
}

/** Message d'erreur d'un geste de tunnel, quelle que soit la forme remontée. */
function reportTunnelError(error: unknown, fallback: string): void {
  const message =
    typeof error === 'string'
      ? error
      : error instanceof Error
        ? error.message
        : fallback
  ui.showError(message)
}

async function onMergeClimb(id: number): Promise<void> {
  if (!traceId.value) return
  if (isSharedClimb(id)) {
    ui.showInfo(
      'Montée identique à la trace principale : elle ne se modifie pas depuis l’alternative.',
    )
    return
  }
  if (creating.value) {
    ui.showWarning(
      "Terminez ou annulez la création de montée avant de modifier la liste.",
    )
    return
  }
  try {
    await altimetrieStore.mergeClimb(traceId.value, id)
  } catch (error) {
    const message =
      typeof error === 'string' ? error : 'Fusion des montées impossible.'
    ui.showError(message)
  }
}

/**
 * Fusionne une montée avec la **précédente** de la liste.
 *
 * Même garde que la refusion d'un groupe : une montée héritée de la principale
 * ne se modifie pas depuis l'alternative — ici, la fusion toucherait aussi la
 * montée voisine, d'où le contrôle sur les deux.
 */
async function onMergeAdjacentClimb(id: number): Promise<void> {
  if (!traceId.value) return
  const climbs = altimetrieStore.climbs
  const index = climbs.findIndex(climb => climb.id === id)
  const previous = index > 0 ? climbs[index - 1] : null
  if (!previous) return
  if (isSharedClimb(id) || isSharedClimb(previous.id)) {
    ui.showInfo(
      'Montée identique à la trace principale : elle ne se modifie pas depuis l’alternative.',
    )
    return
  }
  if (creating.value) {
    ui.showWarning(
      "Terminez ou annulez la création de montée avant de modifier la liste.",
    )
    return
  }
  try {
    await altimetrieStore.mergeWithPreviousClimb(traceId.value, id)
  } catch (error) {
    const message =
      typeof error === 'string' ? error : 'Fusion des montées impossible.'
    ui.showError(message)
  }
}

/** Quitte sans enregistrer : les créations en cours sont abandonnées. */
function onExitConfirmed(): void {
  finishExit()
}

/**
 * Enregistre les onglets concernés puis quitte.
 *
 * Les montées passent en premier : leurs marqueurs d'examen ne réécrivent pas
 * le GPX. L'enregistrement des tunnels ne change le GPX que si une création ou
 * des bornes viennent d'être appliquées ; dans ce cas le backend régénère
 * l'altimétrie et le travail de montées est de toute façon invalidé par le
 * lissage.
 */
async function onExitSave(): Promise<void> {
  if (savingExit.value || !traceId.value) return
  const savesClimbs = climbExitWork.value
  const savesTunnels = tunnelExitWork.value
  savingExit.value = true
  try {
    if (savesClimbs) {
      await altimetrieStore.save(traceId.value)
    }
    if (savesTunnels) {
      await tunnelsStore.save(traceId.value)
    }
    await reloadRegistry()
    if (savesClimbs || savesTunnels) {
      ui.showSuccess('Analyse enregistrée.')
    }
    finishExit()
  } catch (error) {
    const message =
      typeof error === 'string'
        ? error
        : "Enregistrement de l'analyse impossible."
    ui.showError(message)
  } finally {
    savingExit.value = false
  }
}

/** Ferme la vue : les deux stores sont réinitialisés. */
function finishExit(): void {
  dialogExitOpen.value = false
  leaving.value = true
  creating.value = false
  creatingTunnel.value = false
  altimetrieStore.reset()
  tunnelsStore.reset()
  router.push({ name: 'accueil' })
}

/** Source chargée : évite de recharger sur un changement de query sans effet. */
const loadedVariant = ref<TraceVariant | null>(null)

/**
 * Charge la session de la source courante : analyse, tunnels et éléments
 * hérités de la principale. Appelée au montage puis à chaque bascule.
 */
async function loadSession(): Promise<void> {
  if (!traceId.value) return
  initializing.value = true
  errorMessage.value = null
  try {
    await tracesStore.loadTraces()

    const current = trace.value
    if (!current) {
      ui.showError('Trace introuvable.')
      router.replace({ name: 'accueil' })
      return
    }
    if (current.audit_status !== 'clean') {
      ui.showWarning(
        "L'altimétrie n'est disponible qu'après nettoyage de la trace.",
      )
      router.replace({ name: 'accueil' })
      return
    }
    if (variant.value === 'alternative' && !current.alternative?.published_at) {
      ui.showWarning('Aucune trace alternative publiée pour ce circuit.')
      await switchVariant('main')
      return
    }

    // Source alternative : rattrape une modification de la principale faite
    // analyse fermée (commande défensive, best-effort).
    if (variant.value === 'alternative') {
      try {
        await invoke('alternative_sync', { traceId: traceId.value })
      } catch (error) {
        console.warn('[Altimetrie] Synchronisation alternative impossible :', error)
      }
    }

    const source = variant.value
    const alternative = current.alternative
    const tunnelsStatus =
      source === 'alternative'
        ? alternative?.tunnels_status
        : current.tunnels_status
    const altimetrieValidated =
      source === 'alternative'
        ? alternative?.altimetrie_validated ?? false
        : current.altimetrie_validated

    try {
      // Le cache a pu être rempli avant un nettoyage qui réécrit le GPX et
      // `trace.geojson` : on force une relecture pour colorer les segments
      // sur la géométrie réellement nettoyée.
      tracesStore.invalidateGeometry(traceId.value, source)
      traceGeometry.value = await tracesStore.getTraceGeometry(
        traceId.value,
        source,
      )
    } catch (error) {
      console.warn(
        `[Altimetrie] Géométrie indisponible pour ${traceId.value} :`,
        error,
      )
    }

    await altimetrieStore.loadOrDetect(
      traceId.value,
      buildParams(),
      altimetrieValidated,
      source,
    )

    // Onglet Tunnels : fichier éventuel (ou état local vide pour permettre la
    // création manuelle). La détection hermes est déclenchée par la file
    // globale ; un fichier vide hors couverture n'est pas « validé ».
    await tunnelsStore.loadOrCreate(
      traceId.value,
      tunnelsStatus === 'success',
      tunnelsStatus === 'outside_coverage',
      source,
    )
    await refreshSharedElements()
    sessionReady.value = true
    loadedVariant.value = source
  } catch (error) {
    const message =
      typeof error === 'string' ? error : 'Analyse altimétrique impossible.'
    errorMessage.value = message
    ui.showError(message)
  } finally {
    initializing.value = false
  }
}

/**
 * Recalcule les montées et tunnels de l'alternative identiques à la principale.
 * Sur la source principale, ou sans alternative publiée, il n'y a rien à
 * hériter.
 */
async function refreshSharedElements(): Promise<void> {
  if (variant.value !== 'alternative' || !traceId.value) {
    sharedClimbIds.value = []
    sharedTunnelKeys.value = []
    return
  }
  try {
    const shared = await invoke<{
      climbIds: number[]
      tunnelGroupKeys: string[]
    }>('alternative_shared_elements', { traceId: traceId.value })
    sharedClimbIds.value = shared.climbIds
    sharedTunnelKeys.value = shared.tunnelGroupKeys
  } catch (error) {
    console.warn('[Altimetrie] Éléments partagés indisponibles :', error)
    sharedClimbIds.value = []
    sharedTunnelKeys.value = []
  }
}

/** Écrit la source choisie dans la query : le watcher recharge la session. */
async function switchVariant(next: TraceVariant): Promise<void> {
  // Une création en cours n'a pas de sens sur l'autre source.
  creating.value = false
  creatingTunnel.value = false
  createHelpOpen.value = false
  tunnelCreateHelpOpen.value = false
  const query = { ...route.query }
  if (next === 'alternative') query.variant = 'alternative'
  else delete query.variant
  await router.replace({ query })
}

/** Sélecteur de la toolbar : confirmation si du travail serait perdu. */
function onVariantChange(next: TraceVariant): void {
  if (next === variant.value) return
  if (hasExitWork.value) {
    pendingVariant.value = next
    dialogSwitchOpen.value = true
    return
  }
  void switchVariant(next)
}

/** Bascule confirmée : les modifications non enregistrées sont abandonnées. */
function confirmSwitch(): void {
  dialogSwitchOpen.value = false
  void switchVariant(pendingVariant.value)
}

/**
 * Enregistre l'analyse de la source courante, puis bascule vers la source
 * visée. La sauvegarde vaut validation, comme le bouton de la barre.
 */
async function saveAndSwitch(): Promise<void> {
  if (savingSwitch.value || !traceId.value) return
  const savesClimbs = climbExitWork.value
  const savesTunnels = tunnelExitWork.value
  savingSwitch.value = true
  try {
    if (savesClimbs) await altimetrieStore.save(traceId.value)
    if (savesTunnels) await tunnelsStore.save(traceId.value)
    await reloadRegistry()
    if (savesClimbs || savesTunnels) ui.showSuccess('Analyse enregistrée.')
    dialogSwitchOpen.value = false
    await switchVariant(pendingVariant.value)
  } catch (error) {
    const message =
      typeof error === 'string'
        ? error
        : "Enregistrement de l'analyse impossible."
    ui.showError(message)
  } finally {
    savingSwitch.value = false
  }
}

onMounted(async () => {
  if (!traceId.value) {
    ui.showError('Aucune trace à analyser.')
    router.replace({ name: 'accueil' })
    initializing.value = false
    return
  }

  await settingsStore.loadSettings()
  await tracesStore.loadTraces()

  // Query alternative sur un circuit sans GPX alternatif publié : retomber sur
  // la source principale avant de charger la session.
  if (variant.value === 'alternative' && !alternativePublished.value) {
    ui.showWarning('Aucune trace alternative publiée pour ce circuit.')
    await switchVariant('main')
  }

  await loadSession()
})

// Le changement de query (sélecteur, histoire) recharge la session quand elle
// est déjà chargée. Le montage initial passe par `loadSession` directement.
watch(variant, next => {
  if (!sessionReady.value || next === loadedVariant.value) return
  void loadSession()
})

onUnmounted(() => {
  if (inspectTimer) clearTimeout(inspectTimer)
  inspectTimer = null
  tunnelsStore.reset()
})

onBeforeRouteLeave(() => {
  if (leaving.value) return true
  if (!hasExitWork.value) {
    altimetrieStore.reset()
    tunnelsStore.reset()
    return true
  }
  if (dialogExitOpen.value) return false
  dialogExitOpen.value = true
  return false
})

/**
 * La grille d'accrochage suit la trace : elle arrive avec la géométrie, et se
 * recompose quand l'analyse (sa longueur totale) est chargée ou remplacée.
 */
watch(
  traceGridDistances,
  distances => altimetrieStore.setTraceDistances([...distances]),
  { immediate: true },
)
</script>

<style scoped>
.altimetrie-center {
  position: relative;
  display: flex;
  align-items: center;
  justify-content: center;
  height: 100%;
}

.altimetrie-inspect {
  position: absolute;
  top: 16px;
  left: 16px;
  z-index: 6;
  min-width: 150px;
  padding: 8px 10px;
  border-radius: 8px;
  background: rgba(var(--v-theme-surface), 0.95);
  border: 1px solid rgba(var(--v-theme-on-surface), 0.12);
  box-shadow: 0 4px 14px rgba(0, 0, 0, 0.18);
  font-size: 0.75rem;
  pointer-events: none;
}

.altimetrie-inspect__row {
  display: flex;
  justify-content: space-between;
  gap: 16px;
}

.altimetrie-inspect__row + .altimetrie-inspect__row {
  margin-top: 2px;
}

.altimetrie-inspect__label {
  color: rgba(var(--v-theme-on-surface), 0.6);
}

.altimetrie-inspect__value {
  font-weight: 600;
  color: rgba(var(--v-theme-on-surface), 0.92);
}
</style>
