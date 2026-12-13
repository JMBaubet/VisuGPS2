<script setup lang="ts">
/**
 * Vue d'édition caméra (Phase 2 de la spec « Visualisation GPX sur MapBox »).
 *
 * Mise en page (spec §4.1) :
 *   - barre d'outils supérieure semi-transparente (EditionToolbar) ;
 *   - zone centrale : carte MapBox satellite + terrain (EditionMap) avec,
 *     en overlays absolus, le cadre ViewPort 16:9 (ViewportFrame) et le HUD
 *     de télémétrie (TelemetryHud) ;
 *   - bandeau inférieur fixe : contrôle de lecture (PlaybackControls) avec
 *     graphe SVG d'avancement (spec §4.6), bouton Play/Pause, sélecteur
 *     de vitesse et distance parcourue.
 *
 * Garde-fou : si aucune trace n'est sélectionnée (par exemple après un
 * rechargement direct de /edition-camera), on redirige vers l'accueil.
 */
import { onMounted, onUnmounted, ref, watch } from 'vue'
import { useRouter } from 'vue-router'
import { useAppStore } from '../stores/app'
import { useSettingsStore } from '../stores/settings'
import { useTracesStore } from '../stores/traces'
import type { TraceVariant } from '../stores/traces'
import { useEditionStore } from '../stores/edition'
import { useUiStore } from '../stores/ui'
import EditionMap from '../components/Edition/EditionMap.vue'
import EditionToolbar from '../components/Edition/EditionToolbar.vue'
import ViewportFrame from '../components/Edition/ViewportFrame.vue'
import PlaybackControls from '../components/Edition/PlaybackControls.vue'
import TelemetryHud from '../components/Edition/TelemetryHud.vue'
import HeadingChangesPanel from '../components/Edition/HeadingChangesPanel.vue'
import CameraEditor from '../components/Edition/CameraEditor.vue'
import LabelEditor from '../components/Edition/LabelEditor.vue'
import InheritedUnlockDialog from '../components/Edition/InheritedUnlockDialog.vue'
import SettingsDrawer from '../components/Accueil/SettingsDrawer.vue'

const router = useRouter()
const appStore = useAppStore()
const settingsStore = useSettingsStore()
const tracesStore = useTracesStore()
const editionStore = useEditionStore()
const ui = useUiStore()

/** Segment hérité en attente de confirmation de détachement (m), ou null. */
const pendingInheritedUnlock = ref<number | null>(null)

/** Ouvre la confirmation de détachement d'un segment hérité. */
function requestInheritedUnlock(fromDistanceM: number): void {
  pendingInheritedUnlock.value = fromDistanceM
}

/** Confirme le détachement : le segment devient propre à l'alternative. */
function confirmInheritedUnlock(): void {
  if (pendingInheritedUnlock.value === null) return
  editionStore.overrideInheritedSegment(pendingInheritedUnlock.value)
  pendingInheritedUnlock.value = null
}

/**
 * Bascule la source éditée sans quitter la vue (switch de la toolbar).
 *
 * Les mêmes barrières qu'à l'entrée en édition s'appliquent à la source
 * visée : audit pour la principale, complétude Multiride pour la principale
 * comme pour l'alternative — une barrière ouverte redirige vers la vue qui la
 * lève. Sinon `selectTrace` remet la vue en écran vierge et EditionMap
 * recharge la géométrie et les keyframes de la nouvelle source.
 */
function switchVariant(target: TraceVariant): void {
  if (target === editionStore.selectedVariant) return
  // Vue encore en écran vierge : une bascule maintenant laisserait le
  // chargement en cours appliquer des fichiers de l'autre source.
  if (!editionStore.editionViewReady) return
  const trace = tracesStore.traces.find(t => t.id === editionStore.selectedTraceId)
  if (!trace) return

  if (target === 'alternative') {
    const alternative = trace.alternative
    if (!alternative?.published_at) {
      ui.showWarning("Aucun GPX alternatif publié n'est disponible.")
      return
    }
    if (
      alternative.multiride_status != null &&
      alternative.multiride_status !== 'none' &&
      alternative.multiride_complete !== true
    ) {
      router.replace({
        name: 'multiride',
        query: { traceId: trace.id, variant: 'alternative' },
      })
      return
    }
  } else {
    if (trace.audit_status !== 'clean') {
      router.replace({ name: 'audit', query: { traceId: trace.id } })
      return
    }
    if (
      trace.multiride_status != null &&
      trace.multiride_status !== 'none' &&
      trace.multiride_complete !== true
    ) {
      router.replace({ name: 'multiride', query: { traceId: trace.id } })
      return
    }
  }

  editionStore.pause()
  editionStore.selectTrace(trace.id, target)
}

onMounted(async () => {
  // Garde-fou : pas de trace sélectionnée → retour à l'accueil.
  if (!editionStore.selectedTraceId) {
    router.replace({ name: 'accueil' })
    return
  }

  // Précharger le nécessaire au rendu de la vue.
  await appStore.loadExecutionEnv()
  await appStore.loadModes()
  await settingsStore.loadSettings()
  await tracesStore.loadTraces()

  // Garde-fou « validité » : une trace non « clean » (anomalies détectées, audit
  // non appliqué) n'est pas candidate à l'édition caméra — on redirige vers la
  // vue d'audit, qui reçoit la trace par la query de la route.
  const trace = tracesStore.traces.find(t => t.id === editionStore.selectedTraceId)
  const variant = editionStore.selectedVariant

  if (variant === 'alternative') {
    // L'alternative n'a pas de barrière d'audit ni d'altimétrie : elle dérive
    // d'une trace propre. La trace principale doit rester « clean » (défense :
    // la réécriture du GPX principal détruit l'alternative).
    if (!trace || trace.audit_status !== 'clean' || !trace.alternative?.published_at) {
      ui.showWarning(
        'Trace alternative indisponible : revenez à la carte du circuit.',
      )
      editionStore.clearSelection()
      router.replace({ name: 'accueil' })
      return
    }
    // La barrière Multiride s'applique à l'alternative comme à la principale :
    // elle n'est fermée que si des segments restent sans verdict, quel que soit
    // le statut global enregistré.
    const altStatus = trace.alternative.multiride_status
    if (
      altStatus != null &&
      altStatus !== 'none' &&
      trace.alternative.multiride_complete !== true
    ) {
      router.replace({
        name: 'multiride',
        query: { traceId: trace.id, variant: 'alternative' },
      })
      return
    }
  } else {
    if (trace && trace.audit_status !== 'clean') {
      router.replace({ name: 'audit', query: { traceId: trace.id } })
      return
    }

    // Garde-fou « passages multiples » : une trace dont les portions répétées ne
    // sont pas toutes jugées reste fermée à l'édition caméra — redirection vers
    // la vue qui lève la barrière. La détection suit l'audit et précède
    // l'édition ; une détection complète est validée automatiquement.
    if (
      trace &&
      trace.multiride_status != null &&
      trace.multiride_status !== 'none' &&
      trace.multiride_complete !== true
    ) {
      router.replace({ name: 'multiride', query: { traceId: trace.id } })
      return
    }
  }

  // (Le seeding initial des paramètres d'édition est assuré par EditionMap
  // avant la génération des keyframes : `loadSettings` + `applySettings(true)`.)
})

// Réactivité live : toute sauvegarde d'un paramètre dans le panneau Paramètres
// (rechargement de `settings`) est répercutée sur le store édition — sans
// toucher au viewport actif (le flip-flop de session n'est pas écrasé).
watch(
  () => settingsStore.settings,
  () => editionStore.applySettings(false),
)

// Mise à jour live du **viewport** : quand c'est **ce paramètre** qui change
// dans le panneau Paramètres, on bascule le ratio actif (cadre ViewPort +
// fichier keyframes du ratio). Les autres paramètres ne déclenchent pas ce
// watch (la valeur lue ne change pas) → le flip-flop de session est préservé.
watch(
  () => settingsStore.settings.find(s => s.path === 'Edition.Camera.viewportDefaut')?.value,
  vp => {
    if (vp === '16:9' || vp === '4:3') editionStore.setViewportAspect(vp)
  },
)

// Mise à jour live de l'affichage du panneau des changements de cap brutaux
// (paramètre comme le HUD de télémétrie) : n'applique que quand **ce paramètre**
// change, pour ne pas écraser la bascule manuelle de la toolbar.
watch(
  () =>
    settingsStore.settings.find(s => s.path === 'Edition.Camera.afficherCapBrutaux')?.value,
  visible => {
    if (typeof visible === 'boolean') editionStore.setHeadingChangesPanel(visible)
  },
)

// Mise à jour live du HUD de télémétrie : idem, pour ne pas réafficher le HUD
// après une fermeture manuelle (bouton Fermer) quand un autre paramètre change.
watch(
  () =>
    settingsStore.settings.find(s => s.path === 'Edition.Camera.afficherTelemetrie')?.value,
  visible => {
    if (typeof visible === 'boolean') editionStore.setTelemetryHud(visible)
  },
)

// --- Raccourcis clavier ---
//   Espace        → Play/Pause ;
//   Entrée        → en mode validation : déverrouille le segment courant dans
//                   tous les cas (équivalent au clic carte, y compris s'il
//                   était déjà verrouillé) ;
//   Flèche droite → pause (si lecture) + cible suivante : point de RdV, ou
//                   pause caméra en mode pauses ;
//   Flèche gauche → pause (si lecture) + cible précédente : point de RdV, ou
//                   pause caméra en mode pauses.

/**
 * `true` si le focus est dans un champ de saisie (on laisse alors le clavier
 * faire son travail, sans interférer avec la frappe).
 */
function isEditableTarget(target: EventTarget | null): boolean {
  const el = target as HTMLElement | null
  return (
    el?.tagName === 'INPUT' ||
    el?.tagName === 'TEXTAREA' ||
    !!el?.isContentEditable
  )
}

function onEditionKeydown(event: KeyboardEvent) {
  if (isEditableTarget(event.target)) return

  switch (event.code) {
    case 'Space':
      event.preventDefault()
      if (editionStore.hasKeyframes) editionStore.togglePlay()
      break
    case 'Enter':
    case 'NumpadEnter':
      // En mode validation : Entrée = clic carte — le segment courant est
      // déverrouillé dans tous les cas (mémorisé + déverrouillé s'il était
      // verrouillé). Sur un segment hérité, une confirmation est demandée.
      if (!editionStore.validationMode) break
      event.preventDefault()
      {
        const from = editionStore.currentSegmentFromDistance
        if (from !== null && editionStore.isSegmentInherited(from)) {
          requestInheritedUnlock(from)
          break
        }
      }
      editionStore.markValidationClick()
      break
    case 'ArrowRight':
      event.preventDefault()
      if (editionStore.labelMode) editionStore.goToNextLabel()
      else if (editionStore.pauseMode) editionStore.goToNextPause()
      else editionStore.goToNextRdv()
      break
    case 'ArrowLeft':
      event.preventDefault()
      if (editionStore.labelMode) editionStore.goToPrevLabel()
      else if (editionStore.pauseMode) editionStore.goToPrevPause()
      else editionStore.goToPrevRdv()
      break
  }
}

// Phase de capture : intercepte les touches avant les handlers du canvas
// Mapbox (qui, lui, capte les flèches en premier sinon).
window.addEventListener('keydown', onEditionKeydown, true)

onUnmounted(() => {
  window.removeEventListener('keydown', onEditionKeydown, true)
})
</script>

<template>
  <v-app :theme="appStore.theme" class="h-screen w-screen">
    <v-layout>
      <EditionToolbar
        @open-settings="appStore.isSettingsDrawerOpen = !appStore.isSettingsDrawerOpen"
        @switch-variant="switchVariant"
      />

      <!--
        v-main en colonne flex : la zone carte occupe toute la place
        restante au-dessus du bandeau de lecture. Le wrapper de la carte
        est positionné en relatif pour servir de repère d'ancrage aux
        overlays absolus (ViewportFrame, TelemetryHud).
      -->
      <v-main fill-height class="edition-main">
        <div class="edition-map-wrapper">
          <!-- La carte se monte immédiatement (chargement des tuiles) mais reste
               masquée tant que `editionViewReady` est false ; un spinner centré
               est affiché à la place. Les overlays et le bandeau de lecture ne
               sont montés qu'à la révélation. -->
          <EditionMap @request-inherited-unlock="requestInheritedUnlock" />
          <div v-if="!editionStore.editionViewReady" class="edition-loading">
            <div class="edition-loading-inner">
              <v-progress-circular :size="70" :width="7" color="primary" indeterminate />
              <span class="edition-loading-text">Chargement en cours…</span>
            </div>
          </div>
          <template v-if="editionStore.editionViewReady">
            <ViewportFrame />
            <TelemetryHud />
            <HeadingChangesPanel />
            <CameraEditor v-if="!editionStore.labelMode" />
            <LabelEditor v-else />
          </template>
        </div>
        <PlaybackControls
          v-if="editionStore.editionViewReady"
          @request-inherited-unlock="requestInheritedUnlock"
        />
      </v-main>

      <!-- Panneau Paramètres (comme sur l'Accueil) : catégories de la vue active
           uniquement — pas de sections système (prop `show-system`). -->
      <SettingsDrawer :show-system="false" />
    </v-layout>

    <InheritedUnlockDialog
      :model-value="pendingInheritedUnlock !== null"
      :distance-m="pendingInheritedUnlock"
      @confirm="confirmInheritedUnlock"
      @cancel="pendingInheritedUnlock = null"
    />
  </v-app>
</template>

<style scoped>
.edition-main {
  display: flex;
  flex-direction: column;
}

/* La zone carte prend toute la hauteur disponible ; repère d'ancrage des overlays. */
.edition-map-wrapper {
  position: relative;
  flex: 1 1 auto;
  min-height: 0;
}

/* Spinner centré pendant le chargement initial de la vue (écran vierge avant
   la révélation de la carte et des composants). */
.edition-loading {
  position: absolute;
  inset: 0;
  z-index: 5;
  display: flex;
  align-items: center;
  justify-content: center;
  background: rgba(0, 0, 0, 0.25);
  pointer-events: none;
}

/* Colonne spinner + message. */
.edition-loading-inner {
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 16px;
}

.edition-loading-text {
  font-size: 14px;
  color: rgba(255, 255, 255, 0.92);
  text-shadow: 0 1px 3px rgba(0, 0, 0, 0.6);
  letter-spacing: 0.03em;
}
</style>
