import { computed, ref } from 'vue'
import { defineStore } from 'pinia'
import { invoke } from '@tauri-apps/api/core'
import {
  applyClimbBounds,
  climbToEdit,
  constrainClimbBound,
  nearestDistanceKm,
  applyClimbEnvelope,
  type ClimbHandle,
} from '../utils/altimetrieClimbs'
import type { TraceVariant } from './traces'

/** Paramètres du pipeline, miroir de `AltimetrieParams` côté Rust. */
export interface AltimetrieParams {
  pasEchantillonnage: number
  correctionPlateaux: number
  fenetreAntiPic: number
  seuilAntiPic: number
  fenetreAltitude: number
  fenetrePente: number
  sigmaGaussien: number
  fenetreMediane: number
  lissageRenforce: boolean
  seuilMontee: number
  ecartFusion: number
  rechercheExtrema: number
  fenetreCalcul: number
  longueurMin: number
}

/** Contexte de la trace dans le fichier. */
export interface AltimetrieTrace {
  totalDistanceM: number
  totalDistanceSampledM: number
  trailingGapM: number
  stepM: number
  totalPoints: number
}

/** Point du profil affiché. */
export interface AltimetrieProfilePoint {
  d: number
  ele: number
  lat: number
  lon: number
}

/** Segment de pente. */
export interface AltimetrieSegment {
  index: number
  startKm: number
  endKm: number
  startProgress: number
  endProgress: number
  categoryId: string
  avgSlopePct: number
  dPlusM: number
}

/** Sous-montée d'une montée fusionnée. */
export interface AltimetrieMergedPart {
  partIndex: number
  startKm: number
  endKm: number
  startProgress: number
  endProgress: number
  dPlusM: number
  avgSlopePct: number
  altStartM: number
  altEndM: number
  /** Clé d'origine de la sous-montée, restaurée par une séparation. */
  originKey?: string | null
}

/** Montée détectée ou créée manuellement. */
export interface AltimetrieClimb {
  id: number
  index: number
  startKm: number
  endKm: number
  startProgress: number
  endProgress: number
  dPlusM: number
  avgSlopePct: number
  altStartM: number
  altEndM: number
  mergedCount: number
  fallback: boolean
  /** L'élément a été examiné et accepté (marqueur d'avancement, et gel des bornes). */
  valide: boolean
  isMerged: boolean
  isSeparated: boolean
  groupId?: number | null
  mergedParts?: AltimetrieMergedPart[] | null
  /** Clé d'origine : identifie la montée équivalente dans l'autre trace. */
  originKey?: string | null
}

/** Définition d'une catégorie de pente dans la légende. */
export interface AltimetrieCategoryDef {
  id: string
  label: string
  minPct: number | null
  maxPct: number | null
}

/** Légende du fichier. */
export interface AltimetrieLegend {
  note: string
  fenetreCalcul: number
  longueurMin: number
  categories: AltimetrieCategoryDef[]
}

/** Contenu complet de `traces/{trace_id}/altimetrie.json`. */
export interface AltimetrieFile {
  version: number
  traceId: string
  source: string
  updatedAt: string
  params: AltimetrieParams
  trace: AltimetrieTrace
  profile: AltimetrieProfilePoint[]
  segments: AltimetrieSegment[]
  climbs: AltimetrieClimb[]
  legend: AltimetrieLegend
  /** Clés d'origine des montées supprimées (tombstones). */
  deletedOriginKeys?: string[]
}

/** Sous-montée éditable. */
export interface AltimetrieMergedPartEdit {
  startKm: number
  endKm: number
  originKey?: string | null
}

/** Forme éditable d'une montée, miroir de `AltimetrieClimbEdit` côté Rust. */
export interface AltimetrieClimbEdit {
  id: number
  startKm: number
  endKm: number
  isMerged: boolean
  isSeparated: boolean
  groupId: number | null
  mergedParts: AltimetrieMergedPartEdit[] | null
  fallback: boolean
  /** Le marqueur d'examen, recopié tel quel par la reconstruction côté Rust. */
  valide: boolean
  /** Clé d'origine, recopiée telle quelle ; absente pour une création manuelle. */
  originKey?: string | null
}

/** Bornes d'une montée en cours de glissement, avant validation backend. */
interface BoundsDraft {
  climbId: number
  startKm: number
  endKm: number
}

export const useAltimetrieStore = defineStore('altimetrie', () => {
  // ─── État ──────────────────────────────────────────────────────────
  const file = ref<AltimetrieFile | null>(null)
  const loading = ref(false)
  const saving = ref(false)
  /** Des montées ont été éditées et ne sont pas encore enregistrées. */
  const dirty = ref(false)
  /**
   * L'opérateur a validé l'analyse : une sauvegarde utilisateur a été effectuée.
   *
   * Distinct de `dirty` : une analyse générée automatiquement n'est pas
   * validée, même sans modification en attente. Le drapeau persiste dans le
   * registre des traces (`altimetrie_validated`) et pilote le libellé du bouton
   * de la toolbar — « Valider » tant qu'aucune sauvegarde n'a eu lieu,
   * « Sauvegarder » ensuite.
   */
  const validated = ref(false)
  const selectedClimbId = ref<number | null>(null)
  /** Aperçu local d'une borne déplacée, affiché sans attendre le backend. */
  const boundsDraft = ref<BoundsDraft | null>(null)
  /**
   * Source analysée : analyse principale ou celle de la trace alternative.
   *
   * Posée au chargement et au recalcul ; toutes les commandes d'édition
   * (aperçu, sauvegarde) l'emportent avec elles, sans la redemander aux
   * appelants — une seule vue pilote le store.
   */
  const variant = ref<TraceVariant>('main')
  /**
   * Distances cumulées (m) des **points de la trace**, fournies par la vue.
   *
   * C'est la grille d'accrochage des montées : le backend résout les bornes sur
   * ces mêmes points (`find_idx_at_dist`), si bien qu'une borne accrochée est
   * renvoyée telle quelle par l'aperçu. Le profil ne convient pas — il n'est
   * échantillonné que tous les 50 m.
   */
  const traceDistances = ref<number[]>([])

  // ─── Getters ───────────────────────────────────────────────────────
  /**
   * Fichier affiché : l'état persisté, avec la borne en cours de glissement
   * appliquée. La carte, le widget et les cartes de montée lisent cette
   * projection pour réagir en temps réel, sans appel IPC pendant le drag.
   */
  const displayFile = computed<AltimetrieFile | null>(() => {
    const current = file.value
    const draft = boundsDraft.value
    if (!current || !draft) return current

    return {
      ...current,
      climbs: current.climbs.map(climb =>
        climb.id === draft.climbId
          ? applyClimbBounds(
              climb,
              draft.startKm,
              draft.endKm,
              current.profile,
              current.trace.totalDistanceM,
            )
          : climb,
      ),
    }
  })
  const climbs = computed(() => displayFile.value?.climbs ?? [])
  const selectedClimb = computed(
    () => climbs.value.find(climb => climb.id === selectedClimbId.value) ?? null,
  )
  /** Montées examinées, pour le compteur d'avancement de la barre. */
  const validatedClimbCount = computed(
    () => climbs.value.filter(climb => climb.valide).length,
  )

  // ─── Actions ───────────────────────────────────────────────────────
  /** Argument `variant` des commandes : absent pour la source principale. */
  function variantArgs(): { variant?: TraceVariant } {
    return variant.value === 'alternative' ? { variant: 'alternative' } : {}
  }

  /**
   * Charge l'analyse existante ou la génère si le fichier est absent.
   *
   * C'est le point d'entrée de la vue : les traces importées avant la
   * fonctionnalité, ou dont la génération automatique a échoué, sont couvertes
   * à la première ouverture. `source` choisit l'analyse principale ou celle de
   * la trace alternative.
   */
  async function loadOrDetect(
    traceId: string,
    params: AltimetrieParams,
    persistedValidated = false,
    source: TraceVariant = 'main',
  ): Promise<void> {
    variant.value = source
    loading.value = true
    try {
      const existing = await invoke<AltimetrieFile | null>('altimetrie_load', {
        traceId,
        ...variantArgs(),
      })
      if (existing) {
        file.value = existing
        // Un fichier existant conserve l'état de validation persisté.
        validated.value = persistedValidated
      } else {
        // La détection produit une analyse neuve : le backend repose le
        // drapeau du registre, la validation appartient à l'opérateur.
        file.value = await invoke<AltimetrieFile>('altimetrie_detect', {
          traceId,
          params,
          ...variantArgs(),
        })
        validated.value = false
      }
      dirty.value = false
      selectedClimbId.value = null
      boundsDraft.value = null
    } finally {
      loading.value = false
    }
  }

  /** Rejoue la détection avec les paramètres fournis (recalcul explicite). */
  async function detect(
    traceId: string,
    params: AltimetrieParams,
    source: TraceVariant = variant.value,
  ): Promise<void> {
    variant.value = source
    loading.value = true
    try {
      file.value = await invoke<AltimetrieFile>('altimetrie_detect', {
        traceId,
        params,
        ...variantArgs(),
      })
      dirty.value = false
      // Le backend repose le drapeau du registre : l'analyse recalculée n'a pas
      // été relue par l'opérateur.
      validated.value = false
      selectedClimbId.value = null
      boundsDraft.value = null
    } finally {
      loading.value = false
    }
  }

  /**
   * Reconstruit l'analyse avec des montées éditées, sans écrire le fichier.
   *
   * Le backend reprend les paramètres et l'horodatage du fichier existant. En
   * cas d'échec, l'état précédent est restauré : le widget ne conserve pas une
   * borne que le backend a refusée.
   */
  async function preview(
    traceId: string,
    climbs: AltimetrieClimbEdit[],
  ): Promise<void> {
    const snapshot = file.value
    try {
      file.value = await invoke<AltimetrieFile>('altimetrie_preview', {
        traceId,
        climbs,
        ...variantArgs(),
      })
      dirty.value = true
    } catch (error) {
      file.value = snapshot
      throw error
    } finally {
      boundsDraft.value = null
    }
  }

  /**
   * Déplace une borne de montée et reconstruit l'aperçu.
   *
   * Les contraintes de voisinage et de longueur minimale sont appliquées ici,
   * puis revalidées par le backend. Un déplacement nul ne déclenche pas
   * d'appel IPC ni ne marque l'état modifié.
   */
  async function updateClimbBound(
    traceId: string,
    climbId: number,
    handle: ClimbHandle,
    km: number,
  ): Promise<void> {
    const current = file.value
    if (!current) {
      boundsDraft.value = null
      return
    }

    const climb = current.climbs.find(entry => entry.id === climbId)
    if (!climb) {
      boundsDraft.value = null
      return
    }
    // Une montée validée est **gelée** : ses bornes ne bougent qu'après
    // invalidation. Les poignées sont d'ailleurs masquées — c'est la défense en
    // profondeur, au cas où le geste viendrait d'ailleurs.
    if (climb.valide) {
      boundsDraft.value = null
      return
    }

    const lastProfilePoint = current.profile[current.profile.length - 1]
    const totalKm = lastProfilePoint
      ? lastProfilePoint.d / 1000
      : current.trace.totalDistanceM / 1000
    // Accrochage au point du profil, puis contraintes de voisinage : la borne
    // retenue est un échantillon dès que les contraintes le permettent.
    const snapped = nearestDistanceKm(traceDistances.value, km)
    const constrained = constrainClimbBound(
      current.climbs,
      climbId,
      handle,
      snapped,
      totalKm,
    )
    const original = handle === 'valley' ? climb.startKm : climb.endKm
    if (Math.abs(constrained - original) < 1e-4) {
      boundsDraft.value = null
      return
    }

    const startKm = handle === 'valley' ? constrained : climb.startKm
    const endKm = handle === 'summit' ? constrained : climb.endKm
    const edits = current.climbs.map(entry => {
      if (entry.id !== climbId) return climbToEdit(entry)
      // L'enveloppe d'une montée fusionnée entraîne sa première et sa dernière
      // sous-montée : sans cela, le fichier enregistrerait un état contradictoire.
      return climbToEdit(applyClimbEnvelope(entry, startKm, endKm))
    })

    await preview(traceId, edits)
  }

  /**
   * Applique localement une borne déplacée, sans appel backend.
   *
   * Appelée à chaque déplacement du pointeur : la carte et les cartes de
   * montée suivent immédiatement, avec les métriques recalculées depuis le
   * profil courant. Le backend reprend la main au relâchement.
   */
  function draftClimbBound(
    climbId: number,
    handle: ClimbHandle,
    km: number,
  ): void {
    const current = file.value
    if (!current) return

    const climb = current.climbs.find(entry => entry.id === climbId)
    if (!climb || climb.valide) return

    const lastPoint = current.profile[current.profile.length - 1]
    const totalKm = lastPoint
      ? lastPoint.d / 1000
      : current.trace.totalDistanceM / 1000
    const snapped = nearestDistanceKm(traceDistances.value, km)
    const constrained = constrainClimbBound(
      current.climbs,
      climbId,
      handle,
      snapped,
      totalKm,
    )

    boundsDraft.value = {
      climbId,
      startKm: handle === 'valley' ? constrained : climb.startKm,
      endKm: handle === 'summit' ? constrained : climb.endKm,
    }
  }

  /** Abandonne l'aperçu local (relâchement sans modification, annulation). */
  function clearClimbDraft(): void {
    boundsDraft.value = null
  }

  /** Enregistre les montées courantes ; le backend met à jour `updatedAt`. */
  async function save(traceId: string): Promise<void> {
    const current = file.value
    if (!current) return

    saving.value = true
    try {
      const climbs = current.climbs.map(climbToEdit)
      file.value = await invoke<AltimetrieFile>('altimetrie_save', {
        traceId,
        climbs,
        ...variantArgs(),
      })
      dirty.value = false
      // `altimetrie_save` pose le drapeau dans le registre : c'est la
      // validation de l'opérateur, qu'elle passe par « Valider » ou
      // « Sauvegarder ».
      validated.value = true
    } finally {
      saving.value = false
    }
  }

  /** Prochain identifiant de montée disponible. */
  function nextClimbId(climbs: AltimetrieClimb[]): number {
    return climbs.reduce((max, climb) => Math.max(max, climb.id), 0) + 1
  }

  /** Prochain identifiant de groupe séparé disponible. */
  function nextGroupId(climbs: AltimetrieClimb[]): number {
    return (
      climbs.reduce((max, climb) => Math.max(max, climb.groupId ?? 0), 0) + 1
    )
  }

  /**
   * Supprime une montée.
   *
   * Un membre d'un groupe séparé est retiré seul ; si le groupe tombe sous deux
   * membres, le dernier membre redevient une montée simple.
   */
  async function deleteClimb(
    traceId: string,
    climbId: number,
  ): Promise<void> {
    const current = file.value
    if (!current) return

    const target = current.climbs.find(climb => climb.id === climbId)
    if (!target) return

    const remaining = current.climbs
      .filter(climb => climb.id !== climbId)
      .map(climbToEdit)

    if (target.groupId != null) {
      const siblings = remaining.filter(
        climb => climb.groupId === target.groupId,
      )
      if (siblings.length < 2) {
        for (const sibling of siblings) {
          sibling.groupId = null
          sibling.isSeparated = false
        }
      }
      // La composition du groupe a changé : ses membres redeviennent à examiner.
      for (const sibling of siblings) sibling.valide = false
    }

    await preview(traceId, remaining)
    if (selectedClimbId.value === climbId) {
      selectedClimbId.value = null
    }
  }

  /**
   * Sépare une montée fusionnée en ses sous-montées.
   *
   * Les membres partagent un nouveau `groupId` et portent `isSeparated` ;
   * leurs bornes sont celles des `mergedParts` conservées par le backend.
   */
  async function splitClimb(
    traceId: string,
    climbId: number,
  ): Promise<void> {
    const current = file.value
    if (!current) return

    const target = current.climbs.find(climb => climb.id === climbId)
    if (!target || !target.isMerged || !target.mergedParts) return

    const parts = target.mergedParts.filter(
      part => part.endKm > part.startKm,
    )
    if (parts.length < 2) return

    const groupId = nextGroupId(current.climbs)
    let nextId = nextClimbId(current.climbs)
    const members: AltimetrieClimbEdit[] = parts.map(part => ({
      id: nextId++,
      startKm: part.startKm,
      endKm: part.endKm,
      isMerged: false,
      isSeparated: true,
      groupId,
      mergedParts: null,
      fallback: false,
      // Une séparation crée des éléments neufs : à examiner.
      valide: false,
      originKey: part.originKey ?? null,
    }))

    const edits = current.climbs
      .filter(climb => climb.id !== climbId)
      .map(climbToEdit)
    edits.push(...members)

    await preview(traceId, edits)
    selectedClimbId.value = members[0].id
  }

  /**
   * Refusionne les membres d'un groupe séparé en une montée fusionnée.
   *
   * L'identifiant du premier membre est conservé ; les bornes courantes de
   * chaque membre deviennent les `mergedParts` de l'entrée fusionnée.
   */
  async function mergeClimb(
    traceId: string,
    climbId: number,
  ): Promise<void> {
    const current = file.value
    if (!current) return

    const target = current.climbs.find(climb => climb.id === climbId)
    if (!target || !target.isSeparated || target.groupId == null) return

    const groupId = target.groupId
    const members = current.climbs
      .filter(climb => climb.groupId === groupId)
      .sort((a, b) => a.startKm - b.startKm)
    if (members.length < 2) return

    const mergedId = members[0].id
    const merged: AltimetrieClimbEdit = {
      id: mergedId,
      startKm: members[0].startKm,
      endKm: members[members.length - 1].endKm,
      isMerged: true,
      isSeparated: false,
      groupId: null,
      mergedParts: members.map(member => ({
        startKm: member.startKm,
        endKm: member.endKm,
        originKey: member.originKey ?? null,
      })),
      fallback: false,
      // Une fusion crée un élément neuf : à examiner.
      valide: false,
    }

    const edits = current.climbs
      .filter(climb => climb.groupId !== groupId)
      .map(climbToEdit)
    edits.push(merged)

    await preview(traceId, edits)
    selectedClimbId.value = mergedId
  }

  /**
   * Fusionne une montée avec la **précédente** de la liste.
   *
   * Même logique que la fusion de tunnels : la montée fusionnée conserve les
   * bornes des deux montées comme `mergedParts`, ce qui la rend **séparable**
   * ensuite. Réservée aux montées non séparées — un membre d'un groupe séparé
   * se refusionne par `mergeClimb`. Une montée validée peut être fusionnée : le
   * résultat repart à `valide = false`, comme les membres d'un tunnel fusionné.
   *
   * Édition de proposition : `preview` met à jour l'analyse sans écrire le
   * fichier, la sauvegarde reste explicite.
   */
  async function mergeWithPreviousClimb(
    traceId: string,
    climbId: number,
  ): Promise<void> {
    const current = file.value
    if (!current) return

    const index = current.climbs.findIndex(climb => climb.id === climbId)
    if (index <= 0) return

    const target = current.climbs[index]
    const previous = current.climbs[index - 1]
    if (!target || !previous) return
    if (target.isSeparated || previous.isSeparated) return

    /** Parties d'une montée : ses sous-montées, ou sa propre bornée. */
    const partsOf = (climb: AltimetrieClimb): AltimetrieMergedPartEdit[] =>
      climb.mergedParts && climb.mergedParts.length > 0
        ? climb.mergedParts.map(part => ({
            startKm: part.startKm,
            endKm: part.endKm,
            originKey: part.originKey ?? null,
          }))
        : [
            {
              startKm: climb.startKm,
              endKm: climb.endKm,
              originKey: climb.originKey ?? null,
            },
          ]

    const mergedId = previous.id
    const merged: AltimetrieClimbEdit = {
      id: mergedId,
      startKm: previous.startKm,
      endKm: target.endKm,
      isMerged: true,
      isSeparated: false,
      groupId: null,
      mergedParts: [...partsOf(previous), ...partsOf(target)],
      fallback: false,
      // Une fusion crée un élément neuf : à examiner.
      valide: false,
      originKey: null,
    }

    const edits = current.climbs
      .filter(climb => climb.id !== previous.id && climb.id !== target.id)
      .map(climbToEdit)
    edits.push(merged)

    await preview(traceId, edits)
    selectedClimbId.value = mergedId
  }

  /** Crée une montée manuelle entre deux kilomètres. */
  async function createClimb(
    traceId: string,
    startKm: number,
    endKm: number,
  ): Promise<void> {
    const current = file.value
    if (!current) return

    const id = nextClimbId(current.climbs)
    const edit: AltimetrieClimbEdit = {
      id,
      startKm,
      endKm,
      isMerged: false,
      isSeparated: false,
      groupId: null,
      mergedParts: null,
      fallback: false,
      valide: false,
      originKey: null,
    }

    const edits = current.climbs.map(climbToEdit)
    edits.push(edit)

    await preview(traceId, edits)
    selectedClimbId.value = id
  }

  /** Sélectionne une montée (ou désélectionne avec `null`). */
  function selectClimb(id: number | null): void {
    selectedClimbId.value = id
  }

  /**
   * Renseigne la grille d'accrochage : les distances cumulées des points de la
   * trace, dans la métrique du backend (haversine 2D sur les points bruts).
   */
  function setTraceDistances(distances: number[]): void {
    traceDistances.value = distances
  }

  /**
   * Bascule le marqueur d'examen d'une montée et l'**enregistre aussitôt**.
   *
   * Le marqueur n'attend pas « Valider » : l'icône du circuit avance à chaque
   * validation individuelle. Le backend persiste le fichier sans poser
   * `altimetrie_validated` ; les bornes éventuellement éditées suivent.
   * Une montée validée voit ses bornes gelées jusqu'à son invalidation.
   */
  async function toggleClimbValidated(
    traceId: string,
    climbId: number,
  ): Promise<void> {
    const current = file.value
    if (!current || saving.value) return
    const climb = current.climbs.find(entry => entry.id === climbId)
    if (!climb) return

    const climbs = current.climbs.map(entry =>
      entry.id === climbId ? { ...entry, valide: !entry.valide } : entry,
    )
    // Affichage immédiat ; le retour du backend fait foi.
    file.value = { ...current, climbs }
    saving.value = true
    try {
      file.value = await invoke<AltimetrieFile>(
        'altimetrie_save_examination',
        {
          traceId,
          climbs: climbs.map(climbToEdit),
          ...variantArgs(),
        },
      )
      dirty.value = false
    } catch (error) {
      file.value = current
      throw error
    } finally {
      saving.value = false
    }
  }

  /**
   * Relit l'analyse sur disque, sans détection.
   *
   * Appelée quand le GPX a été réécrit (lissage d'altitude des tunnels) ou que
   * la détection des tunnels a rétabli ses valeurs : le backend a régénéré
   * `altimetrie.json`, et le profil affiché doit suivre. Les modifications de
   * montées en cours sont abandonnées — elles ne décrivent plus la trace.
   *
   * `validated` vient du registre (`altimetrie_validated`), seul juge de
   * l'état : une régénération le repose à `false`.
   */
  async function reload(
    traceId: string,
    persistedValidated = false,
    source: TraceVariant = 'main',
  ): Promise<void> {
    variant.value = source
    const next = await invoke<AltimetrieFile | null>('altimetrie_load', {
      traceId,
      ...variantArgs(),
    })
    if (!next) return

    file.value = next
    dirty.value = false
    selectedClimbId.value = null
    boundsDraft.value = null
    validated.value = persistedValidated
  }

  /** Réinitialise l'état à la sortie de la vue. */
  function reset(): void {
    file.value = null
    loading.value = false
    saving.value = false
    dirty.value = false
    validated.value = false
    selectedClimbId.value = null
    boundsDraft.value = null
    traceDistances.value = []
    variant.value = 'main'
  }

  return {
    // État
    file,
    loading,
    saving,
    dirty,
    validated,
    selectedClimbId,
    traceDistances,
    variant,
    // Getters
    displayFile,
    climbs,
    selectedClimb,
    validatedClimbCount,
    // Actions
    loadOrDetect,
    detect,
    reload,
    preview,
    updateClimbBound,
    draftClimbBound,
    clearClimbDraft,
    save,
    deleteClimb,
    splitClimb,
    mergeClimb,
    mergeWithPreviousClimb,
    createClimb,
    selectClimb,
    toggleClimbValidated,
    setTraceDistances,
    reset,
  }
})
