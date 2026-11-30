# Architecture à tâches et messages, note de cadrage

30 nov. 2026, @Marc CHACHEREAU

## Résumé

Solite est déjà multithread, mais tous ses threads partagent un seul état, la maison
(`Arc<Mutex<Home>>`), protégé par un seul verrou. C'est du multithread **à état partagé**. Ce choix
était le bon pour démarrer : simple à raisonner, sans données dupliquées, rendu sûr par Rust.

Il devient une limite pour la suite :

- une recette lente bloque la radio et l'API, car elle tourne sous le verrou ;
- une sauvegarde en flash bloque la boucle radio, car elle tourne sur le même thread ;
- chaque nouvelle fonction se branche sur l'état central et peut ralentir tout le reste.

**Proposition** : migrer par étapes vers une architecture **à tâches et messages**. Chaque tâche
possède ses données, les tâches se parlent par files bornées, et les priorités sont explicites.

**Effet sur la RAM interne** : à peu près neutre, voire un gain de 10 à 20 Ko, si les files sont
préallouées et les messages courts (estimation, à mesurer dès la première étape).

Les chiffres marqués **M** sont mesurés, ceux marqués **E** sont estimés.

## Ce qui existe aujourd'hui

Les threads de l'image radio, d'après `firmware/src/` :

| Thread | Cœur | Pile | Rôle |
| ------ | ---- | ---- | ---- |
| `engine` | 1 | 32 Ko, RAM interne | La boucle : radio, recalcul, recettes, ordres, sauvegardes |
| Serveur HTTP (ESP-IDF) | 0 | 8 Ko, priorité 5 | Accepte les connexions |
| 4 workers HTTP | 0 | 10 Ko chacun, PSRAM | Les requêtes, `GET` compris |
| `script` | 0 | 32 Ko, PSRAM | Les requêtes d'écriture de l'API, une à la fois, par canal |
| `recipe` | 0 | 20 Ko, RAM interne | Installations de recettes, une à la fois, par canal |
| `live` | 0 | 4 Ko | Le direct, par paquets de 200 ms |
| `console`, `pair-watch`, `marker` | 0 ou libre | 4 à 6 Ko | Console série, fenêtre d'appairage, marqueur de démarrage |
| `ota` | libre | 6 Ko, RAM interne | Écritures en flash d'une mise à jour, période d'essai |
| Temporaires : `backup`, `update`, `update-check`/`update-pull`, `impacts` | 0 | 10 à 20 Ko, RAM interne | Une tâche ponctuelle chacun |

Des briques du modèle à messages existent déjà : les threads `script` et `recipe` reçoivent leur
travail par `sync_channel`, les ordres passent par une file bornée (2 pour l'API, 32 pour les
recettes), et le direct a ses files bornées par client.

## Les limites constatées

1. **Les recettes tournent sous le verrou global.** Dans `engine::run`, `run_recipes` s'exécute
   pendant que le verrou de la maison est pris : jusqu'à 300 ms d'appels de scripts par tour (D74).
   Pendant ce temps, la radio, l'API et le direct attendent. Sur le Mac, le verrou est tenu au plus
   1,9 ms avec 8 instances (**M**). Sur la box, ce temps n'a jamais été mesuré avec plusieurs
   instances ; la doc l'estime 20 à 50 fois plus long (**E**).
2. **Les sauvegardes bloquent la boucle radio.** Le `Saver` tourne sur le thread `engine`. Il lâche
   bien le verrou entre deux morceaux, mais la boucle ne lit pas la radio pendant qu'il écrit. La
   plus longue sauvegarde mesurée sur la box a duré 3,8 s (`devices.json`, 98 Ko, image de mesure,
   22 nov. 2026, **M**). Le tampon de réception série de 4 Ko se remplit en environ 0,35 s à
   115 200 bauds (**E**) ; il n'a jamais débordé avec un seul appareil.
3. **QuickJS est appelé depuis deux threads** : les recettes depuis `engine` sur le cœur 1, et les
   écritures de l'API depuis `script` sur le cœur 0. C'est le verrou qui les empêche de se croiser.
4. **Les priorités ne sont pas utilisées.** Le code ne fixe aucune priorité de thread, sauf celle
   du serveur HTTP (5). Tout tourne à la priorité par défaut, valeur à confirmer dans la
   configuration d'ESP-IDF. Seul le cœur sépare la radio du reste.
5. **Pour faire évoluer le produit**, toute nouvelle fonction (lien avec Sowel, scènes, énergie…)
   lit et écrit l'état central sous le même verrou.

## L'architecture visée

| Tâche | Cœur | Ordre de priorité | Pile | Possède |
| ----- | ---- | ----------------- | ---- | ------- |
| **Radio** | 1 | 1 (la plus haute) | RAM interne, réduite | ASH, EZSP, le coordinateur, l'envoi des ordres |
| **Maison** | 1 | 2 | PSRAM si elle ne touche jamais la flash | Appareils, zones, équipements, modes, réglages, compte |
| **Stockage** | 0 | 3 | RAM interne (la flash l'exige) | Toutes les écritures et lectures de `/data` |
| **API** (workers existants) | 0 | 4 | PSRAM, inchangée | Rien : demande à la tâche maison et attend sa réponse |
| **Recettes** | 1 | 5 (la plus basse) | PSRAM, c'est le thread `script` actuel | QuickJS, seule tâche à l'appeler |

Le Wi-Fi et la pile réseau restent sur le cœur 0 avec leurs priorités d'ESP-IDF. Les recettes ne
vont pas sur le cœur 0, pour ne pas faire décrocher le Wi-Fi : elles restent sur le cœur 1 en
priorité basse, et FreeRTOS les interrompt dès que la radio a du travail.

**Condition de la priorité haute.** La règle des deux cœurs de la roadmap (22 nov. 2026) dit que
le moteur ne monte pas en priorité sans lecture bloquante : le chien de garde surveille aussi la
tâche inactive (`idle`) du cœur 1. La tâche radio ne peut donc prendre la priorité la plus haute
que si elle **attend sur la lecture série** (lecture bloquante ou notification de l'interruption
UART) au lieu de sonder en boucle. Sinon, la tâche inactive du cœur 1 ne tourne plus et la box
redémarre. Même chose pour la tâche maison : elle dort sur sa file quand elle n'a rien à faire.

**Les flux principaux**

- Radio vers maison : les mesures et les événements du réseau.
- Maison vers recettes : les événements que chaque instance écoute.
- Recettes vers maison : des **intentions**, c'est-à-dire des ordres, un nouvel état et des timers.
  Une recette ne modifie jamais la maison directement : elle travaille sur une copie des valeurs de
  ses slots, prise au moment de l'événement.
- Maison vers radio : les ordres, par la file existante.
- Maison vers stockage : des instantanés à écrire, par morceaux.
- API vers maison : une requête et une réponse. Les `GET` passent aussi par là ; s'ils deviennent
  un goulot, on publiera plus tard un instantané en lecture seule.

**Les règles des messages**, pour que les files ne créent pas elles-mêmes d'interblocage :

1. Toutes les files sont **bornées**, avec une politique décidée pour chacune quand elle est pleine :
   jeter, garder seulement la dernière valeur (une mesure), ou attendre (une écriture de l'API).
2. **La radio n'attend jamais** : si sa file de sortie est pleine, elle regroupe ou jette.
3. Jamais deux tâches qui attendent chacune une place dans la file de l'autre. Les dépendances
   suivent l'ordre de priorité, et une réponse remonte toujours par une file dédiée.
4. Des messages **courts et de taille fixe** : une énumération, des identifiants numériques. Les gros
   contenus passent par un tampon en PSRAM désigné par le message.

## Budget de RAM interne

**Aujourd'hui sur la box** (0.3.1, 4 recettes installées, spec 056, **M**) :

- libre au repos : 104 à 112 Ko ;
- point le plus bas au repos et pendant les installations : 88 à 90 Ko ;
- seuil de sécurité : 64 Ko réservés au Wi-Fi et au DMA (`CONFIG_SPIRAM_MALLOC_RESERVE_INTERNAL`).

La marge au-dessus du seuil est donc d'environ 25 Ko. (Correction : l'échange précédent parlait de
10 Ko, d'après un chiffre plus ancien de la spec 041.)

**Ce que la nouvelle architecture changerait** (**E**, à mesurer) :

| Poste | Effet sur la RAM interne |
| ----- | ------------------------ |
| Pile de la tâche radio | **−16 à −20 Ko** : elle n'exécute plus les scripts. 27 Ko de ses 32 Ko étaient inutilisés avant les scripts (**M**). Une pile de 12 à 16 Ko garde de la marge pour l'écriture en flash, si elle reste là pendant la migration |
| Tâche recettes | **0** : c'est le thread `script` existant, déjà en PSRAM |
| Tâche maison | **0** si sa pile est en PSRAM, ce qui suppose qu'elle ne touche jamais la flash |
| Tâche stockage | **+10 Ko** permanents, mais elle remplace le thread temporaire `impacts` (10 Ko) et retire les sauvegardes de la pile radio |
| Files de messages | **+2 à +6 Ko** : 4 ou 5 files de 16 à 32 messages de 32 à 64 octets, préallouées |
| **Total** | **−5 à −15 Ko**, donc plutôt un gain |

**Le piège principal.** Toute allocation de 512 octets ou moins va en RAM interne
(`CONFIG_SPIRAM_MALLOC_ALWAYSINTERNAL`, D86). Des messages alloués un par un fragmenteraient vite
cette RAM. Il faut donc :

- des files créées une fois, avec `std::sync::mpsc::sync_channel(n)`, dont le tampon est alloué à
  la création, et jamais avec `channel()`, qui alloue au fil des messages ;
- aucun `String`, `Vec` ni `Box` créé à chaque message. Le travail envoyé aujourd'hui au thread
  `script` sous forme de fermeture est à vérifier sur ce point ;
- les contenus volumineux dans un tampon PSRAM réutilisé.

## Migration par étapes

Chaque étape a sa mesure. On s'arrête dès que les mesures sont bonnes.

0. **Mesurer d'abord**, sur la box et dans QEMU, à côté de la ligne `heap:` : le temps maximum où
   le verrou est tenu, la durée maximale d'un tour de boucle, la plus longue sauvegarde et le point
   le plus bas de RAM interne. Avec une rafale de mouvements qui réveille les 16 instances.
1. **Sortir les recettes du verrou.** Le thread `script` devient le seul propriétaire de QuickJS,
   passe sur le cœur 1 en priorité basse, et travaille sur des copies et des intentions. On peut
   réduire la pile radio dès cette étape. C'est l'étape la plus rentable.
2. **Sortir les sauvegardes de la boucle radio** vers une tâche stockage. La radio n'est plus jamais
   bloquée par la flash.
3. **Rendre la tâche maison seule propriétaire de l'état.** L'API passe par des messages, et le
   verrou disparaît.
4. **Fixer les priorités explicitement**, et faire surveiller chaque tâche par le chien de garde du
   superviseur, qui ne surveille aujourd'hui que le thread `engine`.

Le cœur est déjà fait de machines à états pures, nourries d'octets, d'heure et de hasard. La
migration touche donc surtout le câblage dans `firmware/` et `crates/host/`, et la boucle de
`engine`, pas la logique métier.

## Risques et précautions

- **Le déterminisme des tests.** Ta force aujourd'hui, ce sont des tests reproductibles sur le Mac.
  Avec des tâches, il faut un mode de test où un ordonnanceur fait avancer les tâches une à une,
  dans un ordre fixé, pour garder des tests reproductibles et le simulateur intact.
- **Des valeurs vieilles de quelques millisecondes.** Une recette voit l'état au moment de
  l'événement. C'est sans conséquence pour de la domotique, mais à écrire dans la living spec.
- **Les files pleines.** Chaque politique (jeter, garder la dernière valeur, attendre) doit être
  testée, et chaque abandon doit être compté et visible, par exemple dans `/system/resources`.
- **La RAM interne.** Mesurer à chaque étape, avec le seuil de 64 Ko comme limite à ne jamais
  franchir.
- **Le trafic PSRAM sur le cœur 1.** La box a redémarré une fois par son chien de garde
  d'interruption (`TG1WDT_SYS_RESET`, roadmap, 27 nov. 2026). La cause probable est un blocage du
  cache de l'ESP32 quand les deux cœurs sollicitent beaucoup la PSRAM. Aujourd'hui, le cœur 1
  travaille surtout en RAM interne. La cible y met la pile de la tâche maison et celle des
  recettes en PSRAM : le cœur 1 sollicitera davantage la PSRAM. À surveiller à chaque étape
  (compteur de redémarrages du superviseur). Si ce redémarrage revient, la pile de la tâche maison
  repasse en RAM interne, au prix d'environ 16 Ko.
- **La complexité.** Plus de tâches, c'est plus d'interfaces à documenter. Une page dans
  `docs/architecture.md` doit décrire les tâches, leurs files et leurs politiques.

## Hors périmètre

- **Découper le verrou en plusieurs verrous** (appareils, zones…) : c'est la porte ouverte aux
  interblocages, contre l'ordre de verrouillage strict qui fonctionne aujourd'hui.
- **Mettre les recettes sur le cœur 0** : risque de faire décrocher le Wi-Fi.
- **Un exécuteur asynchrone** (Embassy ou autre) : c'est une autre voie, mais elle change le style
  de tout le code et sort du choix `std` de D1.
- **Le passage du shim en Rust** (note à part) : il complète cette note, car il raccourcit chaque
  appel de recette, mais il se fait indépendamment.

## Décision à inscrire au journal

Une décision (D1xx) qui fixe la cible (tâches propriétaires, files bornées, priorités explicites),
les règles des messages et l'ordre de migration, avant toute spec d'implémentation.

## Questions ouvertes

- Les `GET` de l'API : passent-ils par la tâche maison, ou lisent-ils un instantané publié ? À
  trancher avec la mesure de l'étape 3.
- La tâche stockage : une file par type de fichier, ou une seule file ordonnée ?
- Le direct (`live`) : abonné aux messages de la tâche maison, ou alimenté par sa propre file ?
- Sur le Mac (`crates/host`) : les mêmes tâches avec des threads `std`, pour que le Mac reste fidèle
  à la box ?
