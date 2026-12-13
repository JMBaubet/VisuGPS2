<template>
  <v-app-bar flat class="edition-toolbar" density="compact">
    <v-app-bar-title class="text-truncate">
      {{ traceName }}
    </v-app-bar-title>

    <!--
      Source éditée : le libellé actif est vert (trace principale) ou violet
      (trace alternative). Le switch central n'existe qu'avec un GPX alternatif
      publié ; sans alternative, seul « Trace principale » est affiché.
    -->
    <div class="d-flex align-center ml-4">
      <span
        class="source-label"
        :class="{ 'source-label--main': !isAlternative }"
      >
        Trace principale
      </span>
      <v-switch
        v-if="hasAlternative"
        v-model="alternativeEnabled"
        class="mx-2"
        color="purple-lighten-2"
        density="compact"
        hide-details
        :disabled="!editionStore.editionViewReady"
      />
      <span
        v-if="hasAlternative"
        class="source-label"
        :class="{ 'source-label--alternative': isAlternative }"
      >
        Trace alternative
      </span>
    </div>

    <v-spacer />

    <!--
      Cadre ViewPort : flip-flop 16:9 / 4:3.
      Icône = ratio (monitor / monitor-small) ; couleur = taux de verrouillage
      (vert 100 %, jaune > 50 %, orange ≥ 10 %, rouge sinon).
    -->
    <v-btn
      icon
      :color="viewportColor"
      :title="viewportTitle"
      @click="onViewportFlip"
    >
      <v-icon>
        {{ editionStore.viewportAspect === '16:9' ? 'mdi-monitor' : 'mdi-monitor-small' }}
      </v-icon>
    </v-btn>

    <!-- Mode validation : verrouillage automatique des segments sans clic -->
    <v-btn
      icon
      :color="editionStore.validationMode ? 'primary' : ''"
      :title="
        editionStore.validationMode
          ? 'Mode validation actif — clic carte ou Entrée = problème, segments sans clic verrouillés'
          : 'Mode validation (verrouille les segments sans clic)'
      "
      @click="editionStore.toggleValidationMode()"
    >
      <v-icon>mdi-camera-lock</v-icon>
    </v-btn>

    <!-- Mode pauses : création et édition des arrêts caméra (orange) -->
    <v-btn
      icon
      :color="editionStore.pauseMode ? '#FF9800' : ''"
      :title="
        editionStore.pauseMode
          ? 'Mode pauses actif — Ajouter une pause, curseurs caméra et timer ; chevrons orange = pause précédente/suivante'
          : 'Mode pauses (poser des arrêts et régler leur point de vue caméra)'
      "
      @click="editionStore.togglePauseMode()"
    >
      <v-icon>mdi-panorama-outline</v-icon>
    </v-btn>

    <!-- Mode étiquettes : pose et édition des panneaux SVG (bleu) -->
    <v-btn
      icon
      :color="editionStore.labelMode ? '#2196F3' : ''"
      :title="
        editionStore.labelMode
          ? 'Mode étiquettes actif — catalogue SVG, fenêtre pré/post et zoom ; chevrons bleus = étiquette précédente/suivante'
          : 'Mode étiquettes (poser des panneaux SVG sur le parcours)'
      "
      @click="editionStore.toggleLabelMode()"
    >
      <v-icon>mdi-label</v-icon>
    </v-btn>

    <!-- Paramètres de la vue (panneau Paramètres, comme la toolbar Accueil) -->
    <v-btn
      icon="mdi-cog-outline"
      slim
      :color="appStore.isSettingsDrawerOpen ? 'primary' : ''"
      :title="appStore.isSettingsDrawerOpen ? 'Fermer les paramètres' : 'Paramètres de la vue Edition'"
      @click="emit('open-settings')"
    ></v-btn>

    <!-- Quitter l'édition (retour à l'accueil), complètement à droite -->
    <v-btn icon :to="{ name: 'accueil' }" title="Quitter l'édition — retour à l'accueil">
      <v-icon>mdi-location-exit</v-icon>
    </v-btn>
  </v-app-bar>
</template>

<script setup lang="ts">
/**
 * Barre d'outils supérieure de la vue d'édition caméra.
 *
 * Semi-transparente par-dessus la carte, elle expose :
 *   - le titre de la trace éditée et les **libellés de source** de part et
 *     d'autre du switch : « Trace principale » (vert quand elle est active) et
 *     « Trace alternative » (violet quand elle est active) ;
 *   - un **switch** central quand un GPX alternatif est publié : bascule
 *     la source éditée sans quitter la vue (la vue se recharge sur l'autre
 *     trace, avec sa géométrie et ses keyframes) ; sans alternative, seul le
 *     libellé « Trace principale » est affiché ;
 *   - le bouton **ViewPort** : **flip-flop** entre 16:9 et 4:3 — icône
 *     `mdi-monitor` (16:9) / `mdi-monitor-small` (4:3), chaque ratio exploite
 *     son propre fichier keyframes et son cadre ; **couleur** = avancement du
 *     verrouillage (vert 100 %, jaune > 50 %, orange ≥ 10 %, rouge sinon)
 *   - le bouton **Mode validation** (`mdi-camera-lock`) : pendant la lecture,
 *     un clic carte signale un problème (segment déverrouillé), les segments
 *     sans clic sont verrouillés
 *   - le bouton **Mode pauses** (`mdi-panorama-outline`, orange quand actif) :
 *     pose et édition des arrêts caméra (exclusif des modes validation et
 *     étiquettes)
 *   - le bouton **Mode étiquettes** (`mdi-label`, bleu quand actif) : catalogue
 *     SVG, pose sur le parcours et réglage de la fenêtre pré/post et du zoom
 *     (exclusif des modes validation et pauses)
 *   - le bouton **Paramètres** (`mdi-cog-outline`, comme la toolbar Accueil) :
 *     ouvre le panneau Paramètres de la vue (algorithme, gap min, zoom/pitch,
 *     viewport et couleurs y sont gérés)
 *   - le bouton **Quitter** (`mdi-location-exit`, complètement à droite de la
 *     barre) : retour à l'accueil
 */
import { computed } from 'vue'
import { useAppStore } from '../../stores/app'
import { useEditionStore } from '../../stores/edition'
import { useTracesStore } from '../../stores/traces'
import type { TraceVariant } from '../../stores/traces'

/** Ouvre le panneau Paramètres de la vue (reçu par EditionCamera). */
const emit = defineEmits<{
  (e: 'open-settings'): void
  (e: 'switch-variant', target: TraceVariant): void
}>()

const appStore = useAppStore()
const editionStore = useEditionStore()
const tracesStore = useTracesStore()

/** Trace éditée, lue depuis le store des traces. */
const editedTrace = computed(() =>
  tracesStore.traces.find(t => t.id === editionStore.selectedTraceId),
)

/** Nom de la trace éditée. */
const traceName = computed(() => editedTrace.value?.name ?? 'Édition caméra')

/** `true` quand un GPX alternatif publié existe : le switch est proposé. */
const hasAlternative = computed(() => !!editedTrace.value?.alternative?.published_at)

/** `true` quand c'est l'alternative qui est éditée. */
const isAlternative = computed(() => editionStore.selectedVariant === 'alternative')

/** Bascule de source (v-switch) : émet le changement, la vue applique le garde. */
const alternativeEnabled = computed({
  get: () => isAlternative.value,
  set: (enabled: boolean) =>
    emit('switch-variant', enabled ? 'alternative' : 'main'),
})

// --- Bouton ViewPort : ratio (icône) + avancement du verrouillage (couleur) ---

/** Ratio (0..1) de segments verrouillés sur l'ensemble des segments. */
const lockRatio = computed(() => {
  const all = editionStore.headingChanges.length
  if (all === 0) return 0
  const locked = editionStore.headingChanges.filter(h =>
    editionStore.isSegmentLocked(h.fromDistanceM),
  ).length
  return locked / all
})

/** Pourcentage de segments verrouillés (pour le tooltip). */
const lockPct = computed(() => Math.round(lockRatio.value * 100))

/**
 * Couleur de l'icône ViewPort selon l'avancement du verrouillage :
 * vert si **tous** les segments sont verrouillés, jaune si **> 50 %**, orange
 * si **≥ 10 %**, rouge sinon (validation pas encore avancée).
 *
 * **Neutre au lancement** : tant que la vue n'est pas prête
 * (`editionViewReady` false), l'icône n'affiche pas la couleur de la session
 * précédente — elle n'est colorée qu'à la révélation, avec le ratio de la
 * trace courante.
 */
const viewportColor = computed(() => {
  if (!editionStore.editionViewReady) return ''
  const r = lockRatio.value
  if (r >= 1) return '#4CAF50' // vert
  if (r > 0.5) return '#FFEB3B' // jaune
  if (r >= 0.1) return '#FF9800' // orange
  return '#F44336' // rouge
})

/**
 * Tooltip du bouton ViewPort : neutre pendant le chargement, sinon ratio actif
 * + pourcentage de segments verrouillés.
 */
const viewportTitle = computed(() => {
  if (!editionStore.editionViewReady) return 'ViewPort — chargement de la trace…'
  return `ViewPort ${editionStore.viewportAspect} · ${lockPct} % des segments verrouillés — cliquer pour basculer`
})

/**
 * Bascule (flip-flop) du ratio d'écran entre 16:9 et 4:3. Affiche le cadre et
 * charge/génère le fichier keyframes du ratio sélectionné.
 */
function onViewportFlip() {
  editionStore.setViewportAspect(editionStore.viewportAspect === '16:9' ? '4:3' : '16:9')
}
</script>

<style scoped>
/* Barre semi-transparente pour laisser deviner la carte en arrière-plan. */
.edition-toolbar {
  background-color: rgba(var(--v-theme-surface), 0.82);
  backdrop-filter: blur(4px);
}

/* Libellés de source : neutres au repos, colorés quand leur source est active. */
.source-label {
  font-size: 13px;
  letter-spacing: 0.02em;
  white-space: nowrap;
  opacity: 0.55;
  color: rgb(var(--v-theme-on-surface));
}

/* Trace principale active : vert. */
.source-label--main {
  color: #4CAF50;
  opacity: 1;
  font-weight: 600;
}

/* Trace alternative active : violet. */
.source-label--alternative {
  color: #BA68C8;
  opacity: 1;
  font-weight: 600;
}
</style>
