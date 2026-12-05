<template>
  <v-card class="mrl-action-panel" variant="elevated" elevation="8">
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

    <!-- Fenêtre unique : la liste des emprunts, support des bornes, puis les
         gestes du segment. L'emprunt sélectionné est mis en évidence ; les
         poignées n'apparaissent sur la carte que pour un segment encore
         modifiable. -->
    <v-card-text class="mrl-bounds text-body-2">
      <v-alert
        v-if="locked"
        type="info"
        variant="tonal"
        density="compact"
        class="mb-3 text-caption"
      >
        Segment identique à la trace principale — verdict et modifications
        hérités.
      </v-alert>
      <p v-if="boundsBlocked" class="text-caption text-medium-emphasis mb-2">
        {{ boundsNote }}
      </p>
      <p v-else class="text-caption text-medium-emphasis mb-2">
        Déplacez les poignées <b class="text-success">verte</b> (début) et
        <b class="text-error">rouge</b> (fin) : l'itinéraire est recalculé
        automatiquement.
      </p>

      <v-list density="compact" nav class="py-0">
        <v-list-item
          v-for="passage in passages"
          :key="passage.passage"
          :disabled="boundsBlocked"
          :class="[
            'mb-1',
            { 'mrl-bounds-item--selected': passage.passage === editingPassage },
          ]"
          rounded="lg"
          :style="passageStyle(passage)"
          @click="selectPassage(passage.passage)"
        >
          <v-list-item-title class="text-body-2">
            {{ sensLabel(passage.sens) }} ·
            {{ formatPointRange(passage.pointEntree, passage.pointSortie) }}
          </v-list-item-title>
          <v-list-item-subtitle class="text-caption">
            {{ formatKm(passage.kmEntree) }} → {{ formatKm(passage.kmSortie) }}
            <template v-if="passage.bornesAvant"> · bornes modifiées</template>
          </v-list-item-subtitle>
        </v-list-item>
      </v-list>

      <!-- Brouillon : ce que les poignées désignent à l'instant présent. -->
      <v-alert
        v-if="draft"
        class="mt-3 text-caption"
        density="compact"
        variant="tonal"
        color="primary"
      >
        {{ formatPointRange(draft.startPoint, draft.endPoint) }}
        <template v-if="draftLengthKm !== null"> · {{ formatKm(draftLengthKm) }}</template>
      </v-alert>
    </v-card-text>

    <v-card-actions class="flex-column align-stretch">
      <!-- Le titre est porté par l'enveloppe et non par le bouton : un bouton
           désactivé ne reçoit pas le survol, son info-bulle ne s'afficherait
           donc jamais — or c'est elle qui dit pourquoi l'action est refusée. -->
      <div :title="approveNote">
        <v-btn
          block
          :color="approved ? 'warning' : 'success'"
          :prepend-icon="approved ? 'mdi-undo' : 'mdi-check'"
          :disabled="!approved && approveBlocked"
          @click="approved ? undoAndStop() : approveAndStop()"
        >
          {{ approved ? 'Annuler la validation' : 'Valider' }}
        </v-btn>
      </div>

      <div :title="mergeNote">
        <v-btn
          block
          color="primary"
          prepend-icon="mdi-arrow-collapse-up"
          :disabled="mergeBlocked"
          @click="merge()"
        >
          Fusionner
        </v-btn>
      </div>

      <!-- L'annulation de la fusion se lit sous son geste. -->
      <v-btn
        v-if="undoKind === 'merge'"
        block
        color="warning"
        prepend-icon="mdi-undo"
        @click="undoAndStop()"
      >
        Annuler la fusion
      </v-btn>

      <div :title="fpNote">
        <v-btn
          block
          :color="falsePositive ? 'warning' : 'info'"
          :prepend-icon="falsePositive ? 'mdi-undo' : 'mdi-cancel'"
          :disabled="!falsePositive && fpBlocked"
          @click="toggleFpAndStop()"
        >
          {{ falsePositive ? 'Annuler le faux positif' : 'Faux positif' }}
        </v-btn>
      </div>

      <v-btn
        v-if="undoKind === 'bounds'"
        block
        color="warning"
        prepend-icon="mdi-undo"
        @click="undoAndStop()"
      >
        Annuler l'édition des bornes
      </v-btn>

      <v-btn
        block
        variant="text"
        prepend-icon="mdi-close"
        @click="emit('close')"
      >
        Fermer
      </v-btn>
    </v-card-actions>
  </v-card>
</template>

<script setup lang="ts">
/**
 * Fenêtre d'action d'un segment, sur le modèle de `AuditActionPanel` (le clic
 * sur une anomalie ouvre la fenêtre d'action de l'audit).
 *
 * Elle porte les gestes du module, dans l'ordre de fréquence : **approuver** le
 * segment dans son état courant, le **fusionner** avec le précédent, ajuster
 * les **bornes** d'un emprunt, le marquer **faux positif** — puis **annuler** le
 * geste en cours.
 *
 * Deux ordres de gestes, et deux règles : un **verdict** (approuvé, écarté)
 * porte sur le segment tel qu'il est, et les deux verdicts s'excluent ; une
 * **réorganisation** (fusion, édition des bornes) ne juge pas la justesse — un
 * segment fusionné s'approuve donc comme un autre, mais un segment approuvé
 * refuse l'édition de ses bornes, et l'écartement d'un segment fusionné reste
 * refusé. Les gestes impossibles sont grisés, leur info-bulle en donne le motif.
 * L'annulation retire d'abord le verdict, puis l'édition des bornes, puis la
 * fusion.
 *
 * La fenêtre est **unique** : la liste des emprunts, support de l'édition des
 * bornes, et les gestes du segment y cohabitent. L'emprunt sélectionné — la
 * référence par défaut — reçoit les deux poignées sur la carte et un fond plus
 * soutenu, dans sa couleur de sens (référence verte, retour rouge, aller jaune).
 * Valider et Faux positif referment l'édition des bornes pour montrer le verdict,
 * et le pied propose **Annuler** tant qu'un geste reste à défaire — y compris la
 * fusion ; **Fermer** referme la fenêtre, comme la croix de l'en-tête.
 *
 * Comme son homologue de l'audit, la fenêtre est **branchée au store** pour les
 * gestes : elle lit le segment sélectionné et agit elle-même. L'état d'édition,
 * lui, appartient à la vue, qui le partage avec la carte — la fenêtre le reçoit
 * en props et remonte les intentions.
 */
import { computed } from 'vue'
import { useMultirideStore, type MultiridePassage } from '../../stores/multiride'
import { useUiStore } from '../../stores/ui'
import type { TracePoint } from '../../stores/traces'
import {
  formatKm,
  formatPointRange,
  formatSegmentTitle,
  type MultirideBoundsDraft,
} from './multirideFormat'
import { sensColor, sensLabel, sensTint } from './multirideMapLayers'

const props = defineProps<{
  /** Numéro du segment géré, tel que publié par la liste ou la carte. */
  segment: number
  /** Emprunt en cours d'édition de ses bornes (`null` : aucune édition). */
  editingPassage: number | null
  /** Brouillon publié par la carte pendant un glissement. */
  draft: MultirideBoundsDraft | null
  /** Points de la trace : support de la mesure du brouillon. */
  tracePoints: TracePoint[]
  /** Segment hérité de la principale : verdict et bornes verrouillés. */
  locked: boolean
}>()

const emit = defineEmits<{
  close: []
  /** Changer l'emprunt édité. */
  'edit-select': [passage: number]
  /** Refermer l'édition des bornes (après un verdict). */
  'edit-stop': []
}>()

const multirideStore = useMultirideStore()
const ui = useUiStore()

/** Emprunts du segment, du plus ancien au plus récent. */
const passages = computed(() => multirideStore.segmentPassages(props.segment))

/** Emprunts de son précédent — le camp que la fusion viendrait rejoindre. */
const previousPassages = computed(() =>
  multirideStore.previousSegmentPassages(props.segment),
)

/** En-tête : la longueur et le début de la référence du segment. */
const title = computed(() =>
  formatSegmentTitle(props.segment, multirideStore.referenceOf(props.segment)),
)

/** Le segment est écarté : marqué faux positif par l'utilisateur. */
const falsePositive = computed(() => passages.value.some((p) => p.fauxPositif))

/** Le segment a été réuni à son précédent par une fusion manuelle. */
const merged = computed(() => passages.value.some((p) => p.fusionne))

/** Le segment est approuvé tel quel : un vrai passage multiple. */
const approved = computed(() => passages.value.some((p) => p.valide))

/** Au moins un emprunt du segment porte des bornes éditées. */
const boundsEdited = computed(() => passages.value.some((p) => p.bornesAvant != null))

/** Le précédent est écarté : il ne peut rien absorber. */
const previousFalsePositive = computed(() =>
  previousPassages.value.some((p) => p.fauxPositif),
)

/**
 * Approbation refusée sur un segment écarté — un segment exclu de l'export ne
 * s'approuve pas —, et sans objet sur un segment déjà approuvé.
 *
 * Un segment **fusionné** s'approuve, en revanche : la fusion réorganise la
 * détection, elle ne dit rien de sa justesse, et le segment fusionné est un
 * segment neuf, à juger comme les autres.
 */
const approveBlocked = computed(
  () => props.locked || approved.value || falsePositive.value,
)

/** Motif du refus — ou ce que le geste affirme, quand il est possible. */
const approveNote = computed(() => {
  if (props.locked) {
    return 'Segment identique à la trace principale : son verdict est hérité'
  }
  if (approved.value) {
    return "Ce segment est approuvé — « Annuler la validation » revient dessus"
  }
  if (falsePositive.value) {
    return 'Ce segment est un faux positif : un segment écarté ne peut pas être approuvé'
  }
  if (merged.value) {
    return 'Approuver le résultat de la fusion : la fusion réorganise la détection, elle ne juge pas sa justesse'
  }
  return 'Un vrai passage multiple, rien à changer : le segment est approuvé et compte comme examiné'
})

/** Fusion refusée : premier segment, ou faux positif d'un des deux camps. */
const mergeBlocked = computed(
  () =>
    props.locked ||
    props.segment < 2 ||
    previousFalsePositive.value ||
    falsePositive.value,
)

/** Motif du refus — ou ce que le geste produit, quand il est possible. */
const mergeNote = computed(() => {
  if (props.locked) {
    return 'Segment identique à la trace principale : sa structure est héritée'
  }
  if (props.segment < 2) {
    return "Le segment 1 n'a pas de précédent : il ne peut pas être fusionné."
  }
  if (previousFalsePositive.value) {
    return `Le segment ${props.segment - 1} est un faux positif : un faux positif ne peut pas être fusionné.`
  }
  if (falsePositive.value) {
    return 'Ce segment est un faux positif : un faux positif ne peut pas être fusionné.'
  }
  return `Réunir le segment ${props.segment} au précédent : les emprunts sont recousus deux à deux quand ils vont dans le même sens et qu'un kilomètre au plus les sépare`
})

/**
 * Édition refusée sur un segment approuvé ou écarté : un segment validé est figé
 * jusqu'à ce que l'approbation soit annulée, et un segment exclu de l'export n'a
 * rien à corriger.
 */
const boundsBlocked = computed(
  () => props.locked || approved.value || falsePositive.value,
)

const boundsNote = computed(() => {
  if (props.locked) {
    return 'Segment identique à la trace principale : ses bornes sont héritées'
  }
  if (approved.value) {
    return "Ce segment est approuvé : « Annuler la validation » permet de modifier ses bornes"
  }
  if (falsePositive.value) {
    return 'Ce segment est un faux positif : ses bornes ne se modifient pas'
  }
  return "Déplacer le début ou la fin d'un emprunt, en l'accrochant aux points de la trace"
})

/** Longueur du brouillon, lue sur les distances cumulées de la trace (km). */
const draftLengthKm = computed(() => {
  const draft = props.draft
  if (!draft) return null
  const from = props.tracePoints[draft.startPoint - 1]
  const to = props.tracePoints[draft.endPoint - 1]
  if (!from || !to) return null
  return Math.abs(to.distance_m - from.distance_m) / 1000
})

/** Marquage refusé sur un segment fusionné : un segment, un ajustement. */
const fpBlocked = computed(() => props.locked || merged.value)

const fpNote = computed(() => {
  if (props.locked) {
    return 'Segment identique à la trace principale : son verdict est hérité'
  }
  if (falsePositive.value) {
    return 'Rétablir ce segment dans le résultat et les kilomètres répétés'
  }
  return merged.value
    ? 'Ce segment a été fusionné : annulez la fusion pour le marquer faux positif.'
    : 'Détecté à tort : exclure ce segment du résultat et des kilomètres répétés'
})

type UndoKind = 'approval' | 'false-positive' | 'bounds' | 'merge'

/**
 * Prochain geste que l'annulation déferait, dans l'ordre du store : verdict,
 * puis bornes, puis fusion. Les verdicts s'annulent depuis leur propre bouton
 * (Valider ↔ Annuler la validation, Faux positif ↔ Annuler le faux positif) ;
 * seules les bornes et la fusion gardent un bouton dédié.
 */
const undoKind = computed<UndoKind | null>(() => {
  if (props.locked) return null
  if (approved.value) return 'approval'
  if (falsePositive.value) return 'false-positive'
  if (boundsEdited.value) return 'bounds'
  if (passages.value.some((p) => p.avantFusion != null)) return 'merge'
  return null
})

/**
 * Sélectionne un emprunt dans la liste : il reçoit les poignées sur la carte.
 * Sans effet quand le segment est approuvé ou écarté — ses bornes sont figées.
 */
function selectPassage(passage: number): void {
  if (boundsBlocked.value) return
  emit('edit-select', passage)
}

/**
 * Fond d'une ligne d'emprunt : teinte de son sens, renforcée et bordée de la
 * couleur pure quand l'emprunt est sélectionné.
 */
function passageStyle(passage: MultiridePassage): Record<string, string> {
  const selected = passage.passage === props.editingPassage
  return {
    backgroundColor: sensTint(passage.sens, selected),
    boxShadow: selected
      ? `inset 3px 0 0 ${sensColor(passage.sens)}`
      : 'none',
  }
}

/**
 * « Valider » : le segment est approuvé, puis l'édition des bornes se referme —
 * les poignées disparaissent, le verdict reste visible et annulable.
 */
async function approveAndStop(): Promise<void> {
  if (await approve()) emit('edit-stop')
}

/**
 * « Faux positif » : le segment est écarté, puis l'édition des bornes se
 * referme — les poignées disparaissent, le verdict reste visible et annulable.
 */
async function toggleFpAndStop(): Promise<void> {
  if (await toggleFp()) emit('edit-stop')
}

/** Approuve le segment — un vrai passage multiple, rien à changer. */
async function approve(): Promise<boolean> {
  try {
    await multirideStore.validateSegment(props.segment)
    return true
  } catch (error) {
    const msg = typeof error === 'string' ? error : "Échec de l'approbation."
    ui.showError(msg)
    return false
  }
}

/** Réunit le segment à son précédent — le store suit la fusion. */
async function merge(): Promise<void> {
  try {
    await multirideStore.mergeSegment(props.segment)
  } catch (error) {
    const msg = typeof error === 'string' ? error : 'Échec de la fusion.'
    ui.showError(msg)
  }
}

/** Marque ou démarque le segment en faux positif. */
async function toggleFp(): Promise<boolean> {
  try {
    await multirideStore.toggleFp(props.segment)
    return true
  } catch (error) {
    const msg = typeof error === 'string' ? error : 'Échec du marquage.'
    ui.showError(msg)
    return false
  }
}

/** Défait l'ajustement du segment : verdict, bornes, ou fusion. */
async function undo(): Promise<boolean> {
  try {
    await multirideStore.undoSegment(props.segment)
    return true
  } catch (error) {
    const msg = typeof error === 'string' ? error : "Échec de l'annulation."
    ui.showError(msg)
    return false
  }
}

/**
 * « Annuler » : le geste est défait et l'édition des bornes se referme — les
 * emprunts restaurés par une annulation de fusion ou de bornes ne doivent pas
 * garder des poignées indexées sur l'état d'avant.
 */
async function undoAndStop(): Promise<void> {
  if (await undo()) emit('edit-stop')
}
</script>

<style scoped>
.mrl-action-panel {
  position: absolute;
  top: 16px;
  left: 16px;
  width: 320px;
  z-index: 10;
}

/* La liste des emprunts peut être longue ; les gestes restent accessibles. */
.mrl-bounds {
  max-height: 45vh;
  overflow-y: auto;
}

/* L'emprunt sélectionné se lit sur sa couleur de sens, plus soutenue. */
.mrl-bounds-item--selected :deep(.v-list-item-title) {
  font-weight: 600;
}
</style>
