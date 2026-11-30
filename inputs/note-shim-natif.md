# Shim des recettes en natif, note de cadrage

29 nov. 2026, @Marc CHACHEREAU

## Résumé

Le shim (`crates/core/src/recipes/script/shim.js`) est l'intermédiaire entre une recette JavaScript
et le moteur Rust : il traduit les appels, protège le moteur et tient les comptes de chaque
instance. Il est écrit en JavaScript et compilé **une fois par recette**, car chaque recette a son
propre contexte QuickJS (D88). Avec 8 recettes, c'est le premier poste de mémoire des scripts.

**Proposition** : déplacer le plus possible du shim en Rust (fonctions natives exposées au
contexte), et ne garder en JavaScript qu'une couche mince. Le contrat vu par les recettes ne change
pas : les 7 scripts de `recipes/scripts/` doivent tourner sans modification.

**Gain attendu** : de l'ordre de 200 Ko de PSRAM avec 8 recettes, à confirmer par la mesure.

## Le problème, en chiffres

Ces chiffres sont mesurés en QEMU (spec 057, `docs/memory-budget.md`), sauf mention contraire.

| Poste | Coût |
| ----- | ---- |
| Source du shim | 21 125 octets, 505 lignes |
| Le runtime QuickJS (une seule fois) | 19 104 octets |
| Un contexte avec les intrinsèques du moteur | +34 340 octets par recette |
| **Le shim compilé dans un contexte** | **+35 244 octets par recette** |
| `motion-light` chargé (contexte, shim et script) | 113 912 octets |
| Une instance de `motion-light` | +9 952 octets, puis +5 124 pour la deuxième |

- Avec 8 recettes (`MAX_SCRIPT_RECIPES`), le shim seul pèse environ **8 × 35 Ko ≈ 280 Ko**, sur
  les 896 Ko du runtime (`SHARED_MEMORY_LIMIT`).
- Au pire cas, le budget PSRAM est à **−54 Ko sur le papier** (`docs/memory-budget.md`) ; c'est la
  règle d'admission des installations qui protège la box aujourd'hui.
- Une partie du coût par instance vient de `makeApi`, qui crée une quinzaine de fonctions neuves pour
  chaque instance.
- Une partie du travail du shim est faite deux fois : Rust revérifie déjà ce que `end` lui renvoie
  à la fin de chaque appel (D75).

Le code compilé du shim ne peut pas être partagé entre contextes. Dans QuickJS, il est rattaché à
son contexte, et le partager casserait l'isolation entre recettes voulue par D88. Le seul moyen
d'avoir une lib vraiment partagée sans perdre l'isolation est de l'écrire en natif : le code Rust
est une seule fois en flash, et chaque contexte ne reçoit que de petits objets fonction.

## Ce qui passe en Rust, ce qui reste en JavaScript

**Candidats au natif** (le volumineux et le mécanique) :

- la tenue de compte des instances : abonnements (`pairs`, `npairs`, `rebuildPairs`, `listenOf`),
  timers (`addTimer`, `dropTimer`, l'échéance dans `end` et `tick`), état (`state.set/get/delete`,
  le contrôle de taille `MAX_STATE`) ;
- le calcul de `now()` (heure locale, jour de la semaine ; `H.sun`, `H.offset` et `H.atNext` sont
  déjà en Rust) ;
- les utilitaires de texte : `wf`, `wfJson`, `u8len` ;
- les contrôles de validité des arguments : format de `at`, délais minimaux de `after` et `every`,
  longueur des alias ;
- la construction du résumé de fin d'appel (`end`).

**Reste en JavaScript** (ce qui doit vivre dans le contexte du script) :

- la capture et la suppression de `__host`, et le gel de `JSON.stringify` et `JSON.parse` ;
- le remplacement de `Date` (heure de l'appel) et de `console` ;
- la capture de `recipe({...})` ;
- un objet API mince par instance, qui expose `on`, `get`, `order`, `after`, `every`, `at`,
  `cancel`, `state` et `log` avec la même syntaxe qu'aujourd'hui, et appelle le natif ;
- l'exécution des fonctions de rappel du script : Rust peut en garder une référence, mais c'est
  QuickJS qui les exécute.

## Précautions

1. **Contrat inchangé.** Même API pour les scripts, mêmes messages d'erreur qu'aujourd'hui quand
   c'est possible. Les 7 scripts du catalogue et `big-recipe` passent sans modification.
2. **Mesurer avant et après**, avec les outils existants (`engine_layouts.rs`, la phase script de
   QEMU, `memory_worst_case`) : coût par contexte, coût par instance, pic au chargement.
3. **Surveiller le temps.** Chaque passage entre JavaScript et Rust a un coût. À comparer aux
   limites de D74 : 200 ms par appel, 300 ms d'appels par tour de boucle.
4. **Par morceaux.** D'abord l'état et les timers, puis les abonnements, puis le reste. Mesurer
   après chaque étape et s'arrêter quand le gain devient faible.
5. **Sécurité.** Le code déplacé reste dans `crates/core`, sous `unsafe_code = "forbid"` (D11).
   L'isolation par contexte et les parts mémoire de D88 ne changent pas ; seule la tenue de compte
   change de côté.

## Préalable recommandé

Mesurer **sur la box** le pire cas en temps : une rafale de mouvements qui réveille les 16
instances. Aujourd'hui, seule une recette `motion-light` a été chronométrée sur la box (D74), et le
temps de verrou avec plusieurs instances n'est mesuré que sur le Mac (estimé 20 à 50 fois plus
lent sur la box, `docs/memory-budget.md`). Ce chiffre sert de référence avant et après le passage
en natif.

## Critères de réussite

- Le coût du shim par contexte passe nettement sous les 35 Ko mesurés (l'ordre de grandeur visé est
  de quelques Ko, à confirmer).
- Le coût par instance baisse.
- Le budget PSRAM du pire cas revient au-dessus de zéro sans toucher aux limites.
- Aucun appel ne s'approche davantage des 200 ms sur la box.
- `sh scripts/validate.sh` passe, et les scripts du catalogue passent sans modification.

## Hors périmètre

- **Précompiler les recettes en bytecode QuickJS.** Le chargeur de bytecode n'est pas sûr face à
  un bytecode malveillant : la signature deviendrait la seule barrière.
- **Un format déclaratif** à la place du JavaScript (écarté par D73).
- **Changer les limites** (parts de 224 Ko, 8 recettes, 4 instances par recette). Le gain obtenu
  pourra ensuite servir à remplacer le plafond de 4 instances par recette par une admission au
  budget mémoire, dans une spec à part.

## Questions ouvertes

- Où placer la frontière exacte pour `guard` (les erreurs du script) et pour les rejets de
  promesses (`rejected`) : en JavaScript ou côté Rust ?
- Faut-il garder le shim JavaScript actuel derrière une feature, le temps de comparer les deux ?
- Le brouillon de Sowel (`roadmap/ai-script-recipes/spec.md`) prévoit un contexte par instance. Ce
  changement est l'occasion de lui proposer le modèle de Solite.
