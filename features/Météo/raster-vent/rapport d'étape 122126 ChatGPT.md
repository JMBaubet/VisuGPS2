# RAPPORT D'ÉTAPE
## Architecture de visualisation des particules de vent dans Mapbox

**Date : 21 décembre 2026**

---

# 1. OBJECTIF DU PROJET

L'objectif principal est d'intégrer dans une application Mapbox existante des particules animées représentant la direction et la force du vent.

L'application utilise déjà :
- Des traces GPX.
- Un affichage du relief et de l'altimétrie.
- Un fond de carte satellite.
- Des informations météorologiques.
- Des groupes de cyclistes avec des heures de départ et des vitesses moyennes différentes.
- Un calcul de la météo en fonction de la position, de l'heure de passage et de l'altitude du parcours.

Le moteur de calcul météorologique des groupes existe déjà. Il ne fait pas partie des développements à refaire.

Le nouveau développement concerne principalement la récupération et la transformation des champs météorologiques U/V pour produire des couches Raster Array compatibles avec Mapbox et son moteur d'animation des particules.

Deux usages sont identifiés.

## 1.1. Visualisation du vent pour une sortie à J+1

C'est la priorité du projet.

Objectifs :
- Afficher les particules de vent sur le fond satellite avec le relief activé.
- Disposer d'une prévision sur 24 heures minimum.
- Rechercher la meilleure résolution horizontale possible.
- Pouvoir représenter les vents à différentes altitudes, notamment dans les cols dépassant 2 000 mètres.
- Sélectionner l'heure de prévision.
- Disposer d'un seul raster de particules adapté au profil altimétrique du circuit.

La résolution recherchée est idéalement de l'ordre de 2 à 3 km.

## 1.2. Visualisation pour la planification à J+1 / J+7

Objectif :
- Visualiser les grandes circulations de vent sur une carte 2D.
- Comparer les conditions météorologiques de plusieurs circuits.
- Identifier les vents de face, arrière et latéraux.
- Comparer les conditions selon le jour et l'heure de départ.
- Afficher les précipitations et leur évolution sur une période maximale de sept jours.

La résolution peut être moins fine pour cet usage.

---

# 2. RAPPEL DU FONCTIONNEMENT DES PARTICULES MAPBOX

Mapbox propose deux fonctionnalités particulièrement adaptées :

- `raster-array` : permet de charger des données météorologiques numériques organisées en bandes temporelles.
- `raster-particle` : permet d'animer des particules à partir des champs vectoriels de vent.

Les deux composantes nécessaires sont :

- U : composante du vent est-ouest.
- V : composante du vent nord-sud.

Il ne faut pas transformer ces données en GeoJSON ou en flèches avant leur intégration dans Mapbox.

Les valeurs numériques U et V sont conservées dans le Raster Array et utilisées directement par le moteur de particules.

Le format intermédiaire envisagé est NetCDF, mais Mapbox Raster MTS accepte également GRIB et GeoTIFF pour les recettes Raster Array.

Documentation :
https://docs.mapbox.com/mapbox-tiling-service/examples/raster-mts-wind/

https://docs.mapbox.com/mapbox-tiling-service/raster/supported-file-formats/

https://docs.mapbox.com/mapbox-gl-js/style-spec/reference/layers/

---

# 3. LES SOURCES MÉTÉOROLOGIQUES IDENTIFIÉES

Plusieurs sources sont intéressantes. Elles n'ont toutefois pas toutes les mêmes caractéristiques en matière de résolution, de couverture géographique, de fréquence temporelle et d'accès aux champs verticaux.

Il faut également distinguer :
- La résolution native du modèle.
- La résolution de la grille géographique distribuée.
- La fréquence réelle des calculs météorologiques.
- La fréquence des valeurs fournies par une API après interpolation.

## 3.1. AROME EURW1S40 – Météo-France

**Source prioritaire pour la première visualisation.**

Documentation technique :
https://donneespubliques.meteofrance.fr/client/document/doc_arome_pour-portail_20250806_410.pdf

### Caractéristiques géographiques

Grille : EURW1S40.

Grille de distribution :
- Pas géographique : 0,025°.
- Résolution indicative : environ 2 à 3 km selon la direction et la latitude.
- Latitude : 37,5° à 55,4° Nord.
- Longitude : 12° Ouest à 16° Est.

Attention : le pas de 0,025° ne représente pas exactement une maille carrée de 2,5 km.

Cette couverture convient notamment :
- À la France.
- Aux Alpes françaises.
- À une grande partie de l'Italie.
- Aux Pyrénées.
- Au nord et au centre de l'Espagne.

En revanche, la limite sud de 37,5° Nord exclut une partie de l'Andalousie, notamment Malaga, Cadix et une partie des parcours de Grenade et Almería.

### Prévisions

- Échéances : H+0 à H+51.
- Pas temporel : 1 heure.
- Huit cycles quotidiens : 00, 03, 06, 09, 12, 15, 18 et 21 UTC.
- Les délais de disponibilité varient selon le cycle, avec environ 2 h 45 à 5 h 05 après l'heure nominale dans la documentation technique.

Cette source répond donc très bien au besoin d'une prévision horaire à J+1.

### Niveaux verticaux

Les champs U et V sont disponibles sur :
- 25 niveaux de hauteur, de 10 à 3 000 mètres.
- 24 niveaux de pression, de 100 à 1 000 hPa.

Les 25 niveaux de hauteur sont :

10, 20, 35, 50, 75, 100, 150, 200, 250, 375, 500, 625, 750, 875, 1 000, 1 125, 1 250, 1 375, 1 500, 1 750, 2 000, 2 250, 2 500, 2 750 et 3 000 mètres.

C'est particulièrement intéressant pour les circuits comportant des cols élevés.

**Conclusion : AROME EURW1S40 est la source à privilégier pour les circuits situés dans son domaine géographique.**

Il faut toutefois vérifier les métadonnées GRIB des niveaux HAUTEUR avant de réaliser l'interpolation verticale.

---

## 3.2. HARMONIE-AROME – AEMET (Espagne)

Source potentielle pour compléter AROME EURW1S40 dans le sud de l'Espagne.

Documentation :
https://www.aemet.es/en/eltiempo/prediccion/modelosnumericos/harmoniearome

Documentation technique :
https://repositorio.aemet.es/bitstream/20.500.11765/7288/1/Harmonie_folleto.pdf

### Caractéristiques

- Résolution native : environ 2,5 km.
- Couverture : péninsule Ibérique et Baléares.
- Un domaine distinct existe pour les Canaries.
- Nombre de niveaux verticaux du modèle : 65.
- Prévision : jusqu'à 48 heures.

Les sorties sont horaires, et certaines variables de surface sont disponibles toutes les 15 minutes.

Les cycles principaux de prévision sont 00, 06, 12 et 18 UTC, avec des cycles courts complémentaires à 03, 09, 15 et 21 UTC.

### Données disponibles

Le modèle produit des données en GRIB comprenant notamment :
- Vent U/V.
- Température.
- Humidité.
- Précipitations.
- Variables en niveaux verticaux et en niveaux de pression.

### Limitation concernant l'accès aux données

Il faut distinguer le modèle opérationnel et les données librement téléchargeables.

L'offre publique AEMET propose des données géoréférencées, notamment en GeoTIFF et GeoJSON, mais les produits actuellement documentés ne donnent pas accès à tous les champs tridimensionnels bruts.

La direction du vent pour la péninsule est notamment distribuée à une résolution de 0,40° dans cette offre publique.

La disponibilité des fichiers GRIB complets contenant U/V sur les 65 niveaux du modèle reste donc à confirmer auprès d'AEMET.

**Conclusion : excellente source météorologique pour le sud de l'Espagne, mais l'accès aux champs U/V verticaux bruts doit être validé avant de l'intégrer à notre pipeline.**

---

## 3.3. ICON-EU – DWD (Allemagne)

Source intéressante pour compléter la couverture géographique AROME, notamment dans le sud de l'Espagne.

Documentation :
https://www.dwd.de/SharedDocs/downloads/DE/modelldokumentationen/nwv/icon_d2/icon_d2_dbbeschr_aktuell.pdf

Données :
https://opendata.dwd.de/weather/nwp/v1/m/icon-eu/p/

### Caractéristiques géographiques

- Couverture : Europe et nord de l'Afrique.
- Latitude : environ 29,5° à 70,5° Nord.
- Longitude : environ 23,5° Ouest à 62,5° Est.
- Résolution native : environ 6,5 km.
- Grille native : maillage triangulaire non structuré.
- Une grille régulière latitude/longitude est également distribuée à 0,0625° pour certains champs.

Le modèle couvre donc toute l'Espagne, y compris l'Andalousie.

### Prévisions

Cycles principaux :
- 00 UTC : jusqu'à H+120.
- 06 UTC : jusqu'à H+120.
- 12 UTC : jusqu'à H+120.
- 18 UTC : jusqu'à H+120.

Cycles courts :
- 03, 09, 15 et 21 UTC : jusqu'à H+51.

Pour les sorties sur grille régulière :
- Échéances horaires jusqu'à H+78.
- Échéances toutes les 3 heures ensuite jusqu'à H+120.

Pour les sorties sur grille triangulaire native :
- Échéances horaires jusqu'à H+51.
- Échéances toutes les 6 heures ensuite jusqu'à H+120.

Les champs de vent à 10 mètres U10/V10 sont disponibles toutes les heures jusqu'à la fin des prévisions sur la grille régulière.

Pour les champs verticaux U/V, il faudra vérifier la disponibilité effective de chaque niveau et de chaque grille dans les fichiers GRIB retenus.

### Conclusion

ICON-EU constitue une solution opérationnelle intéressante pour :
- Les parcours dans le sud de l'Espagne.
- Une prévision jusqu'à cinq jours.
- Une visualisation de particules sur les premières 24 à 48 heures.
- Un complément géographique aux données AROME.

La grille native triangulaire nécessite cependant un travail de rééchantillonnage avant de produire un raster régulier adapté à Mapbox.

---

## 3.4. ARPEGE EURAT01 – Météo-France

Cette source mérite également d'être conservée dans les possibilités étudiées.

Documentation technique :
https://donneespubliques.meteofrance.fr/client/document/descriptiontechnique_paquetsarpege_donneespubliques_v3_20240625_376.pdf

### Caractéristiques géographiques

Grille EURAT01 :
- Pas de distribution : 0,1°.
- Latitude : 20° à 72° Nord.
- Longitude : 32° Ouest à 42° Est.
- Couverture : Europe, Afrique du Nord et Atlantique nord-est.

Le sud de l'Espagne est donc couvert.

La grille de distribution à 0,1° est sensiblement moins fine que celle d'AROME EURW1S40.

### Prévisions

- Cycles : 00, 06, 12 et 18 UTC.
- Échéances : H+0 à H+102.
- Pas temporel de la grille EURAT01 : 1 heure.

### Champs verticaux

U et V sont disponibles :
- À 10 mètres.
- Sur 24 niveaux de pression.
- Sur 24 niveaux de hauteur, de 20 à 3 000 mètres.

Les fichiers sont disponibles au format GRIB2.

### Conclusion

ARPEGE EURAT01 présente un avantage important : il couvre toute l'Espagne méridionale et propose des champs U/V en altitude, avec des échéances horaires.

Sa grille de sortie à 0,1° représente cependant un compromis en matière de résolution horizontale.

C'est une alternative particulièrement intéressante à tester pour compléter AROME lorsque HARMONIE n'est pas accessible en données tridimensionnelles.

---

## 3.5. ECMWF IFS Open Data – Centre européen

Source recommandée pour la planification à moyen terme.

Documentation :
https://www.ecmwf.int/en/forecasts/datasets/open-data

### Caractéristiques

- Couverture : mondiale.
- Résolution native : environ 9 km.
- Grilles de distribution : 0,1° et 0,25°.
- Format : GRIB2.
- Champs U/V disponibles en surface et sur différents niveaux verticaux.
- Géopotentiel disponible pour déterminer l'altitude des surfaces de pression.

Depuis le 20 octobre 2026, ECMWF distribue également les sorties IFS à 0,1°, en complément de la grille à 0,25°.

Attention : la grille à 0,1° provient du même modèle d'environ 9 km. Elle ne représente pas une nouvelle simulation avec une résolution native de 0,1°.

### Prévisions

Cycles principaux : 00, 06, 12 et 18 UTC.

Pour les cycles 00 et 12 :
- H+0 à H+144 : pas de 3 heures.
- H+150 à H+360 : pas de 6 heures.

Pour les cycles 06 et 18 :
- H+0 à H+144 : pas de 3 heures.

Le modèle permet donc de couvrir largement la planification d'une semaine.

### Conclusion

ECMWF constitue la source de référence pour la planification à J+1 / J+7 et pour les précipitations.

La fréquence native est moins fine qu'AROME pour les premières échéances, mais la couverture géographique et l'horizon de prévision sont excellents.

---

## 3.6. Open-Meteo – API météorologique mondiale

Open-Meteo reste une source importante à conserver dans notre étude.

Documentation générale :
https://open-meteo.com/en/docs

Documentation DWD :
https://open-meteo.com/en/docs/dwd-api

Documentation ECMWF :
https://open-meteo.com/en/docs/ecmwf-api

Conditions d'utilisation :
https://open-meteo.com/en/terms

### Nature du service

Open-Meteo n'est pas un modèle météorologique unique.

C'est une plateforme qui agrège les données de nombreux modèles nationaux et internationaux :

- ECMWF.
- DWD.
- Météo-France.
- AEMET et autres services météorologiques selon les produits disponibles.
- NOAA.
- JMA.
- UK Met Office.
- Et d'autres fournisseurs.

Son intérêt majeur est sa couverture mondiale.

Le mode `best_match` sélectionne automatiquement le modèle le plus adapté à une position géographique donnée.

La résolution disponible dépend donc du modèle sélectionné et de la localisation.

Les résolutions proposées s'étendent approximativement de 1 à 2 km pour certains modèles régionaux à 9 à 13 km pour les modèles globaux.

### Quelques exemples de modèles

| Modèle | Couverture | Résolution | Horizon |
|---|---|---:|---:|
| DWD ICON-EU | Europe | 6,5 km | 5 jours |
| DWD ICON Global | Monde | 13 km | 7,5 jours |
| ECMWF IFS | Monde | 9 km | 10 à 15 jours selon l'API |

Les données retournées par les API sont généralement disponibles sous forme de séries horaires.

Toutefois, cette fréquence horaire ne signifie pas que tous les modèles réalisent effectivement un nouveau calcul toutes les heures.

Par exemple, ICON-EU et ICON Global fournissent des échéances horaires jusqu'à H+78, puis des échéances toutes les 3 heures. Open-Meteo peut interpoler ces valeurs pour produire une série horaire.

### Variables verticales

L'API DWD propose notamment :
- Vent à 10 mètres.
- Vent sur plusieurs niveaux de pression.
- Vitesse et direction du vent en altitude.
- Hauteur géopotentielle.
- Température et humidité en altitude.

Pour les prévisions générales, l'API propose également :
- Précipitations.
- Probabilité de précipitations.
- Température.
- Rafales.
- Couverture nuageuse.

### Limite pour notre projet Mapbox

Open-Meteo retourne principalement des données météorologiques ponctuelles, sous forme de JSON, CSV ou XLSX.

Il ne fournit pas directement l'ensemble d'une grille numérique U/V en GRIB ou NetCDF, comme le ferait un téléchargement des fichiers bruts du modèle.

Pour fabriquer un Raster Array de particules, il faudrait donc :

1. Interroger l'API sur un ensemble de coordonnées géographiques.
2. Récupérer les valeurs météorologiques aux différents points et échéances.
3. Convertir les vitesses et directions en composantes U/V.
4. Reconstituer une grille régulière.
5. Interpoler les valeurs spatiales.
6. Construire le NetCDF.
7. Publier le Raster Array.

Cette opération est possible, mais elle demande un traitement supplémentaire et ne permet pas de retrouver la résolution native complète du modèle à partir d'un échantillonnage ponctuel.

### Attention à la sélection automatique du modèle

Pour notre besoin de particules, il est préférable de sélectionner explicitement le modèle à utiliser plutôt que de laisser systématiquement `best_match` choisir une source différente selon les points géographiques.

Sinon, un même champ raster pourrait combiner des prévisions issues de modèles différents, ce qui pourrait provoquer des discontinuités.

### Licence et coût

L'API gratuite est réservée aux usages non commerciaux :
- 10 000 appels par jour.
- 5 000 appels par heure.
- 600 appels par minute.

Une utilisation commerciale nécessite une offre payante.

Le serveur Open-Meteo est également open source et peut être auto-hébergé. Cette possibilité demande néanmoins de gérer l'infrastructure, l'ingestion des données météorologiques et les traitements.

**Conclusion : Open-Meteo demeure une source mondiale très intéressante, notamment pour les zones non couvertes par les modèles régionaux. Son exploitation pour produire des rasters de particules est plus complexe que l'utilisation directe des fichiers GRIB des modèles.**

---

# 4. TABLEAU COMPARATIF DES SOURCES

| Source | Résolution de sortie indicative | Pas temporel | Horizon | Couverture |
|---|---:|---|---|---|
| AROME EURW1S40 | 0,025° (~2-3 km) | 1 h | 51 h | Europe occidentale |
| AEMET HARMONIE | 2,5 km natif | Horaire | 48 h | Péninsule Ibérique et Baléares |
| DWD ICON-EU | 6,5 km natif | 1 h puis 3 h ou 6 h selon la grille | 120 h | Europe |
| Météo-France ARPEGE EURAT01 | 0,1° | 1 h | 102 h | Europe et Afrique du Nord |
| ECMWF IFS | ~9 km natif | 3 h puis 6 h | 15 jours | Monde |
| Open-Meteo | Variable selon le modèle | Horaire API, parfois interpolé | 7 à 16 jours selon le service | Monde |

Les valeurs de résolution ne sont pas toutes directement comparables : certaines correspondent à la grille de sortie géographique et d'autres au maillage natif du modèle.

La disponibilité effective des champs verticaux doit aussi être vérifiée pour chaque produit et chaque grille.

---

# 5. STRATÉGIE DE SÉLECTION DES SOURCES

La stratégie envisagée est la suivante.

## Pour les particules à J+1

Priorité :

1. AROME EURW1S40 pour les zones couvertes.
2. HARMONIE-AROME pour le sud de l'Espagne si les GRIB tridimensionnels sont accessibles.
3. DWD ICON-EU pour le sud de l'Espagne si les données HARMONIE ne sont pas accessibles.
4. ARPEGE EURAT01 comme autre solution de complément géographique.

## Pour la planification à J+1 / J+7

Priorité :

1. ECMWF IFS Open Data.
2. Open-Meteo comme source API mondiale complémentaire.

Les données de vent et de précipitations seront exploitées sur une visualisation 2D.

---

# 6. GÉNÉRATION D'UN RASTER À ALTITUDE VARIABLE

Cette partie constitue une piste technique particulièrement intéressante pour simplifier notre visualisation Mapbox.

L'idée est de ne pas créer plusieurs couches de particules correspondant à différents niveaux verticaux.

Nous voulons produire un seul champ U/V bidimensionnel dont l'altitude de prélèvement varie en fonction du relief et du profil du GPX.

Le résultat final sera un raster adapté au parcours.

## 6.1. Principe général

On dispose de trois éléments :

1. La trace GPX avec ses coordonnées et ses altitudes.
2. La grille météorologique avec ses coordonnées géographiques et son relief.
3. Les champs U/V disponibles à différents niveaux verticaux et horaires.

L'objectif consiste à extraire, pour chaque cellule géographique concernée, les valeurs U et V correspondant à l'altitude de la route à proximité.

Nous obtenons ainsi un champ météorologique bidimensionnel personnalisé.

Il ne s'agit pas d'une véritable simulation atmosphérique 3D, mais d'une surface d'échantillonnage verticale qui suit le profil du parcours.

## 6.2. Pourquoi ne pas utiliser une simple altitude moyenne ?

Une première solution serait de calculer l'altitude moyenne du GPX.

Exemple :
- Parcours de 150 km.
- Départ à 500 m.
- Sommet à 2 600 m.
- Altitude moyenne : 1 500 m.

On pourrait alors sélectionner un seul niveau météorologique correspondant à cette altitude.

Cette solution est très simple à mettre en œuvre.

Mais elle présente une limite : le vent affiché dans les vallées correspondrait à un niveau météorologique beaucoup plus élevé que celui du parcours.

À l'inverse, au sommet du col, le vent pourrait être prélevé trop près du terrain.

Pour un circuit comportant de fortes variations altimétriques, cette méthode risque donc de perdre une partie de son intérêt.

## 6.3. Solution recommandée : altitude variable selon la trace GPX

Je recommande une extraction verticale variable.

Le principe est le suivant.

### Étape 1 : connaître l'altitude de la route

Le GPX fournit :
- Latitude.
- Longitude.
- Altitude.
- Distance cumulée.

On interpole le profil altimétrique entre les points GPX.

Pour chaque cellule météorologique située dans le corridor du parcours, on détermine l'altitude de la portion de route la plus proche.

### Étape 2 : connaître l'altitude du terrain du modèle

On utilise le champ orographique d'AROME ou le fichier constant de la grille.

Il faut distinguer :

- L'altitude de la route au-dessus du niveau moyen de la mer.
- L'altitude du terrain représenté par la maille météorologique.

Ces deux altitudes peuvent être différentes.

### Étape 3 : calculer la hauteur recherchée

On définit :

Z_route : altitude de la route au-dessus du niveau moyen de la mer.

Z_modèle : altitude du terrain représenté par le modèle.

H_cible : hauteur du point recherché au-dessus de la route.

Pour une hauteur de vent de référence de 10 mètres au-dessus de la route :

H_recherche = Z_route + 10 - Z_modèle

Cette valeur doit être exprimée dans le même référentiel vertical que les niveaux météorologiques utilisés.

### Étape 4 : rechercher les niveaux météorologiques correspondants

On recherche les deux niveaux verticaux qui encadrent H_recherche.

Exemple :

| Niveau AROME | Vent U | Vent V |
|---|---:|---:|
| 250 m | 8 m/s | 4 m/s |
| 375 m | 12 m/s | 6 m/s |

Pour une hauteur recherchée de 300 m, on effectue une interpolation entre les deux niveaux.

Le calcul est effectué séparément sur U et V.

### Étape 5 : reconstruire le champ horizontal

On répète cette opération pour chaque cellule de la grille située dans le corridor du parcours.

Pour chacune de ces cellules, on obtient :
- U à l'altitude recherchée.
- V à l'altitude recherchée.

On construit ainsi une nouvelle grille bidimensionnelle.

Ce traitement est répété pour chaque échéance temporelle.

## 6.4. Précaution importante concernant les niveaux GRIB

C'est un point fondamental.

Les niveaux verticaux provenant de différents modèles ne possèdent pas nécessairement la même référence.

Les niveaux GRIB identifiés `HAUTEUR` ne doivent pas être interprétés automatiquement comme des altitudes au-dessus du niveau moyen de la mer.

Il faut notamment vérifier la propriété :

`typeOfLevel`

Si elle indique :

`heightAboveGround`

alors un niveau de 1 500 mètres signifie 1 500 mètres au-dessus du terrain du modèle.

Il ne signifie pas 1 500 mètres au-dessus du niveau de la mer.

C'est la définition standard de ce type de niveau GRIB.

Il existe plusieurs situations :

### Cas A : niveaux heightAboveGround

Les niveaux sont exprimés en mètres au-dessus du terrain du modèle.

Le calcul est :

H_cible_AGL = Z_route_MSL + H_référence - Z_terrain_modèle_MSL

Il faut interpoler U et V entre les niveaux disponibles.

### Cas B : niveaux heightAboveSea ou altitude absolue

Les niveaux correspondent à une hauteur référencée au niveau moyen de la mer.

Dans ce cas, on compare directement l'altitude cible avec les niveaux de données.

Il faut vérifier la définition exacte dans les métadonnées GRIB.

### Cas C : niveaux isobares

Les niveaux sont exprimés en pression, par exemple :
- 925 hPa.
- 850 hPa.
- 700 hPa.
- 500 hPa.

Ces niveaux ne correspondent pas à des altitudes fixes.

L'altitude d'une surface de pression varie en fonction de la position géographique et du temps.

Il faut donc récupérer le géopotentiel correspondant au même niveau de pression, à la même échéance et à la même position.

Si le géopotentiel est exprimé en m²/s², il faut le convertir en hauteur géopotentielle en mètres en divisant par l'accélération de la pesanteur.

Attention également aux surfaces isobares situées sous le terrain dans les zones montagneuses : ces valeurs doivent être considérées comme indisponibles.

### Cas D : niveaux de modèle ou niveaux hybrides

Certains modèles, notamment ICON, utilisent des coordonnées verticales hybrides ou des niveaux de modèle.

Ces niveaux ne sont pas des altitudes fixes.

Il faut exploiter les variables de hauteur ou de géopotentiel associées pour calculer leur position verticale réelle avant interpolation.

**Règle générale : ne jamais considérer que deux niveaux portant le même nombre dans deux modèles représentent nécessairement la même hauteur physique.**

## 6.5. Autres précautions entre les différentes sources

Si nous souhaitons combiner AROME, ICON-EU, ARPEGE et ECMWF, plusieurs opérations seront indispensables.

### Référence géographique

Les modèles n'utilisent pas tous la même géométrie de grille.

Exemples :
- AROME EURW1S40 : grille géographique à 0,025°.
- ARPEGE EURAT01 : grille géographique à 0,1°.
- ICON-EU : grille native triangulaire et grille géographique régulière à 0,0625°.
- ECMWF : grilles de distribution à 0,1° et 0,25°.

Il faudra définir une grille cible commune pour le raster final.

Outils possibles :
- GDAL.
- Rasterio.
- xarray.
- CDO.
- PyProj.

### Référence verticale

Il faudra harmoniser :
- Les niveaux au-dessus du sol.
- Les niveaux au-dessus du niveau de la mer.
- Les niveaux de pression.
- Les coordonnées verticales hybrides.

L'orographie utilisée par chaque modèle doit également être connue.

### Référence temporelle

Les prévisions doivent correspondre à la même date et à la même heure de validité.

Il ne faut pas associer par erreur :
- Un vent AROME valable à 12 UTC.
- Un vent ICON valable à 09 UTC.

Il faut contrôler le cycle d'initialisation et le temps de validité de chaque champ.

### Composantes du vent

Les deux composantes U et V doivent être correctement orientées.

Il faudra notamment vérifier le paramètre GRIB `uvRelativeToGrid`.

Certains champs sont exprimés dans le repère géographique est/nord, d'autres peuvent être exprimés dans le repère de la grille.

En cas de grille tournée, les vecteurs doivent être transformés dans le repère géographique avant d'être utilisés par Mapbox.

Les valeurs doivent également être harmonisées en m/s.

Mapbox attend les composantes dans cet ordre :
1. Est-Ouest.
2. Nord-Sud.

### Mélange de modèles

Il est préférable d'utiliser un modèle homogène pour un même domaine géographique.

Si plusieurs modèles doivent être combinés :
- Harmoniser leurs grilles.
- Harmoniser les heures de validité.
- Harmoniser les unités.
- Harmoniser les références verticales.
- Gérer les zones de recouvrement.

La transition doit être réalisée sur les composantes U et V, jamais directement sur les angles de direction du vent.

Une fusion progressive dans une zone de recouvrement peut permettre de limiter les discontinuités.

---

# 7. STRUCTURE DU RASTER FINAL

Le résultat du traitement pourrait être un fichier NetCDF multidimensionnel.

Exemple pour AROME :

`wind_route.nc`

Dimensions :

- time = 25 ou 52 échéances selon le besoin.
- latitude = nombre de lignes.
- longitude = nombre de colonnes.

Variables :

- U(time, latitude, longitude)
- V(time, latitude, longitude)

Les variables U et V contiennent déjà les valeurs interpolées verticalement en fonction de l'altitude de la trace GPX.

Le fichier ne conserve donc plus la totalité des niveaux verticaux du modèle.

Il contient uniquement le champ adapté au parcours.

Les valeurs pourront ensuite être envoyées dans Mapbox Raster MTS.

La recette Raster Array sélectionnera les deux variables :
- U en premier.
- V en second.

La dimension temporelle permettra de sélectionner les bandes correspondant aux échéances de prévision.

---

# 8. LIMITES DE LA VISUALISATION MAPBOX

Il faut distinguer trois notions.

### Affichage des particules

Une couche `raster-particle` utilise un champ U/V horizontal pour animer les particules.

### Élévation cartographique

Mapbox permet de positionner une couche de particules à une élévation donnée avec `raster-particle-elevation`.

Cette propriété ne transforme cependant pas les particules en véritables particules atmosphériques tridimensionnelles.

### Raster à altitude variable

Le raster proposé ici contient des vents prélevés à différentes hauteurs selon la position géographique.

Il reste un champ météorologique horizontal unique.

Cela permet de conserver :
- Une seule source Raster Array.
- Une seule couche `raster-particle`.
- Un seul rendu animé.
- Une sélection temporelle globale.

Le rendu suit le profil d'altitude du GPX sur le plan météorologique, mais les particules ne se déplacent pas verticalement dans un volume 3D.

Autre limite : la sélection temporelle native Mapbox s'applique à toute la couche. Si l'on souhaite que chaque point du raster corresponde à l'heure de passage spécifique d'un groupe, il faudra produire un champ composite temporel particulier.

---

# 9. ARCHITECTURE TECHNIQUE ENVISAGÉE

## Sources

AROME / ICON-EU / ARPEGE / ECMWF / Open-Meteo.

## Traitement Python

Outils :
- ecCodes : décodage des GRIB.
- cfgrib : lecture GRIB avec xarray.
- xarray : manipulation des dimensions temporelles et verticales.
- NumPy / SciPy : interpolation.
- GDAL : traitement des grilles.
- Rasterio : manipulation des rasters.
- PyProj : transformation des coordonnées.
- CDO : rééchantillonnage météorologique et géospatial.

## Chaîne de production

1. Télécharger les données météorologiques.
2. Identifier les grilles, niveaux et échéances.
3. Extraire U et V.
4. Lire l'orographie.
5. Lire le profil altimétrique du GPX.
6. Calculer l'altitude cible pour chaque maille du corridor.
7. Interpoler U/V verticalement.
8. Rééchantillonner sur la grille cible si nécessaire.
9. Produire le NetCDF.
10. Publier le Raster Array via Mapbox MTS.
11. Ajouter la source et la couche `raster-particle` dans Mapbox GL JS.

---

# 10. PLAN DE DÉVELOPPEMENT PROPOSÉ

## Phase 1 : validation des fichiers AROME

Objectif : vérifier la structure réelle des fichiers GRIB EURW1S40.

Opérations :
- Identifier la grille exacte.
- Vérifier les coordonnées.
- Vérifier la disponibilité des champs U/V aux 25 niveaux HAUTEUR.
- Vérifier `typeOfLevel`.
- Vérifier les unités et les références verticales.
- Vérifier le champ d'altitude du terrain.

Résultat attendu : disposer d'un fichier GRIB AROME parfaitement caractérisé.

## Phase 2 : premier raster de vent

Objectif : produire une première animation Mapbox.

- Sélection d'un parcours GPX.
- Sélection d'un seul niveau vertical pour commencer.
- Extraction de U/V.
- Production du NetCDF.
- Publication dans Mapbox Raster MTS.
- Affichage des particules.

Résultat attendu : une première animation de vent opérationnelle sur la carte satellite avec relief.

## Phase 3 : raster à altitude variable

Objectif : adapter le vent au profil du circuit.

- Lecture du profil GPX.
- Extraction de l'orographie.
- Calcul des hauteurs cibles.
- Interpolation verticale par maille.
- Production du raster U/V personnalisé.

Résultat attendu : une seule couche de particules dont le champ météorologique suit l'altitude du parcours.

## Phase 4 : couverture géographique étendue

- AROME EURW1S40 pour son domaine.
- ICON-EU pour le complément géographique espagnol.
- ARPEGE EURAT01 comme alternative.
- Étude de l'accès aux champs GRIB tridimensionnels HARMONIE.

Résultat attendu : étendre la visualisation à l'ensemble des circuits souhaités.

## Phase 5 : planification hebdomadaire

- Intégration ECMWF IFS.
- Gestion des échéances jusqu'à J+7.
- Vents 2D.
- Précipitations.
- Publication des Raster Tilesets correspondants.

---

# 11. CONCLUSION ET ORIENTATIONS RETENUES

La priorité du projet reste la visualisation des particules de vent dans Mapbox.

La stratégie recommandée à ce stade est :

**Pour la visualisation J+1 :**

AROME EURW1S40 constitue la source prioritaire pour les circuits situés dans sa zone de couverture.

Il fournit des champs U/V aux différents niveaux verticaux, sur des échéances horaires jusqu'à H+51.

Pour le sud de l'Espagne, plusieurs possibilités restent ouvertes :
- HARMONIE-AROME si les champs GRIB tridimensionnels sont accessibles.
- ICON-EU pour une solution opérationnelle.
- ARPEGE EURAT01 pour une autre solution disposant de champs U/V verticaux et d'échéances horaires.

**Pour la planification J+1 à J+7 :**

ECMWF IFS est la source principale recommandée.

Open-Meteo reste une solution mondiale complémentaire, notamment pour des données ponctuelles et des zones géographiques particulières. Son utilisation pour construire des rasters continus demande toutefois des traitements supplémentaires.

**Pour la transformation des données :**

Le principe retenu est la création d'un raster U/V à altitude variable, adapté au profil du GPX.

Plutôt que de conserver plusieurs couches verticales dans Mapbox, le serveur Python extrait les données météorologiques aux hauteurs correspondant au parcours.

Le résultat est un seul champ bidimensionnel U/V pour chaque échéance temporelle.

Ce fonctionnement permet de simplifier considérablement l'intégration et l'affichage dans Mapbox.

**La prochaine étape technique prioritaire est donc la validation d'un fichier GRIB AROME EURW1S40 réel, afin de confirmer précisément les références verticales et la structure des champs U/V avant de développer le traitement du raster à altitude variable.**

---

# 12. DOCUMENTATION DE RÉFÉRENCE

### Météo-France

AROME :
https://donneespubliques.meteofrance.fr/client/document/doc_arome_pour-portail_20250806_410.pdf

ARPEGE :
https://donneespubliques.meteofrance.fr/client/document/descriptiontechnique_paquetsarpege_donneespubliques_v3_20240625_376.pdf

Portail de données :
https://donneespubliques.meteofrance.fr/

### AEMET

HARMONIE-AROME :
https://www.aemet.es/en/eltiempo/prediccion/modelosnumericos/harmoniearome

Documentation technique :
https://repositorio.aemet.es/bitstream/20.500.11765/7288/1/Harmonie_folleto.pdf

### DWD

Documentation ICON :
https://www.dwd.de/SharedDocs/downloads/DE/modelldokumentationen/nwv/icon_d2/icon_d2_dbbeschr_aktuell.pdf

Open Data :
https://opendata.dwd.de/weather/nwp/v1/m/icon-eu/p/

### ECMWF

Open Data :
https://www.ecmwf.int/en/forecasts/datasets/open-data

Documentation technique :
https://confluence.ecmwf.int/spaces/DAC/pages/272310539/ECMWF+open+data+real-time+forecasts+from+IFS+and+AIFS

### Open-Meteo

API générale :
https://open-meteo.com/en/docs

API DWD :
https://open-meteo.com/en/docs/dwd-api

API ECMWF :
https://open-meteo.com/en/docs/ecmwf-api

Conditions d'utilisation :
https://open-meteo.com/en/terms

### Mapbox

Exemple officiel de visualisation du vent :
https://docs.mapbox.com/mapbox-tiling-service/examples/raster-mts-wind/

Formats Raster MTS :
https://docs.mapbox.com/mapbox-tiling-service/raster/supported-file-formats/

Spécification Raster Array :
https://docs.mapbox.com/mapbox-tiling-service/recipe-specification/rasterarray/

Spécification des couches :
https://docs.mapbox.com/mapbox-gl-js/style-spec/reference/layers/