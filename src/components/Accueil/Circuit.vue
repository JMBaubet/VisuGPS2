<template>
  <v-card
    min-height="80px"
    width="500"
    class="mx-auto circuit-card"
    :class="{ 'circuit-hover': isHovering }"
    @mouseenter="isHovering = true"
    @mouseleave="onInfoLeave"
  >

    <!-- Bande couleur gauche -->
    <div
      :class="computedBackgroundColor"
      class="left-strip"
    ></div>

    <v-card-title
      style="max-height: 40px"
      :class="['d-flex', 'align-center']"
    >
      <span
        style="display: block; "
        class="text-headline-small text-truncate"
      >
        {{ trace.name }}
      </span>
      <v-spacer></v-spacer> <!-- Pousse les icônes à droite (alignées sur la ligne Distance/Dénivelé) -->
      <div class="d-flex align-center">
        <!--
          Éditer : icône et couleur selon l'état de la trace.
           - audit requis → mdi-map-marker-path orange (barrière 1) ;
           - sinon → mdi-pencil, couleur = avancement du verrouillage
             (vert / ambre / orange / rouge — seuils identiques à la toolbar
             d'édition, qui emploie le jaune pour le palier > 50 %).
          La barrière 2 (passages multiples à valider) ne figure plus ici :
          elle dispose de sa propre icône mdi-repeat sur la seconde rangée
          (affichée en permanence tant qu'elle reste à lever). **Forcée
          visible** quand l'édition est incomplète (verrouillage partiel ou
          audit restant), même sans survol ; masquée uniquement si verte et
          non survolée ; visible au survol quelle que soit la couleur.
        -->
        <!-- Avec une trace alternative publiée, la source ne se choisit plus
             ici : Éditer ouvre celle dont l'édition caméra reste à faire
             (principale d'abord, alternative ensuite) et la bascule s'opère
             depuis la toolbar de l'édition. La couleur du bouton reste celle
             de la progression de la trace principale. -->
        <v-btn
          class="action-btn"
          :class="{ 'action-btn--hidden': !(isEditionIncomplete || isHovering) }"
          :icon="needsAudit ? 'mdi-map-marker-path' : 'mdi-pencil'"
          :color="editColor"
          variant="text"
          density="comfortable"
          size="small"
          :title="pencilTitle"
          @click="editerCircuit"
        />
        <!-- Gérer la météo : visible au survol uniquement -->
        <v-btn
          class="action-btn"
          :class="{ 'action-btn--hidden': !isHovering }"
          icon="mdi-sun-thermometer-outline"
          variant="text"
          density="comfortable"
          size="small"
          :color="weatherColor"
          :title="weatherTitle"
          @click="gererMeteo"
        />
        <!-- Visualiser : visible au survol uniquement -->
        <v-btn
          class="action-btn"
          :class="{ 'action-btn--hidden': !isHovering }"
          icon="mdi-video-image"
          variant="text"
          density="comfortable"
          size="small"
          color="green"
          title="Visualiser"
          @click="visualiserCircuit"
        />
        <!-- Favoris : visible si actif, sinon au survol (masqué par opacité) -->
        <v-btn
          class="action-btn"
          :class="{ 'action-btn--hidden': !(isSelected || isHovering) }"
          :icon="isSelected ? 'mdi-star' : 'mdi-star-outline'"
          :color="isSelected ? 'orange' : ''"
          variant="text"
          density="comfortable"
          size="small"
          :title="isSelected ? 'Retirer des favoris' : 'Ajouter aux favoris'"
          @click="emitToggleFavorite"
        />
      </div>
    </v-card-title>

    <!-- Affichage des données principales (distance, dénivelé + actions rapides) -->
    <v-card-text
      style="display: flex; align-items: center"
      class="pt-2"
    >
      <span>
        Dist. : {{ formattedDistance }}
        <template v-if="dplus !== null"> | d+ : {{ formattedElevation }}</template>
      </span>
      <v-spacer></v-spacer>
      <div class="d-flex align-center">
        <!--
          Anomalies / source : icône mdi-map-marker-path affichée sur la
          seconde rangée, pour **toute trace propre**.
           - **jamais rendue quand `needsAudit` est vrai** : dans ce cas
             l'icône figure déjà sur la première rangée (bouton Éditer en
             mode audit), la redondance est évitée ;
           - **verte** quand un audit appliqué est archivé
             (`hasAuditArchive`) : la vue `/audit` restitue les anomalies et
             leurs corrections ;
           - **bleue** sans archive : la trace est propre, la vue `/audit`
             charge sa source pour les déports et les portions ;
           - visible **au survol uniquement**, quelle que soit la couleur.
        -->
        <v-btn
          v-if="!needsAudit"
          class="action-btn"
          :class="{ 'action-btn--hidden': !isHovering }"
          :icon="hasAlternative ? 'mdi-source-branch' : 'mdi-map-marker-path'"
          :color="auditSourceColor"
          variant="text"
          density="comfortable"
          size="small"
          :title="auditSourceTitle"
          @click="voirAnomaliesSource"
        />
        <!--
          Passages multiples : icône mdi-repeat affichée ici uniquement
          (jamais en première rangée ni dans la section info).
           - segments de la principale à juger : visible en permanence,
             **orange foncé** — barrière avant l'édition caméra ;
           - principale jugée, segments de l'alternative à juger : visible en
             permanence, **orange clair** ; le clic ouvre la source alternative ;
           - tout jugé : visible au survol, **verte** (consultation) ;
           - **aucun passage détecté** (`multiride_status === "none"`) :
             visible au survol, **blanche**, et le clic affiche le message
             bleu « Aucun passage multiple détecté sur cette trace. » ;
           - **trace jamais détectée** (`multiride_status` nul) : bouton
             **absent** — il n'y a rien à consulter.
        -->
        <v-btn
          v-if="!isMultirideHidden"
          class="action-btn"
          :class="{ 'action-btn--hidden': !(needsMultiride || isHovering) }"
          icon="mdi-repeat"
          :color="multirideColor"
          variant="text"
          density="comfortable"
          size="small"
          :title="multirideTitle"
          @click="voirMultiride"
        />
        <!--
          Icône combinée Tunnels / Terrain (seconde rangée) : une seule icône,
          `mdi-tunnel` ou `mdi-terrain`, selon la priorité du §2.3 de la Note
          technique. La couleur et l'action sont calculées par
          `computeCircuitStatusDisplay` :
           - altitude verrouillée : terrain gris, clic explicatif ;
           - détection des tunnels en cours : tunnel orange + spinner ;
           - erreur de tunnels : tunnel rouge, clic = relance ;
           - tunnels à valider : tunnel jaune, clic = onglet Tunnels ;
           - altimétrie à valider : terrain jaune, clic = onglet Montées ;
           - support OSM absent : tunnel gris, clic = onglet Tunnels ;
           - altimétrie validée : terrain vert (ou blanc sans montée).
        -->
        <v-btn
          class="action-btn"
          :class="{
            'action-btn--hidden':
              statusDisplay.visibility === 'hover' && !isHovering,
          }"
          :icon="statusDisplay.icon"
          :color="statusDisplay.color"
          :loading="statusDisplay.loading"
          variant="text"
          density="comfortable"
          size="small"
          :title="statusDisplay.tooltip"
          @click="onStatusClick"
        />
        <!--
          Communes traversées (mdi-city) : état de la détection, seconde rangée.
           - **gris** : circuit non nettoyé — la détection ne porte que sur une
             trace propre ;
           - **bleu** : ce circuit est en cours d'analyse (import d'une trace
             propre, fin d'audit, tâche de fond ou recalcul) ;
           - **orange** : détection en attente — circuit en file, ou tâche de
             fond occupée sur un autre circuit ;
           - **jaune** : détection **partielle** — une description existe, mais
             une part significative de la trace n'est dans aucune commune ; le
             clic ouvre la fenêtre pour consulter et relancer ;
           - **vert** : détection complète — le clic ouvre la consultation ;
           - **rouge** : circuit propre sans détection — le clic la lance.

          Jaune et rouge restent **forcés visibles** hors survol, puisqu'une
          action reste à mener. L'icône n'est jamais `disabled` : un bouton
          désactivé masque son infobulle et écrase sa couleur. C'est le garde du
          clic (`onCommunesClick`) qui rend gris, bleu et orange inertes.
        -->
        <v-btn
          class="action-btn"
          :class="{ 'action-btn--hidden': !(isCommunesForced || isHovering) }"
          icon="mdi-city"
          :color="communesColor"
          variant="text"
          density="comfortable"
          size="small"
          :title="communesTitle"
          @click="onCommunesClick"
        />
        <!-- Supprimer : visible au survol uniquement -->
        <v-btn
          class="action-btn"
          :class="{ 'action-btn--hidden': !isHovering }"
          icon="mdi-delete"
          color="red-darken-3"
          variant="text"
          density="comfortable"
          size="small"
          title="Supprimer"
          @click="emitDelete"
        />
        <!-- Exporter (non câblé) : visible au survol uniquement -->
        <v-btn
          class="action-btn"
          :class="{ 'action-btn--hidden': !isHovering }"
          icon="mdi-export"
          variant="text"
          density="comfortable"
          size="small"
          title="Exporter"
        />
        <!-- Info : visible au survol uniquement -->
        <v-btn
          class="action-btn"
          :class="{ 'action-btn--hidden': !isHovering }"
          icon="mdi-information-outline"
          variant="text"
          density="comfortable"
          size="small"
          :title="infoExpanded ? 'Masquer les informations' : 'Informations'"
          @click="onInfoClick"
        />
        <!-- Affichage : visible si actif, sinon au survol (masqué par opacité) -->
        <v-btn
          class="action-btn"
          :class="{ 'action-btn--hidden': !(isDisplayed || isHovering) }"
          :icon="isDisplayed ? 'mdi-map-check' : 'mdi-map-check-outline'"
          :color="isDisplayed ? 'blue' : ''"
          variant="text"
          density="comfortable"
          size="small"
          :title="isDisplayed ? 'Masquer' : 'Afficher'"
          @click="emitToggleDisplay"
        />
      </div>
    </v-card-text>

    <!-- Section info déroulante (ouverte au clic sur Info, refermée au survol sortant) -->
    <v-expand-transition>
      <div
        v-if="infoExpanded"
      >
        <v-divider></v-divider>
        <v-card-text class="py-2 px-4">
          <!-- Détails du circuit : date d'import, source, lien. Les actions
               de consultation (anomalies de la source, passages multiples)
               ont été déplacées sur la seconde rangée d'icônes. -->
          <div class="text-body-2 mb-1">
            Importé le {{ formattedImportDate }}
          </div>
          <div class="text-body-2 mb-1">
            Source : {{ trace.source }}
          </div>
          <div v-if="trace.source_url" class="text-body-2 d-flex align-center">
            <v-icon size="small" icon="mdi-link-variant" class="mr-1" />
            <a href="#" @click.prevent="ouvrirSource" class="text-blue">
              {{ trace.source_url }}
            </a>
          </div>

          <v-divider class="my-2" />

          <div v-if="infoLoading" class="text-caption">
            Chargement des informations…
          </div>
          <div v-else-if="infoError" class="text-caption text-warning">
            {{ infoError }}
          </div>
          <template v-else-if="infoSummary">
            <!-- Audit : aller-retours puis rond-points. La date de l'archive
                 est portée par la seconde ligne, les deux catégories la
                 partageant. -->
            <template v-if="infoSummary.audit">
              <div class="circuit-info__row">
                <span class="circuit-info__left">
                  <v-icon
                    size="x-small"
                    :color="progressColor(
                      infoSummary.audit.arTreated,
                      infoSummary.audit.arTotal,
                    )"
                    icon="mdi-map-marker-path"
                    class="mr-1"
                  />
                  <span
                    :style="{
                      color: progressColor(
                        infoSummary.audit.arTreated,
                        infoSummary.audit.arTotal,
                      ),
                    }"
                  >
                    Aller-retours
                  </span>
                  <template v-if="infoSummary.audit.arTotal > 0">
                    :
                    <span
                      v-if="infoSummary.audit.arTreated > 0"
                      class="text-green"
                    >
                      {{ infoSummary.audit.arTreated }}
                      traité{{ plural(infoSummary.audit.arTreated) }}
                    </span>
                    <span
                      v-if="infoSummary.audit.arTreated > 0 && infoSummary.audit.arPending > 0"
                    >
                      /
                    </span>
                    <span
                      v-if="infoSummary.audit.arPending > 0"
                      class="text-red"
                    >
                      {{ infoSummary.audit.arPending }}
                      non traité{{ plural(infoSummary.audit.arPending) }}
                    </span>
                  </template>
                  <template v-else> : Aucun</template>
                </span>
              </div>

              <div class="circuit-info__row">
                <span class="circuit-info__left">
                  <v-icon
                    size="x-small"
                    :color="progressColor(
                      infoSummary.audit.rpTreated,
                      infoSummary.audit.rpTotal,
                    )"
                    icon="mdi-map-marker-path"
                    class="mr-1"
                  />
                  <span
                    :style="{
                      color: progressColor(
                        infoSummary.audit.rpTreated,
                        infoSummary.audit.rpTotal,
                      ),
                    }"
                  >
                    Rond-points
                  </span>
                  <template v-if="infoSummary.audit.rpTotal > 0">
                    :
                    <span
                      v-if="infoSummary.audit.rpTreated > 0"
                      class="text-green"
                    >
                      {{ infoSummary.audit.rpTreated }}
                      traité{{ plural(infoSummary.audit.rpTreated) }}
                    </span>
                    <span
                      v-if="infoSummary.audit.rpTreated > 0 && infoSummary.audit.rpPending > 0"
                    >
                      /
                    </span>
                    <span
                      v-if="infoSummary.audit.rpPending > 0"
                      class="text-red"
                    >
                      {{ infoSummary.audit.rpPending }}
                      non traité{{ plural(infoSummary.audit.rpPending) }}
                    </span>
                  </template>
                  <template v-else> : Aucun</template>
                </span>
                <span class="circuit-info__right">
                  Traitement :
                  {{ formatDateTime(infoSummary.audit.updatedAt) }}
                </span>
              </div>

              <!-- Modifications manuelles : elles ne comptent pas dans AR/RP ;
                   déports et reroutages ont leur propre ligne. -->
              <div class="circuit-info__row">
                <span class="circuit-info__left">
                  <v-icon
                    size="x-small"
                    color="#7E57C2"
                    icon="mdi-pencil"
                    class="mr-1"
                  />
                  <span style="color: #7e57c2">Modifications manuelles</span>
                  <template v-if="auditEditTotal > 0">
                    : {{ auditEditSummary }}
                  </template>
                  <template v-else> : Aucune</template>
                </span>
              </div>
            </template>
            <!-- Le repli ne concerne que les traces encore à auditer : une
                 trace propre d'origine n'a jamais eu d'archive, il n'y a rien
                 à annoncer. -->
            <div v-else-if="needsAudit" class="circuit-info__row">
              <span class="circuit-info__left">
                <v-icon size="x-small" icon="mdi-map-marker-path" class="mr-1" />
                Audit :
                <span class="text-medium-emphasis">Aucune archive</span>
              </span>
            </div>

            <!-- Tant que la trace n'est pas nettoyée, seuls l'audit et ses
                 deux familles d'anomalies ont un sens : passages multiples,
                 montées, profil et communes ne s'appliquent qu'à une trace
                 propre. -->
            <template v-if="!needsAudit">
            <!-- Passages multiples : la ligne n'existe que si une détection a
                 laissé une description. La couleur du libellé suit l'icône
                 (verte seulement si la validation est globale et complète). -->
            <div v-if="infoSummary.multiride" class="circuit-info__row">
              <span class="circuit-info__left">
                <v-icon
                  size="x-small"
                  :color="multirideLabelColor"
                  icon="mdi-repeat"
                  class="mr-1"
                />
                <span :style="{ color: multirideLabelColor }">
                  Passages multiples
                </span>
                <template
                  v-if="infoSummary.multiride && infoSummary.multiride.segmentsTotal > 0"
                >
                  :
                  <span
                    v-if="infoSummary.multiride.segmentsTreated > 0"
                    class="text-green"
                  >
                    {{ infoSummary.multiride.segmentsTreated }}
                    traité{{ plural(infoSummary.multiride.segmentsTreated) }}
                  </span>
                  <span
                    v-if="infoSummary.multiride.segmentsTreated > 0 && infoSummary.multiride.segmentsPending > 0"
                  >
                    /
                  </span>
                  <span
                    v-if="infoSummary.multiride.segmentsPending > 0"
                    class="text-red"
                  >
                    {{ infoSummary.multiride.segmentsPending }}
                    non traité{{ plural(infoSummary.multiride.segmentsPending) }}
                  </span>
                </template>
                <template v-else> : Aucune détection</template>
              </span>
              <span
                v-if="infoSummary.multiride && infoSummary.multiride.segmentsTotal > 0"
                class="circuit-info__right"
              >
                Traitement :
                {{ formatDateTime(infoSummary.multiride.updatedAt) }}
              </span>
            </div>

            <!-- Montées : total global et, s'il y en a, nombre de fusionnées.
                 En attente de validation, toute la ligne passe en jaune. -->
            <div
              class="circuit-info__row"
              :class="{ 'circuit-info__row--pending': isAltimetriePending }"
            >
              <span class="circuit-info__left">
                <v-icon
                  size="x-small"
                  :color="infoTerrainColor"
                  icon="mdi-terrain"
                  class="mr-1"
                />
                Montées :
                <template v-if="infoSummary.altimetrie">
                  <template v-if="climbTotal > 0">
                    <b>{{ climbTotal }}</b>
                    <template v-if="infoSummary.altimetrie.mergedClimbs > 0">
                      dont <b>{{ infoSummary.altimetrie.mergedClimbs }}</b>
                      fusionnée{{ plural(infoSummary.altimetrie.mergedClimbs) }}
                    </template>
                  </template>
                  <template v-else>Aucune</template>
                </template>
                <span v-else class="text-medium-emphasis">
                  Analyse indisponible
                </span>
              </span>
              <span v-if="infoSummary.altimetrie" class="circuit-info__right">
                <template v-if="infoSummary.altimetrie.validated">
                  Traitement :
                  {{ formatDateTime(infoSummary.altimetrie.updatedAt) }}
                </template>
                <span v-else>Attente de validation</span>
              </span>
            </div>

            <!-- Profil : uniquement si des montées existent. -->
            <div
              v-if="infoSummary.altimetrie && climbTotal > 0"
              class="circuit-info__profile"
            >
              <div class="circuit-info__label mb-1">
                <v-icon
                  size="x-small"
                  icon="mdi-chart-areaspline"
                  class="mr-1"
                />
                Profil d'altitude
              </div>
              <CircuitAltitudeProfile
                :profile="infoSummary.altimetrie.profile"
                :climbs="infoSummary.altimetrie.climbs"
                :alt-min-m="infoSummary.altimetrie.altMinM"
                :alt-max-m="infoSummary.altimetrie.altMaxM"
                :total-distance-m="infoSummary.altimetrie.totalDistanceM"
              />
            </div>

            <!-- Communes : sous le profil. -->
            <div class="circuit-info__row">
              <span class="circuit-info__left">
                <v-icon
                  size="x-small"
                  :color="communesColor"
                  icon="mdi-city"
                  class="mr-1"
                />
                Communes traversées :
                <template v-if="infoSummary.communes">
                  <b>{{ infoSummary.communes.communeCount }}</b>
                  commune{{ plural(infoSummary.communes.communeCount) }}
                </template>
                <span v-else class="text-medium-emphasis">
                  Détection indisponible
                </span>
              </span>
            </div>

            <!-- Trace alternative : distance et D+ lissé du GPX publié. Le D+
                 reste « — » tant que l'altimétrie alternative n'est pas calculée. -->
            <div v-if="infoSummary.alternative" class="circuit-info__row">
              <span class="circuit-info__left">
                <v-icon
                  size="x-small"
                  color="#4FC3F7"
                  icon="mdi-source-branch"
                  class="mr-1"
                />
                <span style="color: #4fc3f7">Trace alternative</span>
                : {{ formatDistance(infoSummary.alternative.distanceM) }}
                <template v-if="infoSummary.alternative.dplusM !== null">
                  | D+ : {{ formatElevation(infoSummary.alternative.dplusM) }}
                </template>
                <template v-else> | D+ —</template>
              </span>
            </div>
            </template>
          </template>

          <!-- Diagnostic : l'identifiant n'apparaît qu'en mode debug, avec
               une icône de copie dans le presse-papiers du système. -->
          <div v-if="appStore.isDebug" class="circuit-info__id">
            <v-btn
              icon="mdi-content-copy"
              size="x-small"
              variant="text"
              density="comfortable"
              title="Copier l'identifiant de la trace"
              @click.stop="copierIdentifiant"
            />
            <span>ID : {{ trace.id }}</span>
          </div>
        </v-card-text>
      </div>
    </v-expand-transition>

  </v-card>
  <v-divider></v-divider>
</template>

<script setup lang="ts">
/**
 * Composant affichant une carte de circuit (trace GPX importée).
 *
 * Deux lignes d'icônes d'action (masquées par opacité hors survol) :
 *  - ligne de titre : Éditer, Gérer la météo, Visualiser ;
 *  - ligne Distance / Dénivelé : Anomalies de la source (mdi-map-marker-path),
 *    Passages multiples (mdi-repeat), Terrain, Communes (mdi-city), Supprimer,
 *    Exporter, Info, Affichage, Favoris.
 * La section info déroulante (ouverte via Info) ne contient plus que les
 * détails du circuit (date d'import, source, lien).
 *
 * L'icône Éditer (ligne de titre) : mdi-map-marker-path orange tant qu'un
 * audit reste à faire, mdi-pencil sinon — dont la couleur traduit l'avancement
 * du verrouillage (mêmes seuils que la toolbar d'édition, qui emploie le jaune
 * pour le palier > 50 %).
 *
 * Principe général des actions de la seconde rangée : un bouton est **affiché
 * et actif**, ou **absent** — plus d'état grisé désactivé. Les deux exceptions
 * sont des explications au clic, pas des boutons inertes.
 *
 * L'icône d'accès Audit (seconde rangée) matérialise l'entrée dans la vue
 * `/audit` pour toute trace propre (`needsAudit` faux ; sinon l'icône figure déjà
 * sur la première rangée, via le bouton Éditer) : **verte** quand un audit est
 * archivé (`hasAuditArchive`) — consultation des anomalies et de leurs
 * corrections —, **bleue** sans archive — modification de la source (déports,
 * portion), sans anomalie à restituer. Avec une trace alternative publiée, elle
 * prend l'icône mdi-source-branch (mêmes couleurs et navigation). Visible au
 * survol uniquement.
 *
 * L'icône mdi-repeat (seconde rangée) matérialise la barrière des passages
 * multiples : **blanche** et accompagnée du message bleu « Aucun passage
 * multiple détecté sur cette trace. » quand la détection n'a rien trouvé
 * (`multiride_status === "none"`), visible **en permanence** et ambre tant que
 * `needsMultiride` est vrai, verte une fois les passages validés. Une trace
 * jamais détectée (`multiride_status` nul) n'affiche **pas** le bouton.
 *
 * L'icône mdi-city (seconde rangée) matérialise la **détection des communes
 * traversées** (module Communes), par sa couleur : **grise** tant que la trace
 * n'est pas nettoyée (le clic explique la condition d'accès), **jaune** pendant
 * que ce circuit est effectivement traité, **orange** en attente de traitement
 * (en file, ou tâche de fond occupée ailleurs), **verte** une fois la détection
 * aboutie et **rouge** dans les autres cas. Deux états seulement sont
 * actionnables : le **rouge** (le clic lance la détection de ce circuit) et le
 * **vert** (le clic ouvre la fenêtre des communes). L'icône n'est jamais
 * désactivée — un bouton `disabled` masquerait son infobulle et éteindrait la
 * couleur de l'état : c'est le garde du clic qui rend les autres états inertes.
 *
 * L'icône combinée `mdi-tunnel` / `mdi-terrain` (seconde rangée) suit la
 * priorité du §2.3 de la Note technique : grise si la trace n'est pas
 * nettoyée, orange pendant la préparation des tunnels, rouge en erreur, jaune
 * tant que des tunnels ou l'altimétrie restent à valider, grise si le support
 * OSM manque, verte ou blanche une fois l'altimétrie validée.
 *
 * Le bouton Info déploie une section (v-expand-transition) contenant les
 * détails du circuit (date d'import, source, lien) puis une **synthèse** lue à
 * la demande par `get_trace_info` : une ligne par catégorie, date à droite —
 * **aller-retours** puis **rond-points** (libellé rouge / jaune / vert selon
 * l'avancement, compteurs traités en vert et non traités en rouge), **passages
 * multiples** (libellé de la couleur de l'icône), **montées** (total global et
 * nombre de fusionnées, avec « Attente de validation » ou la date), puis le
 * **profil d'altitude seulement si des montées existent** et le nombre de
 * **communes** en dessous. En **mode debug** (`appStore.isDebug`), l'identifiant
 * de la trace est ajouté en pied avec une icône de copie. La section se réduit
 * dès que le curseur quitte la carte. Le clic Info déclenche en outre un focus
 * carte (état `focusedTraceId` du store traces) : Map.vue isole la trace et la
 * cadre.
 */
import { ref, computed, watch, onMounted } from 'vue'
import { invoke } from '@tauri-apps/api/core'
import { useRouter } from 'vue-router'
import { useAppStore } from '../../stores/app'
import { useTracesStore } from '../../stores/traces'
import type { TraceMetadata } from '../../stores/traces'
import { useCommunesStore } from '../../stores/communes'
import { useTunnelsStore } from '../../stores/tunnels'
import { useEditionStore } from '../../stores/edition'
import { useSettingsStore } from '../../stores/settings'
import { useUiStore } from '../../stores/ui'
import type { ViewportAspect } from '../../algorithms/keyframeGenerator'
import { loadEditionRatio } from '../../utils/editionProgress'
import { useWeatherClock } from '../../composables/useWeatherClock'
import { useCircuitInfo } from '../../composables/useCircuitInfo'
import { weatherFreshness } from '../../utils/weatherFreshness'
import {
  computeCircuitStatusDisplay,
  type CircuitAlternativeStatus,
  type CircuitAltitudeStatus,
  type CircuitTunnelStatus,
  type TunnelStatusState,
} from '../../composables/useCircuitStatusIcon'
import CircuitAltitudeProfile from './CircuitAltitudeProfile.vue'
import {
  formatDateTime,
  formatDistance,
  formatElevation,
} from '../../utils/format'

const emit = defineEmits<{
  /** Émis quand l'utilisateur demande la suppression de la trace. */
  (e: 'delete', id: string): void
  /** Émis quand l'utilisateur bascule le favori. */
  (e: 'toggle-favorite', id: string): void
  /** Émis quand l'utilisateur bascule l'affichage. */
  (e: 'toggle-display', id: string): void
}>()

const props = defineProps<{
  /** Métadonnées de la trace importée. */
  trace: TraceMetadata
  /** Classe CSS de la bande couleur gauche (optionnel). */
  backgroundColor?: string
}>()

const appStore = useAppStore()
const router = useRouter()
const tracesStore = useTracesStore()
const communesStore = useCommunesStore()
const tunnelsStore = useTunnelsStore()
const editionStore = useEditionStore()
const settingsStore = useSettingsStore()
const ui = useUiStore()
const now = useWeatherClock()

// Synthèse du volet Info, chargée à la première ouverture de la section.
const {
  summary: infoSummary,
  loading: infoLoading,
  error: infoError,
  load: loadInfo,
} = useCircuitInfo()

const weatherColor = computed(() =>
  weatherFreshness(props.trace.weather_updated_at, now.value).color,
)

const weatherTitle = computed(() => {
  const freshness = weatherFreshness(props.trace.weather_updated_at, now.value)
  if (freshness.level === 'none') return 'Gérer la météo'
  return `Météo — ${freshness.label.toLowerCase()} (${freshness.ageLabel})`
})

/** Total des modifications manuelles de la trace (déports + reroutages). */
const auditEditTotal = computed(() => {
  const audit = infoSummary.value?.audit
  return audit ? audit.startEdits + audit.endEdits + audit.reroutes : 0
})

/** Résumé « 2 départs · 1 arrivée · 3 reroutages » (catégories non nulles). */
const auditEditSummary = computed(() => {
  const audit = infoSummary.value?.audit
  if (!audit) return ''
  const parts: string[] = []
  if (audit.startEdits > 0) {
    parts.push(`${audit.startEdits} départ${plural(audit.startEdits)}`)
  }
  if (audit.endEdits > 0) {
    parts.push(`${audit.endEdits} arrivée${plural(audit.endEdits)}`)
  }
  if (audit.reroutes > 0) {
    parts.push(`${audit.reroutes} reroutage${plural(audit.reroutes)}`)
  }
  return parts.join(' · ')
})

/** État d'ouverture de la section info déroulante. */
const infoExpanded = ref(false)
/** true tant que le curseur survole la carte (régit l'affichage des actions). */
const isHovering = ref(false)

/** Nombre total de montées, fusionnées et séparées comprises. */
const climbTotal = computed(() => {
  const altimetrie = infoSummary.value?.altimetrie
  if (!altimetrie) return 0
  return (
    altimetrie.simpleClimbs +
    altimetrie.mergedClimbs +
    altimetrie.separatedClimbs
  )
})

/**
 * Couleur de l'icône Terrain du volet Info, lue sur l'analyse affichée :
 * jaune tant qu'elle n'est pas validée, blanche si validée sans montée, verte
 * sinon. Neutre quand l'analyse est indisponible.
 */
const infoTerrainColor = computed(() => {
  const altimetrie = infoSummary.value?.altimetrie
  if (!altimetrie) return ''
  if (!altimetrie.validated) return '#FBC02D'
  return climbTotal.value === 0 ? 'white' : '#4CAF50'
})

/**
 * L'analyse existe mais n'a pas été validée : toute la ligne « Montées »
 * passe en jaune, pour attirer l'attention sur la validation à mener.
 */
const isAltimetriePending = computed(
  () => infoSummary.value?.altimetrie?.validated === false,
)

// --- Avancement de l'édition (icône Éditer) ---

/**
 * Ratio (0..1) de segments **verrouillés** pour le **viewport paramétré**
 * (`Edition.Camera.viewportDefaut`). 0 si aucun jeu de keyframes ou indisponible
 * (édition jamais commencée). Calculé au montage (les cartes sont remontées à
 * chaque retour sur l'accueil, l'état est donc rafraîchi).
 */
const lockRatio = ref(0)

/**
 * Ratio de verrouillage des keyframes **alternatifs** (même viewport
 * paramétré), ou `null` tant qu'il n'a pas été lu. Il ne colore pas l'icône
 * Éditer (la couleur reste celle de la principale) : il choisit la source
 * ouverte au clic et maintient le bouton visible quand l'alternative reste à
 * éditer.
 */
const alternativeLockRatio = ref<number | null>(null)

/** Ratio viewport paramétré (`Edition.Camera.viewportDefaut`) utilisé pour l'édition. */
const viewportAspect = ref<ViewportAspect>('16:9')

/** Lit les keyframes alternatifs du viewport paramétré (sans effet sans GPX publié). */
async function loadAlternativeLockRatio(): Promise<void> {
  if (!hasAlternative.value) return
  try {
    alternativeLockRatio.value = await loadEditionRatio(
      props.trace.id,
      [viewportAspect.value],
      'alternative',
    )
  } catch (e) {
    console.warn(
      `[Circuit] État d'édition alternative indisponible pour ${props.trace.id} :`,
      e,
    )
    alternativeLockRatio.value = 0
  }
}

/**
 * Charge le fichier keyframes du viewport paramétré et calcule le ratio de
 * verrouillage des segments (segments verrouillés / segments totaux), pour la
 * principale puis pour l'alternative publiée.
 */
onMounted(async () => {
  try {
    const raw = await settingsStore.getSettingValue('Edition.Camera.viewportDefaut')
    viewportAspect.value = raw === '4:3' ? '4:3' : '16:9'
    lockRatio.value = await loadEditionRatio(props.trace.id, [viewportAspect.value])
  } catch (e) {
    console.warn(`[Circuit] État d'édition indisponible pour ${props.trace.id} :`, e)
    lockRatio.value = 0
  }
  await loadAlternativeLockRatio()
})

/**
 * Couleur de l'icône Éditer.
 * La barrière d'audit prime sur l'avancement du verrouillage, car elle ferme
 * l'accès à l'édition : une trace non « clean » est orange. Sinon :
 * vert (tout verrouillé) → ambre (> 50 %) → orange (≥ 10 %) → rouge.
 *
 * La barrière des passages multiples n'entre pas dans cette couleur : elle
 * dispose de sa propre icône mdi-repeat sur la seconde rangée.
 */
const editColor = computed(() => {
  if (needsAudit.value) return '#FF9800' // orange — à auditer
  const r = lockRatio.value
  if (r >= 1) return '#4CAF50' // vert
  if (r > 0.5) return '#FFC107' // ambre
  if (r >= 0.1) return '#FF9800' // orange
  return '#F44336' // rouge
})

/**
 * `true` si la trace doit être auditée avant toute édition (anomalies
 * détectées à l'import, ou audit non encore appliqué).
 */
const needsAudit = computed(() => props.trace.audit_status !== 'clean')

/**
 * `true` si l'édition de la trace est **incomplète** pour le viewport
 * paramétré (ratio < 1 → icône non verte), ou si un audit reste à mener.
 * Dans ce cas l'icône Éditer (1ʳᵉ rangée) est **toujours visible** (même sans
 * survol) pour signaler qu'une action reste à mener.
 *
 * La barrière des passages multiples n'entre pas dans ce calcul : c'est
 * l'icône mdi-repeat de la seconde rangée qui en porte le signal.
 */
const isEditionIncomplete = computed(
  () =>
    lockRatio.value < 1 ||
    needsAudit.value ||
    (hasAlternative.value &&
      alternativeLockRatio.value !== null &&
      alternativeLockRatio.value < 1),
)

/** Tooltip de l'icône Éditer (barrière d'audit, source ouverte, avancement). */
const pencilTitle = computed(() => {
  if (needsAudit.value) return 'Auditer la trace (anomalies détectées)'
  const altIncomplete =
    hasAlternative.value && (alternativeLockRatio.value ?? 1) < 1
  if (lockRatio.value >= 1 && altIncomplete) {
    const pct = Math.round((alternativeLockRatio.value ?? 0) * 100)
    return `Éditer la trace alternative — édition incomplète (${pct} % des segments verrouillés)`
  }
  const pct = Math.round(lockRatio.value * 100)
  const vp = viewportAspect.value
  return lockRatio.value >= 1
    ? `Éditer — édition complète (${vp})`
    : `Éditer (${vp}) — édition incomplète (${pct} % des segments verrouillés)`
})

/**
 * `true` si un audit archivé est disponible pour cette trace : la vue `/audit`
 * restitue alors les anomalies et les corrections appliquées. Sinon la trace est
 * propre sans archive, et l'icône de la seconde rangée ouvre la modification de
 * la source.
 */
const hasAuditArchive = computed(() => !!props.trace.audit_archived)

/**
 * `true` quand un GPX alternatif est publié pour cette trace : l'entrée Audit
 * prend l'icône `mdi-source-branch` (branche dérivée) et le volet Info expose
 * sa synthèse.
 */
const hasAlternative = computed(() => !!props.trace.alternative?.published_at)

/**
 * Couleur de l'icône d'accès Audit de la seconde rangée : **verte** quand un
 * audit est archivé (consultation), **bleue** quand la trace est propre sans
 * archive (modification de la source).
 */
const auditSourceColor = computed(() =>
  hasAuditArchive.value ? 'green' : 'blue',
)

/**
 * Info-bulle de l'icône : consulter les anomalies, modifier la source, ou
 * gérer la trace alternative selon l'état de la trace.
 */
const auditSourceTitle = computed(() => {
  if (hasAlternative.value) {
    return hasAuditArchive.value
      ? 'Voir les anomalies et la trace alternative'
      : 'Modifier la source et la trace alternative'
  }
  return hasAuditArchive.value
    ? 'Voir les anomalies de la source'
    : 'Modifier la source'
})

// --- Icône Passages multiples (seconde rangée) ---

/**
 * Phase de l'icône Passages multiples, sur le modèle de l'icône combinée
 * Tunnels / Montées :
 * - `hidden`       : détection jamais jouée — rien à consulter, bouton absent ;
 * - `none`         : aucune portion répétée — icône blanche, message au clic ;
 * - `main-pending` : segments de la principale encore sans verdict — orange
 *   foncé, barrière de l'édition caméra ;
 * - `alt-pending`  : principale entièrement jugée, segments de l'alternative
 *   encore sans verdict — orange clair ;
 * - `complete`     : tous les segments des deux traces ont un verdict — vert.
 *
 * Le verdict par segment fait foi, jamais le seul drapeau global : une
 * détection complète est validée automatiquement côté backend.
 */
type MultiridePhase =
  | 'hidden'
  | 'none'
  | 'main-pending'
  | 'alt-pending'
  | 'complete'

const multiridePhase = computed<MultiridePhase>(() => {
  const status = props.trace.multiride_status
  if (status == null) return 'hidden'

  const mainHasSegments = status !== 'none'
  const mainComplete = props.trace.multiride_complete === true

  const meta = props.trace.alternative
  const altStatus = meta?.multiride_status ?? null
  const altHasSegments = altStatus != null && altStatus !== 'none'
  const altComplete = meta?.multiride_complete === true

  if (mainHasSegments && !mainComplete) return 'main-pending'
  if (altHasSegments && !altComplete) return 'alt-pending'
  if (mainHasSegments || altHasSegments) return 'complete'
  return 'none'
})

/** Trace jamais détectée : le bouton est masqué, pas grisé. */
const isMultirideHidden = computed(() => multiridePhase.value === 'hidden')

/** Barrière encore ouverte sur l'une des deux sources : icône toujours visible. */
const needsMultiride = computed(
  () =>
    multiridePhase.value === 'main-pending' ||
    multiridePhase.value === 'alt-pending',
)

/** Barrière propre à la **principale** : l'édition caméra principale attend. */
const mainMultiridePending = computed(
  () => multiridePhase.value === 'main-pending',
)

/**
 * Couleur de l'icône mdi-repeat, calquée sur l'icône des montées :
 * orange foncé pour la principale incomplète, orange clair pour l'alternative,
 * vert quand tout est jugé, blanc sans passage.
 */
const multirideColor = computed(() => {
  switch (multiridePhase.value) {
    case 'main-pending':
      return 'orange-darken-2'
    case 'alt-pending':
      return 'orange-lighten-2'
    case 'complete':
      return 'green'
    case 'none':
      return 'white'
    default:
      return ''
  }
})

/**
 * Couleur du libellé « Passages multiples » du volet Info : la même que
 * l'icône, pour que les deux lisent le même état. Neutre quand la détection
 * n'a jamais été jouée (icône absente).
 */
const multirideLabelColor = computed(() => {
  switch (multiridePhase.value) {
    case 'main-pending':
      return '#F57C00'
    case 'alt-pending':
      return '#FFB74D'
    case 'complete':
      return '#4CAF50'
    case 'none':
      return 'white'
    default:
      return ''
  }
})

/** Tooltip de l'icône Passages multiples, selon la phase. */
const multirideTitle = computed(() => {
  switch (multiridePhase.value) {
    case 'main-pending':
      return 'Passages multiples de la trace principale à valider'
    case 'alt-pending':
      return "Passages de la trace principale validés — segments de l'alternative à valider"
    case 'complete':
      return 'Voir les passages multiples (validés)'
    case 'none':
      return 'Aucun passage multiple détecté sur cette trace'
    default:
      return ''
  }
})

/**
 * Couleur d'une catégorie d'anomalies selon son avancement : rouge sans
 * traitement, jaune partiel, vert complet. Chaîne vide si la catégorie est
 * absente (total nul), pour laisser le libellé dans sa couleur neutre.
 */
function progressColor(treated: number, total: number): string {
  if (total === 0) return ''
  if (treated === 0) return '#F44336'
  if (treated >= total) return '#4CAF50'
  return '#FBC02D'
}

/** Suffixe de pluriel des libellés de comptage (« 1 traité », « 2 traités »). */
function plural(count: number): string {
  return count > 1 ? 's' : ''
}

// --- Icône combinée Tunnels / Terrain (seconde rangée) ---

/** État de l'altimétrie, tel que le lit l'icône combinée. */
const altitudeStatus = computed<CircuitAltitudeStatus>(() => ({
  state: needsAudit.value
    ? 'locked'
    : props.trace.altimetrie_validated
      ? 'validated'
      : 'pending',
  climbCount: props.trace.altimetrie_climb_count ?? null,
  validatedClimbCount: props.trace.altimetrie_validated_climb_count ?? null,
}))

/**
 * État des tunnels pour cette carte. La file de détection du store Tunnels
 * prime sur le registre : une trace en cours d'analyse via hermes est
 * « pending », même si son ancien fichier portait un autre statut. Le registre
 * porte ensuite `waiting_validate`, `success`, `error`, `outside_coverage` ou
 * les statuts hérités du moteur local (`not_configured`, `missing_pbf`).
 *
 * `validatedCount` est la somme des groupes entièrement validés : c'est elle,
 * comparée à `count`, qui fait avancer l'icône — pas la validation globale.
 */
const tunnelStatus = computed<CircuitTunnelStatus>(() => {
  const count = props.trace.tunnels_count ?? null
  const validatedCount = props.trace.tunnels_validated_count ?? null
  const message =
    tunnelsStore.lastErrorTraceId === props.trace.id
      ? tunnelsStore.lastError
      : null

  if (tunnelsStore.isPending(props.trace.id)) {
    const status = props.trace.tunnels_status
    return {
      state: 'pending',
      hasFile: status === 'waiting_validate' || status === 'success',
      count,
      validatedCount,
      message,
    }
  }

  const status = props.trace.tunnels_status
  if (
    status === 'waiting_validate' ||
    status === 'success' ||
    status === 'error' ||
    status === 'not_configured' ||
    status === 'missing_pbf' ||
    status === 'outside_coverage'
  ) {
    return {
      state: status,
      hasFile: status === 'waiting_validate' || status === 'success',
      count,
      validatedCount,
      message,
    }
  }

  return { state: 'hidden', hasFile: false, count, validatedCount, message }
})

/**
 * Analyse de la trace alternative, quand elle existe. Ses compteurs viennent de
 * `AlternativeMeta` : l'icône de la carte doit connaître l'avancement de
 * l'alternative sans ouvrir ses fichiers.
 */
const alternativeStatus = computed<CircuitAlternativeStatus | null>(() => {
  const meta = props.trace.alternative
  if (!meta) return null

  const altTunnelStatus = meta.tunnels_status
  const tunnel: CircuitTunnelStatus | null =
    altTunnelStatus === 'waiting_validate' ||
    altTunnelStatus === 'success' ||
    altTunnelStatus === 'error' ||
    altTunnelStatus === 'not_configured' ||
    altTunnelStatus === 'missing_pbf' ||
    altTunnelStatus === 'outside_coverage'
      ? {
          state: altTunnelStatus as TunnelStatusState,
          hasFile:
            altTunnelStatus === 'waiting_validate' ||
            altTunnelStatus === 'success',
          count: meta.tunnels_count,
          validatedCount: meta.tunnels_validated_count,
        }
      : null

  return {
    altitude: {
      state: 'pending',
      climbCount: meta.altimetrie_climb_count,
      validatedClimbCount: meta.altimetrie_validated_climb_count,
    },
    tunnel,
  }
})

const statusDisplay = computed(() =>
  computeCircuitStatusDisplay(
    altitudeStatus.value,
    tunnelStatus.value,
    alternativeStatus.value,
  ),
)

function onStatusClick(): void {
  switch (statusDisplay.value.action) {
    case 'warning-altitude':
      ui.showWarning(
        "L'altimétrie n'est disponible qu'après le nettoyage de la trace.",
      )
      break
    case 'altimetrie-climbs':
      router.push({
        name: 'altimetrie',
        query: { traceId: props.trace.id, tab: 'climbs' },
      })
      break
    case 'altimetrie-climbs-alt':
      router.push({
        name: 'altimetrie',
        query: {
          traceId: props.trace.id,
          tab: 'climbs',
          variant: 'alternative',
        },
      })
      break
    case 'altimetrie-tunnels':
      router.push({
        name: 'altimetrie',
        query: { traceId: props.trace.id, tab: 'tunnels' },
      })
      break
    case 'altimetrie-tunnels-alt':
      router.push({
        name: 'altimetrie',
        query: {
          traceId: props.trace.id,
          tab: 'tunnels',
          variant: 'alternative',
        },
      })
      break
    case 'relaunch-tunnels':
      tunnelsStore.request(props.trace.id)
      break
    case 'settings':
      appStore.isSettingsDrawerOpen = true
      break
    default:
      break
  }
}

// --- Icône Communes (seconde rangée) ---------------------------------

/**
 * État de la détection des communes, du point de vue de cette carte :
 * - `grey`   : circuit non nettoyé — la détection ne porte que sur une trace propre ;
 * - `blue`   : **ce circuit** est effectivement en cours d'analyse, quelle que
 *              soit l'origine de la demande (import, fin d'audit, tâche de fond,
 *              recalcul depuis la fenêtre de consultation) ;
 * - `orange` : détection en attente — circuit dans la file, ou tâche de fond
 *              occupée sur un autre circuit ;
 * - `yellow` : détection **partielle** — une description existe, mais une part
 *              significative de la trace n'est dans aucune commune ; le clic
 *              ouvre la fenêtre pour consulter et relancer ;
 * - `green`  : détection complète — le clic ouvre la consultation ;
 * - `red`    : circuit propre sans aucune détection, **seul état où le clic
 *              lance** la détection.
 */
type CommunesState = 'grey' | 'blue' | 'yellow' | 'orange' | 'green' | 'red'

/**
 * État de la détection des communes traversées (module Communes) pour cette
 * trace.
 *
 * L'ordre d'évaluation compte : le circuit **en cours** passe au bleu, celui qui
 * attend son tour à l'orange, puis le **statut du registre** tranche — partiel
 * (jaune) ou complet (vert). Un circuit déjà détecté reste vert pendant que la
 * tâche de fond traite d'autres circuits : seuls les deux états chauds du
 * circuit lui-même le font sortir de son statut.
 */
const communesState = computed<CommunesState>(() => {
  if (needsAudit.value) return 'grey'        // trace non nettoyée : hors sujet
  if (
    communesStore.currentTraceId === props.trace.id &&
    communesStore.currentVariant === 'main'
  ) {
    return 'blue'
  }
  if (communesStore.isPending(props.trace.id)) return 'orange'
  if (props.trace.communes_status === 'partial') return 'yellow'
  if (props.trace.communes_status === 'complete') return 'green'
  if (communesStore.isRunning) return 'orange'
  return 'red'
})

/**
 * Couleur de l'icône : bleu pendant l'analyse de ce circuit, jaune quand la
 * détection est partielle, vert quand elle est complète, rouge quand elle reste
 * à lancer.
 *
 * Le jaune est volontairement assombri (`yellow-darken-2`) : le jaune de base
 * est illisible sur une carte claire.
 */
const communesColor = computed(() => {
  const colors: Record<CommunesState, string> = {
    grey: 'grey',
    blue: 'blue',
    yellow: 'yellow-darken-2',
    orange: 'orange',
    green: 'green',
    red: 'red',
  }
  return colors[communesState.value]
})

/**
 * Le bouton est **forcé visible** quand une action reste à mener : détection à
 * lancer (rouge) ou détection partielle à revoir (jaune).
 */
const isCommunesForced = computed(
  () => communesState.value === 'red' || communesState.value === 'yellow',
)

/** Tooltip de l'icône Communes : l'état réel, ou l'action quand il y en a une. */
const communesTitle = computed(() => {
  const titles: Record<CommunesState, string> = {
    grey: "Les communes traversées ne sont disponibles qu'après le nettoyage de la trace.",
    blue: 'Communes — détection en cours pour ce circuit…',
    yellow: 'Communes détectées partiellement — voir et relancer',
    orange: 'Communes — détection en attente…',
    green: 'Voir les communes traversées',
    red: 'Détecter les communes traversées',
  }
  return titles[communesState.value]
})

/**
 * Action de l'icône Communes : **rouge** lance la détection de ce circuit,
 * **jaune** (détection partielle) et **verte** ouvrent la fenêtre de
 * consultation — la jaune pour y relancer le calcul. Bleu et orange n'ont
 * aucune action, et n'ouvrent pas non plus de fenêtre.
 *
 * L'icône n'étant jamais `disabled` — un bouton désactivé masquerait son
 * infobulle et éteindrait la couleur de l'état —, c'est ce garde qui rend ces
 * états inertes. Le gris (trace non nettoyée) explique la condition d'accès
 * par un message, au lieu de rester silencieux.
 */
function onCommunesClick() {
  if (communesState.value === 'grey') {
    ui.showWarning(
      "Les communes traversées ne sont disponibles qu'après le nettoyage de la trace.",
    )
    return
  }
  if (communesState.value === 'red') {
    // La trace passe en tête de la file du store : une analyse déjà en cours se
    // termine d'abord, puis la détection enchaîne.
    communesStore.request(props.trace.id)
    return
  }
  if (communesState.value === 'yellow' || communesState.value === 'green') {
    appStore.openCommunes(props.trace.id)
  }
}

/**
 * Ouvre/ferme la section info et pilote le focus carte correspondant.
 * Une seule carte peut avoir le focus à la fois : la prise d'un nouveau focus
 * ferme automatiquement les autres sections ouvertes (via le watcher ci-dessous).
 */
function onInfoClick() {
  if (infoExpanded.value) {
    infoExpanded.value = false
    if (tracesStore.focusedTraceId === props.trace.id) tracesStore.focusedTraceId = null
  } else {
    infoExpanded.value = true
    tracesStore.focusedTraceId = props.trace.id
    // Lecture disque à la première ouverture seulement : le résultat reste
    // en cache tant que la carte est montée.
    void loadInfo(props.trace.id)
  }
}

/** Ferme la section info et libère le focus quand le curseur quitte la carte. */
function onInfoLeave() {
  isHovering.value = false
  if (!infoExpanded.value) return
  infoExpanded.value = false
  if (tracesStore.focusedTraceId === props.trace.id) tracesStore.focusedTraceId = null
}

// Synchronisation : si une autre carte prend le focus, refermer celle-ci.
watch(() => tracesStore.focusedTraceId, (newId) => {
  if (newId !== props.trace.id && infoExpanded.value) {
    infoExpanded.value = false
  }
})

// --- État persisté (lié aux props via le backend) ---

const isSelected = computed(() => props.trace.favorite)
const isDisplayed = computed(() => props.trace.is_displayed)

// --- Formatted stats ---

const formattedDistance = computed(() => formatDistance(props.trace.stats.distance_m))
/**
 * « D+ lissé » de l'analyse altimétrique, ou `null` tant qu'elle n'existe pas.
 *
 * Les stats brutes d'import ne sont jamais affichées : elles additionnent le
 * bruit altimétrique du GPX et doublent souvent le chiffre d'un outil de
 * routage. Sans analyse, la carte n'annonce aucun dénivelé.
 */
const dplus = computed(() => props.trace.altimetrie_dplus_m ?? null)
const formattedElevation = computed(() =>
  dplus.value === null ? '' : formatElevation(dplus.value),
)

/** Date d'import formatée en français (JJ/MM/AAAA à HH:MM). */
const formattedImportDate = computed(() => {
  try {
    const date = new Date(props.trace.import_date)
    return date.toLocaleDateString('fr-FR', {
      day: '2-digit',
      month: '2-digit',
      year: 'numeric',
      hour: '2-digit',
      minute: '2-digit',
    })
  } catch {
    return props.trace.import_date
  }
})

/**
 * Classe CSS de la bande couleur, neutre par défaut.
 * Conservée pour un usage futur (mise à jour des données de visualisation).
 */
const computedBackgroundColor = computed(() =>
  props.backgroundColor ? props.backgroundColor : 'bg-grey'
)

// --- Actions ---

/** Émet l'événement de suppression vers le composant parent. */
function emitDelete() {
  emit('delete', props.trace.id)
}

/** Émet un événement de bascule du favori vers le composant parent. */
function emitToggleFavorite() {
  emit('toggle-favorite', props.trace.id)
}

/** Émet un événement de bascule de l'affichage vers le composant parent. */
function emitToggleDisplay() {
  emit('toggle-display', props.trace.id)
}

/** Ouvre l'URL source dans le navigateur par défaut. */
async function ouvrirSource() {
  if (props.trace.source_url) {
    try {
      const { openUrl } = await import('@tauri-apps/plugin-opener')
      await openUrl(props.trace.source_url)
    } catch (e) {
      console.error("Erreur lors de l'ouverture de l'URL source :", e)
    }
  }
}

/**
 * Copie l'identifiant de la trace dans le presse-papiers du système.
 *
 * L'API Clipboard du webview est tentée d'abord ; le repli `execCommand`
 * couvre les webviews où elle n'est pas exposée. L'action n'est proposée
 * qu'en mode debug, où l'identifiant est affiché.
 */
async function copierIdentifiant(): Promise<void> {
  const value = props.trace.id

  try {
    if (navigator.clipboard?.writeText) {
      await navigator.clipboard.writeText(value)
      ui.showSuccess('Identifiant copié.')
      return
    }
  } catch {
    // Repli ci-dessous : certains webviews refusent l'API Clipboard.
  }

  try {
    copierViaExecCommand(value)
    ui.showSuccess('Identifiant copié.')
  } catch {
    ui.showError("Copie de l'identifiant impossible.")
  }
}

/** Repli de copie pour les webviews sans API Clipboard. */
function copierViaExecCommand(value: string): void {
  const textarea = document.createElement('textarea')
  textarea.value = value
  textarea.style.position = 'fixed'
  textarea.style.opacity = '0'
  document.body.appendChild(textarea)
  textarea.focus()
  textarea.select()
  const copied = document.execCommand('copy')
  document.body.removeChild(textarea)
  if (!copied) throw new Error('Copie refusée par le webview.')
}

/**
 * Ouvre l'édition caméra à partir du bouton Éditer.
 *
 * La source ne se choisit plus ici : la **principale d'abord**, tant que son
 * édition caméra n'est pas complète (tous les segments verrouillés pour le
 * viewport paramétré) — ses barrières d'audit et de passages multiples
 * s'appliquent comme avant. Une fois la principale complète, le clic poursuit
 * sur l'**alternative** publiée si son édition reste à faire ; si les deux
 * sont complètes, la principale est ouverte. La bascule entre les deux sources
 * se fait ensuite depuis la toolbar de l'édition caméra.
 */
async function editerCircuit() {
  if (needsAudit.value) {
    router.push({ name: 'audit', query: { traceId: props.trace.id } })
    return
  }

  if (lockRatio.value < 1) {
    openMainEdition()
    return
  }

  if (hasAlternative.value) {
    if (alternativeLockRatio.value === null) await loadAlternativeLockRatio()
    if ((alternativeLockRatio.value ?? 1) < 1) {
      openAlternativeEdition()
      return
    }
  }

  openMainEdition()
}

/**
 * Ouvre l'édition caméra de la **trace principale** : la barrière des passages
 * multiples redirige vers `/multiride?traceId=…` tant que des segments restent
 * sans verdict (l'audit a déjà été levé par l'appelant).
 */
function openMainEdition() {
  if (mainMultiridePending.value) {
    router.push({ name: 'multiride', query: { traceId: props.trace.id } })
    return
  }
  editionStore.selectTrace(props.trace.id)
  router.push({ name: 'editionCamera' })
}

/**
 * Ouvre l'édition caméra de la **trace alternative** publiée.
 *
 * La barrière Multiride de l'alternative s'applique : un statut `pending`
 * redirige vers la vue des passages multiples, source alternative. Aucune
 * barrière d'audit ni d'altimétrie (l'alternative dérive d'une trace propre).
 */
function openAlternativeEdition() {
  const alternative = props.trace.alternative
  if (!alternative?.published_at) return
  if (
    alternative.multiride_status === 'pending' &&
    alternative.multiride_complete !== true
  ) {
    router.push({
      name: 'multiride',
      query: { traceId: props.trace.id, variant: 'alternative' },
    })
    return
  }
  editionStore.selectTrace(props.trace.id, 'alternative')
  router.push({ name: 'editionCamera' })
}

/**
 * Ouvre la vue d'audit de la trace.
 *
 * Cible de l'icône mdi-map-marker-path de la seconde rangée, rendue pour toute
 * trace « clean » (une trace à auditer voit l'icône sur la première rangée, via
 * le bouton Éditer) : consultation des anomalies quand un audit est archivé,
 * modification de la source sinon.
 */
function voirAnomaliesSource() {
  router.push({ name: 'audit', query: { traceId: props.trace.id } })
}

/**
 * Ouvre la vue des passages multiples (validation ou consultation).
 *
 * Cible unique de l'icône mdi-repeat de la seconde rangée : que la trace soit
 * en attente de validation (barrière à lever) ou déjà validée (consultation),
 * la vue est la même. Un ajustement y est **toujours** possible, y compris sur
 * des passages déjà validés : il réécrit le fichier de description sans faire
 * rebasculer le statut, un ajustement n'ayant pas d'incidence sur l'édition
 * caméra.
 *
 * Une détection sans passage (`none`) n'a rien à ouvrir : le clic se contente
 * du message bleu, l'icône restant blanche.
 */
function voirMultiride() {
  if (multiridePhase.value === 'none') {
    ui.showInfo('Aucun passage multiple détecté sur cette trace.')
    return
  }
  // Phase alternative — ou seule l'alternative porte des segments : la vue
  // s'ouvre directement sur cette source, comme l'icône combinée pour les
  // tunnels et les montées.
  const altStatus = props.trace.alternative?.multiride_status
  const altOnly =
    props.trace.multiride_status === 'none' &&
    altStatus != null &&
    altStatus !== 'none'
  if (multiridePhase.value === 'alt-pending' || altOnly) {
    router.push({
      name: 'multiride',
      query: { traceId: props.trace.id, variant: 'alternative' },
    })
    return
  }
  router.push({ name: 'multiride', query: { traceId: props.trace.id } })
}

/** Lance la visualisation 3D du circuit. */
function gererMeteo(): void {
  void router.push({ name: 'weather', query: { traceId: props.trace.id } })
}

async function visualiserCircuit() {
  // Recharger les informations des écrans pour détecter en temps réel un branchement
  await appStore.loadDisplays()

  if (appStore.displays.length >= 2) {
    try {
      await invoke('open_second_window')
      appStore.isScreenBisOpen = true
    } catch (e) {
      console.error("Erreur lors de l'ouverture de la seconde fenêtre :", e)
    }
  } else {
    // Configuration mono-écran : afficher ScreenBis.vue dans la fenêtre actuelle
    appStore.isScreenBisOpen = true
    router.push({ name: 'screenBis' })
  }
}
</script>

<style scoped>
.left-strip {
  position: absolute;
  left: 0;
  top: 0;
  width: 10px;
  height: 100%;
  border-radius: 8px 0 0 8px;
}

/*
 * Survol du circuit : on teinte la surface avec une part de `on-surface`.
 * Cette variable est foncée en thème clair et claire en thème sombre, le
 * mélange assombrit donc la carte en mode clair et l'éclaircit en mode sombre,
 * sans aucune détection de thème.
 */
.circuit-card {
  transition: background-color 0.15s ease;
}

.circuit-hover {
  background-color: color-mix(in srgb, rgb(var(--v-theme-surface)) 88%, rgb(var(--v-theme-on-surface)));
}

/*
 * Boutons d'action : toujours présents dans le layout (ils gardent leur
 * emplacement), mais masqués visuellement par opacité tant que le curseur
 * n'est pas sur la carte. L'icône reste intangible quand elle est masquée.
 *
 * Aucune `opacity: 1` n'est déclarée ici : ce serait écraser l'opacité
 * réduite que Vuetify applique aux boutons désactivés (0.26 par défaut),
 * rendant indistinguables un bouton actif et un bouton disabled.
 */
.action-btn {
  transition: opacity 0.15s ease;
}

.action-btn--hidden {
  opacity: 0;
  pointer-events: none;
}

/* Synthèse du volet Info : une ligne par thème, la date en retrait. */
.circuit-info__row {
  display: flex;
  align-items: baseline;
  justify-content: space-between;
  gap: 12px;
  font-size: 0.8rem;
  line-height: 1.45;
}

.circuit-info__row + .circuit-info__row {
  margin-top: 4px;
}

.circuit-info__left {
  display: flex;
  flex-wrap: wrap;
  align-items: baseline;
  gap: 0 4px;
  min-width: 0;
}

.circuit-info__right {
  flex: 0 0 auto;
  font-size: 0.68rem;
  color: rgba(var(--v-theme-on-surface), 0.55);
  white-space: nowrap;
}

.circuit-info__label {
  font-size: 0.72rem;
  font-weight: 500;
  color: rgba(var(--v-theme-on-surface), 0.62);
  white-space: nowrap;
}

/* Ligne « Montées » en attente de validation : toute la ligne en jaune. */
.circuit-info__row--pending,
.circuit-info__row--pending .circuit-info__right {
  color: #FBC02D;
}

.circuit-info__profile {
  margin-top: 10px;
}

.circuit-info__id {
  display: flex;
  align-items: center;
  gap: 4px;
  margin-top: 10px;
  font-family: monospace;
  font-size: 0.68rem;
  color: rgba(var(--v-theme-on-surface), 0.55);
  word-break: break-all;
}
</style>
