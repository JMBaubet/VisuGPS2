# PRD — GPX Météo
## Application de visualisation météo pour parcours cyclistes (vélo de route, Europe, montagne)

**Version :** démo fonctionnelle (fichier HTML autonome)
**Périmètre géographique :** France, Espagne, Italie, Suisse limitrophe
**Périmètre horaire :** 48 heures après le départ
**Statut :** prototype avancé, prêt pour itérations

---

## 1. Contexte et objectifs

L'application cible les cyclistes sur route qui préparent ou simulent un parcours montagneux (cols, demi-tours au sommet). Elle doit permettre de répondre à trois questions :
- **Fait-il beau / froid / venteux ?** le long du tracé, heure par heure.
- **Le vent sera-t-il de face ou de dos ?** à chaque instant du parcours.
- **Quand passer les cols ?** avec un profil altimétrique et une heure de passage estimée.

L'application n'est pas un outil de navigation ni un planificateur multi-utilisateurs. C'est un outil d'analyse météorologique ponctuel, utilisé avant ou pendant un trajet, à partir d'une trace GPX personnelle.

---

## 2. Périmètre

### 2.1 Dans le périmètre
- Lecture d'une trace GPX.
- Extraction d'échantillons tous les 5 km et détection des sommets.
- Calcul des heures de passage par vitesse linéaire.
- Récupération des prévisions météo via Open-Meteo.
- Affichage cartographique, profils altimétriques, courbes météo.
- HUD dynamique synchronisé à un curseur.
- Widgets flottants détachables.

### 2.2 Hors périmètre (V1)
- Navigation pas-à-pas.
- Multi-trace, comparaison de parcours.
- Enregistrement / partage de sessions.
- Comptes utilisateurs, persistance.
- Alertes push en temps réel.
- Météo au-delà de 48 h.
- Prévisions d'ensemble (probabilistes).

---

## 3. Sources et récupération des données

### 3.1 Source unique : Open-Meteo
- **Endpoint :** `https://api.open-meteo.com/v1/forecast`
- **Authentification :** aucune (API ouverte).
- **Format :** JSON, tableau d'objets (un par point) si requête multi-points.
- **Fuseau interne :** `timezone=UTC` côté API. Les heures sont converties en heure locale du navigateur à l'affichage.

### 3.2 Variables demandées (à chaque requête)

**Variables générales :**
- `temperature_2m` (°C)
- `wind_speed_10m` (km/h)
- `wind_direction_10m` (degrés, provenance)
- `wind_gusts_10m` (km/h)
- `precipitation` (mm/h)
- `sunshine_duration` (secondes par heure)
- `weather_code` (code WMO 0–99)
- `cloud_cover` (%)
- `snowfall` (cm/h)
- `freezing_level_height` (m, altitude de l'isotherme 0 °C)

**Variables de direction en altitude** pour les niveaux de pression :
`1000, 975, 950, 925, 900, 850, 800, 700 hPa`
Pour chaque niveau :
- `wind_direction_{level}hPa`
- `geopotential_height_{level}hPa` (altitude réelle du niveau au point et à l'échéance)

### 3.3 Sélection du niveau de vent pertinent par point

- Pour chaque point échantillonné, on compare l'altitude du point (`ele` du GPX) à la `geopotential_height` de chaque niveau au moment du passage.
- On retient **le niveau dont l'altitude réelle est la plus proche** de l'élévation du point (approche dynamique, pas de paliers arbitraires).
- **Fallback** si `geopotential_height` indisponible : altitudes moyennes estimées (`1000hPa ≈ 110 m`, `925 ≈ 800 m`, `850 ≈ 1500 m`, `700 ≈ 3000 m`). Le HUD/popup indique « estimé » dans ce cas.
- Le niveau retenu est exposé à l'utilisateur (popup, badges) : « niveau 700 hPa, alt. 2890 m, écart 30 m ».

### 3.4 Surcharge d'altitude par point

- La requête multi-points envoie `elevation=...` avec l'altitude exacte de chaque point.
- Objectif : forcer le downscaling d'Open-Meteo à cette altitude (modèle de terrain 90 m, AROME 1,5 km en France, ICON-D2/EU ailleurs en Europe).
- Conséquence : la température, le vent et le gel reflètent le col et non la vallée.

### 3.5 Fenêtre temporelle et `forecast_days`

- Fenêtre utilisateur : `[departure, departure + 48 h]`.
- `forecast_days = ceil((endMs − todayStart) / 24h) + 1`, borné à `[2, 16]` (limite API).
- Les points dont `passageUtcMs > departure + 48 h` sont **exclus de la requête météo**. Ils restent visibles sur la carte (trace complète) mais sans widget.

### 3.6 Requêtes par lots

- **Lot max : 50 points** par requête (limite pratique d'Open-Meteo sur URL multi-points).
- Les coordonnées et élévations sont envoyées en CSV dans l'URL.
- Les erreurs HTTP déclenchent un message dans le panneau de statut et l'analyse est abandonnée.

### 3.7 Interpolation météo à la volée (côté client)

Deux types d'interpolation sont utilisés :

1. **Interpolation météo dense** (`interpolateWeatherPointAt`) : entre deux points échantillonnés (5 km / sommets), la vitesse, les rafales, la température sont interpolées linéairement ; la direction du vent et le cap sont interpolés **circulairement** (moyenne vectorielle sur le cercle unité). Sert aux courbes lissées et au HUD.

2. **Interpolation per-km** (`interpolatePerKmAt`) : les données calculées par km (±500 m de cap, vitesse météo interpolée) sont interpolées pour produire un maillage dense destiné au dégradé de l'aire colorée sous la courbe de vent.



---

## 4. Traitement de la trace


### 4.1 Échantillonnage météo
- 1 point tous les 5 km par **interpolation linéaire** sur la trace lissée (lat, lon, ele, dist).

### 4.2 Détection de sommets
Critères cumulés :
- Un sommet **remplace** le point 5 km le plus proche s'il est à moins de 1,5 km, sinon il est ajouté. Le point porte `isSummit = true`.

### 4.3 Cap du cycliste — deux logiques
- **Cap local pour l'analyse météo** (`computeHeadingAt`, ±500 m) : cap amont (`bearing(back→point)`) et cap aval (`bearing(point→fwd)`). Si l'écart angulaire ≥ 90°, marquage `uturnFlag = true` et cap retenu = cap amont. Sinon cap = `bearing(back→fwd)`. Sert aux popups, cartes latérales et courbe de vent.
- **Cap instantané pour le HUD** (`computeInstantHeading`, ±50 m) : `bearing(back→fwd)` sans logique U-turn. L'aiguille tourne en continu au fil des virages et passe naturellement par la perpendiculaire lors d'un demi-tour.

### 4.4 Angle de vent relatif
- `relSigned = ((windDirFrom − heading + 540) % 360) − 180` (dans `[-180, 180]`).
- `relAngleAbs = |relSigned|` (dans `[0, 180]`).
- Libellés : `< 22.5°` plein face, `< 67.5°` 3/4 face, `< 112.5°` de travers, `< 157.5°` 3/4 dos, sinon plein dos.

---

## 5. Affichages — chapitres dédiés

### 5.1 Carte et marqueurs

**Rôle** : contextualiser la trace géographiquement et porter les marqueurs météo.

**Caractéristiques**
- Marqueurs tous les 5 km + sommets : cercle 36 px, icône WMO, badge température sous le cercle.
- Marqueur sommet : bordure renforcée + badge ⛰.
- Couleur de bordure = classe météo (ensoleillé / nuageux / pluie / neige / verglas / brouillard / orage).
- Marqueur curseur (cercle blanc à halo) au-dessus de tout, non interactif.
- `fitBounds` sur la trace complète au chargement.

**Contraintes**
- Le rendu SVG/DOM des icônes est limité à des tailles raisonnables (36 px) : le nombre de marqueurs à l'écran doit rester lisible. Tout comme pour les étiquettes on pourra paramètrer la pré et post visualisation par rapport à l'avancement du curseur. 



**Points d'interrogation / amélioration possible**
- Marqueurs adaptatifs : masquer ceux qui se chevauchent selon le niveau de zoom.
- Marqueur « sommet » toujours visible (dézoomer ne doit pas le masquer).
- Cluster météo pour les portions homogènes.


---

### 5.2 HUD

**Rôle** : lecture instantanée de l'état météo au point courant, sans quitter la carte des yeux durant la visualisation.

**Caractéristiques**
- Panneau HTML flottant en haut à droite de la carte, fond `rgba(15,23,42,0.92)`, bordure 1 px, largeur ~200 px.
- **En-tête** : heure de passage locale et distance (km).
- **Bloc principal** : icône météo 28 px + température 30 px colorée par plage (bleu < 0, cyan < 5, vert < 10, jaune < 20, orange < 28, rouge au-delà) + libellé d'état.
- **Bloc vent** :
  - Rose des vents SVG 60×60 avec triangle « avant » fixe en haut (orientation du vélo).
  - Flèche colorée tournant selon `rotation = (180 + relSigned) mod 360`.
    - Vent de face → flèche vers le bas.
    - Vent de dos → flèche vers le haut.
    - Vent de droite → flèche vers la gauche.
    - Vent de gauche → flèche vers la droite.
  - Vitesse en gros + rafales + libellé directionnel coloré (Vuetify, voir §7).
  - Avertissement ⚠︎ si `uturnFlag` (détecté à ±500 m) — indépendant du cap instantané.
- **Grille 2×2** : pluie (mm/h), ensoleillement (min/h), altitude (m), pente instantanée (flèche + %).
- Cap instantané recalculé à chaque frame via `computeInstantHeading(trace, dist, 50)`.

**Contraintes**
- Le HUD ne masque jamais la trace : placement dans un coin, taille compacte.
- Un seul HUD à la fois : pas de comparaison A/B dans cette version.
- La pente instantanée nécessite une trace lissée : sur du GPS bruité, la pente oscille autour de 0.

**Points d'interrogation / amélioration possible**
- Bouton « masquer HUD » pour libérer la carte.
- Afficher la **limite 0 °C** et le **refroidissement éolien** dans le HUD.
- Afficher la **fenêtre de pluie imminente** (dans les 30 min) sous forme de bandeau.
- Variante « ghost » : marqueur 30 min devant le curseur montrant ce qui attend.
- Mode « navigation » : HUD étendu avec prochaine bifurcation, distance au sommet.
- Accessibilité daltonien : la couleur seule ne doit pas porter l'information (la flèche + libellé le font déjà).

---

### 5.3 Profil altimétrique

**Rôle** : visualiser le relief et repérer les sommets.

**Caractéristiques**
- SVG 360×110, fond bleu acier semi-transparent, courbe bleue.
- Marqueurs de sommets (orange) et de points 5 km (bleu clair), cliquables → `flyTo` carte.

- **Aucun point tous les X km** en fond (les courbes météo portent déjà les points cliquables).

N'est pas nécessaire dans l'application VisuGPS2

---

### 5.4 Courbe de température

**Rôle** : visualiser l'évolution de la température le long du parcours.

**Caractéristiques**
- SVG 360×110 (ou 820×490 en fenêtre flottante).
- Courbe orange pleine.
- **Fond altimétrique gris** (silhouette discrète, opacité 0.18–0.20), sans marqueurs de points.
- **Ligne pointillée orange à 0 °C** (repère gel).
- Points cliquables aux 5 km + sommets, colorés par plage de température.
- Point d'origine porteur de `data-lat`/`data-lon` pour `flyTo`.
- Coordonnées SVG stockées dans `svg.__chartMeta` pour la ligne de curseur.
- Ligne de curseur blanche pointillée superposée (voir §5.7).

**Contraintes**
- Les points d'origine (5 km) sont cliquables mais le clic ne doit pas déclencher le drag du curseur → `e.stopPropagation()`.
- Le drag tient compte du `preserveAspectRatio="xMidYMid meet"` (letterbox) pour rester précis.

**Points d'interrogation / amélioration possible**
- Ajouter la **température ressentie** (refroidissement éolien) en second trait. 

---

### 5.5 Courbe de vent (aire colorée sous la courbe)

**Rôle** : porter la direction ET la force du vent sur un seul canal visuel, sans surcharge.

**Caractéristiques**
- SVG 380×150 (ou 820×460 en fenêtre flottante).
- **Aire colorée entre l'axe des abscisses et la courbe de vitesse** :
  - Un **unique `<rect>`** rempli par un **`<linearGradient>` horizontal multi-stops** (~160 à 500 stops).
  - Un **`<clipPath>`** contenant la forme de l'aire (courbe en haut, axe en bas).
  - Résultat : dégradé continu, sans couture verticale.
- **Courbe blanche** (2,5 px) soulignant le bord supérieur.
- **Rafales** en rose pointillé (2 px).
- **Fond altimétrique gris** (opacité 0.10), sans marqueurs.
- **Hachures diagonales** dans les zones `uturnFlag = true`, elles aussi rendues via `<rect fill="pattern">` + `<clipPath>` de sous-chemins contigus.
- Points 5 km + sommets cliquables, colorés selon `getWindColor(relAngle, windSpeed)`.
- Légendes sous le graphique : gradient face→dos, barre d'intensité (lighten-4 → darken-4).
- Ligne de curseur blanche pointillée superposée.

**Contraintes**
- **Ne jamais dessiner l'aire comme une juxtaposition de `<polygon>`** : les jointures créent des traits verticaux d'anti-aliasing (artefact Skia/Chrome). Solution : `<rect>` + `<clipPath>` (cf. ci-dessus).
- **Ne pas mettre `shape-rendering="crispEdges"`** : aggrave les artefacts aux frontières.
- Le pattern hachures doit contenir un `<rect fill="none">` explicite pour forcer la transparence, sinon le fond du pattern peut masquer l'aire.
- Le multi-gradient a une limite pratique (~500 stops). Au-delà, il faut regrouper les échantillons.
- Le rendu reste stable jusqu'à ~500 points par courbe.

**Points d'interrogation / amélioration possible**
- **Vraie détection de demi-tour** (segmentation aller/retour) pour remplacer l'heuristique de différence de caps. Objectif : supprimer les faux positifs sur les lacets serrés et détecter les demi-tours progressifs.
- Afficher la **direction 16 points** en surbrillance sous le curseur.
- Annoter les **changements de direction** (petites flèches le long de l'axe).
- Variante « ruban 3D drapé » sur le tracé lui-même.
- Rendre le fond altimétrique activable/désactivable.

---

### 5.6 Panneau latéral : cartes météo par point

**Rôle** : lister les points analysés de manière exploitable.

**Caractéristiques**
- Une carte par point (5 km + sommets).
- Bordure gauche colorée selon la classe météo.
- En-tête : icône, distance, altitude, icône WMO.
- Ligne d'état + heure de passage.
- Statistiques condensées : température, vent (km/h + direction 16 points + pastille couleur relative), pluie.
- Seconde ligne : ensoleillement (min/h), nuages (%), limite 0 °C (m).
- Clic → `flyTo` carte.

**Contraintes**
- Longue liste sur les parcours longs (scroll).
- Les cartes ne portent pas de curseur : elles sont purement cliquables.

**Points d'interrogation / amélioration possible**
- **Filtres** (pluie seulement, vent > 30 km/h, gel).
- **Tri** par altitude, par sévérité météo, par heure de passage.
- **Recherche** par km.
- Regroupement par tronçon homogène (plutôt qu'une carte par point).
- Pastille de tendance (amélioration / dégradation dans les 30 prochaines minutes).

---

### 5.7 Curseur (slider + drag + marqueur carte)

**Rôle** : explorer le parcours en continu et synchroniser tous les affichages.

**Caractéristiques**
- **Slider** dans le panneau latéral :
  - Plage `[0, totalDist]`, pas de 50 m.
  - Affichage live : « km X.X · HH:MM ».
  - Trois boutons : Lire/Pause, Début, Fin.
- **Drag sur les courbes** (vent et température, y compris dans les fenêtres flottantes) :
  - Curseur souris `ew-resize` sur les SVG.
  - Calcul de la position via `__chartMeta` (dimensions, marges) + `preserveAspectRatio`.
  - Un clic sur un cercle (point 5 km) ne déclenche pas le drag.
- **Ligne verticale** pointillée blanche superposée aux courbes, à la position courante.
- **Marqueur sur la carte** : cercle blanc à halo, mis à jour à chaque frame, non interactif.
- **Animation lecture** : vitesse simulée (30 km/h) × facteur d'accélération (×4 pour la démo), bouton Pause qui interrompt l'animation, `requestAnimationFrame` pour la fluidité.
- **Synchronisation bidirectionnelle** : slider ↔ drag ↔ carte, tous partagent `cursorState.dist`.

**Contraintes**
- Le curseur ne peut pas aller au-delà de `totalDist`.
- Sur les parcours longs, `slider.step = 50` m reste gérable mais l'animation est lente ; le facteur d'accélération est ajustable.
- Le marqueur carte est ajouté par-dessus les marqueurs météo (`zIndexOffset = 1000`), il peut masquer l'icône météo sous lui.

**Points d'interrogation / amélioration possible**
- **Aimantation** sur les événements (sommets, lever/coucher du soleil, bascule de vent, début de pluie) plutôt qu'un pas régulier.
- **Deux curseurs** (A / B) pour comparer deux moments du parcours.
- **Curseur sur le profil altimétrique** également.
- **Curseur temporel** (heure de départ déplaçable) → recalcule toute la météo.
- **Heatmap 2D distance × heure de départ** pour visualiser la fenêtre optimale.
- **Clavier** (flèches gauche/droite, PageUp/Down).

---

### 5.8 Popups

**Rôle** : détail exhaustif d'un point au clic sur un marqueur. en mode visualisation et traitement méteo

**Caractéristiques**
- Ouverture au clic sur un marqueur météo (5 km ou sommet).
- Contenu : altitude, heure de passage, cap du cycliste (16 points + degrés), état, température, vent (vitesse, direction 16 points, niveau de pression sélectionné, altitude réelle du niveau, écart, mention « estimé » si fallback), vent/parcours (libellé + degrés, couleur Vuetify), rafales, pluie, ensoleillement (min/h), nuages (%), limite 0 °C, neige (si > 0).
- Avertissement ⚠︎ « virage serré » si `uturnFlag`.

**Contraintes**
- La popup n'est pas ouverte par défaut ; le HUD porte l'information du point courant.
- Les popups ne se mettent pas à jour automatiquement au déplacement du curseur (statiques, ouvertes à la demande).

**Points d'interrogation / amélioration possible**
- **Popup du point courant** (au curseur) en plus du HUD, avec plus de détails.
- Comparaison « maintenant / dans 30 min / dans 1 h ».
- Boutons d'action (recentrer la carte, copier les coordonnées, ouvrir dans un autre outil).

---

### 5.9 Fenêtres flottantes détachables

**Rôle** : agrandir les courbes pour une lecture précise, sans changer d'écran.

**Caractéristiques**
- Bouton `⇱` dans le titre de chaque panneau de courbe.
- Ouvre une fenêtre `position: fixed` de 820×490 (température) ou 840×530 (vent), déplaçable par la barre de titre.
- Empilement en cascade (décalage 50 px par fenêtre ouverte).
- Bouton `✕` pour refermer et rattacher.
- Redessin automatique au redimensionnement ou à la réanalyse.
- Le `viewBox` passe de 360×110 à 800×400 : polices plus lisibles, grille plus fine (5 lignes Y), graduations X adaptées à la longueur, épaisseur de trait et taille des points augmentées.
- État conservé dans `lastData` : une nouvelle analyse met à jour les fenêtres sans les fermer.

**Contraintes**
- Une seule fenêtre par courbe (pas de duplication).
- Le drag de la fenêtre et le drag du curseur dans le SVG partagent la souris : `e.stopPropagation()` nécessaire, `mousedown` sur le header seulement.
- La fenêtre n'est pas redimensionnable dans cette version.

**Points d'interrogation / amélioration possible**
- **Fenêtre redimensionnable** (poignée en bas à droite).
- **Sauvegarde de la position** dans le localStorage.
- **Mode plein écran** sur une courbe.
- **Synchronisation de zoom horizontal** entre courbes (brush commun).
- echelles verticale et horizontale fixes quelque soit la trace gpx et les paramètres méteo
---

## 6. Aspects statiques vs dynamiques

### 6.1 Statique (calculé une fois par analyse)

| Élément | Calculé par | Dépend de |
|---|---|---|
| Lecture GPX, correction BOM/XML | `readGPXFile`, `parseGPX` | Fichier |
| Distance cumulée | `computeCumDist` | Trace |
| Lissage d'altitude | `smoothElevation` | Trace |
| Sous-échantillonnage 100 m | `downsampleByDistance` | Trace |
| Échantillons 5 km | `sampleEvery` | Trace |
| Détection sommets | `detectSummits` | Trace |
| Fusion échantillons + sommets | `mergePoints` | Trace |
| Cap local ±500 m + flag U-turn | `computeHeadings` | Trace + points |
| Requête météo (tous les points) | `fetchWeather` | Trace + heure départ + vitesse |
| Sélection du niveau de pression | `selectWindForElevation` | Élévation + `geopotential_height` |
| Interpolation météo dense | `interpolateWeatherPoints` | Points météo |
| Calcul per-km (cap ±500 m + météo interpolée) | `computePerKmWindData` | Trace + points météo |
| Rendu initial des courbes | `drawWindChart`, `drawTemperatureChart` | `lastData` |
| Rendu initial du profil | `drawElevationProfile` | Trace |
| Rendu initial des marqueurs carte | `buildMarker` | `lastData` |
| Rendu initial des cartes latérales | `buildSidebarCard` | `lastData` |
| Summary | `analyze` | `lastData` |

**Déclencheur de recalcul** : bouton « Analyser la trace », changement de fichier, de date de départ ou de vitesse.

### 6.2 Dynamique (recalculé à chaque déplacement du curseur)

| Élément | Recalculé par | Dépend de |
|---|---|---|
| Position du curseur | `cursorState.dist` | Interaction utilisateur |
| HUD (icône, température, vent, pente, heure) | `updateHUD` | `cursorState.dist` |
| Cap instantané au curseur | `computeInstantHeading(±50 m)` | Trace |
| Ligne de curseur sur courbes | `updateChartCursorLines` | `cursorState.dist` + `__chartMeta` |
| Marqueur carte du curseur | `updateMapMarker` | Trace + `cursorState.dist` |
| Slider et info de position | `updateSliderUI` | `cursorState.dist` |
| Animation de lecture | `playAnimation` (RAF) | Horloge + `cursorState.dist` |

**Fréquence** : à chaque `input` du slider, chaque `mousemove` pendant drag, chaque frame d'animation (~60 Hz).

**Coût** : négligeable — les données sont déjà en mémoire ; seuls les calculs d'interpolation légère et le DOM du HUD sont refaits.

### 6.3 Ce qui n'est ni l'un ni l'autre

- **Fenêtres flottantes** : état de déplacement stocké côté DOM (position libre), mais le contenu est redessiné statiquement à chaque `renderChart`.
- **Légendes, titres, étiquettes** : statiques par rapport à l'analyse ; changent avec les données mais pas avec le curseur.
- **Marqueurs météo carte** : statiques (créés au chargement), cliquables ; non affectés par le curseur.
- **Popups** : statiques, ouvertes à la demande sur un marqueur.
- **Summary** : statique, recalculé à chaque analyse.

### 6.4 Changement d'heure de départ ou de vitesse

Toute modification de `departureUtcMs` ou `speedKmh` suit le même flux que l'analyse initiale : `analyze()` relance `fetchWeather` et tout le pipeline statique. Les fenêtres flottantes restent ouvertes et se mettent à jour au prochain `renderChart`.

**Point d'interrogation** : la modification de l'heure de départ n'est pas interactive dans cette version (il faut re-cliquer « Analyser »). Un slider temporel dédié serait un ajout naturel (cf. §8).

---

## 7. Palette et encodage visuel

### 7.1 Règle d'or
Une variable = un canal. Ne jamais mettre deux variables sur le même canal.

| Variable | Canal principal | Canal secondaire |
|---|---|---|
| Direction relative du vent | Couleur (Vuetify) | Flèche (HUD) |
| Force du vent | Hauteur de l'aire | Intensité de la couleur |
| Rafales | Contour pointillé rose | — |
| Pluie | Jauge dans le HUD | Icône WMO |
| Ensoleillement | Compteur min/h | — |
| Température | Chiffre + teinte du chiffre | Couleur des points |
| Limite 0 °C | Ligne pointillée orange | Champ `freezing_level_height` |
| Virage incertain | Hachures diagonales | Avertissement ⚠︎ |

### 7.2 Palette Vuetify (Material Design)

**Couleur de base selon la direction relative** (`relAngleAbs`, dans `[0, 180]`) :
- `[0, 45°]` → `red` (plein face)
- `[45, 90°]` → `orange` (3/4 face à travers)
- `[90, 135°]` → `yellow` (travers à 3/4 dos)
- `[135, 180°]` → `green` (plein dos)

**Intensité selon la vitesse** (paliers de 10 km/h) :
| Plage (km/h) | Variante |
|---|---|
| ≤ 10 | `lighten-4` |
| 11–20 | `lighten-3` |
| 21–30 | `lighten-2` |
| 31–40 | `lighten-1` |
| 41–50 | `base` |
| 51–60 | `darken-1` |
| 61–70 | `darken-2` |
| 71–80 | `darken-3` |
| > 80 | `darken-4` (max, cf. note ci-dessous) |

**Note** : Vuetify ne propose pas de `darken-5` ; `darken-4` est le maximum. Au-delà de 80 km/h on reste à `darken-4`.

### 7.3 Classes météo (icônes)
- `sunny` (codes 0, 1)
- `cloudy` (2, 3)
- `fog` (45, 48)
- `verglas` (56, 57, 66, 67)
- `neige` (71–77, 85, 86)
- `pluie` (51–67 hors verglas, 80–82)
- `orage` (95–99)

### 7.4 Direction du vent
- Direction météorologique standard : **d'où vient le vent**, mesurée en degrés depuis le Nord (0° = Nord, 90° = Est, 180° = Sud, 270° = Ouest).
- Affichage : 16 points cardinaux en français (`N, NNE, NE, ENE, E, ESE, SE, SSE, S, SSO, SO, OSO, O, ONO, NO, NNO`).
- Dans le HUD : orientation relative au vélo, pas au Nord.

---

## 8. Contraintes techniques transverses

- **Limite API** : 50 points par requête, 16 jours de prévision max.
- **Fenêtre 48 h** : au-delà, pas de météo, mais la trace reste visible.
- **BOM et namespaces GPX** : pièges de parsing, contournés par lecture binaire + fallback.
- **Artefacts SVG** : jamais de `<polygon>` juxtaposés pour l'aire colorée ; toujours `<rect>` + `<clipPath>` + `<linearGradient>` multi-stops.
- **`preserveAspectRatio`** : le drag sur les SVG doit tenir compte du letterbox (calcul `scale = min(rectW/W, rectH/H)` + offset).
- **`e.stopPropagation()`** : nécessaire entre les clics sur les points cliquables et le drag du curseur.
- **Fuseau** : tout en UTC interne, affichage en heure locale.
- **Cache** : aucun cache dans cette version. Toute réanalyse relance les requêtes API.

---

## 9. Points d'interrogation et améliorations possibles

### 9.1 Données
- **Cache par (trace, heure de départ arrondie à l'heure)** pour éviter les appels API redondants.
- **Vraie détection de demi-tour** : segmentation structurelle de la trace en branches aller/retour, avec distance entre branches parallèles et détection d'un point de rebroussement. Objectif : supprimer les faux positifs et gérer les U-turns progressifs.
- **Cols nommés** : enrichissement via une base externe (OSM, IGN).
- **Prévisions d'ensemble** pour estimer l'incertitude sur les cols (> 3 jours).
- **Modèle météo explicite** : exposer AROME vs ICON vs IFS à l'utilisateur (fiabilité différente selon les zones).

### 9.2 Affichages
- **Ruban 3D drapé** sur le tracé (couleur + épaisseur).
- **Manche à air 3D** au curseur.
- **Nappe de la limite 0 °C** dans la vue 3D.
- **Effets d'ambiance** (particules pluie/neige, brume).
- **Marqueurs adaptatifs** selon zoom (masquer les chevauchements).
- **Heatmap 2D distance × heure de départ** pour identifier la fenêtre optimale.
- **Comparaison A / B** (deux curseurs, deux HUD).
- **Popup du point courant** en plus du HUD.
- **Curseur sur le profil altimétrique** également.

### 9.3 Interaction
- **Curseur temporel** (heure de départ déplaçable) → recalcul complet.
- **Aimantation** sur événements (sommets, bascules de vent, début de pluie).
- **Clavier** (flèches, PageUp/Down).
- **Mode « planifier » vs mode « simuler »** : bascule entre vue graphes et vue HUD minimal.
- **Fenêtres flottantes redimensionnables** et position sauvegardée.
- **Zoom horizontal synchronisé** entre courbes.
- **Filtres et tri** sur les cartes latérales.
- **Bouton « masquer HUD »** pour libérer la carte.

### 9.4 Accessibilité
- Ne jamais s'appuyer sur la couleur seule (flèche, libellé, motif en complément).
- Contrastes suffisants sur fond sombre.
- Taille de police des axes adaptée au mode flottant.

### 9.5 Performance
- Simplification Douglas-Peucker pour les traces longues (> 10 000 points).
- Débounce du recalcul HUD en cas de drag intensif.
- Regroupement des stops du gradient au-delà de 500 échantillons.

---

## 10. Annexes

### 10.1 Formule haversine utilisée
```
R = 6371000 m
dLat = (b.lat - a.lat) * π/180
dLon = (b.lon - a.lon) * π/180
lat1 = a.lat * π/180, lat2 = b.lat * π/180
h = sin(dLat/2)² + cos(lat1) * cos(lat2) * sin(dLon/2)²
dist = 2R * asin(√h)
```

### 10.2 Formule de cap (bearing)
```
φ1, φ2 = lat en radians
Δλ = (b.lon - a.lon) en radians
y = sin(Δλ) * cos(φ2)
x = cos(φ1)*sin(φ2) - sin(φ1)*cos(φ2)*cos(Δλ)
bearing = (atan2(y, x) * 180/π + 360) mod 360
```

### 10.3 Angle de vent relatif signé
```
relSigned = ((windDirFrom - heading + 540) mod 360) - 180   ∈ [-180, 180]
```

### 10.4 Interpolation circulaire
```
x = (1-t)cos(θ1) + t·cos(θ2)
y = (1-t)sin(θ1) + t·sin(θ2)
θ = atan2(y, x) · 180/π
```

### 10.5 Codes WMO principaux
- 0–3 : ciel (dégagé → couvert)
- 45, 48 : brouillard / brouillard givrant
- 51–57 : bruine (dont verglaçante 56–57)
- 61–67 : pluie (dont verglaçante 66–67)
- 71–77 : neige
- 80–82 : averses
- 85–86 : averses de neige
- 95–99 : orage (dont grêle)

---
### 11. Intégration des tuiles météo Open-Meteo (`om://`) — version Mapbox GL JS

### 11.1 Principe et différence avec MapLibre

Le protocole `om://` est conçu à l’origine pour MapLibre GL JS, où il s’enregistre via `maplibregl.addProtocol('om', omProtocol)`. Mapbox GL JS n’expose pas cette fonction : les sources de type `'custom'` de Mapbox ne transportent que des données raster, et il n’existe pas de hook générique pour un protocole personnalisé.

L’adaptateur Mapbox du package contourne cette limitation :
- Il enregistre le protocole via un mécanisme interne propre à Mapbox ;
- Il expose `createRasterSource`, une source raster `type: 'custom'` utilisable avec `map.addSource` ;
- Il expose `addVectorSource(map, sourceId, url)` pour les tuiles vectorielles (flèches de vent, contours), en maintenant une source GeoJSON synchronisée avec les tuiles du viewport, car les sources `custom` de Mapbox ne portent que du raster.

### 11.2 Installation et initialisation

Via npm (recommandé) :

```bash
npm install @openmeteo/weather-map-layer
```

```js
import mapboxgl from 'mapbox-gl';
import { addMapboxProtocolSupport } from '@openmeteo/weather-map-layer/mapbox';

mapboxgl.accessToken = 'YOUR_MAPBOX_TOKEN';

const map = new mapboxgl.Map({
  container: 'map',
  style: 'mapbox://styles/mapbox/dark-v11',
  center: [2.5, 46.5],
  zoom: 7
});

// Enregistre le protocole et récupère les factories Mapbox
const om = addMapboxProtocolSupport();
```

Via UNPKG (fichier HTML autonome, cohérent avec votre architecture de démo) :

```html
<script type="module">
  import * as mapboxgl from 'https://api.mapbox.com/mapbox-gl-js/v3.37.0/mapbox-gl.js';
  import * as OM from 'https://unpkg.com/@openmeteo/weather-map-layer@0.3.2/dist/mapbox.mjs';

  mapboxgl.accessToken = 'YOUR_MAPBOX_TOKEN';
  const map = new mapboxgl.Map({ /* ... */ });

  const om = OM.addMapboxProtocolSupport();
</script>
```

Le package est livré en ES module uniquement ; le worker de rendu et le binaire WebAssembly sont chargés depuis le même répertoire que le module.

### 11.3 Ajout d’une couche raster (vent, pluie, nuages)

La source raster Mapbox est une source `custom` créée par la factory `createRasterSource` :

```js
const omUrl = 'https://map-tiles.open-meteo.com/data_spatial/icon_eu/latest.json?variable=wind_speed_10m&dark=true';

map.on('load', () => {
  map.addSource('omWindSource', om.createRasterSource('om://' + omUrl, {
    maxzoom: 12 // au-delà, le rendu ne gagne plus en détail
  }));

  map.addLayer({
    id: 'omWindLayer',
    type: 'raster',
    source: 'omWindSource',
    paint: { 'raster-opacity': 0.65 }
  });
});
```

Le paramètre `maxzoom: 12` est le même que pour MapLibre : les tuiles restent visuellement identiques en dessous de ce niveau, même avec les modèles haute résolution.

### 11.4 Flèches de vent vectorielles : source GeoJSON synchronisée

Pour les flèches directionnelles, Mapbox ne peut pas utiliser de tuiles vectorielles comme source `custom`. L’adaptateur fournit donc `addVectorSource`, qui crée une source GeoJSON mise à jour à chaque déplacement du viewport :

```js
map.on('load', () => {
  om.addVectorSource(map, 'omWindVector', 'om://' + omUrl);

  map.addLayer({
    id: 'omWindArrowsLayer',
    type: 'line', // ou 'symbol' selon le rendu souhaité
    source: 'omWindVector',
    filter: ['==', ['get', 'layer'], 'wind-arrows'],
    paint: { 'line-color': '#ffffff', 'line-width': 1.5 }
  });
});
```

Point important : le filtrage des features se fait sur la propriété `layer` (par exemple `['==', ['get', 'layer'], 'wind-arrows']`), et non sur `source-layer` comme en MapLibre. C’est la contrepartie du passage par une source GeoJSON.

### 11.5 Personnalisation du rendu

Les options de personnalisation restent portées par l’URL, comme pour MapLibre :

- `dark=true` : palettes optimisées pour fond sombre, cohérent avec votre HUD `rgba(15,23,42,0.92)`.
- `custom-rgba` : gradient linéaire à partir d’un tableau de valeurs RGBA.
- `custom-breakpoints` : seuils personnalisés dans l’échelle de couleurs.

L’opacité se règle sur `paint['raster-opacity']` de la couche Mapbox, exactement comme en MapLibre.

Le callback post-lecture (`postReadCallback`) fonctionne de la même manière : il est invoqué après le parsing par `omFileReader`, avant le rendu, et permet des transformations d’unités ou de normalisation. En Mapbox, il s’applique aux données avant qu’elles ne soient tuilées dans la source `custom`.

### 11.6 Contraintes spécifiques à Mapbox

| Contrainte | Détail |
|---|---|
| Pas de `addProtocol` natif | L’adaptateur encapsule cette limitation ; ne pas tenter d’appeler `mapboxgl.addProtocol` directement. |
| Sources `custom` = raster uniquement | Toute couche vectorielle (flèches, contours) passe par une source GeoJSON synchronisée (`addVectorSource`), avec un coût de mise à jour au déplacement de la carte. |
| Filtrage par `layer` | Les features vectorielles portent une propriété `layer` ; utiliser `['==', ['get', 'layer'], '...']` au lieu de `source-layer`. |
| `maxzoom: 12` | Recommandation identique à MapLibre : au-delà, aucun gain visuel. |
| Isolation cross-origin | Le protocole utilise `SharedArrayBuffer` pour partager les données décodées avec les workers de rendu. Sans en-têtes `Cross-Origin-Opener-Policy` et `Cross-Origin-Embedder-Policy`, le protocole fonctionne mais bloque le thread principal lors des déplacements de carte. |
| Package en construction | `@openmeteo/weather-map-layer` n’est pas encore « production-ready » ; verrouiller une version précise dans la démo. |

### 11.7 Intégration recommandée dans GPX Météo (version Mapbox)

| Élément | Recommandation |
|---|---|
| Couche vent raster | `wind_speed_10m` avec `dark=true`, opacité `0.65`, `maxzoom: 12`, via `createRasterSource`. |
| Couche précipitations | `precipitation` avec palette `dark=true`, opacité `0.55`, activable/désactivable. |
| Couche nuages | `cloud_cover` avec opacité `0.4`, superposition discrète. |
| Flèches de vent | `addVectorSource` + filtre `layer = 'wind-arrows'`, activable en option. |
| Contrôle utilisateur | Sélecteur de couches (checkboxes) dans le panneau latéral ; état par défaut : vent raster activé, pluie et nuages désactivés. |
| Fallback | Si le protocole `om://` échoue (CDN indisponible), message dans le panneau de statut et bascule automatique sur l’affichage sans couche météo. |
| Token Mapbox | Le token Mapbox reste nécessaire pour le style de fond ; les tuiles `om://` ne consomment pas de quota Mapbox, elles sont servies par Open-Meteo. |

### 11.8 Points d’interrogation / améliorations possibles

- Coût de la source GeoJSON synchronisée : `addVectorSource` met à jour une source GeoJSON à chaque déplacement du viewport ; pour les traces longues, activer un clipping sur la bounding box de la trace afin de limiter les features chargées.
- Synchronisation temporelle : comme pour MapLibre, vérifier si le protocole accepte un paramètre `time` pour aligner la couche sur l’heure de passage du curseur ; à défaut, la couche reste indicative (« météo actuelle ») et le HUD porte la précision horaire.
- Contours vectoriels : utiliser `addVectorSource` pour les isobares ou isothermes, avec un filtrage `layer` adapté.
- Performance : la source `custom` raster de Mapbox ne bénéficie pas du même pipeline que les tuiles raster natives ; surveiller le temps de rendu sur les zooms élevés et envisager de désactiver la couche au-delà de `maxzoom: 12`.
---



## 12. Type de données composite : « Vent 10 m + Direction + Rafales » (Open-Meteo `om://` / Mapbox GL JS)

### 12.1 Objectif

Reproduire sur la carte Mapbox de GPX Météo une couche météo unique et lisible, équivalente à la vue de référence Open-Meteo :
- fond raster coloré pour la **vitesse du vent à 10 m** (`wind_speed_10m`) ;
- champ de **flèches d’orientation** indiquant d’où vient le vent (`wind_direction_10m`) ;
- accès aux **rafales** (`wind_gusts_10m`) via la couche de rafales et/ou l’info-bulle au survol.

Cette couche constitue un « type de données » activable/désactivable en bloc dans le sélecteur de couches de l’application.

### 12.2 Composition de la couche (3 sous-couches solidaires)

| Sous-couche | Variable Open-Meteo | Type Mapbox | Rôle visuel |
|---|---|---|---|
| Vitesse vent 10 m | `wind_speed_10m` | Source `custom` raster (`createRasterSource`) | Dégradé de couleur continu (vert → jaune → orange/rouge selon vitesse) |
| Direction / flèches | `wind_direction_10m` + `wind_speed_10m` | Source GeoJSON synchronisée (`addVectorSource`) ou couche symbol/line | Flèches orientées sur grille régulière |
| Rafales | `wind_gusts_10m` | Raster secondaire (optionnel) + lecture ponctuelle | Superposition discrète ou valeurs dans l’info-bulle |

L’ensemble est piloté par un même identifiant de groupe de couches (`om-wind-composite`) dans l’UI.

### 12.3 Sources et ordre d’empilement Mapbox

Ordre d’ajout recommandé (du bas vers le haut) :

1. `omWindSpeedSource` + `omWindSpeedLayer` (raster, opacité 0.65)
2. `omWindGustSource` + `omWindGustLayer` (raster optionnel, opacité 0.35, activé par défaut ou à la demande)
3. `omWindVectorSource` + `omWindArrowsLayer` (flèches, au-dessus du raster)
4. Trace GPX, marqueurs 5 km/sommets, HUD et marqueur curseur (déjà prévus au PRD §5)

Exemple d’URL de tuile :

```
https://map-tiles.open-meteo.com/data_spatial/icon_eu/latest.json?variable=wind_speed_10m&dark=true
```

Pour les rafales :

```
https://map-tiles.open-meteo.com/data_spatial/icon_eu/latest.json?variable=wind_gusts_10m&dark=true
```

Pour les flèches, utiliser la source vectorielle du même manifeste / variable vent, avec filtrage sur la propriété `layer` (ex. `wind-arrows`).

### 12.4 Initialisation Mapbox GL JS

```js
const windUrl = 'https://map-tiles.open-meteo.com/data_spatial/icon_eu/latest.json?variable=wind_speed_10m&dark=true';
const gustUrl = 'https://map-tiles.open-meteo.com/data_spatial/icon_eu/latest.json?variable=wind_gusts_10m&dark=true';

map.on('load', () => {
  // 1. Vitesse vent 10 m (raster)
  map.addSource('omWindSpeedSource', om.createRasterSource('om://' + windUrl, {
    maxzoom: 12
  }));
  map.addLayer({
    id: 'omWindSpeedLayer',
    type: 'raster',
    source: 'omWindSpeedSource',
    paint: { 'raster-opacity': 0.65 }
  });

  // 2. Rafales (raster secondaire, optionnel)
  map.addSource('omWindGustSource', om.createRasterSource('om://' + gustUrl, {
    maxzoom: 12
  }));
  map.addLayer({
    id: 'omWindGustLayer',
    type: 'raster',
    source: 'omWindGustSource',
    paint: { 'raster-opacity': 0.35 },
    layout: { visibility: 'visible' }
  });

  // 3. Flèches d'orientation
  om.addVectorSource(map, 'omWindVector', 'om://' + windUrl);
  map.addLayer({
    id: 'omWindArrowsLayer',
    type: 'line', // ou 'symbol' selon le rendu des flèches
    source: 'omWindVector',
    filter: ['==', ['get', 'layer'], 'wind-arrows'],
    paint: {
      'line-color': '#0f172a', // noir sur fond clair ; utiliser #ffffff ou dark=true sur fond sombre
      'line-width': 1.5
    }
  });
});
```

### 12.5 Palettes et légendes

#### 12.5.1 Distinction avec la palette du §7.2

La palette Vuetify du §7.2 (rouge → orange → jaune → vert) encode la **direction relative du vent** pour la courbe de vent (§5.5) et le HUD (§5.2). Elle ne s’applique pas à la couche raster de la carte, qui ne porte **que la vitesse**.

Il y a donc deux palettes distinctes dans l’application :
- **Palette raster carte (ce chapitre)** : encode la **vitesse** du vent à 10 m, en dégradé continu.
- **Palette Vuetify (§7.2)** : encode la **direction relative** (face / travers / dos) combinée à l’intensité de la vitesse, pour la courbe et le HUD.

Cette séparation est cohérente avec la règle d’or du §7.1 (une variable = un canal) : la carte porte la vitesse brute sur le fond ; la courbe et le HUD portent la direction relative.

#### 12.5.2 Palette de vitesse (fond raster)

Dégradé continu du plus clair au plus soutenu, exprimé en **km/h** (convention GPX Météo, cf. §12.7). La légende Open-Meteo de référence est en m/s ; la conversion est systématique.

| Plage (km/h) | Équivalent m/s | Interprétation | Couleur indicative |
|---|---|---|---|
| 0–5 | 0–1.4 | Calme | Transparent / très pâle |
| 5–15 | 1.4–4.2 | Léger | Vert très clair |
| 15–25 | 4.2–6.9 | Faible | Vert clair |
| 25–35 | 6.9–9.7 | Modéré | Vert-jaune |
| 35–45 | 9.7–12.5 | Sensible | Jaune |
| 45–55 | 12.5–15.3 | Fort | Jaune-orangé |
| 55–65 | 15.3–18.1 | Très fort | Orange |
| 65–80 | 18.1–22.2 | Tempête | Orange-rouge |
| > 80 | > 22.2 | Tempête violente | Rouge / violet |

Notes :
- Les seuils sont alignés sur les paliers Vuetify du §7.2 (10 km/h par tranche), pour que la carte et la courbe restent cohérentes en lecture.
- Sur fond sombre (style `dark-v11` ou HUD `rgba(15,23,42,0.92)`), activer `dark=true` dans l’URL pour que la palette basse soit plus lisible.
- L’opacité globale de la couche (défaut 0.65, cf. §12.4) s’applique par-dessus la palette.

#### 12.5.3 Convention de direction (flèches)

- Les flèches pointent vers **où va le vent**, ou indiquent **d’où il vient** ? Open-Meteo suit la convention météo : `wind_direction_10m` = **provenance** (0° = Nord, 90° = Est). Les flèches du champ vectoriel pointent dans le sens d’**écoulement** (opposé à la provenance), conformément à la lecture habituelle d’une carte de vent.
- **Contraste** : flèches sombres (`#0f172a`) sur fond clair, flèches claires (`#e2e8f0` ou `#ffffff`) sur fond sombre. L’option `dark=true` aligne automatiquement la palette des flèches sur le fond.
- **Densité** : grille régulière ; l’espacement s’adapte au zoom (plus dense à bas zoom, plus aéré à haut zoom). Ne pas descendre sous `maxzoom: 12` (cf. §12.4).
- **Taille** : longueur de flèche proportionnelle à la vitesse si le rendu `symbol` est utilisé ; sinon taille fixe avec espacement variable.

#### 12.5.4 Rafales (couche secondaire)

Deux options de rendu, mutuellement exclusives ou combinables :

| Option | Rendu | Usage |
|---|---|---|
| Raster superposé | `wind_gusts_10m` avec `raster-opacity` réduite (0.35) | Vision d’ensemble rapide |
| Contours / hachures | Iso-lignes de rafale via la source vectorielle | Lecture des zones critiques sans surcharge |

Pour la couche raster, utiliser une palette distincte (par exemple orange-rouge) pour ne pas se confondre avec la palette de vitesse moyenne. Pour les contours, préférer un trait fin (1 px) dans une teinte qui tranche (magenta ou violet) et un filtrage `layer = 'wind-gusts'` sur la source vectorielle.

#### 12.5.5 Légende à l’écran

Reproduire le principe de la capture Open-Meteo : **barre verticale de couleur** ancrée sur le bord gauche ou dans un coin de la carte, avec :

- **Unité en tête** (`km/h`, avec rappel `m/s` en sous-titre si utile)
- **Graduations** alignées sur les paliers du §12.5.2 (5, 15, 25, 35, 45, 55, 65, 80 km/h)
- **Dégradé vertical** identique à celui de la palette raster
- **Étiquette de titre** : « Vent 10 m » (ou « Vent 10 m + rafales » si la couche rafales est active)

Position et comportement :
- **Ancrage** : bord gauche de la carte, en dehors du HUD (§5.2) qui occupe le coin haut-droit.
- **Masquable** : bouton discret pour replier la légende si elle gêne la lecture de la trace.
- **Synchronisée** avec l’état des couches : si la couche Vent est désactivée, la légende disparaît ; si la couche Rafales est activée, une seconde barre (ou un second jeu de graduations) apparaît.
- **Cohérente avec le HUD** : la couleur du chiffre de température du HUD (§5.2) suit la palette de température, pas celle du vent ; la légende vent ne doit pas induire de confusion.

#### 12.5.6 Personnalisation

Le protocole `om://` accepte trois mécanismes de personnalisation, à utiliser dans cet ordre de priorité :

1. **`dark=true`** dans l’URL — bascule la palette et le contraste des flèches pour fond sombre. **Recommandé par défaut** pour GPX Météo (style `dark-v11`).
2. **`custom-breakpoints`** — ajuste les seuils de couleur (par exemple pour resserrer l’échelle autour des vitesses réellement rencontrées sur la trace).
3. **`custom-rgba`** — impose un gradient linéaire à partir d’un tableau de valeurs RGBA, pour aligner strictement la palette carte sur la charte visuelle de l’application.

En complément, le callback `postReadCallback` permet une transformation d’unité (m/s → km/h) avant rendu, mais il est préférable de laisser les paliers en km/h côté légende et de convertir à l’affichage, pour ne pas fausser les seuils d’intensité.

#### 12.5.7 Contraintes et critères d’acceptation

- La légende affiche l’unité **km/h** en tête, avec équivalent m/s en sous-titre optionnel.
- Les graduations de la légende correspondent exactement aux seuils de la palette raster.
- Sur fond sombre, la palette basse (vents faibles) reste lisible ; les flèches sont contrastées.
- La légende se masque/affiche en même temps que la couche Vent ; elle n’empiète jamais sur le HUD.
- Aucune confusion entre palette carte (vitesse seule) et palette Vuetify (§7.2, direction relative × vitesse) : les deux ne sont jamais affichées côte à côte sans étiquette.
- Les options `dark=true`, `custom-breakpoints`, `custom-rgba` sont documentées dans le panneau de contrôle des couches (§12.8), avec un jeu de valeurs par défaut cohérent avec le §12.5.2.


### 12.6 Flèches d’orientation : rendu et lisibilité

- Les flèches sont orientées selon la direction d’**origine** du vent (`wind_direction_10m`, convention météo : 0° = vent de Nord).
- Taille et espacement : grille adaptée au zoom, avec `maxzoom: 12` comme pour le raster.
- Sur fond sombre (`dark-v11` ou HUD `rgba(15,23,42,0.92)`), utiliser des flèches claires (`#e2e8f0` ou `#ffffff`) et/ou l’option `dark=true` des tuiles.
- Prévoir un toggle « Flèches » dans le panneau de couches pour masquer le champ vectoriel si la lisibilité de la trace GPX prime.

### 12.7 Info-bulle / interrogation ponctuelle (comme sur la capture)

Au survol (ou clic) d’un point de la carte, afficher une info-bulle compacte :

- **Rafale** : valeur en tête, en gras (ex. `8.7 m/s` ou `31.3 km/h`)
- **Vent moyen 10 m** : seconde ligne (ex. `Wind: 4.0 m/s` ou `14.4 km/h`)
- **Direction** (optionnel) : secteur cardinal 16 points + degrés

Deux méthodes possibles :
1. **Lecture directe dans les tuiles `.om`** via `omFileReader` / API du package, pour une réponse immédiate sans appel réseau supplémentaire.
2. **Fallback / synchronisation** : interrogation de l’API JSON `forecast` déjà utilisée au §3.2 pour le point et l’échéance courante, garantissant la cohérence avec le HUD et les courbes.

L’info-bulle doit préciser l’unité retenue et le modèle (`icon_eu`, `arome`, etc.).

### 12.8 Conversion d’unités : m/s → km/h

La démo Open-Meteo et la légende de la capture sont en **m/s**, alors que GPX Météo exprime le vent en **km/h** (PRD §3.2, §5.2, §7.2).

Règle à appliquer partout dans l’application :
```
vitesse_kmh = vitesse_ms × 3.6
```

- Les palettes et paliers de couleur du §7.2 (≤10, 11–20, …, >80 km/h) restent exprimés en km/h.
- Les info-bulles et légendes peuvent afficher km/h (par défaut) et m/s en secondaire si besoin.
- Si un `postReadCallback` est utilisé sur la source raster, la conversion peut y être centralisée avant rendu, mais veiller à ne pas fausser les seuils de la palette.

### 12.9 Panneau de contrôle des couches (aligné sur la capture)

Ajouter dans le panneau latéral ou une barre flottante un bloc « Vent » :

- Titre : **Vent 10 m** (type de données composite)
- Interrupteur maître : activer/désactiver le groupe complet
- Sous-interrupteurs :
  - Vitesse (raster)
  - Rafales (raster / contours)
  - Flèches de direction
- Opacité réglable (slider 0–100 %, défaut 65 %)
- Légende compacte : dégradé de vitesse + unité (`km/h`), et rappel du codage des flèches.

État par défaut recommandé pour GPX Météo : **Vitesse ON, Flèches ON, Rafales ON (opacité réduite)**, afin de retrouver la lecture de la capture sans masquer la trace GPX.

### 12.10 Articulation avec le pipeline 48 h de GPX Météo

- Les tuiles `latest.json` reflètent la météo **courante / la plus récente** du modèle : elles donnent le contexte cartographique et le champ de vent visible.
- Pour l’analyse à l’**heure de passage** (fenêtre `[départ, départ + 48 h]`), les valeurs de référence restent celles de l’API JSON `forecast` (§3.2) : `wind_speed_10m`, `wind_direction_10m`, `wind_gusts_10m`.
- La couche composite carte et le HUD/courbes doivent rester **sémantiquement cohérents** : même unité (km/h), même définition de direction (d’où vient le vent), même niveau (10 m).
- La colorisation de la trace GPX selon la contrainte aérodynamique (§4.4 / §7) continue de s’appuyer sur `wind_direction_10m` et le cap du cycliste issus de l’API JSON, pas sur les seules tuiles raster.

### 12.11 Contraintes et critères d’acceptation

- La couche composite s’active/désactive en un clic sans recharger la carte.
- Les trois sous-couches restent alignées spatialement au zoom et au déplacement.
- L’info-bulle affiche bien rafale + vent moyen (et idéalement direction) avec unité lisible.
- Aucune confusion d’unité : tous les affichages GPX Météo en km/h, conversion m/s → km/h appliquée.
- `maxzoom: 12` respecté ; au-delà, pas de requêtes de tuiles inutiles.
- En cas d’indisponibilité du CDN `om://`, les couches se masquent proprement et un message apparaît dans le panneau de statut, sans casser la trace GPX ni le HUD.
- Sur fond sombre, flèches et légende restent contrastées (option `dark=true` ou styles dédiés).



## 13. Types de données : Précipitations et Couverture nuageuse (Open-Meteo `om://` / Mapbox GL JS)

### 13.1 Principe

Les variables `precipitation` et `cloud_cover` sont exposées par le protocole `om://` sous forme de **sources raster** (champs continus), sur le même modèle que `wind_speed_10m`. Contrairement au vent, elles ne nécessitent **aucune source vectorielle** ni champ de flèches : ce sont des couches raster uniques, superposables à la carte Mapbox.

Le package `@openmeteo/weather-map-layer` fournit d’ailleurs un exemple dédié `examples/precipitation.html` qui sert de référence d’intégration[reference:0][reference:1].

Les deux variables sont accessibles via le même schéma d’URL :

```
https://map-tiles.open-meteo.com/data_spatial/{modele}/latest.json?variable=precipitation
https://map-tiles.open-meteo.com/data_spatial/{modele}/latest.json?variable=cloud_cover
```

Le paramètre `dark=true` active les palettes optimisées fond sombre, comme pour le vent.

### 13.2 Composition des couches

| Couche | Variable Open-Meteo | Type Mapbox | Rôle visuel |
|---|---|---|---|
| Précipitations | `precipitation` | Source `custom` raster (`createRasterSource`) | Dégradé d’intensité en mm/h |
| Couverture nuageuse | `cloud_cover` | Source `custom` raster (`createRasterSource`) | Dégradé de gris/opacité selon le pourcentage |

Aucune sous-couche vectorielle n’est requise : ces variables ne portent pas d’information directionnelle.

### 13.3 Initialisation Mapbox GL JS

```js
const precipUrl = 'https://map-tiles.open-meteo.com/data_spatial/icon_eu/latest.json?variable=precipitation&dark=true';
const cloudUrl  = 'https://map-tiles.open-meteo.com/data_spatial/icon_eu/latest.json?variable=cloud_cover&dark=true';

map.on('load', () => {
  // 1. Couverture nuageuse (à placer sous les précipitations)
  map.addSource('omCloudSource', om.createRasterSource('om://' + cloudUrl, {
    maxzoom: 12
  }));
  map.addLayer({
    id: 'omCloudLayer',
    type: 'raster',
    source: 'omCloudSource',
    paint: { 'raster-opacity': 0.45 }
  });

  // 2. Précipitations
  map.addSource('omPrecipSource', om.createRasterSource('om://' + precipUrl, {
    maxzoom: 12
  }));
  map.addLayer({
    id: 'omPrecipLayer',
    type: 'raster',
    source: 'omPrecipSource',
    paint: { 'raster-opacity': 0.75 }
  });
});
```

Ordre d’empilement recommandé : **nuages en dessous, précipitations au-dessus**, afin que les zones de pluie restent lisibles sans être voilées par la couche nuageuse.

### 13.4 Palettes et légendes

#### Précipitations (mm/h)

Palette à seuils, du transparent vers le violet/rouge pour les intensités fortes. Seuils usuels :

| Seuil (mm/h) | Interprétation | Couleur indicative |
|---|---|---|
| 0 | Aucune | Transparent |
| 0.1–1 | Très faible / bruine | Bleu très clair |
| 1–3 | Faible | Vert |
| 3–6 | Modérée | Jaune |
| 6–12 | Forte | Orange |
| 12–20 | Très forte | Rouge |
| > 20 | Intense | Violet / magenta |

L’URL accepte `custom-breakpoints` pour ajuster ces seuils, et `custom-rgba` pour imposer un gradient linéaire personnalisé[reference:2].

#### Couverture nuageuse (%)

Échelle de 0 à 100 %, du transparent (ciel dégagé) au blanc/gris opaque (couvert) :

| Plage (%) | Interprétation | Rendu |
|---|---|---|
| 0–20 | Ciel dégagé | Transparent |
| 20–50 | Épars | Gris très clair, faible opacité |
| 50–80 | Fragmenté | Gris moyen |
| 80–100 | Couvert | Gris/blanc quasi opaque |

L’opacité de la couche Mapbox (`raster-opacity`) permet de doser la discrétion de cette couche (défaut 0.45). Avec `dark=true`, la palette est adaptée au fond sombre.

### 13.5 Info-bulle / interrogation ponctuelle

Au survol ou clic, afficher les valeurs du point :

- **Précipitations** : `X.X mm/h` (ou `0 mm/h` si sec)
- **Couverture nuageuse** : `XX %`
- **Modèle** : `icon_eu`, `arome`, etc.

Comme pour le vent (§12.6), deux méthodes : lecture directe dans les tuiles `.om`, ou fallback via l’API JSON `forecast` déjà utilisée au §3.2 pour garantir la cohérence avec le HUD et les courbes.

### 13.6 Panneau de contrôle des couches

Ajouter dans le panneau latéral ou la barre flottante un bloc « Précipitations & Nuages » :

- **Interrupteur Précipitations** (ON/OFF)
- **Interrupteur Couverture nuageuse** (ON/OFF)
- **Opacité réglable** pour chaque couche (slider 0–100 %)
- **Légende compacte** : échelle mm/h pour la pluie, échelle % pour les nuages

État par défaut recommandé pour GPX Météo : **Précipitations OFF, Nuages OFF**, pour ne pas surcharger la carte au chargement ; l’utilisateur les active à la demande. (Le vent reste ON par défaut, conformément au §12.8.)

### 13.7 Articulation avec le pipeline 48 h

- Les tuiles `latest.json` reflètent la météo **courante / la plus récente** du modèle.
- Pour l’analyse à l’**heure de passage** (fenêtre `[départ, départ + 48 h]`), les valeurs de référence restent celles de l’API JSON `forecast` (§3.2) : `precipitation`, `cloud_cover`.
- La couche carte et le HUD/courbes doivent rester **sémantiquement cohérents** : même unité (mm/h pour la pluie, % pour les nuages), même définition (couverture nuageuse totale).
- La courbe de température (§5.4) et le HUD (§5.2) continuent d’utiliser les valeurs JSON ; les couches raster apportent le **contexte cartographique**.

### 13.8 Contraintes et critères d’acceptation

- Les deux couches s’activent/désactivent indépendamment sans recharger la carte.
- `maxzoom: 12` respecté pour les deux sources ; au-delà, pas de requêtes de tuiles inutiles.
- Les palettes restent lisibles sur fond sombre (`dark=true`).
- L’info-bulle affiche les valeurs avec unité et modèle.
- En cas d’indisponibilité du CDN `om://`, les couches se masquent proprement et un message apparaît dans le panneau de statut, sans casser la trace GPX ni le HUD.
- La couche nuages, plus discrète, ne masque pas la trace GPX : opacité par défaut ≤ 0.45.
*Fin du document.*