// Libellés de la restitution des passages multiples.
//
// La représentation d'un segment se lit sur son emprunt de **référence** : sa
// longueur et son début. Les autres emprunts n'en sont que les répétitions, et
// n'affichent donc que leur propre début.
//
// Fonctions pures, sans dépendance UI : la liste des segments et la fenêtre
// d'action affichent les mêmes libellés, ils sont donc écrits une seule fois.
// Les valeurs sortent en français (`fr-FR`) — virgule décimale et séparateur de
// milliers — comme le reste de l'application.

import type { MultiridePassage } from '../../stores/multiride'

/**
 * Bornes d'un emprunt en cours d'édition.
 *
 * Des numéros de points de trace (1-based) : c'est la forme même du contrat de
 * fichier, et celle que la commande d'édition attend. Le brouillon ne porte que
 * ce que l'utilisateur a désigné ; kilomètres et coordonnées sont recalculés
 * côté Rust.
 */
export interface MultirideBoundsDraft {
  /** Numéro de l'emprunt édité dans son segment. */
  passage: number
  startPoint: number
  endPoint: number
}

/** Emprunt dont les bornes sont en cours d'édition. */
export interface MultirideEditTarget {
  segment: number
  passage: number
}

/** Une position ou une longueur en kilomètres : « 11,07 km ». */
export function formatKm(km: number): string {
  return `${km.toLocaleString('fr-FR', {
    minimumFractionDigits: 2,
    maximumFractionDigits: 2,
  })} km`
}

/** Une plage de points de trace : « n°120 → n°340 ». */
export function formatPointRange(startPoint: number, endPoint: number): string {
  return `n°${startPoint} → n°${endPoint}`
}

/** Le début d'un emprunt : « début 51,37 km ». */
export function formatStart(km: number): string {
  return `début ${formatKm(km)}`
}

/**
 * En-tête d'un segment : « Segment 2 : 11,07 km — début 7,62 km ».
 *
 * La longueur et le début sont ceux de l'emprunt de référence. Sans référence
 * — état inexploitable, aucun emprunt de référence dans le segment —, seul le
 * numéro est rendu, plutôt qu'un libellé à trous.
 */
export function formatSegmentTitle(
  segment: number,
  reference: MultiridePassage | null,
): string {
  if (!reference) return `Segment ${segment}`
  return `Segment ${segment} : ${formatKm(reference.longueurKm)} — ${formatStart(reference.kmEntree)}`
}
