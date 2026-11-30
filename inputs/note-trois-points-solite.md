# Trois points relevés dans le code de Solite

30 nov. 2026, @Marc CHACHEREAU

Trois sujets indépendants, relevés en relisant le dépôt (`main` au 29 nov. 2026). Chacun peut
devenir une spec à part. Les chiffres marqués **M** sont mesurés, ceux marqués **E** sont estimés.

## 1. `devices.json` réécrit en entier à chaque sauvegarde

**Constat.**

- `devices.json` contient à la fois les **définitions** des appareils et leurs **valeurs**. Les
  définitions sont écrites 2 s après un changement (D40), les valeurs toutes les 10 minutes.
- À chaque fois, le fichier entier est réécrit : un fichier temporaire, écrit morceau par morceau,
  puis renommé.
- Pour une maison réaliste, le fichier pèse 98 Ko, et sa sauvegarde a pris **3,8 s** sur la box
  (image de mesure, 22 nov. 2026, **M**). C'est la plus longue écriture connue : D58 dimensionne
  d'ailleurs le chien de garde à 20 s d'après ce chiffre.
- Pendant cette écriture, la boucle moteur ne lit pas la radio, car le `Saver` tourne sur le même
  thread.

**Pourquoi c'est un problème.**

- Ce point revient sur un choix de la roadmap (entrée du 22 nov. 2026, spec 020) : « un message
  peut se perdre pendant une sauvegarde ; ce qui compte, c'est la performance en marche
  normale ». Ce choix tenait avec un seul appareil ; avec 50, il est à rouvrir explicitement.
- Toutes les 10 minutes, la radio est sourde pendant plusieurs secondes, au moment même où l'on
  écrit les valeurs. Le tampon série de 4 Ko se remplit en environ 0,35 s à 115 200 bauds (**E**).
  Il n'a jamais débordé avec un seul appareil, mais rien ne le garantit avec 50.
- Renommer un appareil ou changer une liaison réécrit aussi les 98 Ko.
- L'usure de la flash n'est pas le vrai sujet : environ 14 Mo écrits par jour sur une partition de
  8 Mo avec répartition de l'usure, c'est très loin des limites de la flash (**E**). Le sujet,
  c'est la durée du blocage.

**Pistes, de la plus simple à la plus lourde.**

1. **Séparer les valeurs des définitions** : un `device-values.json` compact (identifiant, alias,
   valeur), réécrit toutes les 10 minutes, et un `devices.json` qui ne change que sur un vrai
   changement de définition. C'est probablement le plus gros gain pour le moins de travail.
2. **Un fichier par appareil**, ou par groupe de 8 appareils : un changement ne réécrit que le
   fichier concerné. Le prix est plus de fichiers dans la FAT, et une sauvegarde complète
   (`backup/`) à adapter.
3. **Un journal en ajout seul** pour les valeurs, compacté de temps en temps. C'est le plus économe
   en écritures, mais le plus complexe à rendre sûr en cas de coupure de courant.

À combiner avec la tâche stockage de la note sur l'architecture à tâches et messages : elle empêche
l'écriture de bloquer la radio, et ce point-ci réduit la durée de l'écriture elle-même.

**Mesure de réussite.** La plus longue sauvegarde sur la box (ligne `saves:` de l'image de mesure),
avant et après, avec la maison réaliste.

## 2. Le chien de garde ne voit qu'une partie de la box

**Constat** (D58, `firmware/src/supervisor.rs`, `sdkconfig.radio.defaults`).

- Le thread `engine` est inscrit au chien de garde des tâches d'ESP-IDF, avec un délai de 20 s.
  Il le nourrit à chaque lecture radio, à chaque tour de boucle et avant chaque fichier écrit.
- Les tâches inactives (`idle`) sont aussi surveillées. Un cœur saturé qui ne rend jamais la main
  redémarre donc la box.
- En revanche, **aucun autre thread n'est surveillé** : ni le serveur HTTP, ni les 4 workers, ni
  `live`, ni `script`, ni `recipe`.

**Pourquoi c'est un problème.** Le cas non couvert est la **panne partielle** : la radio continue
de tourner, mais l'interface ou l'API ne répondent plus. Par exemple, un worker bloqué, le thread
`script` coincé, ou le serveur HTTP qui ne sert plus. La box paraît morte à l'utilisateur, et rien
ne la redémarre. Pour un appareil qui doit tenir un mois sans intervention dans une annexe, c'est le
scénario à couvrir.

**Piste.**

- Ne pas inscrire chaque thread au chien de garde d'ESP-IDF : un thread qui attend légitimement
  sur sa file sans travail le déclencherait à tort.
- Donner plutôt à chaque thread permanent un **compteur de vie**, incrémenté à chaque travail
  terminé et à chaque attente bornée. Le superviseur, qui a déjà un tick d'une seconde sur le
  thread `ota`, vérifie les compteurs.
- Un thread est déclaré bloqué si son compteur ne bouge plus **alors qu'il a du travail en
  attente**, au-delà d'un délai propre à chacun. Le superviseur écrit alors la raison dans son
  enregistrement RTC (un nouveau code de `Reason`) et redémarre la box, comme il le fait déjà pour
  la radio.
- En complément, une **auto-vérification de l'API** : le superviseur appelle périodiquement le
  routeur avec l'équivalent de `GET /health`. C'est simple, et ça détecte le cas « tout semble
  vivant mais rien ne répond ».

**Mesure de réussite.** Un test par thread permanent (dans QEMU, avec une fonction de test qui le
bloque volontairement) qui finit sur un redémarrage, avec la bonne raison relue au démarrage
suivant.

À relier à l'étape 4 de la note sur l'architecture à tâches et messages, qui prévoit déjà la
surveillance de chaque tâche.

## 3. Une documentation remarquable, mais difficile à suivre dans la durée

**Constat.**

| Document | Taille |
| -------- | ------ |
| `docs/decisions.md` | 103 décisions, 2 257 lignes |
| `docs/living-spec/README.md` | 2 542 lignes, en un seul fichier |
| `docs/architecture.md` | 127 lignes, dont des lignes de tableau de plus de 5 000 caractères |
| `specs/` | 75 dossiers de 3 fichiers |

(Chiffres du 30 nov. 2026, après la spec 076.)

- **31 titres de décisions** indiquent qu'elles en remplacent, affinent ou amendent une autre
  (« replaces », « refines », « amends »…). Pour savoir ce qui est vrai aujourd'hui sur un sujet
  (par exemple les limites des recettes : D74, D78, D83, D85, D88), il faut suivre une chaîne de
  décisions.
- La living spec dit ce que fait l'outil, mais pas pourquoi. Le pourquoi est dispersé dans ces
  chaînes.
- Ces documents sont écrits pour être exhaustifs, et donc en grande partie par et pour des agents.
  Ça fonctionne aujourd'hui, mais un humain, toi dans six mois ou un contributeur, aura du mal à
  s'y retrouver.

**Pistes.**

1. **Un index des décisions en vigueur** (`docs/decisions-index.md`) : une ligne par décision,
   avec son statut (en vigueur, remplacée par Dxx, amendée par Dxx), son sujet et une phrase. Il
   peut être vérifié par `check-docs.sh`, comme `specs-index.md`, pour qu'il ne dérive pas.
2. **Une synthèse par domaine** : radio, stockage, recettes, mise à jour, sécurité, mémoire. Une
   page courte qui dit la règle actuelle et renvoie aux décisions sources. La première à écrire
   serait celle des recettes, qui a la chaîne la plus longue.
3. **Découper la living spec par domaine**, avec un sommaire, plutôt qu'un fichier de 2 500 lignes.
4. **Une version courte d'`architecture.md`** : un schéma et un tableau d'une ligne par bloc, les
   détails renvoyés vers les pages de domaine.

**Mesure de réussite.** Pour trois questions types (« combien de recettes au plus ? », « où va une
allocation de 400 octets ? », « que se passe-t-il si une mise à jour échoue ? »), la réponse se
trouve en une page et en moins d'une minute.
