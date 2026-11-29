<template>
  <v-navigation-drawer permanent width="360" class="mrl-panel">
    <div class="mrl-panel-body">
      <div class="mrl-panel-list">
        <v-list v-if="segmentNumbers.length > 0" nav class="py-0">
          <v-list-item
            v-for="segment in segmentNumbers"
            :key="segment"
            :active="segment === selectedSegment"
            class="mrl-segment"
            :class="{
              'mrl-segment--fp': isFalsePositive(segment),
              'mrl-segment--selected': segment === selectedSegment,
            }"
            @click="emit('select', segment)"
          >
            <!-- En-tête de la carte : numéro, icône de passage multiple, puis
                 les actions — approuver et écarter — à droite. -->
            <div class="mrl-segment__header">
              <span class="mrl-segment__index">{{ segment }}</span>
              <v-icon
                icon="mdi-repeat"
                size="16"
                class="mrl-segment__icon"
                title="Passage multiple"
              />
              <v-chip
                v-if="isMerged(segment)"
                size="x-small"
                variant="tonal"
                color="info"
              >
                fusionné
              </v-chip>
              <v-spacer />
              <v-btn
                :icon="
                  isValidated(segment)
                    ? 'mdi-check-circle'
                    : 'mdi-check-circle-outline'
                "
                size="x-small"
                variant="text"
                :color="isValidated(segment) ? 'success' : undefined"
                :disabled="isValidated(segment) || isFalsePositive(segment)"
                :title="
                  isValidated(segment)
                    ? 'Segment approuvé'
                    : 'Approuver ce segment'
                "
                @click.stop="emit('validate', segment)"
              />
              <v-btn
                :icon="
                  isFalsePositive(segment)
                    ? 'mdi-delete'
                    : 'mdi-delete-outline'
                "
                size="x-small"
                variant="text"
                :color="isFalsePositive(segment) ? 'warning' : 'error'"
                :disabled="isMerged(segment)"
                :title="
                  isFalsePositive(segment)
                    ? 'Rétablir le segment'
                    : 'Écarter le segment (faux positif)'
                "
                @click.stop="emit('fp', segment)"
              />
            </div>

            <!-- Profil altimétrique lissé de la trace, avec une bande par
                 emprunt dans la couleur de son sens. -->
            <ProfileSparkline
              class="mrl-profile"
              :profile="altitudeProfile"
              :ranges="profileRanges(segment)"
              :total-distance-m="altitudeDistanceM"
            />

            <!-- Emprunts du segment : la référence, puis les retours, puis les
                 allers, chacun dans la couleur de son sens. -->
            <div class="mrl-segment__lines">
              <div
                v-for="passage in orderedPassages(segment)"
                :key="passage.passage"
                class="mrl-segment__line"
                :style="{ color: sensColor(passage.sens) }"
              >
                <span class="mrl-segment__line-sens">
                  {{ passageLabel(passage) }}
                </span>
                <span>Début : {{ formatKm(passage.kmEntree) }}</span>
                <span>Longueur : {{ formatKm(passage.longueurKm) }}</span>
              </div>
            </div>
          </v-list-item>
        </v-list>

        <v-empty-state
          v-else
          icon="mdi-check-circle"
          title="Aucun passage multiple"
          text="La trace ne repasse sur aucun troncçon."
        />
      </div>

      <v-divider />

      <!-- La synthèse ferme le panneau, sous la liste : une lecture de
           contexte, repliée tant qu'on ne la demande pas. -->
      <MultirideSynthesis
        :passages="passages"
        :repeated-km="repeatedKm"
        :analysis-duration-ms="analysisDurationMs"
        :params="params"
      />
    </div>
  </v-navigation-drawer>
</template>

<script setup lang="ts">
/**
 * Panneau latéral des passages multiples : une carte par segment — en-tête
 * (numéro, icône de passage multiple, actions approuver/écarter), **profil
 * altimétrique lissé** et emprunts (référence, retours, allers) —, fermé par la
 * synthèse.
 *
 * Chaque emprunt est lu sur sa ligne : début et longueur, dans la couleur de son
 * sens (vert référence, rouge retour, jaune aller). Les bornes de points ne
 * servent pas la décision et restent dans le fichier, contrat de sortie du
 * module.
 *
 * Les actions de carte sont les deux verdicts du module : **approuver** (check)
 * et **écarter** (poubelle, faux positif). La fusion, l'édition des bornes et
 * l'annulation restent dans la fenêtre d'action, ouverte par le clic. La
 * sélection remonte au parent, qui la publie dans le store : la carte s'y
 * synchronise et cadre l'étendue du segment.
 */
import type { MultirideParams, MultiridePassage } from '../../stores/multiride'
import type { ProfilePoint, ProfileRange } from '../../utils/altitudeProfile'
import ProfileSparkline from '../ProfileSparkline.vue'
import MultirideSynthesis from './MultirideSynthesis.vue'
import { sensColor, sensLabel } from './multirideMapLayers'
import { formatKm } from './multirideFormat'

const props = defineProps<{
  /** Emprunts détectés, tous segments confondus, triés. */
  passages: MultiridePassage[]
  /** Numéros des segments détectés, dans l'ordre. */
  segmentNumbers: number[]
  /** Segment mis en avant (`null` : aucun). */
  selectedSegment: number | null
  /** Profil altimétrique **lissé** de la trace (distance cumulée + altitude). */
  altitudeProfile: ProfilePoint[]
  /** Longueur de référence du profil (m). */
  altitudeDistanceM: number
  /** Longueur cumulée des portions répétées, faux positifs exclus (km). */
  repeatedKm: number
  /** Durée de la dernière détection jouée (ms). */
  analysisDurationMs: number
  /** Paramètres ayant produit la détection. */
  params: MultirideParams | null
}>()

const emit = defineEmits<{
  select: [segment: number]
  /** Verdict « approuvé » demandé depuis la carte. */
  validate: [segment: number]
  /** Verdict « écarté » (faux positif) basculé depuis la carte. */
  fp: [segment: number]
}>()

/** Emprunts d'un segment, triés par numéro d'emprunt. */
function segmentPassages(segment: number): MultiridePassage[] {
  return props.passages
    .filter((p) => p.segment === segment)
    .sort((a, b) => a.passage - b.passage)
}

/**
 * Emprunts d'un segment dans l'ordre de lecture : la référence, puis les
 * retours, puis les allers, chacun par numéro d'emprunt.
 */
function orderedPassages(segment: number): MultiridePassage[] {
  const rank: Record<string, number> = { reference: 0, retour: 1, aller: 2 }
  return segmentPassages(segment).sort((a, b) => {
    const diff = (rank[a.sens] ?? 9) - (rank[b.sens] ?? 9)
    return diff !== 0 ? diff : a.passage - b.passage
  })
}

/** Libellé d'un emprunt : « Référence », « Retour 2 », « Aller 1 ». */
function passageLabel(passage: MultiridePassage): string {
  return passage.sens === 'reference'
    ? 'Référence'
    : `${sensLabel(passage.sens)} ${passage.passage}`
}

/** `true` si le segment a été écarté par l'utilisateur. */
function isFalsePositive(segment: number): boolean {
  return segmentPassages(segment).some((p) => p.fauxPositif)
}

/** `true` si le segment a été réuni à son précédent par une fusion. */
function isMerged(segment: number): boolean {
  return segmentPassages(segment).some((p) => p.fusionne)
}

/** `true` si le segment a été approuvé tel quel. */
function isValidated(segment: number): boolean {
  return segmentPassages(segment).some((p) => p.valide)
}

/** Plages d'un segment sur le profil : une bande par emprunt, sa couleur. */
function profileRanges(segment: number): ProfileRange[] {
  return segmentPassages(segment).map(passage => ({
    startM: passage.kmEntree * 1000,
    endM: passage.kmSortie * 1000,
    color: sensColor(passage.sens),
  }))
}
</script>

<style scoped>
.mrl-panel-body {
  display: flex;
  flex-direction: column;
  height: 100%;
  min-height: 0;
}

.mrl-panel-list {
  flex: 1;
  overflow-y: auto;
  min-height: 0;
}

.mrl-segment {
  align-items: flex-start;
  cursor: pointer;
  border: 1px solid rgba(var(--v-theme-on-surface), 0.45);
  border-radius: 8px;
  margin: 4px 8px;
  padding: 8px 10px;
}

.mrl-segment:hover {
  border-color: rgba(156, 39, 176, 0.55);
}

/* Sélection : violet de l'édition, comme le segment sur la trace. */
.mrl-segment--selected {
  border-color: #9c27b0;
  background: rgba(156, 39, 176, 0.08);
}

.mrl-segment--fp {
  opacity: 0.55;
}

/* En-tête de carte : numéro, icône, badges et actions. */
.mrl-segment__header {
  display: flex;
  align-items: center;
  gap: 6px;
  width: 100%;
}

.mrl-segment__index {
  font-size: 0.8rem;
  font-weight: 600;
}

.mrl-segment__icon {
  opacity: 0.85;
}

/* Profil altimétrique du segment, sur toute la largeur de la carte. */
.mrl-profile {
  margin-top: 6px;
}

/* Emprunts : une ligne par emprunt, dans la couleur de son sens. */
.mrl-segment__lines {
  margin-top: 6px;
  display: flex;
  flex-direction: column;
  gap: 2px;
}

.mrl-segment__line {
  display: flex;
  gap: 10px;
  font-size: 11px;
  line-height: 1.6;
}

.mrl-segment__line-sens {
  min-width: 64px;
  font-weight: 500;
}
</style>
