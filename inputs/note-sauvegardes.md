# Sauvegardes de Solite : quand écrire, et comment

1er déc. 2026. Étude en lecture seule (rien modifié, rien flashé). **M** = mesuré sur la box,
**C** = lu dans le code, **E** = estimé ou déduit.

## Résumé

1. Une sauvegarde coûte environ 10 réécritures de secteur de 4 Ko, dont 9 de « métadonnées » (le
   répertoire et la table d'allocation de la FAT), quelle que soit la taille du fichier (E, cohérent
   avec les temps M).
2. L'usure n'est pas le problème : environ 3 000 effacements par jour aujourd'hui, soit 5,5 % de
   l'endurance en 10 ans en moyenne et 29 % au pire secteur (E).
3. Le temps n'est plus le problème depuis la spec 083 (radio lue pendant la sauvegarde, M).
4. Le vrai risque est la coupure de courant : chaque sauvegarde efface puis réécrit **sur place** le
   secteur qui contient le répertoire de **tous** les fichiers. Une coupure entre les deux peut faire
   disparaître toute la maison, pas seulement le fichier en cours (C, non reproduit). Aujourd'hui la
   box s'y expose 288 fois par jour.
5. Stratégie : garder les tolérances actuelles pour ce qui compte (définitions 2 s, états 10 min),
   relâcher à 60 min ce qui revient tout seul (mesures, `lastSeen`) et l'état des recettes.
6. Technique : garder FAT, mais écrire relevés et état des recettes dans un fichier **préalloué**, en
   deux emplacements alternés (A/B) avec numéro de séquence et somme de contrôle, sans renommage :
   0 écriture de métadonnées, environ 200 ms au lieu de 950 (E).
7. Les définitions gardent leurs fichiers JSON et leur sauvegarde actuelle (rares, lisibles par une
   ancienne version, D54).
8. NVS, partition brute et réglages FAT : écartés. LittleFS : la bonne réponse de fond, mais une
   migration risquée ; à garder en option.
9. Résultat visé : de ~3 000 à 100-350 effacements par jour, et une fenêtre de risque qui n'existe
   plus que lorsqu'une personne modifie la maison.
10. Plan en 5 petits pas, chacun vérifiable avec les lignes `flash:` et `load:` existantes.

## 1. Ce que coûte une sauvegarde aujourd'hui

**Les faits.** La partition `storage` fait 0x7E0000 = 8 257 536 octets, soit 2016 secteurs de 4 Ko
(`firmware/partitions.csv:9`). Un *secteur* est la plus petite zone que la flash sait effacer ; on
ne peut réécrire un octet qu'après avoir effacé ses 4 Ko. FAT et la répartition d'usure travaillent
toutes deux en secteurs de 4096 (`CONFIG_FATFS_SECTOR_4096`, `CONFIG_WL_SECTOR_SIZE=4096`, sdkconfig
généré de l'image radio). Chaque écriture d'un secteur par FAT est un effacement puis une
réécriture au même endroit (ESP-IDF v5.5.5, `components/fatfs/diskio/diskio_wl.c:50-55`).

**Le décompte (C + E).** La séquence de `put` puis `finish_save` (`firmware/src/storage.rs:152-211`),
suivie dans le code de FatFS, donne pour un fichier de moins de 4 Ko :

| Étape | Secteurs réécrits | Temps M (devices.json, 2 appareils) |
| --- | --- | --- |
| créer `.tmp`, écrire | 1 (répertoire) | write 93 ms |
| `sync_all` | 4 (données, table FAT en 2 copies, répertoire) | sync 368 ms |
| renommer `.tmp` → `.new`, supprimer l'ancien, renommer `.new` → nom | 5 (répertoire 3, table FAT 2) | names 490 ms |

Soit 10 réécritures pour 951 ms : environ **95 ms par secteur** (E). Le même calcul redonne le
fichier de 98 Ko : 24 secteurs de données + 10 = 34 secteurs, 3,2 à 3,7 s, pour 3 770 ms mesurés.
Le modèle tient donc : *coût = 10 secteurs fixes + 1 secteur par 4 Ko*. Sur ces 10, le secteur du
répertoire est réécrit 5 fois et la table d'allocation 2 fois (en 2 copies, `ff.c:1068-1071`).

**Pourquoi c'est dangereux (C, non reproduit).** Le volume est une FAT12 (moins de 4085 blocs) :
toute la table d'allocation tient dans **un** secteur, et les entrées des ~15 fichiers de la racine
dans **un** secteur du répertoire (E). Le schéma `.tmp` / `.new` protège bien le *fichier* écrit,
mais pas le *secteur* : entre l'effacement et la fin de la réécriture du secteur répertoire, une
coupure laisse un secteur vide, donc plus aucun fichier (`devices.json`, `zones.json`,
`zigbee.json`...). Pour la table d'allocation, tous les fichiers de plus de 4 Ko sont tronqués. Et
si le montage échoue, la box **formate** (`storage.rs:98-107`, `main.rs:70-72`).

Ordre de grandeur (E) : 9 réécritures de métadonnées × 50 à 95 ms = 0,45 à 0,85 s par sauvegarde,
× 288 par jour = 2 à 4 minutes par jour, soit 0,15 à 0,28 % du temps. Une coupure à un instant
quelconque a donc environ **1 chance sur 350 à 670** de tomber dedans. C'est faible par coupure,
mais c'est une perte totale, et rien dans le dépôt ne la mentionne (D25 a choisi FAT « parce
qu'elle est dans ESP-IDF »).

**Ce qui n'est plus un problème.** Depuis la spec 083, `away from the radio` vaut 14,8 ms au plus
pendant les sauvegardes (M, `specs/083-saver-thread/spec.md:155`) : chaque arrêt des caches est
court, et le tampon série de 4 Ko (0,35 s à 115 200 bauds) ne risque rien. Non mesuré avec 50
appareils.

**Combien de fois par jour.** Tout message reçu marque les relevés « à écrire »
(`crates/core/src/devices/registry.rs:634-637`), donc `device-values.json` part toutes les 10 min,
qu'une valeur ait changé ou non : 144 par jour. Toute ligne de journal d'une recette marque
`recipe-state.json` (`crates/core/src/recipes/mod.rs:892-896`) : jusqu'à 144 par jour. Total : jusqu'à
288 sauvegardes par jour (`saver.rs:31`, `persist.rs:20`).

## 2. Usure : les chiffres

La *répartition d'usure* (wear levelling, WL) est la couche d'ESP-IDF qui déplace les données pour
que tous les secteurs s'usent à peu près pareil. Une flash NOR tient environ 100 000 effacements par
secteur.

| | Aujourd'hui | Cible (annexe seule) | Cible (maison habitée) |
| --- | --- | --- | --- |
| Sauvegardes par jour | 288 | ~48 | ~170 |
| Effacements par jour (E) | ~3 060 (288 × 10, + 1/16 pour WL) | ~100-150 | ~350 |
| En 10 ans | 11,2 millions | 0,4-0,5 million | 1,3 million |
| Moyenne par secteur en 10 ans | 5 500 cycles (5,5 %) | ~250 (0,25 %) | ~650 (0,65 %) |
| Réécritures de métadonnées par jour | ~2 600 | ~0 | ~0 |

**Le pire secteur (C + E).** La WL d'ESP-IDF n'est pas un allocateur malin : c'est une rotation.
Tous les 16 effacements elle décale un secteur (`wear_levelling.cpp:24`, `WL_Flash.cpp:425-510`), et
il faut 16 × 2016 = 32 256 effacements pour que tout le contenu glisse d'un cran
(`WL_Flash.cpp:514-524`). Un secteur logique « chaud » (répertoire, table) reste donc environ 11
jours sur le même secteur physique aujourd'hui. Conséquence : en 10 ans, environ 330 secteurs
physiques auront reçu chacun ~29 000 effacements (29 % de l'endurance), les autres presque rien. La
borne est structurelle : aucun secteur ne peut dépasser ~32 000 cycles avant un tour complet (environ
60 ans au rythme actuel). La moyenne de 5,5 % sous-estime donc le pire d'un facteur 5, mais on reste sous le
tiers de l'endurance. **L'usure ne doit pas guider le choix** ; la note du 30 nov. avait raison.

## 3. Stratégie : quoi garder, quand écrire

| Nature | Perte tolérable sur coupure | Quand écrire | Par jour |
| --- | --- | --- | --- |
| Définitions (appareils, zones, équipements, recettes, modes, réglages, comptes, lien Sowel) | 2 s (D40, inchangé) | au changement, regroupé sur 2 s ; à l'arrêt | 0 quand la box est seule |
| Relevés « états » : valeur non numérique (contact, présence, fuite, fumée, marche/arrêt) et statut | 10 min (inchangé) | 10 min après un changement d'état ; à l'arrêt | 0 à 144 |
| Relevés « mesures » : nombres (température, humidité, lux, batterie, position) et `lastSeen` | 60 min | toutes les 60 min si rien d'autre ne les a emportés ; à l'arrêt | 24 |
| État et journal des recettes | 60 min | toutes les 60 min si changé ; à l'arrêt et au dernier barreau | ≤ 24 |
| Historique 24 h | tout | jamais (RAM, spec 067, inchangé) | 0 |

**Faut-il garder les relevés ? Oui**, pour trois raisons.

- Sowel écrit chaque valeur en base à chaque mise à jour (`../sowel`,
  `src/devices/device-manager.ts:152`) : après un redémarrage, une valeur est la dernière connue.
- Tous les appareils ne reparlent pas d'eux-mêmes. Un capteur renvoie ses mesures au moins toutes
  les heures, un volet toutes les 300 s, un thermostat toutes les 600 s
  (`docs/living-spec/README.md:346, 385-389`) ; mais un capteur d'alarme (contact, fuite, fumée,
  mouvement en zone IAS) ne parle qu'au changement, et un capteur sur pile ne répond pas à une
  lecture. Sans fichier, une porte ouverte ou une fuite seraient inconnues jusqu'au prochain
  changement, peut-être des jours.
- Les recettes lisent l'agrégat de leur zone au démarrage (`recipes/scripts/motion-light.js:432-434`
  lit `motion`, `luminosity` et l'état des lampes pour décider).

**Pourquoi deux rythmes.** Une mesure perdue revient dans l'heure ; l'écrire toutes les 10 min ne
protège rien. Un état ne revient pas : il garde 10 min. Règle simple : deux drapeaux au lieu d'un
(`registry.rs:216-248, 636, 959`), « état changé » dû à 10 min, « mesure ou lastSeen » dû à 60 min ;
une écriture emporte tout.

**L'état des recettes.** Aucune recette du catalogue ne relit son état au démarrage :
`presence-heater.js:326-327` le remet à zéro, seule `state-watch.js:46` le compare pour éviter une
réécriture. D93 le dit : les minuteries ne sont pas réarmées. Ce fichier sert donc à l'affichage et
au diagnostic (le journal). 60 min suffisent ; un arrêt propre, une mise à jour et le dernier barreau
l'écrivent déjà. D93 a été décidé en autonomie pendant que tu dormais : c'est à toi de trancher.

**Ce qu'un redémarrage restaure.** Les définitions ; les relevés avec leurs dates (l'interface dit
« dernière valeur connue, à telle heure ») ; les statuts recalculés depuis `lastSeen` (un appareil
secteur muet est interrogé, `living-spec:356-359`) ; le journal des recettes. Pas les minuteries :
chaque recette se resynchronise sur les relevés restaurés.

**Fenêtres de faible activité.** Inutile : une sauvegarde de 200 ms sur son propre thread ne gêne
plus la radio. Le portail d'horloge, `saves hold` / `flush` et le budget D39 restent tels quels.

**Question ouverte.** Une présence `true` restaurée dont le « faux » est arrivé pendant la coupure
reste vraie jusqu'au prochain mouvement. C'est déjà vrai aujourd'hui ; une ligne pour la boîte de
réception de la roadmap, pas pour ce chantier.

## 4. Technique : les options

| Option | Coupure de courant | Usure | Temps par sauvegarde | RAM | Migration | Retour arrière (D54) | Risque |
| --- | --- | --- | --- | --- | --- | --- | --- |
| **Aujourd'hui** : FAT + WL, `.tmp` / `.new` / renommages | fichier sûr, répertoire et table exposés 9 fois | 10 secteurs | 950 ms + ~100 ms par 4 Ko (M) | 0 | — | oui | connu |
| **Réglages FAT** (1 seule table, secteurs de 512, fsync immédiat) | pas mieux | −2 secteurs au mieux | −20 % au mieux | 0 | reformatage | non | élevé |
| **Moins de renommages** (écrire `.new` directement, valider au démarrage) | même exposition, 8 fois | 9 secteurs | ~850 ms (E) | 0 | aucune | oui | faible, gain faible |
| **A/B dans un fichier préalloué** (recommandé pour relevés et état des recettes) | sûr : l'autre emplacement reste intact, aucune métadonnée touchée | 2 secteurs pour 7 Ko | ~200 ms (E) | ~9 Ko de PSRAM (E) | lecture de l'ancien JSON au premier démarrage | oui : fichier inconnu, ignoré | moyen : à sonder sur la box |
| **Journal en ajout seul** dans la FAT | sûr si bien fait | pas mieux qu'A/B | idem | tampon | idem + compactage | oui | plus de code, pas de gain |
| **NVS** | sûr | concentrée sur 6 secteurs | rapide | quelques Ko internes | — | oui | inadapté à 7 Ko |
| **Partition brute** + format maison | sûr si bien fait | la meilleure | la meilleure | faible | nouvelle table = flash USB | non sans précaution | élevé |
| **LittleFS** | sûr par construction, tout fichier | bonne, dynamique | ~2-4 secteurs (E) | quelques Ko | reformatage des 7,9 Mo | **non** : l'ancienne version formaterait | élevé |

Détail de chaque ligne :

- **Réglages FAT.** `use_one_fat` (`storage.rs:74`) ne s'applique qu'au formatage. Passer aux
  secteurs de 512 change la géométrie : la partition existante ne monterait plus, donc serait
  formatée. `CONFIG_FATFS_IMMEDIATE_FSYNC` (désactivé, à laisser ainsi) ajouterait une
  synchronisation, donc une réécriture du répertoire, à chaque morceau écrit. Rien à gagner.
- **A/B dans un fichier préalloué.** Un fichier créé une fois à taille fixe, gardé ouvert. On y écrit
  par secteurs entiers, à position fixe, sans `sync` ni fermeture. FatFS écrit alors les secteurs
  directement et ne touche ni le répertoire ni la table : il ne met à jour l'entrée du répertoire
  qu'au `sync` ou à la fermeture (`ff.c`, `f_write` « Write maximum contiguous sectors directly »,
  `f_sync` sous `FA_MODIFIED`). Deux emplacements, A et B, écrits à tour de rôle. Chacun commence par
  un en-tête : marque, numéro de séquence, longueur, *CRC* (somme de contrôle qui détecte un contenu
  coupé). Le premier secteur est gardé en RAM et écrit en dernier : c'est lui qui valide. Au
  démarrage, on prend l'emplacement valide au plus grand numéro. Le contenu reste le JSON actuel,
  octet pour octet : mêmes curseurs, même lecture. La WL continue de répartir l'usure.
- **NVS** (le petit magasin clé-valeur d'ESP-IDF, sûr aux coupures, sur sa propre partition) : la
  partition fait 24 Ko, 6 pages (`partitions.csv:4`), et n'est pas utilisée aujourd'hui
  (`firmware/src/wifi.rs:135`). 7 Ko toutes les 10 min y feraient ~250 effacements de page par jour
  sur 5 pages, soit 100 000 cycles en 5 à 6 ans (E). Bon pour un compteur de 100 octets, pas pour ça.
- **Partition brute.** Il n'y a pas de partition libre, et une mise à jour par le réseau ne change
  pas la table des partitions (D25) : il faudrait reflasher chaque box en USB.
- **LittleFS** (système de fichiers conçu pour la flash : il n'écrase jamais sur place, donc une
  coupure laisse toujours l'ancien ou le nouveau). Disponible : `esp-idf-svc` 0.53.0 a
  `fs::littlefs` (`src/fs.rs:3-4`), à condition d'ajouter le composant externe `joltwallet/littlefs`
  1.14 (`src/fs/littlefs.rs:6`) ; il n'est pas dans ESP-IDF v5.5.5 (seuls `fatfs`, `spiffs`,
  `nvs_flash`). Coûts : une dépendance C téléchargée à la compilation (CI, audit), et surtout la
  migration. On ne convertit pas une FAT sur place ; il faut tout relire, reformater, réécrire, et
  une coupure au milieu perd tout. Une version précédente qui redémarre dessus ne monte pas la
  partition et la formate. Il faudrait deux versions de transition.

## 5. Recommandation

**Cible.** Trois familles, trois traitements.

1. *Définitions* : inchangé (JSON, un fichier par nature, sauvegarde actuelle, 2 s). Zéro écriture
   quand la box est seule ; le risque du répertoire n'existe plus que pendant qu'une personne
   modifie la maison (quelques secondes par mois au lieu de 2 à 4 minutes par jour).
2. *Relevés et état des recettes* : un fichier conteneur préalloué (par exemple `state.bin`, ~350 Ko :
   2 × 48 Ko pour les relevés, 2 × 128 Ko pour les recettes, d'après les plafonds de
   `crates/core/src/engine/storage.rs:22-24` et `crates/core/src/recipes/kept.rs:19-22`), emplacements A/B. `device-values.json` et
   `recipe-state.json` ne sont plus écrits ; ils sont lus une dernière fois s'il n'y a pas
   d'emplacement valide.
3. *Cadences* : celles du tableau de la section 3.

Côté code : la logique (en-tête, choix de l'emplacement, CRC, lecture de secours de l'ancien JSON)
dans `crates/core`, testée sur le Mac ; le trait `Storage` gagne deux méthodes avec une
implémentation par défaut qui retombe sur un fichier ordinaire (Mac, QEMU) ; `FatStorage` fait les
écritures alignées. `max_files: 4` (`storage.rs:70`) monte d'un cran pour le fichier gardé ouvert.
La restauration d'une sauvegarde, qui supprime aujourd'hui `device-values.json` (D110), devra
invalider les emplacements.

**Plan, dans l'ordre.**

| Pas | Contenu | Ce qu'on mesure sur la box |
| --- | --- | --- |
| 1. Cadences | Deux drapeaux pour les relevés (état 10 min, mesure 60 min) ; état des recettes à 60 min. Core seul, aucun format changé. | Lignes `flash:` par heure, box au repos : de 12 à 2. `load: save` inchangé (~1 000 ms). |
| 2. Garde-fou | Ne plus formater une partition non vierge qui ne monte pas : mode sans échec, données laissées en place. | `storage: formatted` n'apparaît que sur une partition vierge. |
| 3. Sonde | Image de mesure : fichier préalloué gardé ouvert, 8 Ko écrits alignés sans `sync` ; redémarrage ; relecture. Demande ton oui pour le flash. | Temps de l'écriture (attendu ≤ 300 ms) ; contenu intact après `panic` et après une prise débranchée. Sinon on s'arrête là. |
| 4. A/B pour les relevés | Conteneur, en-tête, choix au démarrage, reprise de l'ancien JSON. | `flash: … (device-values…, ~200 ms: write ~200, sync 0, names 0)` ; `load: save` ≤ 300 ms en régime établi ; une ancienne version démarre sur ces données. |
| 5. A/B pour l'état des recettes | Même mécanisme. | Même ligne ; `names` > 0 seulement quand une définition change. |

Le pas 1 seul divise déjà par 6 les écritures et l'exposition aux coupures, sans risque technique.
Les pas 3 à 5 suppriment l'exposition en régime établi. En option avant le pas 3, sous QEMU (image
`flash-saves`) : tuer l'émulateur à des instants aléatoires pendant 200 sauvegardes et compter les
démarrages où un autre fichier a disparu. Cela confirmerait ou non le risque de la section 1, sans
user la box (D39).

**LittleFS** reste à décider plus tard, si le risque résiduel sur les définitions te gêne et le jour
où un flash USB de chaque box est acceptable.

## 6. Ce qui reste incertain

- Le décompte « 10 secteurs, 95 ms chacun » est déduit des temps mesurés et du code de FatFS ; il
  n'a pas été instrumenté. Il redonne les deux mesures (951 ms et 3 770 ms), ce qui le rend crédible.
- La perte du répertoire sur coupure est lue dans le code (effacement puis réécriture sur place),
  pas reproduite. La probabilité de 1 sur 350 à 670 dépend de la durée réelle entre effacement et
  fin d'écriture, non mesurée.
- Les ~200 ms de l'écriture A/B supposent que FatFS écrit bien sans toucher au répertoire tant que
  le fichier reste ouvert : c'est ce que dit son code, c'est ce que la sonde du pas 3 vérifie.
- La taille habituelle de `recipe-state.json` n'est pas mesurée (plafond 111 Ko, soit 28 secteurs
  et ~2,7 s ; probablement quelques Ko avec 2 à 4 recettes).
- Le coût réel de LittleFS (temps, RAM, taille de l'image) n'est pas mesuré : les chiffres du
  tableau sont des ordres de grandeur.
- Toutes les mesures box viennent d'une maison de 2 appareils ; la maison de 50 appareils n'a été
  mesurée qu'une fois, le 22 nov., avant le passage de la flash à 80 MHz.
