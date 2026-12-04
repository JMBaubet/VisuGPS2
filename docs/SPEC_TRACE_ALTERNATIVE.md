# Trace alternative — spécification fonctionnelle

## 1. Objectif

Permettre de dériver d'une trace principale **propre** (`audit_status = "clean"`)
une **trace alternative** par déports de départ/arrivée et portions remplacées,
sans modifier la trace principale, et d'exploiter ensuite cette alternative
comme une trace à part entière : GPX, analyses (altimétrie, tunnels, communes,
multiride), keyframes et édition caméra.

L'alternative sert notamment à comparer deux itinéraires possibles avant de
choisir celui qui sera visualisé.

## 2. Décisions actées

- **Branche** : `feature/trace-alternative`.
- **Rattachement** : l'alternative vit dans `traces/{trace_id}/alternative/`.
  Elle n'a pas d'entrée de registre propre ; sa méta `alternative`
  (`AlternativeMeta`) est portée par la trace principale. Supprimer la trace
  principale supprime le dossier, donc l'alternative.
- **Base** : le GPX principal **sur disque**. L'entrée en mode alternative est
  refusée si la session principale porte des modifications non appliquées.
- **Cycle de vie** : la réécriture du GPX principal (`audit_validate`) et le
  retour à auditer (`audit_revert`) suppriment l'alternative, ses analyses et ses
  keyframes.
- **Zéro modification** : supprimer la dernière modification d'une alternative
  publiée ouvre une confirmation de suppression du GPX et de ses analyses ; sans
  GPX publié, l'état est effacé et le mode quitté.
- **Éléments identiques** : une montée ou un groupe de tunnels de l'alternative
  est identique à celui de la principale quand ses **deux extrémités coïncident à
  ≤ 1 m**, en coordonnées résolues sur les traces (jamais en kilomètres, qu'un
  déport amont décale).
- **Publication** : génère GPX, GeoJSON, stats, hash, altimétrie et multiride
  alternatifs ; communes et tunnels sont demandés ensuite par les files du front.

## 3. Stockage

```text
traces/{trace_id}/
└── alternative/
    ├── alternative.json   # état éditable (source de vérité)
    ├── alternative.gpx    # GPX publié
    ├── trace.geojson
    ├── altimetrie.json | tunnels.json | communes.json | multiride.json
    ├── keyframes_169.json
    └── keyframes_43.json
```

`alternative.json` porte `version`, `traceId`, `baseHash`, `updatedAt`,
`publishedAt`, `publishedStateHash` (SHA256 de `points + edits` au moment de la
publication, d'où `needsPublish` sans dépendre de l'horloge), `points`
(`AuditPoint[]`) et `edits` (`TraceEdit[]`).

`AlternativeMeta` (registre) porte la distance publiée, `gpxHash`, `dplusM`,
`publishedAt`, `updatedAt` et les états des analyses : `altimetrieValidated`,
`altimetrieClimbCount`, `tunnelsStatus`, `tunnelsCount`, `communesStatus`,
`multirideStatus`, `multirideComplete`.

## 4. Vue Audit

- Les onglets **Principale / Alternative** en tête de colonne (trace `clean`)
  remplacent l'ancien bouton « Créer une trace alternative ».
- En mode alternative, la session principale est mise de côté ; seules les
  modifications de l'alternative sont listées, avec une carte de tête résumant
  distance et D+ estimé. Le bouton **Créer / Recréer le GPX** est le seul de la
  carte — la sortie du mode passe par l'onglet Principale — et passe en **vert**
  dès que des modifications restent à publier. À sa gauche s'affiche, en
  **rouge**, « Modifications non publiées », ou, une fois le GPX à jour, la date
  de publication en **vert** sur deux lignes (« GPX publié le : » puis la date).
  Quitter la vue avec des modifications non publiées ouvre une modale
  (**Rester** / **Quitter sans publier**) : l'état est persisté, mais le GPX et
  ses analyses restent à la dernière publication.
- La carte superpose :
  - la trace **principale en bleu** ;
  - les **portions** de l'alternative en **bleu ciel** (`#4FC3F7`) ;
  - les déports du **départ** en **vert clair** (`#81C784`) et de l'**arrivée**
    en **rouge clair** (`#E57373`), sur leur nouveau tracé ;
  - les pins des extrémités alternatives dans ces teintes claires.
- La publication persiste l'état, publie le GPX, recharge le registre, invalide
  la géométrie alternative, puis demande les communes et tunnels de
  l'alternative.

## 5. Sélecteur de source dans les vues d'analyse

Altimétrie, Multiride et la fenêtre Communes proposent les onglets/toggle
**Principale / Alternative** (affichés seulement si un GPX alternatif est
publié). La source est portée par `?variant=alternative` ; elle recharge les
points, la géométrie, l'analyse et les statuts de la variante.

### Altimétrie

- Montées et groupes de tunnels **identiques** à la principale (1 m) :
  cartes verrouillées (cadenas, « Identique à la trace principale — validation
  héritée »), bornes figées, exclus du compteur `x/y` et de la proposition
  d'enregistrement. Les éléments propres restent éditables.
- La sauvegarde valide l'analyse alternative (`AlternativeMeta`).

### Multiride

- Détection propre à l'alternative (`alternative/multiride.json`, GPX
  alternatif), gestes et validation variante.
- L'alternative **n'hérite pas** des fusions/validations de la principale.
- La validation alternative lève sa propre barrière et revient à l'accueil.

### Communes

- Lecture, recalcul et reset variante ; résumé et ratio calculés sur
  `AlternativeMeta.distance_m`.

## 6. Circuit et édition caméra

- Trace alternative publiée :
  - l'icône d'accès Audit devient `mdi-source-branch` (mêmes couleurs,
    navigation et verrou) ;
  - le bouton Éditer ouvre un menu **« Éditer la trace principale » /
    « Éditer la trace alternative »** ;
  - le volet Info ajoute une ligne **« Trace alternative »** (distance, D+
    lissé, « D+ — » si l'altimétrie manque).
- L'alternative a ses propres `alternative/keyframes_{169,43}.json`. L'édition
  caméra de l'alternative :
  - exige un GPX alternatif publié et une principale `clean` (défense) ;
  - applique la barrière Multiride de l'alternative
    (`/multiride?traceId=…&variant=alternative`) ;
  - n'applique aucune barrière d'audit ni d'altimétrie ;
  - titre suffixé « · alternative ».
- Une publication invalide les keyframes alternatifs (géométrie changée) ; le
  lissage des tunnels alternatifs les conserve (coordonnées inchangées).

## 7. Hors périmètre

- Aucune seconde entrée de registre ni fichier plat `*_alt`.
- Aucune recette d'éditions rejouée à la volée depuis la principale : l'état
  alternatif est une trace de travail complète.
- Pas d'héritage des passages multiples de la principale : la détection
  alternative est autonome.
- Le progress de l'édition alternative n'est pas reporté sur la couleur du
  bouton Éditer de Circuit (celle-ci reste celle de la principale).

## 8. Vérifications

- Rust : état et publication, suppression et réconciliation, chemins variantes,
  keyframes variantes, identité 1 m, cycle de vie principal (tests unitaires
  par module) ; `cargo check`, `cargo test`.
- Front : `npx vue-tsc --noEmit` après chaque étape ; scénarios manuels —
  création, édition, publication, republication, suppression de la dernière
  modification, réécriture principale, bascule de source dans les trois vues,
  éléments hérités, édition caméra alternative et barrière Multiride.
