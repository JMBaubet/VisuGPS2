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
- **Éléments identiques** : une montée, un tunnel (ou groupe) ou un segment
  Multiride est identique à son homologue quand ils portent la **même clé
  d'origine** (`originKey`), calculée à la détection et conservée par les
  éditions. Les fichiers antérieurs sans clé retombent sur la comparaison des
  **deux extrémités à ≤ 1 m**, en coordonnées résolues sur les traces (jamais en
  kilomètres, qu'un déport amont décale).
- **Héritage** : la principale fait foi. Ses **validations, modifications de
  bornes, suppressions, fusions et séparations** sont recopiées sur les éléments
  équivalents de l'alternative, qui restent verrouillés en édition. Les
  suppressions faites **avant** la création sont propagées par **tombstones**.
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

## 4bis. Synchronisation principale → alternative

- **Clés d'origine** : `cl:…` (montée), `tn:…` (tunnel), `mp:…` (emprunt
  Multiride), `mr:…` (segment) ; les fusions produisent `clm:[…]` pour les
  montées et `mrm:…` pour les segments fusionnés. Elles sont conservées par
  toutes les éditions ; une fusion de montées porte les clés de ses parties.
- **Tombstones** : `deletedOriginKeys` dans `altimetrie.json` et `tunnels.json`
  conserve les clés des éléments supprimés dans la principale ; la génération
  de l'alternative les retire. Une clé redétectée efface son tombstone.
- **Moteur** (`gpx_alternative/sync.rs`) : recopie `valide`, projette les bornes
  par coordonnées (tolérance 5 m), supprime sur tombstone, propage fusions et
  séparations, et détache en « orphelin » (clé vide) un élément dont la clé a
  disparu sans suppression. Les tunnels synchronisés reçoivent leur lissage
  d'altitude sur le GPX alternatif et l'altimétrie alternative est régénérée.
- **Déclencheurs** : après chaque écriture de la principale (sauvegardes,
  détections, gestes Multiride), après la **publication** de l'alternative
  (pull initial), après la détection des tunnels alternatifs, et par la commande
  défensive `alternative_sync` à l'ouverture des vues de l'alternative.
- La **validation globale** d'une analyse n'est jamais recopiée : elle reste
  propre à chaque source.

## 5. Sélecteur de source dans les vues d'analyse

Altimétrie, Multiride et la fenêtre Communes proposent les onglets/toggle
**Principale / Alternative** (affichés seulement si un GPX alternatif est
publié). La source est portée par `?variant=alternative` ; elle recharge les
points, la géométrie, l'analyse et les statuts de la variante.

### Altimétrie

- Montées et groupes de tunnels **identiques** à la principale :
  cartes verrouillées (cadenas, validation héritée affichée en lecture seule,
  « Identique à la trace principale — validation et modifications héritées »),
  bornes figées, exclus du compteur `x/y`.
  Les éléments propres restent éditables.
- La sauvegarde valide l'analyse alternative (`AlternativeMeta`).

### Multiride

- Détection propre à l'alternative (`alternative/multiride.json`, GPX
  alternatif), gestes et validation variante.
- Les segments **identiques** reçoivent les **verdicts, bornes et fusions** de
  la principale et sont verrouillés en conséquence (cadenas, gestes désactivés).
  Cliquer sur un segment hérité le met en évidence mais **n'ouvre pas** la
  fenêtre d'action : il n'y a aucun geste à y proposer.
- Chaque verdict est écrit immédiatement ; quand **tous** les segments de
  l'alternative sont jugés (hérités compris), la détection est validée
  automatiquement et sa barrière s'ouvre. Aucune modale de sauvegarde n'est
  affichée à l'achèvement, à la sortie ou à la bascule de source.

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
- Synchronisation **alternative → principale** : elle n'existe pas, la
  principale fait foi.
- Propagation de la validation globale des analyses : elle reste propre à
  chaque source.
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
