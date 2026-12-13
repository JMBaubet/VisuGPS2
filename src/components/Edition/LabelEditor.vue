<template>
  <div v-if="editionStore.hasKeyframes" class="label-editor">
    <div class="dock">
    <div class="selector-panel">
      <!-- Sélecteur : catalogue fusionné (dossiers + étiquettes), panneau étroit -->
      <section class="catalog">
        <header class="catalog-header">
          <v-btn
            icon
            size="x-small"
            variant="text"
            :disabled="!currentFolder"
            title="Dossier parent"
            @click="currentFolder = parentOf(currentFolder)"
          >
            <v-icon>mdi-arrow-up</v-icon>
          </v-btn>
          <nav class="crumbs">
            <button type="button" class="crumb" @click="currentFolder = ''">
              Étiquettes
            </button>
            <template v-for="crumb in crumbs" :key="crumb.path">
              <span class="crumb-sep">/</span>
              <button type="button" class="crumb" @click="currentFolder = crumb.path">
                {{ crumb.label }}
              </button>
            </template>
          </nav>
          <v-btn
            icon
            size="x-small"
            variant="text"
            title="Recharger le catalogue"
            @click="labelsStore.loadCatalog(true)"
          >
            <v-icon>mdi-refresh</v-icon>
          </v-btn>
        </header>

        <div v-if="childFolders.length" class="folder-row">
          <v-btn
            v-for="folder in childFolders"
            :key="folder.path"
            size="x-small"
            variant="text"
            prepend-icon="mdi-folder"
            @click="currentFolder = folder.path"
          >
            {{ folder.name }}
          </v-btn>
        </div>

        <div class="entry-list">
          <button
            v-for="entry in entries"
            :key="entryKey(entry)"
            type="button"
            class="entry"
            :class="{ 'entry-selected': selectedEntryKey === entryKey(entry) }"
            :title="editedLabel ? `${entry.base} — double-clic pour appliquer` : entry.base"
            @click="selectedEntryKey = entryKey(entry)"
            @dblclick.stop="applyEntryToDraft(entry)"
          >
            <span class="entry-svg" v-html="entry.svg" />
          </button>
          <p v-if="!catalogLoaded" class="empty">Chargement du catalogue…</p>
          <p v-else-if="entries.length === 0" class="empty">
            Aucune étiquette dans ce dossier.
          </p>
        </div>
      </section>
    </div>

    <div class="settings-panel">
      <!-- Aperçu -->
      <section class="middle">
        <div
          ref="previewEl"
          class="preview"
          :style="{ height: previewHeight + 'px' }"
          v-html="previewSvg"
        />
        <p v-if="orientationMissing" class="warn">
          Variante {{ previewOrientation }} indisponible — Centre utilisée.
        </p>
      </section>

      <!-- Réglages et actions -->
      <section class="controls">
        <div class="control-row">
          <span class="control-label">Orientation</span>
          <v-btn-toggle
            v-model="orientationValue"
            mandatory
            divided
            density="compact"
            variant="outlined"
            color="#2196F3"
            :disabled="isAutoEditing"
          >
            <v-btn value="left" size="x-small">Gauche</v-btn>
            <v-btn value="center" size="x-small">Centre</v-btn>
            <v-btn value="right" size="x-small">Droite</v-btn>
          </v-btn-toggle>
        </div>

        <div class="control-row">
          <span
            class="control-label zoom-label clickable"
            :title="`Clic pour remettre ${editionStore.labelDefaultZoomPct} %`"
            @click="resetZoom"
          >
            Zoom {{ zoomValue }} %
          </span>
          <v-slider
            v-model="zoomValue"
            class="zoom-slider"
            :min="LABEL_ZOOM_MIN_PCT"
            :max="LABEL_ZOOM_MAX_PCT"
            :step="LABEL_ZOOM_STEP_PCT"
            color="#2196F3"
            density="compact"
            hide-details
            :disabled="isAutoEditing"
          />
        </div>

        <!-- Mini-timeline pré/post : deux curseurs autour de l'ancre. -->
        <div class="prepost" :class="{ 'prepost-disabled': isAutoEditing }">
          <span
            class="pp-value clickable"
            :title="`Clic pour remettre ${editionStore.labelDefaultPreM} m`"
            @click="resetPre"
          >
            Pré {{ preValue }} m
          </span>
          <div ref="ppTrack" class="pp-track" @pointerdown="onTrackDown">
            <div
              class="pp-band"
              :style="{ left: bandLeft + '%', width: bandWidth + '%' }"
            />
            <div class="pp-anchor" />
            <div
              class="pp-thumb pp-thumb-pre"
              :style="{ left: prePct + '%' }"
              title="Pré-visualisation (m)"
              @pointerdown.stop="startPpDrag('pre', $event)"
            />
            <div
              class="pp-thumb pp-thumb-post"
              :style="{ left: postPct + '%' }"
              title="Post-visualisation (m)"
              @pointerdown.stop="startPpDrag('post', $event)"
            />
          </div>
          <span
            class="pp-value clickable"
            :title="`Clic pour remettre ${editionStore.labelDefaultPostM} m`"
            @click="resetPost"
          >
            Post {{ postValue }} m
          </span>
        </div>

        <!-- Étiquettes automatiques : Départ / Distance / Arrivée -->
        <div class="auto-toggles">
          <v-checkbox
            v-for="auto in AUTO_KINDS"
            :key="auto.kind"
            :model-value="autoChecked(auto.kind)"
            :disabled="!autoAvailable(auto.kind)"
            :label="auto.label"
            :title="autoTitle(auto.kind)"
            color="#2196F3"
            density="compact"
            hide-details
            class="auto-checkbox"
            @update:model-value="toggleAuto(auto.kind, $event === true)"
          />
        </div>
        <p v-if="isAutoEditing" class="auto-note">
          Étiquette automatique — réglée dans Edition › Étiquettes.
        </p>

        <div class="actions">
          <DistanceHud />
          <div v-if="editedLabel && dirty" class="action-buttons">
            <v-btn
              size="small"
              color="primary"
              variant="flat"
              prepend-icon="mdi-undo"
              title="Annuler les modifications"
              @click="cancelDraft"
            >
              Annuler
            </v-btn>
            <v-btn
              size="small"
              color="#2196F3"
              variant="flat"
              prepend-icon="mdi-content-save"
              title="Enregistrer les modifications de l'étiquette"
              @click="validateDraft"
            >
              Valider
            </v-btn>
          </div>
          <v-btn
            v-else-if="editedLabel"
            size="small"
            color="error"
            variant="flat"
            prepend-icon="mdi-delete"
            title="Supprimer l'étiquette"
            @click="removeEdited"
          >
            Supprimer l'étiquette
          </v-btn>
          <v-btn
            v-else
            size="small"
            color="#2196F3"
            variant="flat"
            prepend-icon="mdi-plus"
            :disabled="!selectedEntry"
            title="Ajouter une étiquette à la position du curseur"
            @click="addAtCursor"
          >
            Ajouter une étiquette
          </v-btn>
        </div>
      </section>
    </div>
    </div>
  </div>
</template>

<script setup lang="ts">
/**
 * Widget dédié au **mode étiquettes** (barre basse, comme l'éditeur de pause).
 *
 * Deux panneaux empilés en colonne, ancrés en bas à droite, pour limiter la
 * surface d'affichage :
 *   1. **sélecteur** (au-dessus, étroit) : navigation dans les sous-dossiers du
 *      catalogue fusionné (bundle + dossier utilisateur), liste défilante
 *      verticalement des `*__center.svg` affichés à **100 %** (sans nom de
 *      fichier). Un **double-clic** sur une entrée applique son SVG à
 *      l'étiquette en cours d'édition (brouillon) ;
 *   2. **réglages** (en dessous, largeur minimale contenant toutes les
 *      informations) : aperçu, orientation (Gauche / Centre / Droite), zoom
 *      (50–250 %, pas de 10 %), mini-timeline pré/post (0–5000 m, pas de
 *      100 m) et boutons Valider / Annuler / Supprimer / Ajouter au curseur.
 *
 * Les réglages d'une étiquette existante sont **staged dans un brouillon
 * local** : la carte et le store ne changent qu'à « Valider » ; « Annuler »
 * restaure l'état enregistré. Une étiquette fraîchement ajoutée est retirée par
 * « Annuler ». Copier les valeurs dans le brouillon évite qu'une sauvegarde
 * automatique en attente n'écrive des réglages non validés.
 *
 * **L'étiquette éditée est celle dont l'ancre est sous le curseur
 * d'avancement** : dès que le curseur s'en écarte, l'édition se ferme et le
 * bouton « Ajouter une étiquette » redevient disponible pour poser une autre
 * étiquette.
 *
 * **Étiquettes automatiques** : trois cases à cocher (Départ, Distance,
 * Arrivée) créent les étiquettes issues du paramétrage
 * `Edition.Etiquettes.{Depart,Distance,Arrivee}` ; leur état reflète la
 * présence des étiquettes. Toute modification des paramètres régénère les
 * types présents. Ces étiquettes sont **en lecture seule** dans le widget.
 */
import { computed, ref, watch, onMounted, onUnmounted, nextTick } from 'vue'
import {
  LABEL_PREPOST_MAX_M,
  LABEL_ZOOM_MAX_PCT,
  LABEL_ZOOM_MIN_PCT,
  LABEL_ZOOM_STEP_PCT,
  clampPrePost,
  clampZoomPct,
  type LabelAutoKind,
  type LabelCatalogEntry,
  type LabelOrientation,
  type TraceLabel,
} from '../../algorithms/labels'
import { buildAutoLabelSpecs, type AutoLabelSettings } from '../../algorithms/autoLabels'
import { parseLabelGeometry } from '../../algorithms/labelGeometry'
import { useEditionStore } from '../../stores/edition'
import { useLabelsStore } from '../../stores/labels'
import DistanceHud from './DistanceHud.vue'

const editionStore = useEditionStore()
const labelsStore = useLabelsStore()

/** Dossier affiché dans le catalogue (`''` = racine). */
const currentFolder = ref('')

/** Clé `folder|base` de l'entrée du catalogue sélectionnée. */
const selectedEntryKey = ref<string | null>(null)

/** Étiquette fraîchement ajoutée (son « Annuler » la supprime). */
let justAddedId: string | null = null

/** Brouillon des réglages de l'étiquette éditée (non persisté avant Valider). */
interface LabelDraft {
  id: string
  folder: string
  base: string
  orientation: LabelOrientation
  pre_m: number
  post_m: number
  zoom_pct: number
  isNew: boolean
}

const draft = ref<LabelDraft | null>(null)

/** Valeurs par défaut de la prochaine étiquette ajoutée (sans étiquette ciblée). */
const pendingOrientation = ref<LabelOrientation>('center')
const pendingPre = ref(1000)
const pendingPost = ref(1000)
const pendingZoom = ref(100)

/** Aperçu SVG de l'entrée/étiquette courante. */
const previewSvg = ref('')
/** `true` si la variante demandée est absente et que Center est utilisée. */
const orientationMissing = ref(false)

/** Élément d'aperçu et géométrie naturelle du SVG (pour l'échelle). */
const previewEl = ref<HTMLElement | null>(null)
const previewGeometry = ref<{ width: number; height: number } | null>(null)

/** Hauteur du cadre d'aperçu, ajustée au zoom (le widget grandit si besoin). */
const previewHeight = computed(() => {
  const baseHeight = previewGeometry.value?.height ?? 70
  return Math.round(baseHeight * (zoomValue.value / 100) + 12)
})

/** Piste de la mini-timeline pré/post. */
const ppTrack = ref<HTMLElement | null>(null)
let ppDrag: 'pre' | 'post' | null = null

// --- Catalogue ---

const catalogLoaded = computed(() => labelsStore.catalogLoaded)

function entryKey(entry: LabelCatalogEntry): string {
  return `${entry.folder}|${entry.base}`
}

function parentOf(folder: string): string {
  const index = folder.lastIndexOf('/')
  return index === -1 ? '' : folder.slice(0, index)
}

const crumbs = computed(() => {
  const parts = currentFolder.value.split('/').filter(Boolean)
  const out: { label: string; path: string }[] = []
  let acc = ''
  for (const part of parts) {
    acc = acc ? `${acc}/${part}` : part
    out.push({ label: part, path: acc })
  }
  return out
})

const childFolders = computed(() => {
  const base = currentFolder.value
  const prefix = base ? `${base}/` : ''
  const seen = new Set<string>()
  const out: { name: string; path: string }[] = []
  for (const full of labelsStore.catalog?.folders ?? []) {
    if (full === base || !full.startsWith(prefix)) continue
    const rest = full.slice(prefix.length)
    if (!rest || rest.includes('/') || seen.has(rest)) continue
    seen.add(rest)
    out.push({ name: rest, path: full })
  }
  out.sort((a, b) => a.name.localeCompare(b.name))
  return out
})

const entries = computed(() => labelsStore.entriesInFolder(currentFolder.value))

const selectedEntry = computed<LabelCatalogEntry | null>(() => {
  const key = selectedEntryKey.value
  if (!key) return null
  return (labelsStore.catalog?.labels ?? []).find(e => entryKey(e) === key) ?? null
})

// --- Étiquette éditée ---

/**
 * Étiquette éditée : **uniquement** celle dont l'ancre est sous le curseur
 * d'avancement. On quitte donc l'édition dès que le curseur quitte l'ancre, ce
 * qui permet de poser une autre étiquette au curseur.
 */
const editedLabel = computed<TraceLabel | null>(() => editionStore.currentLabel)

const dirty = computed(() => {
  const label = editedLabel.value
  const d = draft.value
  if (!label || !d || d.id !== label.id) return false
  return (
    d.folder !== label.folder ||
    d.base !== label.base ||
    d.orientation !== label.orientation ||
    d.pre_m !== label.pre_m ||
    d.post_m !== label.post_m ||
    d.zoom_pct !== label.zoom_pct
  )
})

function captureDraft(label: TraceLabel, isNew = false): void {
  draft.value = {
    id: label.id,
    folder: label.folder,
    base: label.base,
    orientation: label.orientation,
    pre_m: label.pre_m,
    post_m: label.post_m,
    zoom_pct: label.zoom_pct,
    isNew,
  }
}

// --- Étiquettes automatiques (Départ / Distance / Arrivée) ---

/** Les trois sets automatiques et leurs libellés. */
const AUTO_KINDS: { kind: LabelAutoKind; label: string }[] = [
  { kind: 'start', label: 'Départ' },
  { kind: 'distance', label: 'Distance' },
  { kind: 'end', label: 'Arrivée' },
]

/** Configuration courante de chaque set (relue par `applySettings`). */
const autoConfigs = computed<Record<LabelAutoKind, AutoLabelSettings>>(() => ({
  start: editionStore.labelAutoStart,
  distance: editionStore.labelAutoDistance,
  end: editionStore.labelAutoEnd,
}))

/** `true` quand l'étiquette éditée est générée par le paramétrage. */
const isAutoEditing = computed(() => !!editedLabel.value?.auto)

/** Spécifications à créer pour un set (vide si non configuré / trace trop courte). */
function autoSpecs(kind: LabelAutoKind) {
  return buildAutoLabelSpecs(kind, autoConfigs.value[kind], editionStore.totalDistanceM)
}

function autoAvailable(kind: LabelAutoKind): boolean {
  return autoSpecs(kind).length > 0
}

function autoChecked(kind: LabelAutoKind): boolean {
  return labelsStore.hasAuto(kind)
}

/** Infobulle explicative d'une case (configuration manquante, trace trop courte). */
function autoTitle(kind: LabelAutoKind): string {
  if (!autoConfigs.value[kind].base) {
    return 'Choisir une étiquette dans Edition › Étiquettes'
  }
  if (autoSpecs(kind).length === 0) {
    return kind === 'distance'
      ? 'Trace trop courte pour un palier de 10 km'
      : 'Trace non chargée'
  }
  return 'Cocher pour créer les étiquettes paramétrées'
}

/** Cocher crée le set, décocher le supprime. */
function toggleAuto(kind: LabelAutoKind, checked: boolean): void {
  if (checked) {
    if (editionStore.isPlaying) editionStore.pause()
    labelsStore.generateAutoLabels(
      kind,
      autoSpecs(kind),
      editionStore.positionAtDistance,
    )
  } else {
    labelsStore.removeAutoLabels(kind)
  }
}

/** Régénère les sets déjà présents (après un changement de paramètres). */
function regenerateExistingAutoLabels(): void {
  for (const { kind } of AUTO_KINDS) {
    if (!labelsStore.hasAuto(kind)) continue
    labelsStore.generateAutoLabels(
      kind,
      autoSpecs(kind),
      editionStore.positionAtDistance,
    )
  }
}

/** Signature des trois configurations : déclenche la régénération. */
function autoConfigSignature(config: AutoLabelSettings): string {
  return [
    config.folder,
    config.base,
    config.orientation,
    config.preM,
    config.postM,
    config.zoomPct,
  ].join('|')
}

const autoConfigsSignature = computed(() =>
  AUTO_KINDS.map(({ kind }) => autoConfigSignature(autoConfigs.value[kind])).join('§'),
)

watch(autoConfigsSignature, () => regenerateExistingAutoLabels())

watch(
  () => editionStore.labelMode,
  active => {
    // Entrée dans le mode : aligne les sets présents sur les paramètres courants.
    if (active) regenerateExistingAutoLabels()
  },
)

/** Valeurs des contrôles : brouillon si une étiquette est éditée, sinon attente. */
const orientationValue = computed<LabelOrientation>({
  get: () => draft.value?.orientation ?? pendingOrientation.value,
  set: value => {
    if (draft.value) draft.value.orientation = value
    else pendingOrientation.value = value
  },
})

const preValue = computed<number>({
  get: () => draft.value?.pre_m ?? pendingPre.value,
  set: value => {
    const clamped = clampPrePost(value)
    if (draft.value) draft.value.pre_m = clamped
    else pendingPre.value = clamped
  },
})

const postValue = computed<number>({
  get: () => draft.value?.post_m ?? pendingPost.value,
  set: value => {
    const clamped = clampPrePost(value)
    if (draft.value) draft.value.post_m = clamped
    else pendingPost.value = clamped
  },
})

const zoomValue = computed<number>({
  get: () => draft.value?.zoom_pct ?? pendingZoom.value,
  set: value => {
    const clamped = clampZoomPct(value)
    if (draft.value) draft.value.zoom_pct = clamped
    else pendingZoom.value = clamped
  },
})

/** Remet le zoom à la valeur par défaut (paramètre `zoomDefautPct`). */
function resetZoom(): void {
  if (isAutoEditing.value) return
  zoomValue.value = editionStore.labelDefaultZoomPct
}

/** Remet la pré-visualisation à la valeur par défaut (paramètre). */
function resetPre(): void {
  if (isAutoEditing.value) return
  preValue.value = editionStore.labelDefaultPreM
}

/** Remet la post-visualisation à la valeur par défaut (paramètre). */
function resetPost(): void {
  if (isAutoEditing.value) return
  postValue.value = editionStore.labelDefaultPostM
}

// --- Mini-timeline pré/post ---

/** Position (%) d'une distance pré/post autour de l'ancre (50 %). */
function distancePct(meters: number): number {
  return 50 + (meters / LABEL_PREPOST_MAX_M) * 50
}

const prePct = computed(() => distancePct(-preValue.value))
const postPct = computed(() => distancePct(postValue.value))
const bandLeft = computed(() => Math.min(prePct.value, postPct.value))
const bandWidth = computed(() => Math.max(0, postPct.value - prePct.value))

function startPpDrag(kind: 'pre' | 'post', event: PointerEvent): void {
  if (isAutoEditing.value) return
  event.preventDefault()
  ppDrag = kind
  window.addEventListener('pointermove', onPpMove)
  window.addEventListener('pointerup', endPpDrag)
}

function onPpMove(event: PointerEvent): void {
  if (!ppDrag || !ppTrack.value) return
  const rect = ppTrack.value.getBoundingClientRect()
  if (rect.width <= 0) return
  const ratio = Math.min(1, Math.max(0, (event.clientX - rect.left) / rect.width))
  const meters = clampPrePost(Math.abs(ratio - 0.5) * 2 * LABEL_PREPOST_MAX_M)
  if (ppDrag === 'pre') preValue.value = ratio <= 0.5 ? meters : 0
  else postValue.value = ratio >= 0.5 ? meters : 0
}

function endPpDrag(): void {
  ppDrag = null
  window.removeEventListener('pointermove', onPpMove)
  window.removeEventListener('pointerup', endPpDrag)
}

function onTrackDown(event: PointerEvent): void {
  if (isAutoEditing.value || !ppTrack.value) return
  const rect = ppTrack.value.getBoundingClientRect()
  if (rect.width <= 0) return
  const ratio = (event.clientX - rect.left) / rect.width
  startPpDrag(ratio <= 0.5 ? 'pre' : 'post', event)
  onPpMove(event)
}

// --- Aperçu ---

const previewSource = computed<{ folder: string; base: string } | null>(() => {
  const d = draft.value
  if (d) return { folder: d.folder, base: d.base }
  return selectedEntry.value
    ? { folder: selectedEntry.value.folder, base: selectedEntry.value.base }
    : null
})

const previewOrientation = computed<LabelOrientation>(
  () => draft.value?.orientation ?? pendingOrientation.value,
)

const previewKey = computed(() => {
  const source = previewSource.value
  return source
    ? `${source.folder}|${source.base}|${previewOrientation.value}`
    : ''
})

/** Applique le zoom courant à l'aperçu (redimensionnement vectoriel). */
function applyPreviewScale(): void {
  const svgEl = previewEl.value?.querySelector('svg')
  const geometry = previewGeometry.value
  if (!svgEl || !geometry) return
  const scale = zoomValue.value / 100
  svgEl.setAttribute('width', String(geometry.width * scale))
  svgEl.setAttribute('height', String(geometry.height * scale))
  svgEl.style.display = 'block'
  svgEl.style.overflow = 'visible'
}

watch(zoomValue, () => applyPreviewScale())

watch(
  previewKey,
  async () => {
    const source = previewSource.value
    orientationMissing.value = false
    if (!source) {
      previewSvg.value = ''
      previewGeometry.value = null
      return
    }
    const orientation = previewOrientation.value
    const svg = await labelsStore.loadEtiquetteSvg(
      source.folder,
      source.base,
      orientation,
    )
    previewSvg.value = svg ?? ''
    if (orientation !== 'center' && svg) {
      const center = await labelsStore.loadEtiquetteSvg(
        source.folder,
        source.base,
        'center',
      )
      orientationMissing.value = svg === center
    }
    await nextTick()
    const geometry = svg ? parseLabelGeometry(svg, orientation) : null
    previewGeometry.value = geometry
      ? { width: geometry.width, height: geometry.height }
      : null
    applyPreviewScale()
  },
  { immediate: true },
)

// --- Actions ---

/**
 * Double-clic sur une entrée du sélecteur : **remplace la source SVG de
 * l'étiquette en cours** (dossier + base), en brouillon. La modification n'est
 * persistée qu'au bouton « Valider ». Sans étiquette ciblée, le double-clic se
 * contente de sélectionner l'entrée.
 */
function applyEntryToDraft(entry: LabelCatalogEntry): void {
  selectedEntryKey.value = entryKey(entry)
  if (!draft.value || isAutoEditing.value) return
  draft.value.folder = entry.folder
  draft.value.base = entry.base
}

function addAtCursor(): void {
  const entry = selectedEntry.value
  if (!entry) return
  if (editionStore.isPlaying) editionStore.pause()
  const distance = editionStore.currentDistanceM
  const anchor = editionStore.positionAtDistance(distance)
  const label = labelsStore.addLabel(
    distance,
    entry,
    {
      orientation: pendingOrientation.value,
      preM: pendingPre.value,
      postM: pendingPost.value,
      zoomPct: pendingZoom.value,
    },
    anchor ?? undefined,
  )
  if (!label) return
  justAddedId = label.id
  // Le curseur est sur l'ancre : l'étiquette est sélectionnée automatiquement.
}

async function validateDraft(): Promise<void> {
  const label = editedLabel.value
  const d = draft.value
  if (!label || !d) return
  labelsStore.updateLabel(label.id, {
    folder: d.folder,
    base: d.base,
    orientation: d.orientation,
    pre_m: d.pre_m,
    post_m: d.post_m,
    zoom_pct: d.zoom_pct,
  })
  d.isNew = false
  justAddedId = null
  await labelsStore.saveNow()
}

function cancelDraft(): void {
  const label = editedLabel.value
  const d = draft.value
  if (!label || !d) return
  if (d.isNew) {
    labelsStore.removeLabel(label.id)
    void labelsStore.saveNow()
    justAddedId = null
    draft.value = null
    return
  }
  captureDraft(label)
}

function removeEdited(): void {
  const label = editedLabel.value
  if (!label) return
  labelsStore.removeLabel(label.id)
  justAddedId = null
  draft.value = null
}

// --- Watchers ---

// Sélection automatique : premier élément du dossier courant.
watch(
  entries,
  list => {
    if (list.length === 0) return
    if (!list.some(entry => entryKey(entry) === selectedEntryKey.value)) {
      selectedEntryKey.value = entryKey(list[0])
    }
  },
  { immediate: true },
)

// Nouvelle étiquette ciblée : capture d'un brouillon (marquée « nouvelle » si
// elle vient d'être ajoutée) ; cible absente : fin de l'édition.
watch(
  () => editedLabel.value?.id ?? null,
  () => {
    const label = editedLabel.value
    if (!label) {
      draft.value = null
      return
    }
    if (draft.value?.id === label.id) return
    captureDraft(label, label.id === justAddedId)
  },
  { immediate: true },
)

// Entrée dans le mode : réinitialise les valeurs d'attente depuis les paramètres.
watch(
  () => editionStore.labelMode,
  active => {
    if (!active) {
      draft.value = null
      justAddedId = null
      return
    }
    pendingOrientation.value = editionStore.labelDefaultOrientation
    pendingPre.value = editionStore.labelDefaultPreM
    pendingPost.value = editionStore.labelDefaultPostM
    pendingZoom.value = editionStore.labelDefaultZoomPct
  },
)

// --- Cycle de vie ---

onMounted(() => {
  void labelsStore.loadCatalog()
})

onUnmounted(() => {
  endPpDrag()
})
</script>

<style scoped>
.label-editor {
  position: absolute;
  inset: 0;
  z-index: 7;
  pointer-events: none;
}

.dock {
  position: absolute;
  right: 12px;
  bottom: 12px;
  display: flex;
  flex-direction: column;
  align-items: flex-end;
  gap: 8px;
  max-height: calc(100% - 24px);
  pointer-events: none;
}

.selector-panel {
  position: static;
  width: 240px;
  max-height: 45vh;
  min-height: 120px;
  flex: 0 1 auto;
  display: flex;
  flex-direction: column;
  padding: 8px;
  background: rgba(0, 0, 0, 0.84);
  border: 1px solid rgba(33, 150, 243, 0.55);
  border-radius: 10px;
  color: #ffffff;
  pointer-events: auto;
  overflow: hidden;
}

.settings-panel {
  position: static;
  width: 320px;
  flex: 0 0 auto;
  display: flex;
  flex-direction: column;
  gap: 8px;
  padding: 10px 14px;
  background: rgba(0, 0, 0, 0.84);
  border: 1px solid rgba(33, 150, 243, 0.55);
  border-radius: 10px;
  color: #ffffff;
  pointer-events: auto;
}

/* --- Catalogue --- */
.catalog {
  display: flex;
  flex-direction: column;
  flex: 1 1 auto;
  min-height: 0;
}
.catalog-header {
  display: flex;
  align-items: center;
  gap: 2px;
}
.crumbs {
  display: flex;
  align-items: center;
  flex: 1 1 auto;
  min-width: 0;
  overflow-x: auto;
  white-space: nowrap;
  scrollbar-width: none;
}
.crumbs::-webkit-scrollbar {
  display: none;
}
.crumb {
  background: none;
  border: none;
  color: #90caf9;
  font-size: 12px;
  cursor: pointer;
  padding: 2px 4px;
}
.crumb:hover {
  text-decoration: underline;
}
.crumb-sep {
  color: rgba(255, 255, 255, 0.4);
  font-size: 12px;
}
.folder-row {
  display: flex;
  flex-wrap: wrap;
  gap: 0;
}
.entry-list {
  flex: 1 1 auto;
  min-height: 0;
  overflow-y: auto;
  display: flex;
  flex-direction: column;
  gap: 4px;
  margin-top: 4px;
  padding-right: 4px;
  scrollbar-width: thin;
  scrollbar-color: rgba(255, 255, 255, 0.4) transparent;
}
.entry-list::-webkit-scrollbar {
  width: 8px;
}
.entry-list::-webkit-scrollbar-thumb {
  background: rgba(255, 255, 255, 0.4);
  border-radius: 4px;
}
.entry-list::-webkit-scrollbar-track {
  background: transparent;
}
.entry {
  display: flex;
  align-items: center;
  justify-content: center;
  padding: 4px 6px;
  background: rgba(255, 255, 255, 0.06);
  border: 1px solid transparent;
  border-radius: 6px;
  color: #ffffff;
  cursor: pointer;
  text-align: left;
}
.entry:hover {
  background: rgba(255, 255, 255, 0.12);
}
.entry-selected {
  border-color: #2196f3;
  background: rgba(33, 150, 243, 0.22);
}
.entry-svg {
  flex: 0 0 auto;
  width: 100%;
  height: 72px;
  display: flex;
  align-items: center;
  justify-content: center;
  overflow: hidden;
}
.entry-svg :deep(svg) {
  display: block;
}

/* --- Aperçu --- */
.middle {
  display: flex;
  flex-direction: column;
  flex: 0 0 auto;
  gap: 6px;
}
.preview {
  flex: 0 0 auto;
  display: flex;
  align-items: center;
  justify-content: center;
  overflow: hidden;
  background: rgba(255, 255, 255, 0.04);
  border-radius: 6px;
  padding: 4px;
}
.preview :deep(svg) {
  display: block;
}
.warn {
  margin: 0;
  font-size: 11px;
  color: #ffb74d;
}

/* --- Réglages --- */
.controls {
  display: flex;
  flex-direction: column;
  flex: 0 0 auto;
  gap: 8px;
  min-width: 0;
}
.control-row {
  display: flex;
  align-items: center;
  gap: 10px;
  flex-wrap: wrap;
}
.control-label {
  font-size: 11px;
  color: rgba(255, 255, 255, 0.7);
  white-space: nowrap;
}
.clickable {
  cursor: pointer;
}
.clickable:hover {
  text-decoration: underline;
}
.zoom-slider {
  flex: 1 1 120px;
  min-width: 90px;
}
.zoom-label {
  min-width: 64px;
}
/* Cases des étiquettes automatiques. */
.auto-toggles {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 0 12px;
}
.auto-checkbox {
  flex: 0 0 auto;
}
.auto-checkbox :deep(.v-label) {
  font-size: 12px;
  opacity: 0.9;
}
.auto-note {
  margin: 0;
  font-size: 11px;
  color: #90caf9;
}
.prepost-disabled {
  opacity: 0.5;
  pointer-events: none;
}
.prepost {
  display: flex;
  align-items: center;
  gap: 10px;
}
.pp-value {
  font-size: 11px;
  color: rgba(255, 255, 255, 0.8);
  white-space: nowrap;
  min-width: 52px;
}
.pp-track {
  position: relative;
  flex: 1 1 auto;
  height: 22px;
  cursor: pointer;
  touch-action: none;
}
.pp-track::before {
  content: '';
  position: absolute;
  left: 0;
  right: 0;
  top: 50%;
  height: 4px;
  margin-top: -2px;
  border-radius: 2px;
  background: rgba(255, 255, 255, 0.18);
}
.pp-band {
  position: absolute;
  top: 50%;
  height: 4px;
  margin-top: -2px;
  border-radius: 2px;
  background: rgba(33, 150, 243, 0.7);
}
.pp-anchor {
  position: absolute;
  left: 50%;
  top: 4px;
  bottom: 4px;
  width: 2px;
  margin-left: -1px;
  background: #ffffff;
}
.pp-thumb {
  position: absolute;
  top: 50%;
  width: 12px;
  height: 12px;
  margin: -6px 0 0 -6px;
  border-radius: 50%;
  background: #2196f3;
  border: 2px solid #ffffff;
  cursor: ew-resize;
}
.pp-thumb-pre {
  background: #64b5f6;
}
.actions {
  display: flex;
  align-items: center;
  justify-content: flex-end;
  flex-wrap: wrap;
  gap: 8px;
  margin-top: auto;
}
/* Annuler et Valider restent sur la même ligne. */
.action-buttons {
  display: flex;
  flex-wrap: nowrap;
  gap: 8px;
}
.actions :deep(.distance-hud) {
  position: static;
  transform: none;
  padding: 3px 10px;
  font-size: 12px;
}
.empty {
  margin: 0;
  font-size: 11px;
  color: rgba(255, 255, 255, 0.5);
}
</style>
