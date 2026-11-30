# Durcissement de la CI, note de cadrage

29 nov. 2026, @Marc CHACHEREAU

## Résumé

La CI de Solite est très solide sur la **qualité** : format, lint, tests, contrat Sowel, budgets de
taille et de mémoire, firmware compilé, ESP32 émulé dans QEMU, tests de bout en bout. Elle ne
contient en revanche **rien côté vulnérabilités** : pas de scan des dépendances, pas d'analyse de
sécurité, pas de fuzzing, pas de SBOM, pas de procédure de signalement.

Or Solite publie un firmware que d'autres utilisateurs de Sowel flashent sur leur box. Combler ces
manques coûte peu en temps de CI, à condition de placer chaque contrôle au bon endroit : sur une
PR, la durée reste fixée par les jobs firmware et QEMU.

## Ce qui existe aujourd'hui

- `ci.yml` : quatre jobs en parallèle (`rust`, `ui`, `firmware`, `qemu`), des contrôles limités
  aux fichiers touchés sur les PR (`--pre-merge`, D87), et les tests lents chaque nuit à 2 h et à
  la demande (D34, D102).
- `release.yml` : une release signée Ed25519 sur un tag `v*`, avec la clé `SOLITE_UPDATE_KEY` dans
  l'environnement GitHub `release`, réservé aux tags `v*`.
- `pages.yml` : le déploiement de la page de roadmap.
- Des permissions explicites dans chaque workflow.
- Les hooks `.githooks/` : `validate.sh --fast` avant chaque commit, la living spec vérifiée et les
  lignes d'attribution à une IA refusées.
- La sécurité de conception, qui est soignée : mises à jour signées (D52), mots de passe hachés en
  PBKDF2-HMAC-SHA256 (D47), recettes cloisonnées (D75), `unsafe` interdit hors des adaptateurs du
  firmware (D11).

## Ce qui manque

Constaté dans le dépôt le 29 nov. 2026 :

- aucun `cargo audit`, `cargo deny` ni `npm audit` ;
- aucun fichier `.github/dependabot.yml` ni configuration Renovate ;
- aucune analyse statique de sécurité (CodeQL ou équivalent) ;
- aucun fuzzing et aucun test par propriétés (`cargo-fuzz`, `proptest`) ;
- aucun SBOM dans les releases ;
- aucun `SECURITY.md` ;
- 24 appels d'actions GitHub épinglés par tag (`@v4`, `@v5`…) dans les trois workflows, dont
  `release.yml` ; seule `Swatinem/rust-cache` est épinglée par hash. S'y ajoutent 3 appels dans
  l'action composite `.github/actions/firmware-toolchain` (`actions/setup-node@v4` et deux
  `actions/cache/restore@v4`), à épingler avec les autres ;
- aucun critère de sécurité dans l'agent `.claude/agents/code-reviewer.md` ;
- la CI ne tourne que sur Ubuntu, alors que le développement se fait sur Mac.

À vérifier dans les réglages GitHub (Settings > Code security), invisibles depuis le dépôt : les
alertes Dependabot, le secret scanning et la protection au push.

## Recommandations, par priorité

### 1. Audit des dépendances, à chaque PR

- **`cargo deny`**, configuré par un `deny.toml` à la racine, pour quatre vérifications :
  - les failles connues de la base RustSec (`advisories`) ;
  - les licences compatibles avec l'AGPL-3.0-only (`licenses`) ;
  - les crates en double ou interdites (`bans`) ;
  - les sources de crates autorisées (`sources`).
- Le faire tourner sur les deux espaces de crates : le workspace Mac, et `firmware/`, qui a son
  propre `Cargo.lock`.
- **`npm audit --audit-level=high`** sur `ui/`, `tools/z2m-coverage/` et `tools/e2e/`.
- Dans un **job séparé**, en parallèle des autres. Installer `cargo-deny` en binaire précompilé
  (par exemple avec `taiki-e/install-action`), pas avec `cargo install`.
- Temps estimé : moins d'une minute (estimation à confirmer). Aucun effet sur la durée d'une PR.

### 2. Dependabot (ou Renovate)

- Un fichier `.github/dependabot.yml` pour `cargo` (le workspace et `firmware/`), `npm` (les trois
  dossiers) et `github-actions`.
- Une fréquence hebdomadaire et des mises à jour groupées, pour limiter le nombre de PR à trier.
- Activer aussi les alertes Dependabot dans les réglages du dépôt.
- Coût en CI : aucun, Dependabot tourne hors CI. Le vrai coût est le tri des PR.

### 3. Actions GitHub épinglées par hash

- Remplacer chaque `@vN` par le hash complet du commit, avec le tag en commentaire, comme c'est
  déjà fait pour `rust-cache`.
- En priorité dans `release.yml`, qui tourne avec accès à la clé de signature.
- Dependabot (`github-actions`) tient ensuite les hashes à jour.
- Coût en CI : aucun.

### 4. `SECURITY.md`

- La version supportée (la dernière release), le canal de signalement privé (GitHub Private
  Vulnerability Reporting, à activer), un délai de réponse indicatif et la façon dont un correctif
  est publié (release signée, D52 à D54).
- C'est le minimum attendu par le CRA pour un produit publié : un processus de gestion des
  vulnérabilités.

### 5. Fuzzing des parseurs exposés, chaque nuit

- Les cibles : tout ce qui lit des octets venus de l'extérieur :
  - les trames EZSP venues de la radio ;
  - les corps JSON de l'API HTTP et des WebSockets ;
  - l'en-tête des fichiers de mise à jour signés (D52) ;
  - les archives de sauvegarde et de restauration (spec 035) ;
  - le catalogue et les fichiers de recettes signés (spec 042) ;
  - les fichiers de `/data` relus au démarrage.
- `cargo-fuzz` sur `crates/core`, qui n'a aucune dépendance matérielle, avec quelques minutes par
  cible dans le job de nuit et un corpus gardé en cache.
- En complément, `proptest` dans les tests pour les invariants simples : par exemple, qu'une
  donnée écrite puis relue redonne la même valeur.
- Coût sur une PR : aucun, tout tourne la nuit.

### 6. SBOM à chaque release

- Un SBOM CycloneDX (`cargo cyclonedx` pour le Rust, l'équivalent npm pour l'interface embarquée)
  ajouté aux fichiers de la release, à côté de `SHA256SUMS` et `manifest.json`.
- Utile pour le CRA, et pour savoir si une release est touchée par une faille publiée plus tard.
- Coût : quelques secondes, seulement lors d'une release.

### 7. Relecture de sécurité dans l'agent `code-reviewer`

- Ajouter une courte liste de contrôle : entrées venues de l'extérieur bornées et validées, pas de
  nouveau `unsafe` hors des adaptateurs, pas de secret dans les logs, routes nouvelles derrière
  l'authentification, effets d'une nouvelle dépendance.
- Coût : aucun en CI.

### 8. En bonus : un job macOS de nuit

- `validate.sh --only rust` sur `macos-latest`, pour détecter ce qui ne casse que sur Mac.
- Coût : des minutes de nuit, gratuites sur un dépôt public.

## Effet sur la durée de la CI

| Ajout | Quand | Effet sur une PR |
| ----- | ----- | ---------------- |
| `cargo deny`, `npm audit` | Chaque PR, job séparé | Aucun (moins d'une minute, en parallèle) |
| Dependabot | Hors CI | Aucun |
| Actions épinglées | Modification des fichiers YAML | Aucun |
| `SECURITY.md`, relecture | Documentation | Aucun |
| Fuzzing, macOS | Chaque nuit | Aucun |
| SBOM | Chaque release | Aucun |

Les durées sont des estimations, à confirmer par une première exécution.

## Ordre proposé

1. Une première PR, environ une heure de travail : `deny.toml` et le job d'audit, `npm audit`,
   `dependabot.yml`, les actions épinglées, `SECURITY.md`, et l'activation des réglages GitHub.
2. Une spec à part pour le fuzzing : choix des cibles, corpus, durée par cible.
3. Le SBOM avec la prochaine release.
4. La liste de contrôle de sécurité dans `code-reviewer`, et le job macOS.

## Hors périmètre

- Les tests automatiques sur la vraie box : ils restent manuels (D6, D55) à ce stade.
- La mesure de couverture du code : utile, mais pas prioritaire, les tests dépassant déjà le code
  de production en volume.
