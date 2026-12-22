# Rapport d'étape et cahier des charges
## Prototype de génération d'un raster de vent à altitude variable à partir d'ARPEGE EURAT01, puis intégration dans Mapbox

**Version :** 1.0  
**Date :** 21 décembre 2026  
**Statut :** EURAT01 retenu pour le prototype de faisabilité ; les références verticales et la présence effective des champs U/V multi-hauteurs restent à vérifier sur des fichiers GRIB réels.

---

# PARTIE A — RAPPORT D'ÉTAPE

## 1. Contexte et objectif

L'application Mapbox existe déjà. Elle affiche notamment des traces GPX, un profil altimétrique, le relief, un fond satellite, les groupes de cyclistes et des informations météorologiques calculées selon l'heure de départ, la vitesse du groupe, la position sur le parcours et l'altitude.

Le calcul de la météo le long du parcours est déjà développé. Il n'est pas dans le périmètre de ce chantier.

Le chantier porte sur la **récupération des champs de vent U/V, leur préparation en rasters numériques, puis leur affichage sous forme de particules animées dans Mapbox**.

Deux usages sont prévus :

### 1.1. Visualisation détaillée pour une sortie à J+1

- Fond satellite Mapbox avec relief.
- Champ de vent animé par particules.
- Prévisions horaires sur au moins les prochaines 24 heures.
- Vents disponibles à plusieurs hauteurs afin de tenir compte des cols et des parcours au-dessus de 2 000 m.
- Idéalement, un champ raster bidimensionnel dont l'altitude d'échantillonnage varie avec le profil du GPX.
- Une seule couche `raster-particle` par rendu de parcours, si le prototype confirme que cette approche est compatible avec les données et le fonctionnement de Mapbox.

### 1.2. Planification à J+1 / J+7

- Carte 2D des vents et de leur direction.
- Comparaison de plusieurs circuits et de plusieurs dates/heures.
- Affichage complémentaire des précipitations.
- Une résolution moins fine est acceptable.

## 2. Principe de fonctionnement des particules Mapbox

Les particules Mapbox sont pilotées par deux champs numériques :

- `U` : composante est-ouest du vent ;
- `V` : composante nord-sud du vent.

Les valeurs doivent être cohérentes en unités, coordonnées, orientation et référence temporelle. Les champs U et V ne doivent pas être remplacés par des flèches ou des points GeoJSON : Mapbox doit recevoir les valeurs raster numériques.

Le chemin d'intégration envisagé est :

1. Fichiers météo GRIB2.
2. Extraction et contrôle des champs U/V.
3. Traitement Python et création d'un NetCDF multidimensionnel.
4. Ingestion dans Mapbox Raster MTS comme source `rasterarray`.
5. Publication d'un Tileset.
6. Ajout d'une source `raster-array` et d'une couche `raster-particle` dans Mapbox GL JS.

Mapbox Raster MTS documente la prise en charge des formats GeoTIFF, GRIB et NetCDF pour les recettes `rasterarray`. Les limites documentées comprennent 20 Go par fichier source et 50 Go au total par source Tileset. Le format MRT conserve des valeurs numériques encodées ; le choix des paramètres `scale` et `offset` doit donc préserver une précision suffisante pour les composantes U/V.

Documentation :
- https://docs.mapbox.com/mapbox-tiling-service/raster/
- https://docs.mapbox.com/mapbox-tiling-service/raster/supported-file-formats/
- https://docs.mapbox.com/mapbox-tiling-service/examples/raster-mts-wind/
- https://docs.mapbox.com/mapbox-gl-js/example/raster-particle-layer/

## 3. Sources de données examinées

Les résolutions ci-dessous désignent tantôt la résolution native du modèle, tantôt le pas de la grille de distribution. Elles ne sont pas strictement comparables. Une grille de sortie plus fine qu'une maille native ne crée pas une information météorologique supplémentaire.

| Source | Résolution indicative | Couverture | Horizon / fréquence utile | Intérêt et limites pour le projet |
|---|---:|---|---|---|
| **ARPEGE EURAT01** | Grille régulière 0,1° ; environ 8–11 km selon la direction et la latitude | Europe étendue : 20–72°N, 32°W–42°E ; comprend France, Espagne, Italie et Andalousie | Jusqu'à H+102. Données EURAT01 : horaire pour certains paramètres ; la fiche du jeu de données indique horaire jusqu'à H+48 puis pas de 3 h pour les autres paramètres. La cadence précise des U/V HP1 doit être contrôlée dans les GRIB. | Source retenue pour le prototype : couverture complète, données GRIB2 et paquet HP1 documenté avec U/V sur 24 niveaux de hauteur de 20 à 3 000 m dans la spécification de paquets du 25/06/2024. |
| **AROME EURW1S40** | Environ 2,5 km | Europe occidentale ; ne couvre pas toute l'Espagne méridionale | Jusqu'à H+51 ; échéances horaires selon la documentation technique AROME examinée précédemment | Très intéressant pour les circuits situés dans son domaine, grâce à sa maille plus fine et ses niveaux verticaux. Ne répond pas seul au besoin de couverture du sud de l'Espagne. |
| **HARMONIE-AROME / AEMET** | Environ 2,5 km | Péninsule Ibérique et Baléares ; un domaine spécifique couvre les Canaries | Prévisions régionales jusqu'à environ 48 h ; sorties horaires selon les produits | Modèle très intéressant pour l'Espagne. L'accès public aux champs GRIB tridimensionnels U/V nécessaires à l'extraction multi-hauteur n'est pas confirmé à ce stade. À conserver comme piste d'amélioration. |
| **DWD ICON-EU** | Environ 6,5 km natifs | Europe, y compris le sud de l'Espagne | Jusqu'à environ 5 jours ; sorties horaires sur une partie de l'horizon, puis cadence plus espacée selon produit/grille | Solution de repli intéressante si EURAT01 ne répond pas à un besoin ou pour comparaison. La grille native ICON est non structurée ; selon le produit, un rééchantillonnage peut être nécessaire. |
| **ECMWF IFS Open Data** | Environ 9 km natifs ; grilles de distribution possibles à 0,1° ou 0,25° | Monde | Jusqu'à 10 jours pour le déterministe HRES ; échéances espacées progressivement, notamment 3 h sur les premières 144 h puis 6 h | Source de planification J+1/J+7. Multi-niveaux et géopotentiel disponibles. Pas le meilleur choix pour la finesse du premier besoin. |
| **Open-Meteo** | Dépend du modèle appelé : par exemple ICON-EU ~6,5 km, ICON Global ~13 km, ECMWF ~9 km | API mondiale via plusieurs modèles et sélections automatiques ou explicites | API de prévision horaire ; certaines valeurs horaires sont interpolées à partir de sorties natives plus espacées. L'horizon dépend du modèle et du point demandé. | À conserver comme source mondiale complémentaire. L'API restitue surtout des prévisions ponctuelles (JSON) et non une grille U/V brute directement prête pour Raster MTS. Pour construire un raster, il faut échantillonner une grille de coordonnées puis la reconstituer. La licence/les conditions d'usage doivent être vérifiées selon utilisation commerciale ou auto-hébergement. |

### 3.1. Pourquoi tester EURAT01 en premier

EURAT01 offre une emprise couvrant les trois pays cibles, y compris l'Andalousie. Le pas de grille de 0,1° correspond à environ 11,1 km nord-sud et à une distance est-ouest plus faible qui dépend de la latitude. Ce n'est donc pas une résolution de 5 km, mais elle est acceptable pour tester le pipeline et la visualisation de particules à l'échelle d'un circuit.

La documentation de distribution des paquets ARPEGE datée du 25 juin 2024 décrit, pour EURAT01 :

- Grille 0,1°, emprise 72°N–20°N et 32°W–42°E.
- Prévisions H+0 à H+102.
- Paquet `HP1` : température, humidité, U, V, direction, vitesse et pression sur 24 niveaux de hauteur, de 20 m à 3 000 m.
- Paquet `SP2` : notamment `ALTITUDE`, utilisé pour documenter l'orographie de la grille.

La fiche du jeu de données ARPEGE 0,1° publiée sur data.gouv.fr est toujours actualisée. Elle indique une cadence d'une heure pour certains paramètres, puis une cadence horaire jusqu'à H+48 et de 3 heures pour les autres paramètres. Le pas précis des U/V verticaux doit être vérifié sur les messages GRIB du paquet HP1, plutôt que déduit de la cadence générale du jeu.

**Point de vigilance documentaire :** le PDF ARPEGE de 2019 liste bien de nombreux niveaux de hauteur pour EURAT01, mais sa section « données temps réel EURAT01 » ne décrit U/V qu'aux niveaux 10, 50 et 100 m. La documentation plus récente des paquets du 25/06/2024 décrit au contraire U/V dans HP1 sur 24 niveaux de hauteur. Le test doit donc se baser sur les paquets GRIB2 réellement distribués aujourd'hui et non sur la seule fiche de 2019.

### 3.2. Volumétrie à anticiper

Sur la fiche data.gouv consultée le 21/12/2026, un groupe HP1 EURAT01 couvrant H+0 à H+12 pesait environ 700 Mo. Les groupes ultérieurs ont des tailles variables. La somme des neuf fichiers HP1 affichés pour un cycle était de l'ordre de 3,7 Go pour H+0 à H+102.

Cela correspond aux paquets complets, contenant plusieurs paramètres et niveaux, et non à un extrait limité aux seules composantes U/V d'un corridor GPX.

**Conséquence :** pour le prototype, un téléchargement complet HP1 H+0–H+12 est acceptable pour caractériser la structure réelle. Pour l'exploitation, il faudra privilégier l'API ARPEGE paramétrable (paramètres, niveaux et sous-domaines) si elle permet bien de demander uniquement U/V, les niveaux retenus et l'emprise du circuit. À défaut, il faudra prévoir le téléchargement séquentiel des paquets et leur filtrage local.

## 4. Sources officielles utiles

- Document ARPEGE 2019 transmis : https://donneespubliques.meteofrance.fr/client/document/doc_arpege_pour-portail_20190827-_249.pdf
- Jeu de données Paquets ARPEGE 0,1° : https://www.data.gouv.fr/datasets/donnees-modele-arpege-resolution-0-1deg
- Documentation générale Météo-France sur les modèles : https://confluence-meteofrance.atlassian.net/wiki/spaces/OpenDataMeteoFrance/pages/621019138/Mod%2Bles%2Bet%2Bdonn%2Bes%2Bde%2Bpr%2Bvision
- API Modèle ARPEGE : https://www.data.gouv.fr/dataservices/api-modele-arpege
- API Package ARPEGE : https://www.data.gouv.fr/dataservices/api-package-arpege
- Documentation des API Paquets : https://confluence-meteofrance.atlassian.net/wiki/spaces/OpenDataMeteoFrance/pages/853639487/API%2BPaquets%2BMod%2Bles%2BFR
- Documentation DWD ICON : https://open-meteo.com/en/docs/dwd-api
- ECMWF Open Data : https://www.ecmwf.int/en/forecasts/datasets/open-data
- Open-Meteo : https://open-meteo.com/en/docs

---

# PARTIE B — CAHIER DES CHARGES DU PROTOTYPE EURAT01

## 5. Objet du prototype

Démontrer qu'il est possible de :

1. Récupérer les données ARPEGE EURAT01 nécessaires.
2. Identifier et vérifier les champs U/V multi-hauteurs dans les GRIB2.
3. Identifier sans ambiguïté la référence verticale des niveaux.
4. Associer l'orographie du modèle à l'altitude issue du GPX.
5. Extraire verticalement les composantes U/V à une hauteur qui varie spatialement suivant le profil du parcours.
6. Produire un fichier NetCDF contenant un champ U/V bidimensionnel par échéance.
7. Mesurer la qualité, la cohérence et la volumétrie du résultat avant toute intégration Mapbox.

Le prototype est considéré comme une étape de faisabilité technique. Il ne vise pas encore l'industrialisation ni la couverture multi-modèles.

## 6. Périmètre et hors périmètre

### Inclus

- Téléchargement d'un cycle ARPEGE EURAT01.
- Inspection de GRIB2.
- Extraction U/V et altitude du modèle.
- Vérification des dimensions, niveaux, échéances et références verticales.
- Lecture d'une trace GPX.
- Génération d'un raster U/V à altitude variable.
- Export NetCDF et rapports de contrôle.

### Hors périmètre du prototype

- Refonte du calcul météo existant des groupes.
- Calcul des heures de passage des groupes, déjà traité par l'application.
- Intégration de la pluie.
- Fusion opérationnelle AROME / ARPEGE / ICON / ECMWF.
- Publication automatique définitive dans Mapbox.
- Véritable rendu atmosphérique volumique 3D.

L'intégration et l'exploitation Mapbox sont décrites dans les macro-étapes ultérieures de ce cahier des charges.

## 7. Pré-requis techniques

### 7.1. Environnement

Environnement Python conseillé :

- Python 3.11 ou version compatible avec les bibliothèques retenues.
- ecCodes : décodage et inspection des messages GRIB.
- cfgrib : ouverture des GRIB2 dans xarray.
- xarray : manipulation des dimensions temps, latitude, longitude et niveau.
- NumPy : calculs et interpolation.
- SciPy : interpolation et opérations spatiales si nécessaire.
- pyproj : contrôle des coordonnées et projections.
- shapely / geopandas : traitement de la trace, des segments et du corridor.
- Rasterio / GDAL : contrôles raster et éventuelles conversions.
- netCDF4 ou h5netcdf : écriture du NetCDF.
- gpxpy : lecture du GPX, ou lecteur GPX déjà utilisé dans le projet.

Outils de contrôle en ligne de commande :

- `grib_ls`
- `grib_get`
- `grib_dump`
- `ncdump`
- `gdalinfo`

### 7.2. Données d'entrée

Le POC doit utiliser :

1. Un cycle ARPEGE EURAT01 récent, commun à tous les fichiers téléchargés.
2. Le paquet HP1 pour U/V en niveaux de hauteur.
3. Le paquet SP2 ou le fichier constant `constant-eurat01.grib2` pour l'altitude du terrain et les champs fixes de la grille.
4. Un fichier GPX existant, avec altitude, comprenant idéalement une portion de montagne et un col au-dessus de 2 000 m.

Un parcours de plaine ou le parcours de Cambrils peut servir à vérifier la chaîne de base. Pour valider spécifiquement la méthode verticale, un deuxième GPX alpin avec une forte variation d'altitude est recommandé.

### 7.3. Accès aux fichiers

Deux voies sont à tester :

**Voie A — Paquets publics data.gouv.fr**

- Jeu : « Données modèle ARPEGE – Résolution 0,1° ».
- Grille : EURAT01.
- Paquet : HP1.
- Fichiers regroupés par plages d'échéances : 000H012H, 013H024H, etc.
- Télécharger d'abord le groupe 000H012H pour l'inspection, puis 013H024H pour vérifier la continuité jusqu'à H+24.
- Télécharger le SP2 ou le fichier constant de grille pour l'orographie.

Cette voie permet de disposer d'un fichier brut représentatif du produit officiellement distribué.

**Voie B — API Modèle ARPEGE paramétrable**

L'API Modèle ARPEGE permet de paramétrer les paramètres, niveaux, échéances et sous-domaines. L'accès est ouvert avec un compte Météo-France. Les formats annoncés comprennent GRIB2, GeoTIFF et PNG.

Le but est de déterminer si l'API peut fournir directement une extraction limitée à :
- U et V uniquement ;
- la liste exacte des niveaux de hauteur nécessaires ;
- la zone géographique du circuit avec une marge ;
- les échéances H+0 à H+24, horaires.

Cette voie est préférable pour l'exploitation si les paramètres/niveaux/sous-domaines requis sont bien disponibles. La forme exacte des requêtes doit être vérifiée dans le Swagger courant de l'API.

**Important :** ne pas télécharger en parallèle plusieurs gros paquets. La documentation Météo-France recommande de séquentialiser les téléchargements des paquets en raison de leur volumétrie.

## 8. TEST 1 — Récupération et caractérisation des données GRIB2

### 8.1. Objectif

Vérifier que les fichiers réellement distribués contiennent les champs U/V attendus, aux niveaux et échéances nécessaires, et que leur grille est exploitable.

### 8.2. Procédure

1. Choisir un cycle ARPEGE disponible (00, 06, 12 ou 18 UTC) et noter sa date/heure de référence.
2. Télécharger le fichier HP1 `000H012H` de ce cycle.
3. Télécharger ensuite le fichier HP1 `013H024H` du même cycle.
4. Télécharger SP2 ou `constant-eurat01.grib2` pour l'orographie et les champs constants.
5. Conserver les fichiers originaux sans modification.
6. Calculer et enregistrer leur taille, date, URL et empreinte SHA-256.
7. Inspecter les messages GRIB avec ecCodes.

### 8.3. Métadonnées à relever

Pour chaque message U/V, relever au minimum :

- `shortName` et `name` ;
- `typeOfLevel` ;
- `level` ;
- `units` ;
- `dataDate` et `dataTime` ;
- `stepType`, `stepRange` ou `forecastTime` ;
- `validityDate` et `validityTime` ;
- `gridType` ;
- `Ni`, `Nj` lorsque présents ;
- latitude/longitude du premier point ;
- incréments i et j ;
- `uvRelativeToGrid` ;
- `typeOfFirstFixedSurface`, `scaleFactorOfFirstFixedSurface` et `scaledValueOfFirstFixedSurface`, si disponibles.

Commande indicative :

```bash
grib_ls -p shortName,name,typeOfLevel,level,units,stepType,stepRange,dataDate,dataTime,validityDate,validityTime,gridType,Ni,Nj,uvRelativeToGrid fichier.grib2
```

Commande d'inspection indicative.

Il est également possible d'utiliser :

```bash
grib_dump -O fichier.grib2
```

Commande de dump détaillé indicative.

Les clés exactes disponibles doivent être adaptées au message inspecté. Un outil peut afficher des valeurs absentes pour des clés non applicables ; cela ne signifie pas automatiquement que le message est invalide.

### 8.4. Contrôles de cohérence

- Présence de U et V pour les mêmes échéances.
- Présence de U et V aux mêmes niveaux verticaux.
- Valeurs exprimées dans des unités compatibles, normalement m/s.
- Coordonnées identiques pour U et V.
- Dimensions de grille cohérentes avec EURAT01.
- Orientation latitude/longitude identifiée.
- Référence temporelle uniforme entre tous les fichiers.
- Valeurs manquantes et masques documentés.
- Vérification de la cadence réelle des U/V verticaux de H+0 à H+24, et si possible jusqu'à H+48.

### 8.5. Livrables du test 1

- Fichiers GRIB2 bruts et constantes de grille.
- Inventaire CSV des messages U/V par niveau et échéance.
- Rapport des dimensions et coordonnées de grille.
- Rapport des tailles et durées de téléchargement.
- Décision sur l'accès ciblé via l'API Modèle ARPEGE.

### 8.6. Critères d'acceptation

Le test 1 est accepté si :

- La grille EURAT01 est identifiée sans ambiguïté.
- Les U et V sont appariables pour chaque combinaison niveau/échéance retenue.
- Les échéances horaires nécessaires à J+1 sont effectivement présentes pour les champs U/V multi-hauteurs, ou une cadence alternative est clairement identifiée.
- Le terrain du modèle est accessible sur la même grille ou peut être ramené sans ambiguïté à cette grille.
- Les unités et l'orientation des composantes sont connues.

Si U/V en hauteur ne sont pas présents dans le fichier HP1 réel, ne pas poursuivre l'hypothèse : documenter le résultat et revenir à l'API ciblée, à une autre famille de produit ou à une source alternative.

## 9. TEST 2 — Vérification verticale et géographique

### 9.1. Objectif

Prouver que chaque niveau vertical peut être interprété dans un référentiel physique connu et associé correctement à l'altitude de la route.

### 9.2. Vérification du type de niveau GRIB

Ne pas déduire la référence verticale du seul libellé `HAUTEUR` dans un document produit.

Inspecter impérativement `typeOfLevel` dans les fichiers GRIB réels.

Cas possibles :

- Si `typeOfLevel = heightAboveGround`, le niveau est une hauteur au-dessus du terrain du modèle.
- Si le niveau est référencé au niveau moyen de la mer ou à une autre surface fixe, appliquer la conversion correspondante.
- Si les données sont sur niveaux isobares, utiliser le géopotentiel Z du même niveau et de la même échéance pour déterminer la hauteur de la surface de pression.
- Si les données sont sur niveaux de modèle/hybrides, utiliser les champs de hauteur associés pour reconstruire leur altitude physique.

Vérifier aussi les métadonnées de surface fixe et les unités du niveau.

### 9.3. Vérification de l'orographie

Comparer :

- le champ `ALTITUDE` contenu dans SP2, si disponible ;
- le fichier constant `constant-eurat01.grib2` ;
- quelques points de terrain connus du parcours ;
- les altitudes GPX.

Le champ orographique doit être identifié comme altitude du terrain du modèle, avec son unité et son référentiel vertical confirmés.

Ne pas supposer que le modèle reproduit exactement l'altitude du GPX : à 0,1°, le relief est lissé et peut différer sensiblement d'un col ou d'une vallée réelle.

### 9.4. Point particulier : raccord entre SP1 à 10 m et HP1 à partir de 20 m

La spécification de paquets 2024 décrit U/V à 10 m dans SP1, tandis que le paquet HP1 décrit les niveaux de hauteur de 20 m à 3 000 m.

Pour un raster visant le vent à environ 10 m au-dessus de la route, le niveau cible peut donc se trouver sous le premier niveau HP1. Il faut tester si les champs U/V SP1 à 10 m peuvent servir de niveau inférieur, après vérification de leur grille, de leur temps de validité, de leurs unités et de leur référence verticale.

Deux options sont prévues :

- **Option préférée si les contrôles sont concluants :** utiliser U/V à 10 m depuis SP1 comme niveau inférieur, puis interpoler entre SP1 et les niveaux HP1 supérieurs.
- **Option de repli :** si les champs SP1 et HP1 ne sont pas strictement compatibles, produire le premier raster à 20 m au-dessus du terrain du modèle, niveau inférieur documenté dans HP1, et indiquer clairement cette hauteur de référence.

Ne pas interpoler entre SP1 et HP1 avant d'avoir confirmé qu'ils représentent bien la même grille, le même cycle, les mêmes échéances, le même repère U/V et des niveaux verticaux compatibles.

### 9.5. Calcul de la hauteur cible

Pour représenter le vent à une hauteur de référence de 10 m au-dessus de la route :

`Z_cible_MSL = Z_route_MSL + 10 m`

Si les niveaux U/V sont exprimés en `heightAboveGround` :

`H_cible_AGL = Z_route_MSL + 10 m - Z_terrain_modele_MSL`

Cette formule n'est valide que si les altitudes GPX et terrain modèle sont ramenées au même référentiel vertical.

La hauteur cible doit ensuite être encadrée par deux niveaux verticaux GRIB disponibles. L'interpolation se fait entre ces deux niveaux.

Ne jamais extrapoler silencieusement au-dessous du niveau le plus bas ou au-dessus du niveau le plus haut. Ces cellules doivent être marquées comme hors domaine vertical et comptabilisées dans le rapport qualité.

### 9.6. Traitement des écarts entre terrain réel et terrain du modèle

Lorsque le terrain du modèle est nettement plus haut ou plus bas que le terrain réel, la hauteur cible peut devenir négative ou dépasser les niveaux disponibles.

Pour ces cellules :

- ne pas sélectionner arbitrairement un niveau extrême ;
- enregistrer un indicateur de qualité ;
- masquer la cellule ou appliquer une règle de repli explicitement décidée ;
- mesurer le pourcentage de cellules concernées dans le corridor.

Une forte différence d'orographie doit être signalée, car elle peut rendre l'extraction verticale peu représentative localement.

### 9.7. Vérification de l'orientation U/V

La signification physique des composantes doit être confirmée.

Vérifier `uvRelativeToGrid` :
- composantes déjà relatives au nord/est géographique : les conserver ;
- composantes relatives à la grille : effectuer la rotation vers les composantes géographiques avant de les publier dans Mapbox.

Ne jamais supposer que U signifie est et V signifie nord sans vérifier l'orientation du champ.

### 9.8. Livrables du test 2

- Tableau des niveaux verticaux réellement présents.
- Valeurs GRIB exactes de `typeOfLevel` et des surfaces fixes.
- Description du référentiel vertical.
- Raster ou tableau de l'orographie EURAT01.
- Comparaison orographie modèle / altitudes GPX.
- Distribution des hauteurs cibles le long du circuit.
- Carte des cellules interpolables et non interpolables.
- Décision formelle sur la formule verticale à appliquer.

### 9.9. Critères d'acceptation

- Référence verticale confirmée par les métadonnées des messages GRIB.
- Terrain modèle identifié sur la grille EURAT01.
- U/V de même orientation et unités connues.
- Interpolation verticale réalisable sur une proportion suffisante du corridor du parcours.
- Les cellules hors domaine sont identifiées et ne sont pas extrapolées silencieusement.

Un seuil initial de 95 % de cellules valides dans le corridor peut être retenu comme objectif de prototype ; ce seuil est un critère projet à confirmer, pas une garantie du modèle météo.

## 10. TEST 3 — Génération d'un raster U/V à altitude variable

### 10.1. Objectif

Produire un seul champ raster bidimensionnel U/V, dont le niveau vertical d'échantillonnage varie selon l'altitude de la route à proximité de chaque cellule de la grille EURAT01.

Ce raster est destiné à représenter les vents rencontrés autour du parcours, et non à reconstituer un volume atmosphérique 3D.

### 10.2. Entrées

- GPX avec latitude, longitude et altitude.
- Grille géographique EURAT01.
- Champ orographique du modèle.
- Champs U/V HP1 aux niveaux verticaux confirmés.
- Liste d'échéances à produire, par exemple H+0 à H+24.
- Paramètre de hauteur de référence au-dessus de la route, initialement 10 m.
- Paramètre de largeur du corridor autour de la trace.

### 10.3. Détermination de l'altitude de route par cellule

1. Découper la trace GPX en segments.
2. Construire un index spatial des segments.
3. Définir un corridor autour de la trace, par exemple une première largeur de test de 10 km de part et d'autre.
4. Pour chaque cellule EURAT01 située dans le corridor, déterminer le segment GPX le plus proche.
5. Projeter la cellule sur ce segment et interpoler l'altitude GPX à cette position.
6. Enregistrer la distance à la trace et le chaînage kilométrique associé.

Pour les boucles et croisements de route, vérifier que le segment retenu correspond bien au passage géographique le plus pertinent. La proximité spatiale seule peut être ambiguë si deux branches du parcours sont très proches.

### 10.4. Extraction verticale

Pour chaque échéance et chaque cellule du corridor :

1. Calculer la hauteur cible dans le référentiel vertical du modèle.
2. Identifier les niveaux verticaux immédiatement inférieur et supérieur.
3. Interpoler U entre les deux niveaux.
4. Interpoler V entre les deux niveaux.
5. Conserver les valeurs dans leur unité native, normalement m/s.
6. Marquer NoData les cellules qui ne peuvent pas être interpolées de façon fiable.

L'interpolation linéaire en hauteur est retenue pour le premier POC. Toute autre méthode devra être justifiée et comparée sur des exemples.

### 10.5. Raster de sortie

Créer un fichier NetCDF, par exemple `wind_route_eurat01.nc`.

Dimensions recommandées :

- `time` : échéances UTC ;
- `latitude` : lignes de la grille ;
- `longitude` : colonnes de la grille.

Variables :

- `u(time, latitude, longitude)` ;
- `v(time, latitude, longitude)` ;
- éventuellement `route_mask(latitude, longitude)` et `target_height(latitude, longitude)` comme variables de diagnostic, si elles ne sont pas destinées à être publiées dans la couche vent.

Métadonnées :
- CRS / coordonnées géographiques ;
- unités des composantes ;
- dates et heures de validité ;
- date/heure du cycle de référence ;
- modèle et grille source ;
- méthode d'interpolation verticale ;
- hauteur de référence au-dessus de la route ;
- référence verticale des niveaux source ;
- convention des composantes U/V.

Les variables de diagnostic peuvent être conservées dans un fichier NetCDF de contrôle séparé si la recette Mapbox n'accepte pas leur présence dans la source finale.

### 10.6. Gestion du fond hors corridor

Le raster de vent est calculé dans un corridor autour du GPX. En dehors de ce corridor, deux stratégies sont à comparer :

- NoData en dehors du corridor ;
- remplissage avec un champ de vent de référence (par exemple une couche de surface ou un niveau fixe).

Le comportement des particules près des limites NoData doit être testé dans Mapbox. Le choix du corridor et de la stratégie de remplissage dépendra de la fluidité du rendu et de la surface effectivement visible.

### 10.7. Contrôles qualité

- U et V ont exactement les mêmes dimensions et coordonnées.
- Toutes les échéances attendues sont présentes.
- Pas de transposition latitude/longitude.
- Pas d'inversion nord-sud.
- Pas de rotation U/V oubliée.
- Valeurs en m/s.
- NoData cohérents et documentés.
- Absence d'extrapolation verticale silencieuse.
- Comparaison des vecteurs extraits avec les champs source à quelques points de contrôle.
- Carte des valeurs U, V, vitesse et direction pour inspection.
- Comparaison avec une extraction à altitude fixe pour mesurer l'effet de l'altitude variable.

Vitesse de contrôle : `sqrt(U*U + V*V)`.

Les directions doivent être calculées avec une convention explicitée ; elles ne sont pas nécessaires pour alimenter Mapbox si U et V sont conservés.

### 10.8. Livrables du test 3

- Script Python reproductible.
- Fichier NetCDF final.
- Fichier de diagnostic (NetCDF ou GeoTIFF) avec corridor et altitude cible.
- Rapport qualité par échéance.
- Images de contrôle des champs U/V et de la vitesse.
- Mesure de temps de traitement et volume disque.
- Comparaison avec un raster à niveau vertical fixe.

### 10.9. Critères d'acceptation

Le test 3 est accepté si :

- Le NetCDF est lisible avec `ncdump`, `xarray` et GDAL lorsque applicable.
- Le géoréférencement est cohérent avec EURAT01.
- U et V sont présents pour chaque échéance et chaque cellule valide.
- L'extraction verticale suit l'altitude de la route dans le corridor.
- Les valeurs ne présentent ni inversion ni rotation incohérente.
- Les cellules hors domaine vertical sont identifiables.
- La volumétrie du fichier est compatible avec une ingestion Raster MTS.

---

# PARTIE C — MACRO-ÉTAPES APRÈS VALIDATION DU POC

## 11. Macro-étape 4 — Transfert vers Mapbox Raster MTS

### 11.1. Vérification du format NetCDF

Avant toute publication, valider la structure du NetCDF avec le format attendu par Raster MTS et l'exemple officiel de vent Mapbox.

Points à vérifier :
- dimensions et coordonnées ;
- variables U et V ;
- dimension temporelle ;
- nommage des bandes temporelles ;
- valeurs NoData ;
- unités ;
- encodage numérique et paramètres de précision.

La présence d'un fichier NetCDF valide ne garantit pas, à elle seule, que sa structure multidimensionnelle sera interprétée automatiquement comme souhaité par Raster MTS. La recette doit être validée sur un fichier de taille réduite avant la publication du fichier complet.

### 11.2. Création de la source Raster MTS

- Créer une source Tileset via l'API Tilesets.
- Téléverser le NetCDF de test.
- Conserver localement le GRIB et le NetCDF source.
- Vérifier le statut de traitement.

### 11.3. Recette Raster Array

Créer une recette `rasterarray` qui :
- sélectionne U et V ;
- les associe à une même couche de vent ;
- crée une bande temporelle pour chaque échéance ;
- place U et V dans l'ordre attendu par l'exemple de vent Mapbox ;
- définit les paramètres de précision et d'encodage requis.

Il est recommandé de reprendre la recette de l'exemple officiel Mapbox Wind comme base, puis de l'adapter aux noms de variables et aux dimensions du NetCDF produit.

### 11.4. Publication et contrôle

- Créer le Tileset.
- Lancer la publication.
- Vérifier le statut final.
- Tester plusieurs bandes temporelles.
- Comparer les vecteurs décodés ou le rendu avec les données NetCDF d'origine.

Les identifiants de Tileset et les jetons secrets doivent être conservés côté serveur. Un jeton Mapbox secret ne doit jamais être exposé dans le navigateur.

## 12. Macro-étape 5 — Exploitation dans Mapbox GL JS

### 12.1. Source et couche

- Ajouter une source de type `raster-array` pointant sur le Tileset.
- Ajouter une couche de type `raster-particle`.
- Définir densité, vitesse, persistance/fondu et coloration des particules.
- Contrôler le rendu sur fond satellite et terrain 3D.

### 12.2. Sélection temporelle

Les bandes doivent être identifiées de manière stable, idéalement avec des timestamps UTC.

L'application sélectionne la bande correspondant à l'heure de prévision choisie.

La sélection de bande est globale à la couche : elle représente le même instant météorologique sur toute la surface affichée. Elle ne représente pas automatiquement l'heure de passage différente de chaque point du GPX.

Les informations météo calculées le long du parcours par le moteur existant restent donc indépendantes du champ de particules.

### 12.3. Test visuel

Tester :
- carte 2D ;
- carte satellite ;
- terrain avec inclinaison ;
- plusieurs niveaux de zoom ;
- changements d'échéance ;
- limites du corridor et NoData ;
- densité de particules et performance navigateur.

### 12.4. Élévation et représentation multi-altitude

Le premier POC produit un champ horizontal issu d'une extraction verticale variable. Les particules restent animées dans un champ 2D ; elles ne se déplacent pas dans un volume atmosphérique 3D.

La propriété `raster-particle-elevation`, lorsqu'elle est prise en charge par la version Mapbox utilisée, positionne une couche à une élévation cartographique uniforme. Elle ne transforme pas le champ à altitude variable en particules véritablement drapées sur une surface 3D suivant la topographie. Cette distinction devra être conservée dans les attentes de rendu.

## 13. Macro-étape 6 — Automatisation et exploitation

Après validation du rendu :

1. Automatiser la détection des nouveaux cycles ARPEGE.
2. Télécharger les seuls champs, niveaux, domaines et échéances nécessaires, si l'API ciblée le permet.
3. Sinon, télécharger les paquets HP1 séquentiellement, puis filtrer localement.
4. Produire les NetCDF à chaque nouveau cycle retenu.
5. Publier ou mettre à jour le Tileset.
6. Vérifier le succès de la publication avant de signaler la nouvelle prévision à l'application.
7. Conserver les données sources et les rapports d'exécution.
8. Gérer les cycles manquants, retards de publication et erreurs de téléchargement.

### 13.1. Paramètres d'exploitation à mesurer

- Volume téléchargé par cycle.
- Temps de téléchargement.
- Temps de décodage et d'extraction.
- Temps de génération du NetCDF.
- Volume du NetCDF.
- Temps de traitement Raster MTS.
- Coût de publication et d'hébergement Mapbox.
- Temps de chargement côté navigateur.
- Fluidité des particules selon la densité et le niveau de zoom.

### 13.2. Gestion des versions

Chaque production doit enregistrer :
- identifiant du cycle ARPEGE ;
- date/heure d'initialisation ;
- date/heure de validité ;
- version du traitement Python ;
- version de la recette Raster MTS ;
- identifiant du Tileset publié ;
- empreinte des fichiers source.

## 14. Macro-étape 7 — Extension des zones et modèles

Une fois le pipeline EURAT01 validé :

- Étudier AROME EURW1S40 pour les zones où sa maille plus fine est disponible.
- Étudier HARMONIE-AROME pour le sud de l'Espagne si les GRIB verticaux sont accessibles.
- Utiliser ICON-EU comme complément ou comparaison sur l'Espagne.
- Conserver ECMWF IFS pour la planification à J+7.
- Évaluer Open-Meteo pour une couverture mondiale complémentaire ou des prévisions ponctuelles.

Avant toute fusion de modèles, harmoniser les grilles, les unités, les temps de validité, les composantes vectorielles et les références verticales. Ne jamais mélanger directement des niveaux simplement parce qu'ils portent le même nombre de mètres ou la même pression.

---

# PARTIE D — ORGANISATION, RISQUES ET DÉCISIONS

## 15. Livrables attendus du POC

| ID | Livrable | Description |
|---|---|---|
| L1 | Inventaire GRIB | Liste des champs, niveaux, échéances, unités et références |
| L2 | Rapport vertical | Référence des niveaux et formule validée de conversion altitude GPX / terrain modèle |
| L3 | Raster de diagnostic | Carte de l'orographie, de la hauteur cible et du corridor |
| L4 | NetCDF vent | U/V à altitude variable par échéance |
| L5 | Rapport de contrôle | Qualité, valeurs manquantes, couverture et comparaison avec données source |
| L6 | Prototype Mapbox | Source Raster Array et animation `raster-particle` sur un circuit de test |
| L7 | Note d'exploitation | Volumes, temps, coûts, fréquence de mise à jour et contraintes |

## 16. Risques et mesures de maîtrise

| Risque | Effet | Mesure prévue |
|---|---|---|
| La structure GRIB réelle diffère des fiches de 2019/2024 | U/V multi-hauteurs indisponibles ou organisés autrement | Inspecter un HP1 récent avant développement ; la réalité du GRIB fait foi |
| Référence verticale mal interprétée | Vent extrait à une mauvaise altitude | Vérifier `typeOfLevel`, surfaces fixes, unités et orographie |
| Différence entre altitude GPX et orographie ARPEGE | Hauteur cible incorrecte | Calculer l'écart de terrain, cartographier les cellules problématiques et les marquer |
| Cadence U/V différente de la cadence générale du produit | Bandes temporelles manquantes | Inventorier `validityTime` de chaque U/V, sans supposer que tous les paramètres sont horaires |
| Paquets HP1 volumineux | Téléchargement et stockage coûteux | Tester l'API ciblée et l'extraction par sous-domaine ; éviter les téléchargements complets en production si possible |
| U/V relatives à la grille | Direction fausse après affichage | Vérifier `uvRelativeToGrid` et effectuer la rotation si nécessaire |
| NoData en dehors du corridor | Particules interrompues aux limites | Tester un masque et différentes largeurs de corridor |
| NetCDF accepté mais mal interprété par MTS | Mauvaise organisation des bandes | Faire une ingestion pilote réduite et valider la recette officielle Mapbox |
| Génération d'un Tileset par circuit | Multiplication des traitements et coûts | Mesurer le coût/temps du POC et décider entre Tilesets par parcours, par région ou autre stratégie |
| Prévision horaire le long du parcours confondue avec champ particules | Mauvaise interprétation temporelle | Garder les particules à une échéance globale ; conserver le calcul horaire par point du moteur existant |

## 17. Planning fonctionnel indicatif

Le planning est exprimé en étapes de travail, sans présumer des délais d'accès aux API ni des temps de traitement réels.

1. **Étape A — Accès et téléchargement :** obtenir un cycle EURAT01, HP1 et orographie.
2. **Étape B — Inventaire GRIB :** confirmer U/V, les niveaux, les échéances, la grille et les métadonnées.
3. **Étape C — Validation verticale :** établir la référence verticale et comparer les altitudes terrain modèle / GPX.
4. **Étape D — Raster à altitude variable :** produire le NetCDF du corridor GPX et le rapport qualité.
5. **Étape E — Ingestion Mapbox :** créer source, recette, Tileset et publication pilote.
6. **Étape F — Exploitation GL JS :** animer les particules, sélectionner les échéances et mesurer les performances.
7. **Étape G — Industrialisation :** automatisation, gestion des cycles, surveillance et extension des sources.

## 18. Décisions à prendre après le POC

Le prototype doit permettre de répondre aux questions suivantes :

1. Les champs U/V HP1 sont-ils effectivement disponibles sur les niveaux de hauteur attendus dans les fichiers EURAT01 actuels ?
2. Leur référence GRIB est-elle bien `heightAboveGround` ou une autre référence ?
3. Les U/V sont-ils horaires sur les 24 premières heures ?
4. L'orographie fournie correspond-elle correctement à la grille EURAT01 et peut-elle être comparée au GPX ?
5. Quel pourcentage des cellules du corridor permet une interpolation verticale sans extrapolation ?
6. Le NetCDF à altitude variable est-il correctement traité par Raster MTS ?
7. Le rendu `raster-particle` est-il satisfaisant sur le fond satellite et le relief Mapbox ?
8. La génération d'un raster/Tileset propre à un circuit est-elle économiquement et techniquement acceptable à l'échelle de l'application ?

**Décision de départ : EURAT01 est retenu comme source du POC. La faisabilité n'est considérée comme validée qu'après inspection d'un paquet HP1 récent et confirmation de la référence verticale dans les messages GRIB.**
