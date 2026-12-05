<template>
  <v-navigation-drawer permanent width="360" class="mrl-panel">
    <div class="mrl-panel-body">
      <!-- Source analysée : principale ou trace alternative publiée. -->
      <v-tabs
        v-if="alternativePublished"
        :model-value="variant"
        density="compact"
        color="info"
        class="mrl-panel__source-tabs"
        show-arrows="false"
        @update:model-value="onSourceChange"
      >
        <v-tab value="main" prepend-icon="mdi-map-marker-path">
          Principale
        </v-tab>
        <v-tab value="alternative" prepend-icon="mdi-source-branch">
          Alternative
        </v-tab>
      </v-tabs>
      <v-divider v-if="alternativePublished" />

      <div class="mrl-panel-list">
        <v-list v-if="segmentNumbers.length > 0" nav class="py-0">
          <v-list-item
            v-for="segment in segmentNumbers"
            :key="segment"
            :active="segment === selectedSegment"
            class="mrl-segment"
            :class="{ 'mrl-segment--selected': segment === selectedSegment }"
            @click="emit('select', segment)"
          >
            <!-- En-tête de la carte : numéro, icône de passage multiple, puis
                 l'indicateur de verdict et l'icône de fusion à droite. Les
                 gestes (approuver, écarter) vivent dans la fenêtre d'action. -->
            <div class="mrl-segment__header">
              <span class="mrl-segment__index">{{ segment }}</span>
              <v-icon
                icon="mdi-repeat"
                size="16"
                class="mrl-segment__icon"
                title="Passage multiple"
              />
              <v-spacer />
              <v-icon
                v-if="isTreated(segment)"
                icon="mdi-check-circle"
                size="20"
                color="success"
                class="mrl-segment__check"
                :title="treatedTitle(segment)"
              />
              <v-icon
                v-if="isMerged(segment)"
                icon="mdi-arrow-collapse-up"
                size="16"
                color="#7E57C2"
                title="Segment fusionné"
              />
              <v-icon
                v-if="isShared(segment)"
                icon="mdi-lock"
                size="16"
                title="Segment identique à la trace principale — verdict et modifications hérités"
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
                 allers. Le libellé de sens et les mesures tiennent sur une même
                 ligne — couleur vive pour le sens, typographie d'audit pour les
                 valeurs. -->
            <div class="mrl-segment__lines">
              <div
                v-for="passage in orderedPassages(segment)"
                :key="passage.passage"
                class="mrl-segment__line"
              >
                <span
                  class="mrl-segment__line-sens"
                  :style="{ color: sensLabelColor(passage.sens) }"
                >
                  {{ passageLabel(passage) }}
                </span>
                <span class="mrl-segment__range-item">
                  <span class="mrl-segment__range-label">Déb.&nbsp;:</span>
                  <span class="mrl-segment__range-value">
                    {{ formatKm(passage.kmEntree) }}
                  </span>
                </span>
                <span class="mrl-segment__range-item mrl-segment__range-item--end">
                  <span class="mrl-segment__range-label">Long.&nbsp;:</span>
                  <span class="mrl-segment__range-value">
                    {{ formatKm(passage.longueurKm) }}
                  </span>
                </span>
              </div>
            </div>

            <div v-if="isShared(segment)" class="mrl-segment__inherited">
              Verdict et modifications hérités de la trace principale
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
 * (numéro, icône de passage multiple, indicateur vert de verdict, icône de
 * fusion), **profil altimétrique lissé** et emprunts (référence, retours,
 * allers) —, fermé par la synthèse.
 *
 * Chaque emprunt affiche son libellé de sens en couleur vive (vert référence,
 * rouge retour, jaune aller), puis ses mesures en blanc à la typographie des
 * cartes d'audit — libellé discret, valeur plus grande. Les bornes de points ne
 * servent pas la décision et restent dans le fichier, contrat de sortie du
 * module.
 *
 * La carte ne porte plus d'action : le verdict — approuver ou écarter — et le
 * faux positif se posent dans la fenêtre d'action, ouverte par le clic. Seul un
 * indicateur vert signale un segment examiné, qu'il soit approuvé ou écarté ; la
 * fusion se lit sur une icône dédiée. La sélection remonte au parent, qui la
 * publie dans le store : la carte s'y synchronise et cadre l'étendue du segment.
 */
import type { MultirideParams, MultiridePassage } from '../../stores/multiride'
import type { TraceVariant } from '../../stores/traces'
import type { ProfilePoint, ProfileRange } from '../../utils/altitudeProfile'
import ProfileSparkline from '../ProfileSparkline.vue'
import MultirideSynthesis from './MultirideSynthesis.vue'
import { sensColor, sensLabel, sensLabelColor } from './multirideMapLayers'
import { formatKm } from './multirideFormat'

const props = defineProps<{
  /** Source analysée (principale ou alternative). */
  variant: TraceVariant
  /** Une trace alternative publiée existe : l'onglet source est proposé. */
  alternativePublished: boolean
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
  /** Clés des segments hérités de la trace principale (verdicts verrouillés). */
  sharedSegmentKeys: string[]
}>()

const emit = defineEmits<{
  select: [segment: number]
  'update:variant': [variant: TraceVariant]
}>()

/** Relaie le choix de source : la vue pilote le rechargement. */
function onSourceChange(value: unknown): void {
  const next: TraceVariant = value === 'alternative' ? 'alternative' : 'main'
  if (next === props.variant) return
  emit('update:variant', next)
}

/** Le segment est identique à un segment de la trace principale. */
function isShared(segment: number): boolean {
  const key = props.passages.find(
    (passage) => passage.segment === segment && passage.segmentKey,
  )?.segmentKey
  return (
    typeof key === 'string' &&
    key !== '' &&
    props.sharedSegmentKeys.includes(key)
  )
}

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

/** `true` si le segment a reçu un verdict — approuvé ou écarté. */
function isTreated(segment: number): boolean {
  return isValidated(segment) || isFalsePositive(segment)
}

/** Infobulle du check : le verdict porté par le segment. */
function treatedTitle(segment: number): string {
  return isFalsePositive(segment)
    ? 'Segment écarté (faux positif)'
    : 'Segment approuvé'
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

/* Onglets de source : fixés en tête, au-dessus de la liste défilante. */
.mrl-panel__source-tabs {
  flex: 0 0 auto;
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

/* En-tête de carte : numéro, icône, indicateur de verdict et fusion. */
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

/* Emprunts : le libellé de sens et les mesures sur une même ligne — couleur
   vive pour le sens, typographie des cartes d'audit pour les valeurs. */
.mrl-segment__lines {
  margin-top: 6px;
  display: flex;
  flex-direction: column;
  gap: 4px;
}

/* Segment hérité : verdict et modifications viennent de la principale. */
.mrl-segment__inherited {
  margin-top: 6px;
  font-size: 0.68rem;
  font-style: italic;
  color: rgba(var(--v-theme-on-surface), 0.6);
}

.mrl-segment__line {
  display: flex;
  align-items: baseline;
  gap: 10px;
  line-height: 1.5;
}

.mrl-segment__line-sens {
  min-width: 74px;
  font-size: 0.78rem;
  font-weight: 600;
  line-height: 1.4;
}

.mrl-segment__range-item {
  display: inline-flex;
  align-items: baseline;
  gap: 4px;
  white-space: nowrap;
}

.mrl-segment__range-item--end {
  margin-left: auto;
}

.mrl-segment__range-label {
  font-size: 0.68rem;
  font-weight: 600;
  letter-spacing: 0.06em;
  text-transform: uppercase;
  color: rgba(var(--v-theme-on-surface), 0.6);
}

.mrl-segment__range-value {
  font-size: 0.95rem;
  font-weight: 600;
  color: rgb(var(--v-theme-on-surface));
}
</style>
