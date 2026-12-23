<p align="center"><img src="logo.png" width="160" alt="Chronicle"></p>

# Chronicle

Chronicle est un fork de [Ludusavi](https://github.com/mtkennerly/ludusavi) : une nouvelle interface de bureau, en Tauri 2 + Svelte 5, qui tient la chronique de tes sauvegardes de jeux.
Le scan, la sauvegarde et la restauration passent par la crate `ludusavi` de ce dépôt
(le même code que le binaire officiel). Seule l'interface change.

![Capture](capture.png)

## Ce qu'elle fait

- Liste des jeux groupée par état : à sauvegarder (modifiés ou nouveaux), à jour,
  sauvegardés mais absents de ce PC, désactivés.
- Fiche du jeu : bannière, état, historique en frise (prochaine sauvegarde automatique
  comprise), fichiers modifiés depuis la dernière sauvegarde, emplacements des données.
- Restauration depuis n'importe quel point de l'historique, avec un aperçu des fichiers
  remplacés avant de confirmer.
- « Sauvegarder maintenant » pour un jeu, ou tous les jeux modifiés d'un coup.
- Menu roue crantée : réglages, jeux personnalisés, cloud, relancer l'analyse, ouvrir config.yaml.
- Réglages modifiables, enregistrés dans `config.yaml` (une copie de l'ancien fichier est
  gardée dans `config.yaml.ui-bak`) : langue, dossiers de sauvegarde et de restauration,
  format et compression, rétention (préréglages ou nombres libres, et règle par jeu),
  sources (ajout, ordre, détection), redirections, filtres, cloud rclone (connexion,
  envoi et récupération avec aperçu), manifestes secondaires, threads.
- Jeux personnalisés : nouveau jeu ou complément d'un jeu connu (chemins, préfixes Wine,
  registre, alias, rétention propre). Le bouton réglages de la fiche d'un jeu y mène directement.
- Interface en français et en anglais ; les autres langues reprennent les traductions
  de Ludusavi quand un libellé existe, sinon l'anglais.
- Palettes : Chronologie, Catppuccin Mocha et Latte, Tokyo Night, Nord, Dracula, Gruvbox, Rosé Pine.
- Icône dans la zone de notification : ouvrir, sauvegarder maintenant (tous les jeux
  modifiés), quitter. Option pour que fermer la fenêtre la cache au lieu de quitter.
- Raccourcis : `Ctrl F` chercher, `↑` `↓` changer de jeu, `Ctrl ,` réglages,
  `Ctrl S` enregistrer, `F5` relancer l'analyse.

## Jaquettes

Ordre de recherche : cache disque de l'interface (`~/.cache/ludusavi-ui/art`), cache local
de Steam, SteamGridDB si une clé d'API est renseignée (Apparence › Jaquettes ; gratuite sur
steamgriddb.com, elle couvre aussi les jeux hors Steam), puis le CDN de Steam.

## Fichiers

- `~/.config/ludusavi/config.yaml` (ou le dossier donné par `LUDUSAVI_CONFIG_DIR`) : la
  config de Ludusavi, partagée avec le binaire officiel et le timer.
- `~/.config/ludusavi-ui/settings.json` (nom historique, conservé pour ne pas perdre les réglages) : réglages propres à l'interface (palette, clé
  SteamGridDB, zone de notification). La zone de notification n'est pas dans config.yaml
  parce que Ludusavi 0.31 réécrit ce fichier et efface les champs qu'il ne connaît pas.

## Compiler

```bash
npm install
npx tauri build --no-bundle
./src-tauri/target/release/chronicle
```

Pour développer : `npx tauri dev`.

Prérequis : Rust stable, Node 20+, WebKitGTK 4.1.
