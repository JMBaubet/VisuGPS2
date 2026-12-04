<template>
  <v-app :theme="appStore.theme" class="h-screen w-screen">
    <v-layout>
      <MultirideToolbar
        :trace-name="traceName"
        :variant="variant"
        :alternative-published="alternativePublished"
        :status="multirideStore.status"
        :loading="multirideStore.loading"
        :validated-at="archive?.updatedAt ?? null"
        :adjustments-locked="multirideStore.hasAdjustments"
        @back="onBackClicked"
        @open-settings="appStore.isSettingsDrawerOpen = !appStore.isSettingsDrawerOpen"
        @update:variant="onVariantChange"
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
        @select="onSelectSegment"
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
            @select-segment="onSelectSegment"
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
            @edit-select="openBoundsEdit"
            @edit-stop="stopBoundsEdit"
          />
        </div>
      </v-main>

      <!-- Panneau Paramètres (groupes Multiride.* de la vue active) -->
      <SettingsDrawer :show-system="false" />

      <SaveProposalDialog
        v-model="dialogSaveOpen"
        :segment-count="multirideStore.segmentCount"
        :pending-count="multirideStore.pendingSegmentCount"
        :context="savePromptContext"
        @later="onSaveProposalLater"
        @stay="onSaveProposalStay"
        @validate="onSaveProposalValidate"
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
import {
  useTracesStore,
  type TracePoint,
  type TraceVariant,
} from '../stores/traces'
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
import SaveProposalDialog from '../components/Multiride/dialogs/SaveProposalDialog.vue'
import SettingsDrawer from '../components/Accueil/SettingsDrawer.vue'
import { fromTracePoints, type ProfilePoint } from '../utils/altitudeProfile'

const route = useRoute()
const router = useRouter()
const appStore = useAppStore()
const multirideStore = useMultirideStore()
const settingsStore = useSettingsStore()
const tracesStore = useTracesStore()
const ui = useUiStore()

/** Proposition de validation, à la fin de l'examen ou à la sortie de la vue. */
const dialogSaveOpen = ref(false)
/** Origine de la proposition : dernier segment examiné, ou sortie de la vue. */
const savePromptContext = ref<'complete' | 'exit'>('complete')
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
/** Source analysée : portée par la query `?variant=alternative`. */
const variant = computed<TraceVariant>(() =>
  route.query.variant === 'alternative' ? 'alternative' : 'main',
)
const trace = computed(
  () => tracesStore.traces.find((t) => t.id === traceId.value) ?? null,
)
/** Une trace alternative publiée existe : le sélecteur de source est proposé. */
const alternativePublished = computed(
  () => !!trace.value?.alternative?.published_at,
)
const traceName = computed(() => {
  const base = trace.value?.name ?? 'Trace'
  return variant.value === 'alternative' ? `${base} · alternative` : base
})
/** Source chargée : évite de recharger sur un changement de query sans effet. */
const loadedVariant = ref<TraceVariant | null>(null)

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
  tracePoints.value = await tracesStore.getTracePoints(
    traceId.value,
    variant.value,
  )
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
      ...(variant.value === 'alternative' ? { variant: 'alternative' } : {}),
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
  await multirideStore.runDetection(
    traceId.value,
    buildParams(),
    variant.value,
  )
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
 * Valide les passages détectés, puis revient à l'accueil : l'édition caméra
 * s'ouvre depuis la carte du circuit, plus depuis cette vue.
 */
async function onValidateClicked(): Promise<void> {
  try {
    await multirideStore.validate()
    await tracesStore.loadTraces()
    ui.showSuccess(
      variant.value === 'alternative'
        ? 'Passages multiples de la trace alternative validés.'
        : 'Passages multiples validés.',
    )
    // Le garde-fou de sortie ne s'y oppose plus : la barrière est levée.
    await router.push({ name: 'accueil' })
  } catch (error) {
    const msg = typeof error === 'string' ? error : 'Échec de la validation.'
    ui.showError(msg)
  }
}

function onBackClicked() {
  // La sortie est arbitrée par onBeforeRouteLeave : la proposition de
  // sauvegarde s'ouvre si la détection n'est pas validée.
  router.push({ name: 'accueil' })
}

/**
 * Propose la validation dès que le dernier segment reçoit son verdict.
 *
 * Déclenché une seule fois par transition `> 0 → 0` : « Plus tard » ne réarme
 * rien tant que le compteur n'est pas repassé par un segment à examiner. La
 * proposition suppose la barrière encore levée — une détection déjà validée
 * n'a rien à sauvegarder.
 */
watch(
  () => multirideStore.pendingSegmentCount,
  (count, previous) => {
    if (previous <= 0 || count !== 0) return
    if (!multirideStore.needsValidation || multirideStore.loading) return
    savePromptContext.value = 'complete'
    dialogSaveOpen.value = true
  },
)

/** « Plus tard » (fin d'examen) ou « Quitter » (sortie). */
function onSaveProposalLater(): void {
  dialogSaveOpen.value = false
  if (savePromptContext.value !== 'exit') return
  // La détection et ses ajustements restent archivés.
  multirideStore.reset()
  void router.push({ name: 'accueil' })
}

/** « Rester » depuis la sortie : la vue reste ouverte, sans rien enregistrer. */
function onSaveProposalStay(): void {
  dialogSaveOpen.value = false
}

/** « Valider » depuis la proposition : validation globale et retour à l'accueil. */
function onSaveProposalValidate(): void {
  dialogSaveOpen.value = false
  void onValidateClicked()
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

/**
 * `true` si le segment n'a reçu aucun **verdict** : ni approuvé, ni écarté.
 * C'est la condition de l'ouverture directe des bornes ; l'édition elle-même
 * reste refusée par la fenêtre sur un segment approuvé ou écarté.
 */
function canOpenBounds(segment: number): boolean {
  const passages = multirideStore.segmentPassages(segment)
  return (
    passages.length > 0 &&
    passages.every((passage) => !passage.valide && !passage.fauxPositif)
  )
}

/**
 * Ouvre l'édition des bornes sur l'emprunt de référence d'un segment sans
 * verdict. Ne touche pas à une édition déjà ouverte sur le même segment — le
 * choix manuel d'un autre emprunt est conservé.
 */
function openBoundsOnSelect(segment: number): void {
  if (editing.value?.segment === segment) return
  editing.value = null
  boundsDraft.value = null
  if (!canOpenBounds(segment)) return
  const passages = multirideStore.segmentPassages(segment)
  const reference =
    passages.find((passage) => passage.sens === 'reference') ?? passages[0]
  if (!reference) return
  editing.value = { segment, passage: reference.passage }
}

/**
 * Sélection depuis la liste ou la carte : publie le segment puis ouvre ses
 * bornes sur la référence quand il n'a pas encore de verdict. L'appel direct
 * évite un rendu intermédiaire sur les gestes ; le watcher de sélection reste
 * nécessaire aux changements internes (fusion) et à la fermeture de l'édition
 * quand on change de segment.
 */
function onSelectSegment(segment: number): void {
  multirideStore.selectSegment(segment)
  openBoundsOnSelect(segment)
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

/**
 * Charge la détection de la source courante : restitution du fichier, ou
 * détection si absent/inexploitable. Appelée au montage puis à chaque bascule.
 */
async function loadSession(): Promise<void> {
  if (!traceId.value) return
  try {
    await tracesStore.loadTraces()
    const current = trace.value
    if (!current) {
      ui.showError('Trace introuvable.')
      router.replace({ name: 'accueil' })
      return
    }
    if (variant.value === 'alternative' && !alternativePublished.value) {
      ui.showWarning('Aucune trace alternative publiée pour ce circuit.')
      await switchVariant('main')
      return
    }

    stopBoundsEdit()
    dialogSaveOpen.value = false
    appliedParamsKey.value = null

    // La détection déjà écrite fait foi — ajustements compris ; elle n'est
    // rejouée que si le fichier est absent ou inexploitable.
    const restored = await multirideStore.restore(traceId.value, variant.value)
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
    loadedVariant.value = variant.value
    // Détection restituée déjà entièrement examinée : la validation est
    // proposée dès l'ouverture, comme la sauvegarde d'un audit terminé.
    if (
      restored &&
      multirideStore.segmentCount > 0 &&
      multirideStore.pendingSegmentCount === 0 &&
      multirideStore.needsValidation
    ) {
      savePromptContext.value = 'complete'
      dialogSaveOpen.value = true
    }
  } catch (error) {
    const msg = typeof error === 'string' ? error : 'Erreur de détection.'
    ui.showError(msg)
    router.replace({ name: 'accueil' })
  }
}

/** Écrit la source choisie dans la query : le watcher recharge la session. */
async function switchVariant(next: TraceVariant): Promise<void> {
  if (next === variant.value) return
  const query = { ...route.query }
  if (next === 'alternative') query.variant = 'alternative'
  else delete query.variant
  await router.replace({ query })
}

/** Sélecteur de la toolbar : refuse une bascule pendant une détection. */
function onVariantChange(next: TraceVariant): void {
  if (next === variant.value) return
  if (multirideStore.loading) {
    ui.showWarning(
      'Détection en cours : attendez la fin avant de changer de source.',
    )
    return
  }
  if (next === 'alternative' && !alternativePublished.value) {
    ui.showWarning('Aucune trace alternative publiée pour ce circuit.')
    return
  }
  // L'état de la source quittée est déjà persisté : la bascule n'exige pas de
  // confirmation. La sélection et l'édition en cours sont abandonnées.
  multirideStore.reset()
  void switchVariant(next)
}

onMounted(async () => {
  // Garde-fou : sans trace en query, la vue n'a rien à analyser.
  if (!traceId.value) {
    ui.showError('Aucune trace à analyser.')
    router.replace({ name: 'accueil' })
    return
  }

  await settingsStore.loadSettings()
  await tracesStore.loadTraces()
  await loadSession()
})

// Le changement de query (sélecteur, histoire) recharge la session quand elle
// est déjà chargée. Le montage initial passe par `loadSession` directement.
watch(variant, next => {
  if (next === loadedVariant.value) return
  if (!traceId.value) return
  void loadSession()
})

onBeforeRouteLeave(() => {
  // Le fichier de description porte l'état : quitter la vue ne perd rien, une
  // reprise restitue la détection et ses ajustements. Sans validation, la
  // proposition de sauvegarde arbitre la sortie — la même que celle de fin
  // d'examen ; « Plus tard » quitte sans valider, l'archive conservant tout.
  if (multirideStore.needsValidation) {
    savePromptContext.value = 'exit'
    dialogSaveOpen.value = true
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
 * portent sur un emprunt précis, et la fenêtre change de sujet. Un segment
 * sans verdict ouvre directement ses bornes sur la référence ; un segment
 * approuvé ou écarté garde la fenêtre de gestes et son annulation.
 */
watch(
  () => multirideStore.selectedSegment,
  (segment) => {
    stopBoundsEdit()
    if (segment !== null) openBoundsOnSelect(segment)
  },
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
