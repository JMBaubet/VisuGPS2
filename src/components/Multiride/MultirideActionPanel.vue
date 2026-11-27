<template>
  <v-card class="mrl-action-panel" variant="elevated" elevation="8">
    <v-card-title class="d-flex justify-space-between align-center text-body-2">
      <span>{{ heading }}</span>
      <v-btn
        icon="mdi-close"
        size="small"
        variant="text"
        title="Fermer"
        @click="emit('close')"
      />
    </v-card-title>

    <!-- Édition des bornes : la fenêtre devient le sélecteur d'emprunt et le
         tableau de bord du brouillon. Les gestes du segment sont suspendus le
         temps de l'édition — on ne juge pas un segment qu'on est en train de
         corriger. -->
    <template v-if="editingPassage !== null">
      <v-card-text class="mrl-bounds text-body-2">
        <p class="text-caption text-medium-emphasis mb-2">
          Choisissez l'emprunt à ajuster, puis glissez ses deux poignées sur la carte.
        </p>

        <v-list density="compact" nav class="py-0">
          <v-list-item
            v-for="passage in passages"
            :key="passage.passage"
            :active="passage.passage === editingPassage"
            @click="emit('edit-select', passage.passage)"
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
        <p v-else class="text-caption text-medium-emphasis mt-3 mb-0">
          Poignée verte : début ; poignée rouge : fin. Les bornes s'accrochent aux points de la
          trace.
        </p>
      </v-card-text>

      <v-card-actions>
        <v-btn
          block
          color="primary"
          variant="tonal"
          prepend-icon="mdi-check"
          @click="emit('edit-stop')"
        >
          Terminer
        </v-btn>
      </v-card-actions>
    </template>

    <v-card-actions v-else class="flex-column align-stretch">
      <!-- Le titre est porté par l'enveloppe et non par le bouton : un bouton
           désactivé ne reçoit pas le survol, son info-bulle ne s'afficherait
           donc jamais — or c'est elle qui dit pourquoi l'action est refusée. -->
      <div :title="approveNote">
        <v-btn
          block
          color="success"
          prepend-icon="mdi-check"
          :disabled="approveBlocked"
          @click="approve()"
        >
          {{ approved ? 'Segment approuvé' : 'Valider le segment' }}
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
          {{ mergeLabel }}
        </v-btn>
      </div>

      <div :title="boundsNote">
        <v-btn
          block
          color="primary"
          variant="tonal"
          prepend-icon="mdi-vector-point-edit"
          :disabled="boundsBlocked"
          @click="startBounds()"
        >
          Modifier les bornes
        </v-btn>
      </div>

      <div :title="fpNote">
        <v-btn
          block
          color="info"
          :prepend-icon="falsePositive ? 'mdi-close-circle-outline' : 'mdi-cancel'"
          :disabled="fpBlocked"
          @click="toggleFp()"
        >
          {{ falsePositive ? 'Retirer le faux positif' : 'Faux positif' }}
        </v-btn>
      </div>

      <!-- L'annulation n'est offerte que si elle est possible : un segment
           fusionné par une version antérieure n'a pas d'enregistrement, et la
           commande le refuserait. -->
      <v-btn
        v-if="undoable"
        block
        color="warning"
        prepend-icon="mdi-undo"
        @click="undo()"
      >
        {{ undoLabel }}
      </v-btn>
    </v-card-actions>
  </v-card>
</template>

<script setup lang="ts">
/**
 * Fenêtre d'action d'un segment (mêmes vues et mêmes gestes que la vue Audit,
 * où le clic sur une anomalie ouvre `AuditActionPanel`).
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
 * La fenêtre a **deux vues**. La principale porte les gestes. « Modifier les
 * bornes » la bascule sur le **sélecteur d'emprunt** : un segment peut être
 * parcouru plusieurs fois, et c'est l'emprunt choisi — la référence par défaut —
 * qui reçoit les deux poignées sur la carte. La vue affiche les bornes de chaque
 * emprunt et, pendant un glissement, le brouillon publié par la carte ; le bouton
 * « Terminer » referme l'édition.
 *
 * Comme son homologue de l'audit, la fenêtre est **branchée au store** pour les
 * gestes : elle lit le segment sélectionné et agit elle-même. L'état d'édition,
 * lui, appartient à la vue, qui le partage avec la carte — la fenêtre le reçoit
 * en props et remonte les intentions.
 */
import { computed } from 'vue'
import { useMultirideStore } from '../../stores/multiride'
import { useUiStore } from '../../stores/ui'
import type { TracePoint } from '../../stores/traces'
import {
  formatKm,
  formatPointRange,
  formatSegmentTitle,
  type MultirideBoundsDraft,
} from './multirideFormat'
import { sensLabel } from './multirideMapLayers'

const props = defineProps<{
  /** Numéro du segment géré, tel que publié par la liste ou la carte. */
  segment: number
  /** Emprunt en cours d'édition de ses bornes (`null` : aucune édition). */
  editingPassage: number | null
  /** Brouillon publié par la carte pendant un glissement. */
  draft: MultirideBoundsDraft | null
  /** Points de la trace : support de la mesure du brouillon. */
  tracePoints: TracePoint[]
}>()

const emit = defineEmits<{
  close: []
  /** Ouvrir l'édition des bornes sur l'emprunt donné. */
  'edit-start': [passage: number]
  /** Changer l'emprunt édité. */
  'edit-select': [passage: number]
  /** Refermer l'édition. */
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

/** En-tête de la vue courante. */
const heading = computed(() =>
  props.editingPassage !== null ? `Bornes du segment ${props.segment}` : title.value,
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

/** Emprunt qui définit le segment : sa référence, sinon le premier. */
const referencePassage = computed(
  () => passages.value.find((p) => p.sens === 'reference') ?? passages.value[0] ?? null,
)

/**
 * Approbation refusée sur un segment écarté — un segment exclu de l'export ne
 * s'approuve pas —, et sans objet sur un segment déjà approuvé.
 *
 * Un segment **fusionné** s'approuve, en revanche : la fusion réorganise la
 * détection, elle ne dit rien de sa justesse, et le segment fusionné est un
 * segment neuf, à juger comme les autres.
 */
const approveBlocked = computed(() => approved.value || falsePositive.value)

/** Motif du refus — ou ce que le geste affirme, quand il est possible. */
const approveNote = computed(() => {
  if (approved.value) {
    return "Ce segment est déjà approuvé — « Annuler l'approbation » revient dessus"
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
  () => props.segment < 2 || previousFalsePositive.value || falsePositive.value,
)

/** Motif du refus — ou ce que le geste produit, quand il est possible. */
const mergeNote = computed(() => {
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

/** Libellé du bouton de fusion, juste même quand il n'y a pas de précédent. */
const mergeLabel = computed(() =>
  props.segment > 1
    ? `Fusionner avec S${props.segment - 1}`
    : 'Fusionner avec le précédent',
)

/**
 * Édition refusée sur un segment approuvé ou écarté : un segment validé est figé
 * jusqu'à ce que l'approbation soit annulée, et un segment exclu de l'export n'a
 * rien à corriger.
 */
const boundsBlocked = computed(() => approved.value || falsePositive.value)

const boundsNote = computed(() => {
  if (approved.value) {
    return "Ce segment est approuvé : « Annuler l'approbation » permet de modifier ses bornes"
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
const fpBlocked = computed(() => merged.value)

const fpNote = computed(() =>
  merged.value
    ? 'Ce segment a été fusionné : annulez la fusion pour le marquer faux positif.'
    : 'Détecté à tort : exclure ce segment du résultat et des kilomètres répétés',
)

/**
 * Un état reste à défaire : une approbation, le marqueur d'un segment écarté,
 * des bornes éditées, ou l'enregistrement des emprunts d'avant une fusion.
 */
const undoable = computed(
  () =>
    approved.value ||
    falsePositive.value ||
    boundsEdited.value ||
    passages.value.some((p) => p.avantFusion != null),
)

const undoLabel = computed(() => {
  if (approved.value) return "Annuler l'approbation"
  if (falsePositive.value) return 'Retirer le faux positif'
  return boundsEdited.value ? "Annuler l'édition des bornes" : 'Annuler la fusion'
})

/** Ouvre l'édition des bornes sur la référence du segment. */
function startBounds(): void {
  const reference = referencePassage.value
  if (!reference) return
  emit('edit-start', reference.passage)
}

/** Approuve le segment — un vrai passage multiple, rien à changer. */
async function approve(): Promise<void> {
  try {
    await multirideStore.validateSegment(props.segment)
  } catch (error) {
    const msg = typeof error === 'string' ? error : "Échec de l'approbation."
    ui.showError(msg)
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
async function toggleFp(): Promise<void> {
  try {
    await multirideStore.toggleFp(props.segment)
  } catch (error) {
    const msg = typeof error === 'string' ? error : 'Échec du marquage.'
    ui.showError(msg)
  }
}

/** Défait l'ajustement du segment : verdict, bornes, ou fusion. */
async function undo(): Promise<void> {
  try {
    await multirideStore.undoSegment(props.segment)
  } catch (error) {
    const msg = typeof error === 'string' ? error : "Échec de l'annulation."
    ui.showError(msg)
  }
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
</style>
