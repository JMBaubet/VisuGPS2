<script setup lang="ts">
/**
 * Vue d'audit d'une trace GPX (plein écran, style Accueil/EditionCamera).
 *
 * Une trace dont le statut d'audit n'est pas « clean » ne peut pas entrer en
 * édition caméra : elle est auditée ici. Le module détecte les **aller-retours**
 * (AR : rebonds, aiguilles) et les **boucles giratoires** (RP : 270°, 360° et
 * plus), puis propose des corrections — suppression de points, routage
 * OpenRouteService, faux positif — annulables par anomalie. Le GPX n'est réécrit
 * qu'à la validation finale (bouton « Appliquer », actif seulement quand plus
 * aucune anomalie n'est `pending`).
 *
 * Le `traceId` arrive par la query de la route (`/audit?traceId=…`), posée par
 * le bouton Éditer de l'accueil ou le garde-fou d'EditionCamera. À la sortie, le
 * store est **réinitialisé** (décision C.2).
 *
 * Trois modes d'entrée, selon le statut de la trace et l'existence d'une
 * archive (avenant à la décision 6 — les findings sont désormais archivés) :
 * - trace `needs_review` sans archive → **détection** (comportement d'origine) ;
 * - trace `needs_review` avec archive → **reprise** de la session interrompue ;
 * - trace `clean` avec archive → **consultation** de l'audit appliqué : lecture
 *   seule verrouillée quand l'édition caméra dépasse le seuil paramétré
 *   (`Audit.Application.seuilVerrouEdition`), déverrouillable pour la session
 *   depuis le pied de la liste ; sous le seuil, l'audit reste modifiable ;
 * - trace `clean` sans archive → **modification de la source** : la trace est
 *   chargée depuis le GPX, sans anomalie, et l'éditeur de trace (déports,
 *   portion) est seul disponible. Même verrou que la consultation.
 *
 * **Sortie cohérente** : le garde de route applique la décision du store
 * (`exitAction`). Le GPX est réécrit automatiquement dès qu'un travail est
 * applicable (cas 2 et 4) ; un dialogue n'avertit que si des keyframes
 * d'édition 3D seraient perdus. Des anomalies non traitées sur une trace déjà
 * validée ouvrent une confirmation de **retour à auditer** (communes,
 * altimétrie et tunnels invalidés, keyframes conservés). Une session propre sans
 * travail laisse la trace d'origine et supprime son archive de travail.
 *
 * Sous-étape 4.1 : squelette (toolbar, liste, dialogues). La carte et le panneau
 * d'action sont intégrés aux sous-étapes 4.2 et 4.3.
 */
import { ref, computed, onMounted, watch } from 'vue'
import { useRoute, useRouter, onBeforeRouteLeave } from 'vue-router'
import { useAppStore } from '../stores/app'
import {
  useAuditStore,
  type AuditParams,
  type EditorMode,
} from '../stores/audit'
import { useSettingsStore } from '../stores/settings'
import { useTracesStore } from '../stores/traces'
import { useCommunesStore } from '../stores/communes'
import { useTunnelsStore } from '../stores/tunnels'
import { useUiStore } from '../stores/ui'
import AuditToolbar from '../components/Audit/AuditToolbar.vue'
import AuditFindingsPanel from '../components/Audit/AuditFindingsPanel.vue'
import AuditMap from '../components/Audit/AuditMap.vue'
import AuditActionPanel from '../components/Audit/AuditActionPanel.vue'
import AuditEditPanel from '../components/Audit/AuditEditPanel.vue'
import AuditEditSegmentMenu from '../components/Audit/AuditEditSegmentMenu.vue'
import ConfirmExitDialog from '../components/Audit/dialogs/ConfirmExitDialog.vue'
import ConfirmApplyDialog from '../components/Audit/dialogs/ConfirmApplyDialog.vue'
import UnlockEditionDialog from '../components/Audit/dialogs/UnlockEditionDialog.vue'
import SaveProposalDialog from '../components/Audit/dialogs/SaveProposalDialog.vue'
import AuditAlertDialog from '../components/Audit/dialogs/AuditAlertDialog.vue'
import AlternativeDeleteDialog from '../components/Audit/dialogs/AlternativeDeleteDialog.vue'
import SettingsDrawer from '../components/Accueil/SettingsDrawer.vue'
import { loadEditionRatio } from '../utils/editionProgress'

const route = useRoute()
const router = useRouter()
const appStore = useAppStore()
const auditStore = useAuditStore()
const settingsStore = useSettingsStore()
const tracesStore = useTracesStore()
const communesStore = useCommunesStore()
const tunnelsStore = useTunnelsStore()
const ui = useUiStore()

const loading = ref(false)
const dialogExitOpen = ref(false)
const dialogApplyOpen = ref(false)
const dialogUnlockOpen = ref(false)
const dialogCompleteOpen = ref(false)
const dialogAlternativeDeleteOpen = ref(false)
/** Modifications de l'alternative non publiées : avertit avant de quitter. */
const dialogAlternativeUnpublishedOpen = ref(false)
/** Nature de la sortie confirmée par le dialogue (`apply` ou `revert`). */
const exitMode = ref<'apply' | 'revert'>('apply')
/** `true` une fois la sortie décidée : le garde de route ne rejoue pas. */
const leaving = ref(false)
/** Destination d'une sortie suspendue par l'avertissement des modifications. */
let pendingLeaveTarget: string | null = null
/** L'utilisateur a accepté de quitter sans publier : le garde ne réavertit pas. */
let alternativeLeaveConfirmed = false
/** Taux de segments verrouillés dans l'édition 3D de la trace (0..1). */
const editionRatio = ref(0)
/** `true` une fois la session chargée : les propositions de sauvegarde armées. */
const sessionReady = ref(false)

const traceId = computed(() => (route.query.traceId as string | null) ?? null)
const trace = computed(
  () => tracesStore.traces.find((t) => t.id === traceId.value) ?? null,
)
const traceName = computed(() => trace.value?.name ?? 'Trace')

/** Une alternative existe sur disque (état de travail ou GPX publié). */
const hasAlternative = computed(() => trace.value?.alternative != null)

/** Anomalies traitées (corrigées ou marquées faux positif). */
const treatedCount = computed(() => auditStore.correctedCount + auditStore.fpCount)

/** Une proposition de sauvegarde peut s'ouvrir sans masquer un autre dialogue. */
function canProposeSave(): boolean {
  return (
    auditStore.canApply &&
    !dialogApplyOpen.value &&
    !dialogExitOpen.value &&
    !dialogUnlockOpen.value
  )
}

/**
 * Propose la sauvegarde dès que la dernière anomalie est traitée.
 *
 * Déclenché une seule fois par transition `> 0 → 0` : « Plus tard » ne réarme
 * rien tant que le compteur n'est pas repassé par une anomalie restante. Un
 * audit verrouillé ne produit jamais de transition (lecture seule).
 */
watch(
  () => auditStore.pendingCount,
  (count, previous) => {
    if (!sessionReady.value) return
    if (previous <= 0 || count !== 0 || !canProposeSave()) return
    dialogCompleteOpen.value = true
  },
)

/**
 * Propose la sauvegarde quand une modification apparaît alors que tout est
 * traité : déport ou portion après une application, correction reprise après
 * le déverrouillage. Une seule fois par cycle — « Plus tard » laisse le travail
 * archivé, et la sortie propose elle aussi l'application.
 */
watch(
  () => auditStore.dirty,
  (isDirty, wasDirty) => {
    if (!sessionReady.value || !isDirty || wasDirty) return
    if (auditStore.pendingCount > 0 || !canProposeSave()) return
    dialogCompleteOpen.value = true
  },
)

/** Valeur d'un paramètre numérique, avec repli sur la valeur par défaut. */
function settingNumber(path: string, fallback: number): number {
  const def = settingsStore.settings.find((s) => s.path === path)
  const value = def?.value
  return typeof value === 'number' ? value : fallback
}

/** Assemble les paramètres du détecteur depuis les réglages `Audit.*`. */
function buildParams(): AuditParams {
  return {
    consolM: settingNumber('Audit.Consolidation.seuil', 0.5),
    tolDeg: settingNumber('Audit.AR.toleranceDeg', 20),
    pairM: settingNumber('Audit.AR.seuilPaireM', 50),
    maxpairs: settingNumber('Audit.AR.maxPaires', 5),
    segM: settingNumber('Audit.AR.branchesMaxM', 200),
    closeM: settingNumber('Audit.RP.seuilFermetureM', 15),
    angleDeg: settingNumber('Audit.RP.angleMinDeg', 270),
  }
}

onMounted(async () => {
  if (!traceId.value) {
    ui.showError('Aucune trace à auditer.')
    router.replace({ name: 'accueil' })
    return
  }

  loading.value = true
  try {
    await settingsStore.loadSettings()
    // Le statut d'audit décide du mode : `clean` → consultation, verrouillée
    // seulement si l'édition caméra dépasse le seuil paramétré ; sinon reprise
    // de l'archive, ou détection.
    await tracesStore.loadTraces()
    const clean =
      tracesStore.traces.find((t) => t.id === traceId.value)?.audit_status === 'clean'
    let locked = false
    if (clean) {
      // Le maximum des deux ratios protège une édition réalisée en 16:9 comme
      // en 4:3 : la réécriture du GPX invalide les deux.
      editionRatio.value = await loadEditionRatio(traceId.value)
      const threshold = settingNumber(
        'Audit.Application.seuilVerrouEdition',
        20,
      )
      locked = editionRatio.value * 100 > threshold
    }
    const restored = await auditStore.restore(traceId.value, { clean, locked })
    if (!restored && clean) {
      // Trace propre sans archive : la vue ne restitue aucune anomalie, elle
      // charge la source pour permettre les déports et portions.
      await auditStore.loadTrace(traceId.value, buildParams(), locked)
    } else if (!restored) {
      await auditStore.runAudit(traceId.value, buildParams())
    }
    // Reprise d'une archive portant du travail jamais appliqué (session
    // `needs_review` entièrement traitée, ou audit déverrouillé modifié) : la
    // sauvegarde est proposée dès l'ouverture.
    if (restored && auditStore.canApply) {
      dialogCompleteOpen.value = true
    }
    sessionReady.value = true
  } catch (error) {
    // Une erreur Rust arrive en chaîne ; une exception JavaScript (par exemple
    // un appel indisponible) doit livrer son message plutôt que le générique.
    const msg =
      typeof error === 'string'
        ? error
        : error instanceof Error
          ? error.message
          : "Erreur d'audit."
    console.error("[audit] Ouverture de la vue impossible :", error)
    ui.showError(msg)
    router.replace({ name: 'accueil' })
  } finally {
    loading.value = false
  }
})

/** Statut courant du registre : `clean` (déjà validée) ou non. */
function traceIsClean(): boolean {
  return (
    tracesStore.traces.find((t) => t.id === traceId.value)?.audit_status ===
    'clean'
  )
}

/** Message d'une erreur de sortie (une erreur Rust arrive en chaîne). */
function exitErrorMessage(error: unknown): string {
  if (typeof error === 'string') return error
  if (error instanceof Error) return error.message
  return "Sortie de l'audit impossible."
}

/**
 * Écrit le GPX puis quitte la vue.
 *
 * Appelée automatiquement par le garde de route (cas 2 et 4 : rien ne doit
 * rester en arrière), ou depuis le dialogue quand une édition 3D serait perdue.
 * L'échec laisse la vue ouverte : un GPX non écrit ne peut pas être quitté en
 * silence.
 *
 * @param navigate `true` pour pousser la navigation après succès (dialogue)
 */
async function applyAndLeave(navigate: boolean): Promise<boolean> {
  if (loading.value) return false
  try {
    loading.value = true
    await auditStore.validateAndRewrite()
    editionRatio.value = 0
    await tracesStore.loadTraces()
    ui.showSuccess('GPX écrit — la trace est auditée.')
    leaving.value = true
    auditStore.reset()
    if (navigate) router.push({ name: 'accueil' })
    return true
  } catch (error) {
    auditStore.showAlert('Application impossible', exitErrorMessage(error))
    return false
  } finally {
    loading.value = false
  }
}

/**
 * Repasse la trace à auditer, invalide les analyses aval puis quitte.
 *
 * Réservée au cas 3 : des anomalies restent à traiter sur une trace déjà
 * validée. L'archive, les keyframes et les passages multiples sont conservés.
 */
async function revertAndLeave(): Promise<boolean> {
  if (loading.value) return false
  try {
    loading.value = true
    await auditStore.revertToReview()
    await tracesStore.loadTraces()
    ui.showInfo(
      'Trace repassée à auditer — communes, altimétrie et tunnels invalidés.',
    )
    leaving.value = true
    auditStore.reset()
    router.push({ name: 'accueil' })
    return true
  } catch (error) {
    auditStore.showAlert('Retour à auditer impossible', exitErrorMessage(error))
    return false
  } finally {
    loading.value = false
  }
}

/**
 * Sortie cohérente de la vue.
 *
 * Décision déléguée au store (`exitAction`) : consultation, anomalies non
 * traitées, GPX à réécrire, archive fantôme, ou rien. L'écriture du GPX et les
 * réconciliations d'archive sont **automatiques** ; le dialogue n'apparaît que
 * pour annoncer la perte des keyframes (cas 2/4) ou confirmer l'invalidation
 * des analyses (cas 3).
 */
/**
 * Quitte la vue malgré des modifications alternatives non publiées : l'état est
 * persisté par la sortie, mais le GPX et ses analyses restent à la dernière
 * publication.
 */
function confirmAlternativeLeave(): void {
  dialogAlternativeUnpublishedOpen.value = false
  alternativeLeaveConfirmed = true
  const target = pendingLeaveTarget
  pendingLeaveTarget = null
  if (target) void router.push(target)
  else void router.back()
}

/** Reste dans la vue : l'avertissement ne s'applique pas. */
function cancelAlternativeLeave(): void {
  dialogAlternativeUnpublishedOpen.value = false
  pendingLeaveTarget = null
  alternativeLeaveConfirmed = false
}

onBeforeRouteLeave(async (to) => {
  if (leaving.value) return true

  // La carte de l'alternative affiche « Modifications non publiées » : prévenir
  // avant de quitter la vue. L'état est conservé, mais le GPX et les analyses
  // resteraient ceux de la dernière publication.
  if (
    auditStore.alternativeMode &&
    auditStore.alternativeNeedsPublish &&
    !alternativeLeaveConfirmed
  ) {
    pendingLeaveTarget = to.fullPath
    dialogAlternativeUnpublishedOpen.value = true
    return false
  }

  // Le mode alternative est refermé d'abord : son état est persisté, puis
  // l'état principal est restauré avant d'appliquer la logique de sortie.
  if (auditStore.alternativeMode) {
    try {
      await auditStore.closeAlternative()
      await tracesStore.loadTraces()
    } catch (error) {
      auditStore.showAlert(
        'Trace alternative non enregistrée',
        exitErrorMessage(error),
      )
      return false
    }
  }

  const action = auditStore.exitAction(traceIsClean())

  switch (action) {
    case 'discard':
      try {
        await auditStore.discardSessionArchive()
      } catch (error) {
        console.warn('[audit] archive de travail non supprimée :', error)
        ui.showWarning(
          "L'archive de travail n'a pas pu être supprimée ; elle sera restituée à la réouverture.",
        )
      }
      auditStore.reset()
      return true

    case 'restore-validated':
      try {
        await auditStore.markArchiveValidated()
      } catch (error) {
        console.warn('[audit] archive non restaurée comme validée :', error)
      }
      auditStore.reset()
      return true

    case 'apply':
      // Une édition 3D ou une alternative serait perdue : l'avertissement
      // précède l'écriture du GPX principal.
      if (editionRatio.value > 0 || hasAlternative.value) {
        exitMode.value = 'apply'
        dialogExitOpen.value = true
        return false
      }
      return await applyAndLeave(false)

    case 'revert':
      exitMode.value = 'revert'
      dialogExitOpen.value = true
      return false

    default:
      auditStore.reset()
      return true
  }
})

function onFindingSelected(findingId: string) {
  // Pendant une édition, la liste ne change pas la sélection : le clic de
  // carte appartient au chemin en cours.
  if (auditStore.editorMode) return
  // Changer d'anomalie abandonne les aperçus en cours et le menu de segment.
  auditStore.selectEditSegment(null)
  auditStore.clearDeletePreview()
  auditStore.clearRoutePreview()
  auditStore.setRouteRange(null)
  auditStore.selectFinding(findingId)
}

/**
 * Ouvre l'éditeur de trace (déport du départ ou de l'arrivée) : la sélection
 * d'anomalie et ses aperçus sont abandonnés, la carte passe en mode saisie.
 */
function onEditRequested(mode: EditorMode) {
  auditStore.clearDeletePreview()
  auditStore.clearRoutePreview()
  auditStore.setRouteRange(null)
  auditStore.selectEditSegment(null)
  auditStore.selectFinding(null)
  auditStore.beginEdit(mode)
}

/** Supprime une édition de trace appliquée (déport, portion). */
async function onRemoveEdit(editId: string) {
  if (await handleLastAlternativeEdit()) return
  try {
    await auditStore.removeEdit(editId)
    ui.showSuccess('Modification supprimée.')
  } catch (error) {
    const message =
      typeof error === 'string' ? error : 'Suppression impossible.'
    auditStore.showAlert('Suppression impossible', message)
  }
}

// ─── Trace alternative ───────────────────────────────────────────────

/** Entre dans le mode d'édition de la trace alternative. */
async function onAlternativeEnter() {
  try {
    await auditStore.openAlternative()
  } catch (error) {
    auditStore.showAlert(
      'Trace alternative impossible',
      exitErrorMessage(error),
    )
  }
}

/** Quitte le mode alternative : persiste l'état puis rafraîchit le registre. */
async function closeAlternativeAndRefresh() {
  try {
    await auditStore.closeAlternative()
    await tracesStore.loadTraces()
  } catch (error) {
    auditStore.showAlert(
      'Trace alternative non enregistrée',
      exitErrorMessage(error),
    )
  }
}

async function onAlternativeExit() {
  await closeAlternativeAndRefresh()
}

/**
 * Publie le GPX alternatif, puis met en file les communes et les tunnels de
 * l'alternative. L'altimétrie et le multiride sont générés par la commande.
 */
async function onAlternativeCreate() {
  try {
    await auditStore.createAlternativeGpx()
    ui.showSuccess('GPX alternatif créé.')
    if (traceId.value) {
      communesStore.request(traceId.value, { variant: 'alternative' })
      tunnelsStore.request(traceId.value, 'alternative')
    }
  } catch (error) {
    auditStore.showAlert('Publication impossible', exitErrorMessage(error))
  }
}

/**
 * Intercepte la suppression de la **dernière** modification de l'alternative.
 * Publiée, elle demande la suppression du GPX et de ses analyses ; sans GPX,
 * l'état est effacé et le mode quitté.
 *
 * @returns `true` quand la suppression de modification a été prise en charge
 */
async function handleLastAlternativeEdit(): Promise<boolean> {
  if (!auditStore.alternativeMode || auditStore.edits.length !== 1) {
    return false
  }
  if (auditStore.alternativePublishedAt) {
    dialogAlternativeDeleteOpen.value = true
    return true
  }
  try {
    await auditStore.deleteAlternative()
    ui.showInfo(
      'Trace alternative supprimée : aucune modification ne reste.',
    )
  } catch (error) {
    auditStore.showAlert('Suppression impossible', exitErrorMessage(error))
  }
  return true
}

async function onAlternativeDeleteConfirmed() {
  dialogAlternativeDeleteOpen.value = false
  try {
    await auditStore.deleteAlternative()
    ui.showInfo('Trace alternative supprimée.')
  } catch (error) {
    auditStore.showAlert('Suppression impossible', exitErrorMessage(error))
  }
}

/** Ferme le panneau d'action (désélection) — les aperçus sont abandonnés. */
function onActionPanelClosed() {
  auditStore.clearDeletePreview()
  auditStore.clearRoutePreview()
  auditStore.setRouteRange(null)
  auditStore.selectFinding(null)
}

/**
 * Confirme la levée du verrou : l'audit redevient modifiable pour la session.
 * L'édition 3D n'est pas supprimée ici, mais elle le sera à la réapplication
 * du GPX (avertissement porté par le dialogue).
 */
function onUnlockConfirmed() {
  dialogUnlockOpen.value = false
  auditStore.unlockEdition()
  ui.showInfo(
    "Audit déverrouillé : les corrections et l'éditeur de trace sont de nouveau disponibles.",
  )
  // Une archive déverrouillée peut porter des modifications jamais appliquées.
  if (auditStore.canApply) dialogCompleteOpen.value = true
}

function onBackClicked() {
  router.push({ name: 'accueil' })
}

/**
 * Confirmation du dialogue de sortie.
 *
 * `revert` (cas 3) : la trace repasse à auditer et les analyses aval sont
 * invalidées. `apply` : le GPX est réécrit — le dialogue n'a été ouvert que
 * parce que des keyframes seront perdus.
 */
async function onExitConfirmed() {
  dialogExitOpen.value = false
  if (exitMode.value === 'revert') {
    await revertAndLeave()
    return
  }
  await applyAndLeave(true)
}

async function onApplyConfirmed() {
  dialogApplyOpen.value = false
  try {
    await auditStore.validateAndRewrite()
    // La vue reste ouverte après l'écriture : l'opérateur peut encore déporter
    // le départ ou l'arrivée, ou modifier une portion, puis réappliquer.
    // Les keyframes viennent d'être supprimés par la réécriture.
    editionRatio.value = 0
    ui.showSuccess(
      'Audit appliqué. Le GPX a été réécrit — la trace reste modifiable.',
    )
    await tracesStore.loadTraces()
  } catch (error) {
    const msg = typeof error === 'string' ? error : 'Échec de la validation.'
    auditStore.showAlert('Application impossible', msg)
  }
}

/** « Plus tard » depuis la proposition de fin d'audit : rien n'est appliqué. */
function onCompleteLater() {
  dialogCompleteOpen.value = false
}

/** « Appliquer » depuis la proposition de fin d'audit. */
function onCompleteApply() {
  dialogCompleteOpen.value = false
  // Une édition 3D ou une alternative existe : leur perte à la réécriture doit
  // être confirmée. Les audits sans keyframes ni alternative enchaînent
  // directement.
  if (editionRatio.value > 0 || hasAlternative.value) {
    dialogApplyOpen.value = true
    return
  }
  void onApplyConfirmed()
}
</script>

<template>
  <v-app :theme="appStore.theme" class="h-screen w-screen">
    <v-layout>
      <AuditToolbar
        :trace-name="traceName"
        :consultation="auditStore.isConsultation"
        :archived-at="auditStore.archivedAt"
        @back="onBackClicked"
        @open-settings="appStore.isSettingsDrawerOpen = !appStore.isSettingsDrawerOpen"
      />

      <AuditFindingsPanel
        :findings="auditStore.findings"
        :selected-id="auditStore.selectedFindingId"
        :alternative-allowed="trace?.audit_status === 'clean'"
        @select="onFindingSelected"
        @edit="onEditRequested"
        @remove-edit="onRemoveEdit"
        @unlock="dialogUnlockOpen = true"
        @alternative-enter="onAlternativeEnter"
        @alternative-create="onAlternativeCreate"
        @alternative-exit="onAlternativeExit"
      />

      <!-- Zone centrale : carte d'audit (rendu des anomalies et étiquettes). -->
      <v-main class="audit-main">
        <div class="audit-center">
          <v-progress-circular
            v-if="loading"
            :size="60"
            :width="7"
            color="primary"
            indeterminate
          />
          <AuditMap v-else />

          <AuditActionPanel
            v-if="
              auditStore.selectedFinding &&
              !auditStore.editorMode &&
              !auditStore.alternativeMode
            "
            :finding="auditStore.selectedFinding"
            :readonly="auditStore.isConsultation"
            @close="onActionPanelClosed"
          />

          <AuditEditPanel v-if="auditStore.editorMode" />

          <AuditEditSegmentMenu
            v-if="auditStore.selectedEditSegment && !auditStore.editorMode"
          />
        </div>
      </v-main>

      <!-- Panneau Paramètres (groupes Audit.* de la vue active) -->
      <SettingsDrawer :show-system="false" />

      <ConfirmExitDialog
        v-model="dialogExitOpen"
        :mode="exitMode"
        :pending-count="auditStore.pendingCount"
        :edition-ratio="editionRatio"
        :has-alternative="hasAlternative"
        @confirm="onExitConfirmed"
        @cancel="dialogExitOpen = false"
      />

      <ConfirmApplyDialog
        v-model="dialogApplyOpen"
        :edition-ratio="editionRatio"
        :has-alternative="hasAlternative"
        @confirm="onApplyConfirmed"
        @cancel="dialogApplyOpen = false"
      />

      <UnlockEditionDialog
        v-model="dialogUnlockOpen"
        :ratio="editionRatio"
        @confirm="onUnlockConfirmed"
        @cancel="dialogUnlockOpen = false"
      />

      <SaveProposalDialog
        v-model="dialogCompleteOpen"
        :treated-count="treatedCount"
        :has-alternative="hasAlternative"
        @later="onCompleteLater"
        @apply="onCompleteApply"
      />

      <AlternativeDeleteDialog
        v-model="dialogAlternativeDeleteOpen"
        :published="!!auditStore.alternativePublishedAt"
        @confirm="onAlternativeDeleteConfirmed"
        @cancel="dialogAlternativeDeleteOpen = false"
      />

      <!-- Quitter la vue avec des modifications alternatives non publiées. -->
      <v-dialog
        v-model="dialogAlternativeUnpublishedOpen"
        max-width="460"
        persistent
      >
        <v-card>
          <v-card-title>
            Modifications de la trace alternative non publiées
          </v-card-title>
          <v-card-text>
            Les modifications sont enregistrées, mais le GPX alternatif et ses
            analyses datent de la dernière publication. Quitter la vue sans
            recréer le GPX ?
          </v-card-text>
          <v-card-actions>
            <v-spacer />
            <v-btn variant="text" @click="cancelAlternativeLeave">
              Rester
            </v-btn>
            <v-btn
              color="warning"
              variant="tonal"
              @click="confirmAlternativeLeave"
            >
              Quitter sans publier
            </v-btn>
          </v-card-actions>
        </v-card>
      </v-dialog>

      <AuditAlertDialog
        v-model="auditStore.alertOpen"
        :title="auditStore.alertTitle"
        :message="auditStore.alertMessage"
      />
    </v-layout>
  </v-app>
</template>

<style scoped>
.audit-center {
  position: relative;
  display: flex;
  align-items: center;
  justify-content: center;
  height: 100%;
}
</style>
