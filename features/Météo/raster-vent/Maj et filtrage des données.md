# Besoin
J'ai beaucoup réfléchi  sur mon besoin et sur le résultat que je voudrais .
On va donc tout reprendre à Zero pour mon besoin, mais avec des certitudes.

J'ai besoin de créer le pipeline suivant ; 
- 1) Captation des données et mise à jour au format GRIB2
- 2) Filtrages de la couverture et des paramètres pour la génération des fichiers NetCDF
- 3) Transfert des fichiers NetCDF vers mapbox
- 4) Visualisation sur la cartographie.

Les points 1, 2 et 3 vont se dérouler sur un serveur sous Ubuntu sur lequel python 3.12.3 est installé.

# Captation des données et mises à jour

Les données récupérées seront au format GRIB2. En fonction de l'éloignement de la prévision et de la précision souhaitée on aura pas les mêmes besoins. 
Jusqu'à J + 4 on privilégiera les données ARPEGE car elle sont plus fines. Pour les échéances au delà de  J + 4 et jusqu'à J + 7 il faudra se tourner vers ECMWF IFS Open Data – Centre européen

## Données à J + 4 
On devra récupérer les données Données modèle ARPEGE - Résolution 0,1°, pour les créneaux horaires de J + 1  de 06h00 UTC  (Paris) à 18h00 UTC  par défaut (soit 08h00 20h00 Loc en été et 07h00 19h00 loc en hiver), sachant que ces données sont disponibles pour les 102 heures à venir.

## Données de J + 5 à J + 7
ECMWF IFS Open Data – Centre européen
Source recommandée pour la planification à moyen terme.

Documentation :
https://www.ecmwf.int/en/forecasts/datasets/open-data

Pour la récupération de ces données, il faut préciser le besoin pour ne pas devoir télécharger des Go 
Les paramètres concernent : 
- le temporelle : J + 5 à J + 7
- les données vents au sol et à différents niveaux
- nébulosité
- precipitation
- ...


## Activation de la récupération
La récupération des données doit se faire de manière autonome, via par exemple une crontab pour le déclenchement. Ensuite il n'est pas utile de devoir récupérer systématiquement les données, mais seulement en cas de besoin. 
Pour cela il faut prévoir une API, qui doit nous permettre d'activer ou pas la récupération, de prioriser le transfert des datas en fonction de la date cible. Par défaut on commence par récupérer les donéee ARPEGE pour J+1 puis J+2 etc. jusquà J+4, et pour les tranches horaire de 06h00 UTC à 18h00 UTC.


Pour le paramétrage je propose d'avoir un service http, sur lequel on doit avoir : 
Pour informaion Les heures de disponibilité de la mise à jour des données sur  météo.data.gouv.fr **03h50 10h35, 15h25 et 22h35 UTC**. 
Si nécessaire on utilisera ces heures dans la crontab si le déclement se fait via celle ci. 
Une time en Heure locale locale commençant à 00h00 locale du jour J et allant jusqu'au 102 heures suivant la dernière mise à jour. Sur cette timeline on aura également un repère sur l'heure actuelle. Les données sont regroupées dans les fichier par tranche de 12h00 donc si on veut les tranche 07h 19h ou 08h 20h en fonction de la saison il faudra rapatrier un ou deux fichiers par date en fonction de l'heure de la dernière mise à jour. 

## Les types de données
📦 Contenu détaillé de chaque paquet

### Paquets de Surface (SP)

SP1 – Paramètres courants : Contient les variables de base comme la pression au niveau de la mer (P(mer)), le vent à 10 m (U, V, DD, FF et les rafales), la température à 2 m (T(2m)), l'humidité à 2 m (HU(2m)), la nébulosité totale (NEBUL), les précipitations (PRECIP), la neige (NEIGE) et le flux solaire (FLSOLAIRE_D).
SP2 – Paramètres additionnels : Complète le SP1 avec des champs comme l'altitude, la pression et la température au sol, la vapeur d'eau intégrée (COLONNE_VAPO), la nébulosité par étage (NEBBAS, NEBHAU, NEBMOY), l'énergie convective disponible (CAPE_INS), les températures min/max à 2 m (TMIN, TMAX), le point de rosée (TD(2m)) et l'humidité spécifique (Q(2m)).

### Paquets Isobares (IP)

IP1 – Paramètres courants : Fournit les champs de base sur les niveaux isobares : la température (T), l'humidité relative (HU), les composantes du vent (U, V) et le géopotentiel (Z).
IP2 – Paramètres additionnels : Ajoute le point de rosée (TD), l'humidité spécifique (Q), la direction et la force du vent (DD, FF), ainsi que la vitesse verticale (VV).
IP3 – Paramètres additionnels (2) : Se concentre sur les champs liés aux nuages et à la turbulence : teneur en eau liquide des nuages (CLD_WATER), teneur en glace nuageuse (CIWC), fraction nuageuse (CLD_FRACT) et énergie cinétique turbulente (TKE).
IP4 – Paramètres additionnels (3) : Contient des champs plus spécifiques comme le vent et le géopotentiel sur des niveaux de tropopause (ISO_TP), la température potentielle (TP), les températures TA et TB, et l'eau précipitable totale (TPW).

### Paquets de Hauteur (HP)

HP1 – Paramètres courants : Inclut la température (T), l'humidité relative (HU), le vent (U, V, DD, FF) et la pression (P) sur une série de niveaux de hauteur.
HP2 – Paramètres additionnels : Complète le HP1 avec le point de rosée (TD), l'humidité spécifique (Q), le géopotentiel (Z), la fraction nuageuse (CLD_FRACT), la turbulence (TKE) et les contenus en eau liquide/glace des nuages (CLD_WATER, CIWC).




----

# Annexe A : GRIB2 et NetCDF : Spécifications et Outils pour la Météorologie

## Table des matières

1. [Spécifications du format GRIB2](#spécifications-du-format-grib2)
2. [Outils Python et Rust pour filtrer et convertir en NetCDF](#outils-python-et-rust-pour-filtrer-et-convertir-en-netcdf)
3. [Spécifications du format NetCDF](#spécifications-du-format-netcdf)

---

## Spécifications du format GRIB2

GRIB2 (*General Regularly-distributed Information in Binary form*, Edition 2) est le standard international de l'OMM pour l'échange de données météorologiques quadrillées. C'est un format binaire **orienté table** : les métadonnées sont encodées sous forme de valeurs entières dont la signification est définie dans des tables de codes publiées par l'OMM.

### Structure d'un message GRIB2

Un message GRIB2 est **basé sur des enregistrements** : il contient généralement un seul paramètre (ex. température), sur un seul niveau (ex. 500 hPa), pour une seule échéance et un seul membre d'ensemble, avec l'ensemble complet de ses métadonnées.

Un message GRIB2 est composé de **9 sections** :

| Section | Nom | Rôle |
|---|---|---|
| **0** | Indicator Section | Identifie le message comme GRIB et indique l'édition (2) |
| **1** | Identification Section | Informations générales (centre émetteur, date/heure de référence, type de données) |
| **2** | Local Use Section (optionnelle) | Métadonnées spécifiques au centre émetteur, sans affecter la structure officielle |
| **3** | Grid Definition Section | Définit la grille spatiale (projection, résolution, coordonnées). **Basée sur un template** |
| **4** | Product Definition Section | Décrit le produit (paramètre, niveau, échéance, traitement statistique). **Basée sur un template** |
| **5** | Data Representation Section | Indique comment les données sont encodées et compressées. **Basée sur un template** |
| **6** | Bit-map Section (optionnelle) | Indique les points de grille où la donnée est manquante |
| **7** | Data Section | Contient les valeurs des données elles-mêmes, compressées |
| **8** | End Section | Marque la fin du message ("7777") |

L'utilisation de **templates** pour les sections 3, 4 et 5 est un point clé : elle permet d'adapter la structure du message à des produits spécifiques et rend le format flexible et extensible. Les templates, comme les tables de codes, sont publiés par l'OMM et peuvent être étendus.

### Caractéristiques clés de GRIB2

- **Compression avancée** : GRIB2 intègre des méthodes de compression sophistiquées, comme l'algorithme **CCSDS** (recommandé par le WMO pour la compression sans perte), qui peuvent réduire significativement la taille des fichiers.
- **Messages multi-champs** : GRIB2 permet, de manière optionnelle, de regrouper plusieurs champs dans un seul message, bien que cette fonctionnalité ne soit pas toujours utilisée par tous les centres.
- **Richesse des métadonnées** : GRIB2 offre une description beaucoup plus fine du contenu des données que les éditions précédentes, avec une précision accrue des coordonnées (microdegré) et une gestion des données modernes (prévisions d'ensemble, probabilités, données radar/satellite).

---

## Outils Python et Rust pour filtrer et convertir en NetCDF

Pour préparer des données GRIB2 en vue d'une visualisation avec MapBox, il est courant de les filtrer (par zone géographique, par variable, par échéance) puis de les convertir au format NetCDF, qui est plus facilement exploitable par les outils de cartographie.

### 🐍 Outils Python

1. **ecCodes (ECMWF)** : La bibliothèque de référence pour décoder et encoder les fichiers GRIB. Elle fournit une API Python (`import eccodes`) et des outils en ligne de commande. L'outil **`grib_to_netcdf`** permet une conversion directe, à condition que les champs GRIB soient sur une grille régulière.
2. **cfgrib + xarray** : `cfgrib` est un backend pour `xarray` qui utilise ecCodes pour lire les fichiers GRIB. Il permet de charger les données dans des `DataArray` xarray, facilitant ainsi le filtrage spatial et temporel avant une exportation en NetCDF.
3. **Metview** : Développé par le CEPMMT, Metview offre une interface Python puissante pour examiner, filtrer, recadrer et regriller les données GRIB, avec un support natif pour NetCDF.
4. **WxData** : Un package Python et un outil CLI qui facilite la création de pipelines ETL pour les données météorologiques, avec un support explicite pour la conversion **GRIB2 → NetCDF**.
5. **Herbie** : Un package Python qui fournit un wrapper pour `wgrib2`, permettant de créer des sous-ensembles régionaux de fichiers GRIB2. Il peut être utilisé pour filtrer les données avant conversion.
6. **Zyra (formerly DataVizHub)** : Offre des fonctions de chargement et de sous-ensemble (spatial et temporel) pour les fichiers GRIB2 et NetCDF, avec `cfgrib` et `pygrib` comme backends par défaut pour le GRIB2.
7. **PyGRIB** : Une interface Python pour lire et écrire des données GRIB, souvent utilisée pour un accès direct aux messages GRIB.

### 🦀 Outils Rust

1. **gribx** : Un lecteur/écrivain GRIB1/GRIB2 en **Rust pur** pour NumPy et xarray. Il est sans dépendance à `libeccodes` à l'exécution et offre des fonctionnalités avancées : filtrage (`filter_grib`), catalogage paresseux (`LazyGribCatalog`), extraction de polygones (`extract_polygon`) et écriture en GRIB compressé. Il peut être utilisé depuis Python via `pip install gribx`.
2. **gribberish** : Une crate Rust pour lire les fichiers GRIB1 et GRIB2. Elle dispose également de bindings Python pour une utilisation avec `xarray`.
3. **fieldglass** : Une crate Rust qui lit les formats GRIB (éditions 1 et 2), NetCDF (classique et NetCDF-4) et Zarr. Elle permet d'ouvrir et d'interroger des données météorologiques de manière unifiée.
4. **grib-rs** : Un parseur de format GRIB pour Rust, utile pour l'analyse syntaxique des messages GRIB.
5. **korp-collectors** : Un projet Rust qui inclut un collecteur pour les modèles météorologiques (Copernicus CDS, DWD ICON) capable de décoder les en-têtes GRIB2 et NetCDF classique.
6. **eccodes-sys** : Fournit des bindings FFI bruts vers la bibliothèque C ecCodes, permettant d'utiliser ecCodes depuis Rust avec un support pour GRIB et NetCDF.

> **Note** : La conversion directe de GRIB2 vers NetCDF en Rust pur est moins mature que dans l'écosystème Python. Pour un pipeline de production, une approche courante consiste à utiliser un outil Rust (comme `gribx` ou `gribberish`) pour le filtrage et l'extraction rapide des données, puis à effectuer la conversion finale en NetCDF avec un outil Python (ecCodes, cfgrib/xarray) ou via une crate Rust comme `fieldglass` qui lit et écrit les deux formats.

---

## Spécifications du format NetCDF

Le format **NetCDF** (*Network Common Data Form*) est un standard de facto pour le stockage de données scientifiques multidimensionnelles, largement utilisé en météorologie et en océanographie. Il est développé et maintenu par l'**Unidata** (UCAR/NCAR).

### 🗂️ Vue d'ensemble : un modèle de données, plusieurs formats de fichier

Il est essentiel de distinguer le **modèle de données** (la façon dont l'information est structurée) du **format de fichier** (la façon dont les octets sont agencés sur le disque).

- **Le modèle de données NetCDF-3 (« classique »)** est simple et plat.
- **Le modèle de données NetCDF-4 (« enrichi »)** ajoute des fonctionnalités avancées (groupes, types de données supplémentaires, etc.).
- **Les formats de fichier** correspondants sont le **NetCDF classique** (et sa variante 64-bit offset) et le **NetCDF-4** (qui est basé sur HDF5).

Un fichier NetCDF-4 peut contenir des données structurées selon le modèle classique ou le modèle enrichi. On parle alors de **« NetCDF-4 classic model format »**.

### 📐 Le modèle de données NetCDF-3 (Classique)

Le modèle classique est volontairement minimaliste. Un fichier NetCDF-3 est composé de **trois types d'entités** :

1. **Les Dimensions (`dimensions`)** : Elles définissent les axes le long desquels les données sont organisées (ex. `time`, `latitude`, `longitude`, `level`). Une dimension a un nom et une longueur. **Une seule dimension** peut avoir une longueur **illimitée** (`UNLIMITED`), ce qui permet d'ajouter des enregistrements (par exemple, des pas de temps successifs) sans recopier tout le fichier.
2. **Les Variables (`variables`)** : Ce sont les tableaux de données eux-mêmes (ex. `temperature`, `pressure`). Une variable est définie par un **nom**, une **forme** (la liste des dimensions qu'elle utilise, comme `(time, level, lat, lon)`) et un **type de données**. Les variables peuvent partager des dimensions, ce qui indique qu'elles sont définies sur la même grille.
3. **Les Attributs (`attributes`)** : Ce sont des métadonnées associées soit à une variable (ex. `units = "K"` pour la température), soit au fichier dans son ensemble (les **attributs globaux**, comme l'institution productrice ou la date de création).

Le modèle classique ne supporte que **six types de données primitifs** : `char` (caractère), `byte` (entier 8 bits), `short` (entier 16 bits), `int` (entier 32 bits), `float` (flottant 32 bits) et `double` (flottant 64 bits).

### 🚀 Le modèle de données NetCDF-4 (Enrichi)

Le modèle NetCDF-4 lève les limitations du classique en introduisant notamment :

- **Les Groupes (`groups`)** : Un fichier possède un groupe racine non nommé, qui peut contenir des **sous-groupes nommés**. Cela permet d'organiser hiérarchiquement les données (par exemple, `/forecast/surface/temperature`), à la manière d'un système de fichiers.
- **Des types de données supplémentaires** : Le modèle enrichi compte **douze types primitifs** (ajout de `int64`, `unsigned byte`, `unsigned short`, `unsigned int`, `unsigned int64`, et `string`) et **quatre types définis par l'utilisateur** (`Enum`, `Opaque`, `Compound`, `VariableLength`).
- **Plusieurs dimensions illimitées** : Un fichier peut avoir plusieurs dimensions de longueur illimitée.
- **Des types de longueur variable** : Pour représenter des tableaux de taille irrégulière (*ragged arrays*).

### 💾 Format de fichier : Classique vs HDF5

- **Format NetCDF classique (et 64-bit offset)** : Le fichier est constitué d'un **en-tête** (contenant les métadonnées sur les dimensions, attributs et variables) suivi des **données** des variables. Ce format est simple mais peu flexible (pas de compression intégrée, espace de noms plat).
- **Format NetCDF-4** : Il est **basé sur la bibliothèque HDF5**. Un fichier NetCDF-4 est, en réalité, un fichier HDF5 qui utilise un sous-ensemble spécifique du modèle HDF5 pour garantir la compatibilité. Cette base HDF5 apporte des fonctionnalités performantes comme la **compression par variable**, le **stockage en blocs (chunking)** pour un accès efficace aux sous-ensembles, et la **possibilité de modifier le schéma** du fichier sans le recopier.

### 📏 Conventions CF : l'étape indispensable pour l'interopérabilité

Le format NetCDF, en lui-même, ne garantit pas que les données soient interprétables de manière universelle. C'est pourquoi la communauté scientifique utilise les **Conventions CF** (*Climate and Forecast*).

Ces conventions définissent un ensemble de règles pour nommer les variables, les dimensions et les attributs de manière standardisée. Par exemple, elles imposent que la variable de température soit nommée `air_temperature` (ou un nom standard), que son attribut `units` contienne une unité reconnue (comme `K`), et que les coordonnées soient définies de manière cohérente (`latitude`, `longitude`, `time`). **Un fichier NetCDF est dit « CF-compliant » lorsqu'il respecte ces règles**, ce qui est un prérequis pour qu'il soit exploitable par la plupart des outils météorologiques et de visualisation, y compris ceux qui alimentent MapBox.

En résumé, pour un usage météorologique, le **format NetCDF-4** est aujourd'hui le plus recommandé pour ses performances et sa flexibilité, et il doit être accompagné des **Conventions CF** pour garantir que les données seront correctement interprétées par les applications en aval.