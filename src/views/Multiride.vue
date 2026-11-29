<template>
  <v-app :theme="appStore.theme" class="h-screen w-screen">
    <v-layout>
      <MultirideToolbar
        :trace-name="traceName"
        :status="multirideStore.status"
        :loading="multirideStore.loading"
        :validated-at="archive?.updatedAt ?? null"
        :pending-count="multirideStore.pendingSegmentCount"
        :treated-count="multirideStore.treatedSegmentCount"
        :fp-count="multirideStore.falsePositiveSegmentCount"
        :adjustments-locked="multirideStore.hasAdjustments"
        @back="onBackClicked"
        @validate="onValidateClicked"
        @open-settings="appStore.isSettingsDrawerOpen = !appStore.isSettingsDrawerOpen"
      />

      <MultirideSegmentsPanel
        :passages="multirideStore.passages"
        :segment-numbers="multirideStore.segmentNumbers"
        :selected-segment="multirideStore.selectedSegment"
        :altitude-profile="altitudeProfile"
        :altitude-distance-m="altitudeDistanceM"
        :repeated-km="multirideStore.repeatedKm"
        :analysis-duration-ms="multirideStore.analysisDurationMs"
        :params="archive?.params ?? null"
        @select="multirideStore.selectSegment"
        @validate="onSegmentValidate"
        @fp="onSegmentFp"
      />

      <!-- Zone centrale : la carte de restitution. Elle n'est montée qu'une fois
           la trace chargée — le découpage des emprunts a besoin de ses points. -->
      <v-main class="multiride-main">
        <div class="multiride-center">
          <MultirideMap
            v-if="tracePoints.length >= 2"
            :passages="multirideStore.passages"
            :trace-points="tracePoints"
            :selected-segment="multirideStore.selectedSegment"
            :editing="editing"
            @select-segment="multirideStore.selectSegment"
            @draft-bounds="onBoundsDraft"
            @commit-bounds="commitBounds"
          />
          <v-progress-circular
            v-else
            :size="60"
            :width="7"
            color="primary"
            indeterminate
          />

          <!-- Fenêtre d'action du segment sélectionné : les gestes du module,
               comme le panneau d'action de la vue Audit. Elle bascule en
               sélecteur d'emprunt quand l'édition des bornes est ouverte. -->
          <MultirideActionPanel
            v-if="multirideStore.selectedSegment !== null"
            :segment="multirideStore.selectedSegment"
            :editing-passage="editing?.passage ?? null"
            :draft="boundsDraft"
            :trace-points="tracePoints"
            @close="closePanel"
            @edit-start="openBoundsEdit"
            @edit-select="openBoundsEdit"
            @edit-stop="stopBoundsEdit"
          />
        </div>
      </v-main>

      <!-- Panneau Paramètres (groupes Multiride.* de la vue active) -->
      <SettingsDrawer :show-system="false" />

      <ConfirmExitDialog
        v-model="dialogExitOpen"
        :segment-count="multirideStore.segmentCount"
        @confirm="onExitConfirmed"
        @cancel="dialogExitOpen = false"
      />
    </v-layout>
  </v-app>
</template>

<script setup lang="ts">
/**
 * Vue de détection des passages multiples (route `/multiride`, plein écran
 * style Accueil/Audit).
 *
 * Une trace valide peut contenir des portions parcourues plusieurs fois :
 * aller-retour sur un tronçon, reconnaissance repassant sur une section, boucle
 * locale. Cette vue les détecte — ou restitue une détection déjà écrite — et
 * les fait valider : **tant qu'un passage reste à valider, l'édition caméra est
 * inaccessible** (`multiride_status = "pending"`), au même titre qu'une trace
 * non auditée. La détection suit donc l'audit et précède l'édition caméra.
 *
 * La restitution est répartie entre le panneau latéral (synthèse, ruban,
 * emprunts) et la carte, qui porte la trace et les portions répétées. Les deux
 * sont synchronisés par le store : la sélection d'un segment y est publiée, le
 * panneau la met en avant et la carte cadre son étendue. Le clic sur un segment
 * — dans la liste ou sur la carte — ouvre en outre la **fenêtre d'action** du
 * segment, où se prennent les gestes du module : approbation, fusion, faux
 * positif, annulation — et l'**édition des bornes** d'un emprunt, qui déplace
 * ses extrémités par deux poignées accrochées aux points de la trace.
 *
 * L'état d'édition (`editing`, `boundsDraft`) est local à cette vue : la fenêtre
 * d'action le reçoit en props, la carte en affiche les poignées et publie le
 * brouillon, et la vue enregistre le geste au relâchement. Aucun de ces états
 * n'appartient au fichier tant que la commande n'a pas écrit.
 *
 * Le `traceId` arrive par la query de la route (`/multiride?traceId=…`), posée
 * par le bouton Éditer de l'accueil ou par le garde-fou d'EditionCamera. À la
 * sortie, le store est réinitialisé — le fichier de description, lui, survit.
 */
import { ref, computed, onMounted, watch } from 'vue'
import { useRoute, useRouter, onBeforeRouteLeave } from 'vue-router'
import { invoke } from '@tauri-apps/api/core'
import { useAppStore } from '../stores/app'
import { useMultirideStore, type MultirideParams } from '../stores/multiride'
import { useSettingsStore } from '../stores/settings'
import { useTracesStore, type TracePoint } from '../stores/traces'
import type { AltimetrieFile } from '../stores/altimetrie'
import { useUiStore } from '../stores/ui'
import MultirideToolbar from '../components/Multiride/MultirideToolbar.vue'
import MultirideMap from '../components/Multiride/MultirideMap.vue'
import MultirideSegmentsPanel from '../components/Multiride/MultirideSegmentsPanel.vue'
import MultirideActionPanel from '../components/Multiride/MultirideActionPanel.vue'
import type {
  MultirideBoundsDraft,
  MultirideEditTarget,
} from '../components/Multiride/multirideFormat'
import ConfirmExitDialog from '../components/Multiride/dialogs/ConfirmExitDialog.vue'
import SettingsDrawer from '../components/Accueil/SettingsDrawer.vue'
import { fromTracePoints, type ProfilePoint } from '../utils/altitudeProfile'

const route = useRoute()
const router = useRouter()
const appStore = useAppStore()
const multirideStore = useMultirideStore()
const settingsStore = useSettingsStore()
const tracesStore = useTracesStore()
const ui = useUiStore()

/** Confirmation de sortie lorsque la barrière est encore levée. */
const dialogExitOpen = ref(false)
/** Emprunt dont les bornes sont en cours d'édition (`null` : aucune édition). */
const editing = ref<MultirideEditTarget | null>(null)
/** Brouillon publié par la carte pendant un glissement de poignée. */
const boundsDraft = ref<MultirideBoundsDraft | null>(null)
/**
 * File des enregistrements de bornes : deux relâchements rapprochés ne doivent
 * pas croiser leurs écritures — le fichier refléterait sinon un geste ancien.
 */
let boundsCommitQueue: Promise<void> = Promise.resolve()
/** Points de la trace, pour le tracé de fond et le découpage des emprunts. */
const tracePoints = ref<TracePoint[]>([])
/** Profil altimétrique lissé de la trace, pour les cartes du panneau. */
const altitudeProfile = ref<ProfilePoint[]>([])
/** Longueur de référence du profil (m). */
const altitudeDistanceM = ref(0)
/**
 * Paramètres ayant produit la détection affichée, en une chaîne comparable.
 * `null` tant qu'aucune détection n'est chargée : c'est ce qui distingue
 * l'ouverture de la vue — où les réglages arrivent après le premier rendu —
 * d'un enregistrement de paramètre.
 */
const appliedParamsKey = ref<string | null>(null)

const traceId = computed(() => (route.query.traceId as string | null) ?? null)
const traceName = computed(
  () => tracesStore.traces.find((t) => t.id === traceId.value)?.name ?? 'Trace',
)

/** L'état de la détection courante (`null` avant la première restitution). */
const archive = computed(() => multirideStore.archive)

/** Paramètres réglés dans le drawer, en une chaîne comparable à l'appliquée. */
const settingsParamsKey = computed(() => paramsKeyOf(buildParams()))

/** Valeur d'un paramètre numérique, avec repli sur la valeur par défaut. */
function settingNumber(path: string, fallback: number): number {
  const def = settingsStore.settings.find((s) => s.path === path)
  const value = def?.value
  return typeof value === 'number' ? value : fallback
}

/** Assemble les paramètres du détecteur depuis les réglages `Multiride.*`. */
function buildParams(): MultirideParams {
  return {
    toleranceM: settingNumber('Multiride.Detection.tolerance', 10),
    longueurMinM: settingNumber('Multiride.Detection.longueurMin', 100),
    pasEchantillonnageM: settingNumber('Multiride.Detection.pasEchantillonnage', 4),
    fusionReferencesM: settingNumber('Multiride.Detection.fusionReferences', 100),
  }
}

/**
 * Les quatre paramètres en une chaîne comparable — les valeurs seules, dans
 * l'ordre de [`MultirideParams`] : deux jeux de paramètres sont identiques
 * quand leurs chaînes le sont.
 */
function paramsKeyOf(params: MultirideParams | null | undefined): string | null {
  if (!params) return null
  return [
    params.toleranceM,
    params.longueurMinM,
    params.pasEchantillonnageM,
    params.fusionReferencesM,
  ].join('|')
}

/** Charge les points de la trace — support du tracé et du découpage des emprunts. */
async function loadTracePoints(): Promise<void> {
  if (!traceId.value) return
  tracePoints.value = await tracesStore.getTracePoints(traceId.value)
  await loadAltitudeProfile()
}

/**
 * Charge le profil altimétrique **lissé** de la trace (`altimetrie.json`).
 *
 * Le Multiride n'est atteignable qu'après un audit validé : la trace est propre
 * et l'analyse altimétrique a été générée. Si le fichier manque malgré tout
 * (génération best-effort), on retombe sur les altitudes brutes de la trace.
 */
async function loadAltitudeProfile(): Promise<void> {
  if (!traceId.value) return
  try {
    const file = await invoke<AltimetrieFile | null>('altimetrie_load', {
      traceId: traceId.value,
    })
    if (file && file.profile.length >= 2) {
      altitudeProfile.value = file.profile.map(point => ({
        d: point.d,
        ele: point.ele,
      }))
      altitudeDistanceM.value =
        file.trace.totalDistanceM ||
        altitudeProfile.value[altitudeProfile.value.length - 1]?.d ||
        0
      return
    }
  } catch {
    /* repli sur le profil brut */
  }

  altitudeProfile.value = fromTracePoints(tracePoints.value)
  altitudeDistanceM.value =
    tracePoints.value[tracePoints.value.length - 1]?.distance_m ?? 0
}

/**
 * Lance la détection sur la trace courante, puis recharge ses points.
 *
 * Les paramètres appliqués sont relevés sur l'état produit — et non sur les
 * réglages : c'est ce que la détection a réellement joué qui fait référence.
 */
async function runDetection(): Promise<void> {
  if (!traceId.value) return
  await multirideStore.runDetection(traceId.value, buildParams())
  appliedParamsKey.value = paramsKeyOf(multirideStore.archive?.params)
  await loadTracePoints()
}

/**
 * Rejoue la détection avec les paramètres qui viennent d'être enregistrés.
 *
 * C'est la **seule** relance : le bouton dédié a disparu. Une relance écrase la
 * détection précédente et ses ajustements, raison pour laquelle les paramètres
 * ne sont pas modifiables tant qu'un ajustement existe — le drawer est fermé et
 * son bouton grisé, l'utilisateur ne peut donc pas déclencher ce cas.
 */
async function onParametersSaved(): Promise<void> {
  try {
    await runDetection()
    ui.showSuccess('Paramètres enregistrés : détection relancée.')
  } catch (error) {
    const msg = typeof error === 'string' ? error : 'Détection impossible.'
    ui.showError(`${msg} Modifiez un paramètre pour réessayer.`)
  }
}

/**
 * Approuve un segment depuis sa carte (même geste que la fenêtre d'action).
 */
async function onSegmentValidate(segment: number): Promise<void> {
  try {
    await multirideStore.validateSegment(segment)
    ui.showSuccess(`Segment ${segment} approuvé.`)
  } catch (error) {
    const msg = typeof error === 'string' ? error : 'Approbation impossible.'
    ui.showError(msg)
  }
}

/**
 * Écarte (ou rétablit) un segment depuis sa carte — le geste « faux positif ».
 */
async function onSegmentFp(segment: number): Promise<void> {
  try {
    await multirideStore.toggleFp(segment)
  } catch (error) {
    const msg = typeof error === 'string' ? error : 'Geste impossible.'
    ui.showError(msg)
  }
}

/**
 * Valide les passages détectés, puis revient à l'accueil : l'édition caméra
 * s'ouvre depuis la carte du circuit, plus depuis cette vue.
 */
async function onValidateClicked(): Promise<void> {
  try {
    await multirideStore.validate()
    await tracesStore.loadTraces()
    ui.showSuccess('Passages multiples validés.')
    // Le garde-fou de sortie ne s'y oppose plus : la barrière est levée.
    await router.push({ name: 'accueil' })
  } catch (error) {
    const msg = typeof error === 'string' ? error : 'Échec de la validation.'
    ui.showError(msg)
  }
}

function onBackClicked() {
  // Quitter sans valider laisse l'édition caméra inaccessible : on le dit.
  if (multirideStore.needsValidation) {
    dialogExitOpen.value = true
    return
  }
  router.push({ name: 'accueil' })
}

function onExitConfirmed() {
  dialogExitOpen.value = false
  multirideStore.reset()
  router.push({ name: 'accueil' })
}

/**
 * Ouvre ou déplace l'édition des bornes sur un emprunt du segment sélectionné.
 *
 * L'état d'édition vit dans la vue — la carte et la fenêtre le partagent — et
 * non dans le store : c'est un mode d'interface, pas une donnée de la détection.
 */
function openBoundsEdit(passage: number): void {
  const segment = multirideStore.selectedSegment
  if (segment === null) return
  editing.value = { segment, passage }
  boundsDraft.value = null
}

/** Referme l'édition des bornes et abandonne le brouillon. */
function stopBoundsEdit(): void {
  editing.value = null
  boundsDraft.value = null
}

/** Brouillon de la carte : la fenêtre d'action le restitue en direct. */
function onBoundsDraft(draft: MultirideBoundsDraft | null): void {
  boundsDraft.value = draft
}

/**
 * Enregistre les bornes relâchées ; la carte se replace ensuite sur l'état
 * retenu par la commande.
 *
 * Les enregistrements sont **sérialisés** : deux relâchements rapprochés
 * enverraient sinon des états concurrents, et le dernier écrit ne serait pas
 * forcément le dernier geste. L'échec referme l'édition : le brouillon n'a plus
 * cours, et l'état enregistré est resté celui d'avant le geste — le laisser
 * affiché ferait croire à une édition appliquée.
 */
async function commitBounds(draft: MultirideBoundsDraft): Promise<void> {
  const target = editing.value
  if (!target) return
  boundsCommitQueue = boundsCommitQueue.then(async () => {
    try {
      await multirideStore.setPassageBounds(
        target.segment,
        draft.passage,
        draft.startPoint,
        draft.endPoint,
      )
      // Un glissement a pu commencer entre-temps : son brouillon fait foi.
      if (boundsDraft.value === draft) boundsDraft.value = null
    } catch (error) {
      const msg =
        typeof error === 'string' ? error : "Échec de l'enregistrement des bornes."
      ui.showError(msg)
      stopBoundsEdit()
    }
  })
  await boundsCommitQueue
}

/** Ferme la fenêtre d'action : l'édition en cours tombe avec elle. */
function closePanel(): void {
  stopBoundsEdit()
  multirideStore.selectSegment(null)
}

onMounted(async () => {
  // Garde-fou : sans trace en query, la vue n'a rien à analyser.
  if (!traceId.value) {
    ui.showError('Aucune trace à analyser.')
    router.replace({ name: 'accueil' })
    return
  }

  try {
    await settingsStore.loadSettings()
    await tracesStore.loadTraces()
    // La détection déjà écrite fait foi — ajustements compris ; elle n'est
    // rejouée que si le fichier est absent ou inexploitable.
    const restored = await multirideStore.restore(traceId.value)
    if (!restored) {
      await runDetection()
    } else {
      // Une détection restituée n'est pas relancée, même si ses paramètres
      // diffèrent des réglages courants : ouvrir la vue ne doit pas écraser
      // des ajustements. Ce sont les paramètres de la détection qui font
      // référence jusqu'au prochain enregistrement.
      appliedParamsKey.value = paramsKeyOf(multirideStore.archive?.params)
      await loadTracePoints()
    }
  } catch (error) {
    const msg = typeof error === 'string' ? error : 'Erreur de détection.'
    ui.showError(msg)
    router.replace({ name: 'accueil' })
  }
})

onBeforeRouteLeave(() => {
  // Le fichier de description porte l'état : quitter la vue ne perd rien, une
  // reprise restitue la détection et ses ajustements. Seule une sortie avec la
  // barrière encore levée demande confirmation — sans boucle infinie, une fois
  // la sortie confirmée le dialogue est refermé.
  if (multirideStore.needsValidation && !dialogExitOpen.value) {
    dialogExitOpen.value = true
    return false
  }
  multirideStore.reset()
  return true
})

/**
 * Relance de la détection à l'enregistrement d'un paramètre.
 *
 * Le déclencheur est l'**enregistrement**, et non la frappe : les curseurs du
 * drawer n'alimentent qu'un brouillon local, rien n'est persisté avant le
 * bouton d'enregistrement. Comparer les valeurs suffit donc, sans temporisation
 * — le rechargement des réglages qui suit un enregistrement ne déclenche rien
 * tant que les valeurs sont celles appliquées.
 *
 * Deux garde-fous. Une détection déjà en cours, pour ne pas empiler deux
 * analyses. Et un ajustement en place : une relance l'écraserait — théoriquement
 * superflu, le bouton des paramètres étant grisé dès qu'un ajustement existe,
 * mais il protège d'une modification venue d'ailleurs.
 */
watch(settingsParamsKey, (key) => {
  // Aucune détection de référence : c'est l'ouverture de la vue, pas un
  // enregistrement — les réglages y arrivent après le premier rendu.
  if (appliedParamsKey.value === null) return
  if (key === appliedParamsKey.value) return
  if (multirideStore.loading || multirideStore.hasAdjustments) return
  void onParametersSaved()
})

/**
 * Les paramètres cessent d'être modifiables dès qu'une détection est en cours
 * ou qu'un ajustement est en place — les deux conditions qui grisent le bouton
 * de la barre. Le drawer se referme donc s'il était ouvert : sans cela, un
 * second enregistrement pendant l'analyse serait ignoré, la détection en cours
 * portant les paramètres qu'elle a reçus, et l'affichage ne correspondrait plus
 * aux réglages enregistrés.
 */
watch(
  () => multirideStore.loading || multirideStore.hasAdjustments,
  (locked) => {
    if (locked) appStore.isSettingsDrawerOpen = false
  },
)

/**
 * La sélection d'un autre segment referme l'édition des bornes : les poignées
 * portent sur un emprunt précis, et la fenêtre change de sujet.
 */
watch(
  () => multirideStore.selectedSegment,
  () => stopBoundsEdit(),
)
</script>

<style scoped>
.multiride-center {
  position: relative;
  display: flex;
  align-items: center;
  justify-content: center;
  width: 100%;
  height: 100%;
}
</style>
