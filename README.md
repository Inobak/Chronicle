# Ludusavi — interface « Chronologie »

Nouvelle interface de bureau pour Ludusavi, en Tauri 2 + Svelte 5.
Le scan, la sauvegarde et la restauration passent par la crate `ludusavi` de ce dépôt
(le même code que le binaire officiel). Seule l'interface change.

![Capture](capture.png)

## Ce qu'elle fait

- Liste des jeux groupée par état : à sauvegarder (modifiés ou nouveaux), à jour,
  sauvegardés mais absents de ce PC, désactivés. Jaquettes et bannières tirées du cache
  local de Steam, ou du CDN de Steam s'il n'y en a pas.
- Fiche du jeu : bannière, état, historique en frise (prochaine sauvegarde automatique
  comprise), fichiers modifiés depuis la dernière sauvegarde, emplacements des données.
- Restauration en un clic depuis n'importe quel point de l'historique, avec un aperçu
  des fichiers qui seront remplacés avant de confirmer.
- « Sauvegarder maintenant » pour un jeu, ou tous les jeux modifiés d'un coup.
- Réglages regroupés par thème (stockage, planification et rétention, sources,
  bibliothèque, filtres, cloud, application), en lecture seule pour l'instant.
- Raccourcis : `Ctrl F` pour chercher, `↑` et `↓` pour changer de jeu, `F5` pour relancer l'analyse.

Elle lit `~/.config/ludusavi/config.yaml` (ou le dossier donné par `LUDUSAVI_CONFIG_DIR`).
L'historique affiche le dossier de sauvegarde et le dossier de restauration s'ils diffèrent.

## Compiler

```bash
npm install
npx tauri build --no-bundle
./src-tauri/target/release/ludusavi-ui
```

Pour développer : `npx tauri dev`.

Prérequis : Rust stable, Node 20+, WebKitGTK 4.1.
