
# Gestion de la météo dans visuGPS2
Prends en compte le document de spécification qui se situe dans le dossier `features/Météo/prd.md` comme exigences générales du besoin de gestion de la météo 
A noter que ce PRD a été ecrit from scratch et ne tient pas compte de l'architecture de visuGPS2. Il va donc falloir adapter ce PRD à l'architecture de visuGPS2.

Tu dois ajouter la fonctionnalité de gestion de la météo dans visuGPS2.
Ce module s'appele weather.
Tu vas l'intégrer avec les composants existants de visuGPS2.

Le nom du module est weather, et il est accessible via une icone météo du widget circuit.

# Périmètre
 Plusieurs aspects sont à prendre en compte. 
- la partie préparation des données (y compris la gestion des groupes) 
- la partie visualisation sous forme de courbes
- la partie visualisation cartographique, avec l'affichage des tuiles météo.
- la partie visualisation dynamique

Pour cette première itération tu vas te concentrer sur les trois premières parties  préparation des données et visualisation des courbes et visualisation cartographique. La parit visualisation dynamique sera traitée plus tard de manière globale avec l'ensemble des autres fonctionnalités.

## La toolbar
Dans la toolBar on retrouvera :
- le nom de la trace séléctionnée 
- le choix trace principale ou alternative si besoin 
- un wiget météo pour la gestion des données (/raffraichissement) un clic sur cet icône doit permettre de pourvoir rafraichir les données 
- un widget groupes qui affichera le nombre de groupe, et le groupe séléectionné pour l'affichage des courbes, cliquable pour ouvir la gestion des groupes. 
- une icone pour le paramèttrage.
- une icone pour revenir à l'accueil. 

## Préparation des données
A partir de la trace gpx et eventuellment de sa trace alternative, tu dois récupérer les données météo telque spécifiées dans le PRD, pour une date cible et non pas pour les prochaines 48 h comme indiqué dans le PRD, pour des tranches horaires comprises entre 07h00 et 19h00 locales. Pour cela nous allons avoir besoin d'un widget calendirer qui sera invoqué à travers un clic sur le widget météo de la toolbar. Il présentera uniquement les 15 prochains jours, par rapport à la date courante. Sur ce calendrier il faudra indiquer sur chacune des dates si les données météo ont été récupérées ou non, avec un index de couleur (voir plus bas dans ce document)

Une fois que tu as ces données, tu vas les stocker dans un fichier json sous l'arobrescence du circuit. Ce fichier json sera utilisé par la partie visualisation statique et dynamique. 

Pour les  15 jours présentés dans le calendrier la date de mise à jour des données sera également gérée dans ce fichier. Une gestion de la fraicheur des données sera effectuée. En focntion de leur age > 24 h 6h, 3h, 1h, la couleur de l'icone météo du widget circuit change.


## Notion de groupes
Il faut prévoir plusieurs groupes de 1 à 10, et pour chacun de ces groupes il faut pouvoir paramètrer :
- une heure de depart, 
- une vitesse moyenne, *(Pour le moment on reste sur une vitesse linéaire, mais il faut garder en mémoire que l'on pouurra plus tard faire varier cette vitesse en fonction du dénivelé)*
- une trace (principale ou alternative)
- le prénom du capitaine

Un widget particulier devra être créé pour gérer ces groupes. Ce widget sera accessible depuis le widget de la toolbar. 


## Visualisation des courbes
Une fois que les données météo sont récupérées, tu dois organiser la visualisation des courbes en fonction de la date et de l'heure de départ prévue et de la vitesse du groupe. 

Pour cela il faut afficher sur la colonne de gauche :
- une courbe de température en fonction de la distance parcourue pour le groupe séléctionné 
- une courbe de vent et de rafales en fonction de la distance parcourue pour le groupe séléctionné
- si il y-a des précipitations prévues, afficher une courbe de précipitations en fonction de la distance parcourue pour le groupe séléctionné
Ces trois courbes seront présentées indivduellement sur la colonne de gauche. 

Sur la colonne de gauche on aurra aussi un widget de même largeur qui nous fera une présentation des groupes avec pour chacun d'eux :
- une ligne avec :
    - le prénom du capitaine, 
    - la vitesse moyenne, 
    - l'heure de départ, 
    - la trace (principale ou alternative)

Sur la vue, les raccourcis clavier de 1 à 9 et 0  permettent de changer de groupe( groupe 1 à 10). (Touches du pavé numérique et touches du claveier azerty, qwerty en accès directe) 

### Courbes en popup
Au delà de la visualisation des courbes dans la colonne de gauche, il faut avoir un affichage plus détaillé de ces données via une popup dédiée.
Pour cela il nous faux une fénêtre dédiée qui affiche sur la même graphique l'ensemble (ou un sous ensemble) des données météo.
Cette vue sera paramétrable à partir des settings de la vue. Les paramètres a y mttre sont 
- l'axe des abscisse en distance et/ou temps, basé sur un nombre de km par pixels
- les axes des ordonnées pour les différentes courbes, position à droite ou à gauche, echelle auto, min, max. pour chaque données 
- la couleur de fond pour le profil altimétrique
- les couleurs pour les seuils de température du bleu (froid) au rouge tres chaud en passant pas le vet le jaune et l'orange. 
- les couleurs pour la force du vent par tranche de 10km/h 
Sur cette popup, nous devons pouvoir selectionner les courbes que nous voulons voir et le(s) groupe(s) pour lesquels nous voulons voir les courbes. Pour voir plusieurs groupes en même temps une solution de visualisation devra être proposée. Cette solution devra être validée par mes soins et pourra être refusée. Dans ce cas on se concentrera, sur la visulisation unique d'un groupe parmeis les n définis. 



# Visualisation cartographique
C'est ici que rentre en jeux les données issues du service om:
on affichera sur la carte les données :
- de vent vistesse et rafale avec la direction  (voir §12 du prd)
- precipitation et couverture nuageuse (voir §13 du prd)

La trace gpx sera tracée en prenant en compte les recommandations décrites dans le document PRD_ColorTrace.md.

Tous les 5km on affichera un mini widget qui reprendra les données suivantes :
- température en °C,
- le wheather code
- les informations de vent si la couche précipitation est affichée
- les information de couverture nuagueuse et précipitation sir la couche vent est affichée. 

En fonction du grpupe sélectionnée les heure de départ et de passage sur les différents points ne sont pas les mêmes. De plus la durée d'une sortie ve lo est supérieur à l'heure. il faut donc avoir une time line pour faire evoluer les données OM en fonction de l'avancement sur le circuit, pour avoir les bonne informations à l'intant t.
Par rapport à cet avancement on visualisera sur la carte le positionnement du groupe via un marqueur le long de la trace gpx. Ce marqueur sera reporté dur les graphes de la colonne de gauche. Cette timeline sera egalement utilisé dans la popup des courbes.  







