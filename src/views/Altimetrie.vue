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
        @update:active-tab="onTabChange"
        @select="onSelectClimb"
        @delete="onDeleteClimb"
        @split="onSplitClimb"
        @merge="onMergeClimb"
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

      <AltimetrieSaveProposalDialog
        v-model="dialogSaveProposalOpen"
        :mode="saveProposalMode"
        :count="saveProposalCount"
        @later="dialogSaveProposalOpen = false"
        @save="onSaveProposalConfirmed"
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
import { useAppStore } from '../stores/app'
import { useAltimetrieStore, type AltimetrieParams } from '../stores/altimetrie'
import { useTunnelsStore } from '../stores/tunnels'
import { useSettingsStore } from '../stores/settings'
import { useTracesStore } from '../stores/traces'
import { useUiStore } from '../stores/ui'
import AltimetrieToolbar from '../components/Altimetrie/AltimetrieToolbar.vue'
import AltimetrieClimbsPanel from '../components/Altimetrie/AltimetrieClimbsPanel.vue'
import AltimetrieMap from '../components/Altimetrie/AltimetrieMap.vue'
import AltimetrieProfileWidget from '../components/Altimetrie/AltimetrieProfileWidget.vue'
import ConfirmExitDialog from '../components/Altimetrie/dialogs/ConfirmExitDialog.vue'
import AltimetrieSaveProposalDialog from '../components/Altimetrie/dialogs/AltimetrieSaveProposalDialog.vue'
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
/** Proposition d'enregistrement à l'achèvement de l'examen. */
const dialogSaveProposalOpen = ref(false)
/** Session chargée : les propositions d'enregistrement sont armées. */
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
const traceName = computed(
  () => tracesStore.traces.find(trace => trace.id === traceId.value)?.name ?? 'Trace',
)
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
/** Mode de création actif, transmis à la carte. */
const creationKind = computed<'climb' | 'tunnel' | null>(() =>
  creating.value ? 'climb' : creatingTunnel.value ? 'tunnel' : null,
)
const mergeGapM = computed(() =>
  settingNumber('Tunnels.Detection.mergeGap', 100),
)
const tunnelPending = computed(() =>
  traceId.value ? tunnelsStore.isPending(traceId.value) : false,
)
const tunnelPreparing = computed(() =>
  traceId.value ? tunnelsStore.isPreparing(traceId.value) : false,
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

  const outside = tunnelsStore.outsideCoverageDataset(id)
  if (outside) {
    return `Trace hors de la couverture du dataset « ${outside} » : aucun tunnel ne peut être détecté. Sélectionnez un dataset qui couvre la trace, puis relancez la détection.`
  }

  const trace = tracesStore.traces.find(candidate => candidate.id === id)
  if (trace?.tunnels_status === 'outside_coverage') {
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
/** Avancement de l'examen, par onglet : éléments validés sur le total. */
const toolbarValidatedCount = computed(() =>
  activeTab.value === 'tunnels'
    ? tunnelsStore.validatedGroupCount
    : altimetrieStore.validatedClimbCount,
)
const toolbarTotalCount = computed(() =>
  activeTab.value === 'tunnels'
    ? tunnelCount.value
    : altimetrieStore.climbs.length,
)

// ─── Travail d'examen et sortie ──────────────────────────────────────

const climbExaminedCount = computed(() => altimetrieStore.validatedClimbCount)
const climbTotalCount = computed(() => altimetrieStore.climbs.length)
const tunnelExaminedCount = computed(() => tunnelsStore.validatedGroupCount)

/** Montées à enregistrer ou à valider avant de quitter. */
const climbExitWork = computed(
  () =>
    altimetrieStore.dirty ||
    (climbExaminedCount.value > 0 && !altimetrieStore.validated),
)

/** Tunnels à enregistrer ou à valider avant de quitter. */
const tunnelExitWork = computed(
  () =>
    tunnelsStore.dirty ||
    (tunnelExaminedCount.value > 0 && !tunnelsStore.validated),
)

/** Travail en attente sur l'onglet Montées, ou `null`. */
const climbExitSummary = computed(() => {
  if (creating.value) return 'Montées : création en cours (non enregistrée).'
  if (!climbExitWork.value) return null
  if (altimetrieStore.dirty) {
    return "Montées : des modifications ou des marqueurs d'examen ne sont pas enregistrés."
  }
  return `Montées : ${climbExaminedCount.value} examinée(s) sur ${climbTotalCount.value}, analyse non validée.`
})

/** Travail en attente sur l'onglet Tunnels, ou `null`. */
const tunnelExitSummary = computed(() => {
  if (creatingTunnel.value) {
    return 'Tunnels : création en cours (non enregistrée).'
  }
  if (!tunnelExitWork.value) return null
  if (tunnelsStore.dirty) {
    return 'Tunnels : des bornes ou des créations ne sont pas enregistrées.'
  }
  return `Tunnels : ${tunnelExaminedCount.value} groupe(s) examiné(s) sur ${tunnelCount.value}, validation globale non posée.`
})

/** Du travail serait perdu en quittant maintenant. */
const hasExitWork = computed(
  () => climbExitSummary.value !== null || tunnelExitSummary.value !== null,
)

/** Cible de la proposition d'enregistrement : l'onglet actif. */
const saveProposalMode = computed<'climbs' | 'tunnels'>(() => activeTab.value)
const saveProposalCount = computed(() =>
  activeTab.value === 'tunnels' ? tunnelCount.value : climbTotalCount.value,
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
  if (!traceId.value) return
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
  const beforeDplus =
    tracesStore.traces.find(trace => trace.id === traceId.value)
      ?.altimetrie_dplus_m ?? null
  try {
    await altimetrieStore.detect(traceId.value, currentParams.value)
    await tracesStore.loadTraces()
    const afterDplus =
      tracesStore.traces.find(trace => trace.id === traceId.value)
        ?.altimetrie_dplus_m ?? null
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
  tunnelsStore.request(traceId.value)
}

async function onDeleteClimb(id: number): Promise<void> {
  if (!traceId.value) return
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
 * Bascule le marqueur d'examen d'une montée.
 *
 * Aucun appel IPC : le marqueur est une modification en attente, comme un
 * déplacement de borne — il part avec le fichier au prochain enregistrement, et
 * il fige les bornes tant qu'il est posé.
 */
function onValidateClimb(id: number): void {
  altimetrieStore.toggleClimbValidated(id)
}

/**
 * Bascule le marqueur d'examen d'un groupe de tunnels (tous ses tronçons).
 *
 * Le geste écrit immédiatement : le backend rétablit ou applique le lissage
 * d'altitude du groupe dans le GPX, puis régénère l'analyse altimétrique.
 */
async function onValidateTunnel(id: string): Promise<void> {
  try {
    await tunnelsStore.toggleGroupValidated(id)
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

/** « Sauvegarder » depuis la proposition de fin d'examen. */
async function onSaveProposalConfirmed(): Promise<void> {
  dialogSaveProposalOpen.value = false
  await onSaveClicked()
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

onMounted(async () => {
  if (!traceId.value) {
    ui.showError('Aucune trace à analyser.')
    router.replace({ name: 'accueil' })
    initializing.value = false
    return
  }

  try {
    await settingsStore.loadSettings()
    await tracesStore.loadTraces()

    const trace = tracesStore.traces.find(entry => entry.id === traceId.value)
    if (!trace) {
      ui.showError('Trace introuvable.')
      router.replace({ name: 'accueil' })
      return
    }
    if (trace.audit_status !== 'clean') {
      ui.showWarning(
        "L'altimétrie n'est disponible qu'après nettoyage de la trace.",
      )
      router.replace({ name: 'accueil' })
      return
    }

    try {
      // Le cache a pu être rempli avant un nettoyage qui réécrit le GPX et
      // `trace.geojson` : on force une relecture pour colorer les segments
      // sur la géométrie réellement nettoyée.
      tracesStore.invalidateGeometry(traceId.value)
      traceGeometry.value = await tracesStore.getTraceGeometry(traceId.value)
    } catch (error) {
      console.warn(
        `[Altimetrie] Géométrie indisponible pour ${traceId.value} :`,
        error,
      )
    }

    await altimetrieStore.loadOrDetect(
      traceId.value,
      buildParams(),
      trace.altimetrie_validated,
    )

    // Onglet Tunnels : fichier éventuel (ou état local vide pour permettre la
    // création manuelle). La détection hermes est déclenchée par la file
    // globale ; un fichier vide hors couverture n'est pas « validé ».
    await tunnelsStore.loadOrCreate(
      traceId.value,
      trace.tunnels_status === 'success',
      trace.tunnels_status === 'outside_coverage',
    )
    sessionReady.value = true
  } catch (error) {
    const message =
      typeof error === 'string' ? error : 'Analyse altimétrique impossible.'
    errorMessage.value = message
    ui.showError(message)
  } finally {
    initializing.value = false
  }
})

onUnmounted(() => {
  if (inspectTimer) clearTimeout(inspectTimer)
  inspectTimer = null
  tunnelsStore.reset()
})

// ─── Proposition d'enregistrement à l'achèvement de l'examen ────────

watch(
  [
    () => altimetrieStore.validatedClimbCount,
    () => altimetrieStore.climbs.length,
  ],
  ([examined, total], previous) => {
    if (!sessionReady.value || activeTab.value !== 'climbs') return
    if (dialogExitOpen.value || dialogRecalcOpen.value) return
    const previousExamined = previous?.[0] ?? 0
    if (
      total > 0 &&
      examined === total &&
      previousExamined !== total &&
      !altimetrieStore.validated
    ) {
      dialogSaveProposalOpen.value = true
    }
  },
)

watch(
  [
    () => tunnelsStore.validatedGroupCount,
    () => tunnelCount.value,
  ],
  ([examined, total], previous) => {
    if (!sessionReady.value || activeTab.value !== 'tunnels') return
    if (dialogExitOpen.value || dialogRecalcOpen.value) return
    const previousExamined = previous?.[0] ?? 0
    if (
      total > 0 &&
      examined === total &&
      previousExamined !== total &&
      !tunnelsStore.validated
    ) {
      dialogSaveProposalOpen.value = true
    }
  },
)

onBeforeRouteLeave(() => {
  if (leaving.value) return true
  if (!hasExitWork.value) {
    altimetrieStore.reset()
    tunnelsStore.reset()
    return true
  }
  if (dialogExitOpen.value) return false
  dialogSaveProposalOpen.value = false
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
