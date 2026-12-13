<template>
  <div v-if="editionStore.hasKeyframes" class="label-editor">
    <div class="panel">
      <!-- Colonne 1 : catalogue fusionné (dossiers + étiquettes) -->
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
            :title="entry.base"
            @click="selectedEntryKey = entryKey(entry)"
          >
            <span class="entry-svg" v-html="entry.svg" />
            <span class="entry-name">{{ entry.base }}</span>
          </button>
          <p v-if="!catalogLoaded" class="empty">Chargement du catalogue…</p>
          <p v-else-if="entries.length === 0" class="empty">
            Aucune étiquette dans ce dossier.
          </p>
        </div>
      </section>

      <!-- Colonne 2 : aperçu + étiquettes posées -->
      <section class="middle">
        <div class="preview" v-html="previewSvg" />
        <p v-if="orientationMissing" class="warn">
          Variante {{ previewOrientation }} indisponible — Center utilisée.
        </p>
        <div class="placed">
          <span class="placed-title">Étiquettes posées</span>
          <div class="placed-list">
            <v-chip
              v-for="label in labelsStore.labels"
              :key="label.id"
              size="x-small"
              variant="tonal"
              :color="label.id === selectedId ? '#2196F3' : undefined"
              @click="selectPlaced(label)"
            >
              {{ label.base }} · {{ (label.distance_from_start_m / 1000).toFixed(2) }} km
            </v-chip>
            <span v-if="labelsStore.labels.length === 0" class="empty">—</span>
          </div>
        </div>
      </section>

      <!-- Colonne 3 : réglages et actions -->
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
          >
            <v-btn value="center" size="x-small">Center</v-btn>
            <v-btn value="left" size="x-small">Left</v-btn>
            <v-btn value="right" size="x-small">Right</v-btn>
          </v-btn-toggle>

          <span class="control-label zoom-label">Zoom {{ zoomValue }} %</span>
          <v-slider
            v-model="zoomValue"
            class="zoom-slider"
            :min="LABEL_ZOOM_MIN_PCT"
            :max="LABEL_ZOOM_MAX_PCT"
            :step="LABEL_ZOOM_STEP_PCT"
            color="#2196F3"
            density="compact"
            hide-details
          />
        </div>

        <!-- Mini-timeline pré/post : deux curseurs autour de l'ancre. -->
        <div class="prepost">
          <span class="pp-value">Pré {{ preValue }} m</span>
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
          <span class="pp-value">Post {{ postValue }} m</span>
        </div>

        <div class="actions">
          <DistanceHud />
          <template v-if="editedLabel">
            <template v-if="dirty">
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
            </template>
            <v-btn
              v-else
              size="small"
              color="error"
              variant="flat"
              prepend-icon="mdi-delete"
              title="Supprimer l'étiquette"
              @click="removeEdited"
            >
              Supprimer l'étiquette
            </v-btn>
          </template>
          <v-btn
            v-else
            size="small"
            color="#2196F3"
            variant="flat"
            prepend-icon="mdi-plus"
            :disabled="!selectedEntry"
            title="Ajouter l'étiquette sélectionnée à la position du curseur"
            @click="addAtCursor"
          >
            Ajouter au curseur
          </v-btn>
        </div>
      </section>
    </div>
  </div>
</template>

<script setup lang="ts">
/**
 * Widget dédié au **mode étiquettes** (barre basse, comme l'éditeur de pause).
 *
 * Trois zones :
 *   1. **catalogue** : navigation dans les sous-dossiers du catalogue fusionné
 *      (bundle + dossier utilisateur), liste scrollable des `*__center.svg`
 *      avec aperçu ;
 *   2. **aperçu** : SVG de l'étiquette en cours (variante de queue courante) et
 *      liste des étiquettes posées (clic = seek sur l'ancre) ;
 *   3. **réglages** : orientation, zoom (50–250 %, pas de 10 %), mini-timeline
 *      pré/post (0–5000 m, pas de 100 m) et boutons Valider / Annuler /
 *      Supprimer / Ajouter au curseur.
 *
 * Les réglages d'une étiquette existante sont **staged dans un brouillon
 * local** : la carte et le store ne changent qu'à « Valider » ; « Annuler »
 * restaure l'état enregistré. Une étiquette fraîchement ajoutée est retirée par
 * « Annuler ». Copier les valeurs dans le brouillon évite qu'une sauvegarde
 * automatique en attente n'écrive des réglages non validés.
 */
import { computed, ref, watch, onMounted, onUnmounted } from 'vue'
import {
  LABEL_PREPOST_MAX_M,
  LABEL_ZOOM_MAX_PCT,
  LABEL_ZOOM_MIN_PCT,
  LABEL_ZOOM_STEP_PCT,
  clampPrePost,
  clampZoomPct,
  type LabelCatalogEntry,
  type LabelOrientation,
  type TraceLabel,
} from '../../algorithms/labels'
import { useEditionStore } from '../../stores/edition'
import { useLabelsStore } from '../../stores/labels'
import DistanceHud from './DistanceHud.vue'

const editionStore = useEditionStore()
const labelsStore = useLabelsStore()

/** Dossier affiché dans le catalogue (`''` = racine). */
const currentFolder = ref('')

/** Clé `folder|base` de l'entrée du catalogue sélectionnée. */
const selectedEntryKey = ref<string | null>(null)

/** Étiquette ciblée par l'éditeur (identifiant), ou null. */
const selectedId = ref<string | null>(null)

/** Brouillon des réglages de l'étiquette éditée (non persisté avant Valider). */
interface LabelDraft {
  id: string
  orientation: LabelOrientation
  pre_m: number
  post_m: number
  zoom_pct: number
  isNew: boolean
}

const draft = ref<LabelDraft | null>(null)

/** Valeurs par défaut de la prochaine étiquette ajoutée (sans étiquette ciblée). */
const pendingOrientation = ref<LabelOrientation>('center')
const pendingPre = ref(300)
const pendingPost = ref(300)
const pendingZoom = ref(100)

/** Aperçu SVG de l'entrée/étiquette courante. */
const previewSvg = ref('')
/** `true` si la variante demandée est absente et que Center est utilisée. */
const orientationMissing = ref(false)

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

const editedLabel = computed<TraceLabel | null>(() => {
  const id = selectedId.value
  if (id) {
    const label = labelsStore.labels.find(l => l.id === id)
    if (label) return label
  }
  return editionStore.currentLabel
})

const dirty = computed(() => {
  const label = editedLabel.value
  const d = draft.value
  if (!label || !d || d.id !== label.id) return false
  return (
    d.orientation !== label.orientation ||
    d.pre_m !== label.pre_m ||
    d.post_m !== label.post_m ||
    d.zoom_pct !== label.zoom_pct
  )
})

function captureDraft(label: TraceLabel, isNew = false): void {
  draft.value = {
    id: label.id,
    orientation: label.orientation,
    pre_m: label.pre_m,
    post_m: label.post_m,
    zoom_pct: label.zoom_pct,
    isNew,
  }
}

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
  if (!ppTrack.value) return
  const rect = ppTrack.value.getBoundingClientRect()
  if (rect.width <= 0) return
  const ratio = (event.clientX - rect.left) / rect.width
  startPpDrag(ratio <= 0.5 ? 'pre' : 'post', event)
  onPpMove(event)
}

// --- Aperçu ---

const previewSource = computed<{ folder: string; base: string } | null>(() => {
  const label = editedLabel.value
  if (label) return { folder: label.folder, base: label.base }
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

watch(
  previewKey,
  async () => {
    const source = previewSource.value
    orientationMissing.value = false
    if (!source) {
      previewSvg.value = ''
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
  },
  { immediate: true },
)

// --- Actions ---

function selectPlaced(label: TraceLabel): void {
  if (editionStore.isPlaying) editionStore.pause()
  selectedId.value = label.id
  editionStore.seekToDistance(label.distance_from_start_m)
}

function addAtCursor(): void {
  const entry = selectedEntry.value
  if (!entry) return
  if (editionStore.isPlaying) editionStore.pause()
  const label = labelsStore.addLabel(
    editionStore.currentDistanceM,
    entry,
    {
      orientation: pendingOrientation.value,
      preM: pendingPre.value,
      postM: pendingPost.value,
      zoomPct: pendingZoom.value,
    },
  )
  if (!label) return
  selectedId.value = label.id
  captureDraft(label, true)
}

async function validateDraft(): Promise<void> {
  const label = editedLabel.value
  const d = draft.value
  if (!label || !d) return
  labelsStore.updateLabel(label.id, {
    orientation: d.orientation,
    pre_m: d.pre_m,
    post_m: d.post_m,
    zoom_pct: d.zoom_pct,
  })
  d.isNew = false
  await labelsStore.saveNow()
}

function cancelDraft(): void {
  const label = editedLabel.value
  const d = draft.value
  if (!label || !d) return
  if (d.isNew) {
    labelsStore.removeLabel(label.id)
    void labelsStore.saveNow()
    selectedId.value = null
    draft.value = null
    return
  }
  captureDraft(label)
}

function removeEdited(): void {
  const label = editedLabel.value
  if (!label) return
  labelsStore.removeLabel(label.id)
  selectedId.value = null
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

// Le curseur sur une ancre sélectionne l'étiquette correspondante.
watch(
  () => editionStore.currentLabel?.id ?? null,
  id => {
    if (id) selectedId.value = id
  },
)

// Nouvelle étiquette ciblée : capture d'un brouillon ; cible absente : fin.
watch(
  () => editedLabel.value?.id ?? null,
  () => {
    const label = editedLabel.value
    if (!label) {
      draft.value = null
      return
    }
    if (draft.value?.id === label.id) return
    captureDraft(label)
  },
  { immediate: true },
)

// Entrée dans le mode : réinitialise les valeurs d'attente depuis les paramètres.
watch(
  () => editionStore.labelMode,
  active => {
    if (!active) {
      draft.value = null
      selectedId.value = null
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

.panel {
  position: absolute;
  left: 12px;
  right: 12px;
  bottom: 12px;
  max-height: 240px;
  display: grid;
  grid-template-columns: 300px 220px minmax(0, 1fr);
  gap: 14px;
  padding: 10px 12px;
  background: rgba(0, 0, 0, 0.84);
  border: 1px solid rgba(33, 150, 243, 0.55);
  border-radius: 10px;
  color: #ffffff;
  pointer-events: auto;
  overflow: hidden;
}

/* --- Catalogue --- */
.catalog {
  display: flex;
  flex-direction: column;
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
  overflow: hidden;
  white-space: nowrap;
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
}
.entry {
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 3px 6px;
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
  width: 74px;
  height: 34px;
  display: flex;
  align-items: center;
  justify-content: center;
  overflow: hidden;
}
.entry-svg :deep(svg) {
  max-width: 100%;
  max-height: 34px;
  display: block;
}
.entry-name {
  font-size: 11px;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

/* --- Aperçu + étiquettes posées --- */
.middle {
  display: flex;
  flex-direction: column;
  min-height: 0;
  gap: 6px;
}
.preview {
  flex: 1 1 auto;
  min-height: 0;
  display: flex;
  align-items: center;
  justify-content: center;
  overflow: hidden;
  background: rgba(255, 255, 255, 0.04);
  border-radius: 6px;
  padding: 4px;
}
.preview :deep(svg) {
  max-width: 100%;
  max-height: 100px;
  display: block;
}
.warn {
  margin: 0;
  font-size: 11px;
  color: #ffb74d;
}
.placed {
  flex: 0 0 auto;
}
.placed-title {
  display: block;
  font-size: 11px;
  color: rgba(255, 255, 255, 0.6);
  margin-bottom: 2px;
}
.placed-list {
  display: flex;
  flex-wrap: wrap;
  gap: 4px;
  max-height: 58px;
  overflow-y: auto;
}

/* --- Réglages --- */
.controls {
  display: flex;
  flex-direction: column;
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
.zoom-slider {
  flex: 1 1 120px;
  min-width: 90px;
}
.zoom-label {
  min-width: 64px;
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
  gap: 8px;
  margin-top: auto;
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
