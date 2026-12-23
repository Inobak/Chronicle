<script>
  import { api, relative, shortPath } from "./api.js";
  import Icon from "./Icon.svelte";

  let { cfg, games, onRefresh } = $props();

  const c = $derived(cfg?.config ?? {});
  const differ = $derived(cfg && cfg.backupPath !== cfg.restorePath);
  const stores = { steam: "Steam", otherWine: "Préfixe Wine", heroic: "Heroic", lutris: "Lutris", epic: "Epic", gog: "GOG", gogGalaxy: "GOG Galaxy", legendary: "Legendary", origin: "Origin", prime: "Prime", uplay: "Ubisoft", ea: "EA", microsoft: "Microsoft", otherHome: "Dossier personnel", otherWindows: "Windows", otherLinux: "Linux", otherMac: "Mac", other: "Autre" };
  const formats = { simple: "Simple (dossiers)", zip: "Archive zip" };
  const timer = $derived(cfg?.timer ?? {});
  const next = $derived(timer.NextElapseUSecRealtime ? new Date(timer.NextElapseUSecRealtime * 1000) : null);
  const last = $derived(timer.LastTriggerUSec ? new Date(timer.LastTriggerUSec * 1000) : null);
  const cloudExcl = $derived(Object.entries(c.backup?.filter?.cloud ?? {}).filter(([k, v]) => k !== "exclude" && v).map(([k]) => k));
  const counts = $derived(games.reduce((m, g) => ((m[g.status.key] = (m[g.status.key] ?? 0) + 1), m), {}));
</script>

<div class="wrap">
  <header>
    <h1>Réglages</h1>
    <p>Lus depuis <button class="inline" onclick={() => api.openPath(cfg?.configPath)}>{shortPath(cfg?.configPath ?? "")}</button>, le même fichier que Ludusavi. Cette version les affiche en lecture seule.</p>
    <button class="btn btn-ghost btn-small" onclick={onRefresh}><Icon name="refresh" size={14} />Relire</button>
  </header>

  {#if differ}
    <div class="notice">
      <Icon name="warn" />
      <div>
        <strong>Les sauvegardes et la restauration utilisent deux dossiers différents.</strong>
        Les nouvelles sauvegardes vont dans <code>{shortPath(cfg.backupPath)}</code>, mais Ludusavi restaure depuis <code>{shortPath(cfg.restorePath)}</code>. L'historique de chaque jeu affiche les deux.
      </div>
    </div>
  {/if}

  <div class="grid">
    <section>
      <h2><Icon name="server" size={16} />Stockage</h2>
      <dl>
        <dt>Sauvegarder vers</dt><dd><button class="inline" onclick={() => api.openPath(cfg.backupPath)}>{cfg?.backupPath}</button></dd>
        <dt>Restaurer depuis</dt><dd><button class="inline" onclick={() => api.openPath(cfg.restorePath)}>{cfg?.restorePath}</button></dd>
        <dt>Format</dt><dd>{formats[c.backup?.format?.chosen] ?? c.backup?.format?.chosen}</dd>
        <dt>Seulement si ajout/maj</dt><dd>{c.backup?.onlyConstructive ? "Oui" : "Non"}</dd>
      </dl>
    </section>

    <section>
      <h2><Icon name="clock" size={16} />Planification et rétention</h2>
      <dl>
        <dt>Automatique</dt><dd>{timer.ActiveState === "active" ? "Toutes les heures (ludusavi-backup.timer)" : "Inactive"}</dd>
        {#if last}<dt>Dernière</dt><dd>{relative(last)}</dd>{/if}
        {#if next && timer.ActiveState === "active"}<dt>Prochaine</dt><dd>{relative(next)}</dd>{/if}
        <dt>Conserver</dt><dd>{c.backup?.retention?.full ?? 0} complète{(c.backup?.retention?.full ?? 0) > 1 ? "s" : ""} · {c.backup?.retention?.differential ?? 0} différentielle{(c.backup?.retention?.differential ?? 0) > 1 ? "s" : ""}</dd>
      </dl>
    </section>

    <section class="wide">
      <h2><Icon name="folder" size={16} />Sources analysées</h2>
      <ul class="roots">
        {#each c.roots ?? [] as r}
          <li><span class="tag">{stores[r.store] ?? r.store}</span><span class="p">{shortPath(r.path)}</span></li>
        {/each}
      </ul>
    </section>

    <section>
      <h2><Icon name="games" size={16} />Bibliothèque</h2>
      <dl>
        <dt>Jeux suivis</dt><dd>{games.length}</dd>
        <dt>Modifiés</dt><dd>{(counts.changed ?? 0) + (counts.new ?? 0)}</dd>
        <dt>Absents de ce PC</dt><dd>{counts.absent ?? 0}</dd>
        <dt>Ignorés</dt><dd>{c.backup?.ignoredGames?.length ?? 0}</dd>
        <dt>Personnalisés</dt><dd>{(c.customGames ?? []).map((g) => g.name).join(", ") || "Aucun"}</dd>
      </dl>
    </section>

    <section>
      <h2><Icon name="search" size={16} />Filtres</h2>
      <dl>
        <dt>Captures d'écran</dt><dd>{c.backup?.filter?.excludeStoreScreenshots ? "Exclues" : "Incluses"}</dd>
        <dt>Jeux avec cloud</dt><dd>{c.backup?.filter?.cloud?.exclude ? `Exclus (${cloudExcl.join(", ") || "aucune plateforme"})` : "Sauvegardés quand même"}</dd>
        <dt>Chemins ignorés</dt><dd>{c.backup?.filter?.ignoredPaths?.length ?? 0}</dd>
      </dl>
    </section>

    <section>
      <h2><Icon name="refresh" size={16} />Cloud</h2>
      <dl>
        <dt>Distant</dt><dd>{c.cloud?.remote ? Object.keys(c.cloud.remote)[0] : "Aucun"}</dd>
        <dt>rclone</dt><dd>{shortPath(c.apps?.rclone?.path) || "Non configuré"}</dd>
        <dt>Dossier</dt><dd>{c.cloud?.path}</dd>
      </dl>
    </section>

    <section>
      <h2><Icon name="gear" size={16} />Application</h2>
      <dl>
        <dt>Langue</dt><dd>{({ "fr-FR": "Français", "en-US": "English" })[c.language] ?? c.language}</dd>
        <dt>Thème Ludusavi</dt><dd>{({ dark: "Sombre", light: "Clair", system: "Système" })[c.theme] ?? c.theme}</dd>
        <dt>Mises à jour</dt><dd>{c.release?.check ? "Vérifiées" : "Ignorées"}</dd>
        <dt>Manifeste</dt><dd>{c.manifest?.enable ? "Activé" : "Désactivé"}</dd>
      </dl>
    </section>
  </div>
</div>

<style>
  .wrap { padding: 32px 40px 48px; max-width: 1100px; }
  header { display: flex; flex-wrap: wrap; align-items: center; gap: 8px 16px; margin-bottom: 24px; }
  h1 { margin: 0; width: 100%; font-family: var(--display); font-size: 32px; font-weight: 600; letter-spacing: -0.02em; }
  header p { margin: 0; color: var(--muted); flex: 1; min-width: 300px; }
  .inline { color: var(--accent); text-align: left; word-break: break-all; user-select: text; }
  .inline:hover { text-decoration: underline; }
  .notice { display: flex; gap: 12px; padding: 14px 16px; border-radius: 14px; background: #261f12; color: #f0d6a6; margin-bottom: 24px; line-height: 1.5; }
  .notice :global(svg) { flex: none; margin-top: 3px; color: var(--changed); }
  .notice strong { display: block; color: var(--changed); }
  code { font-size: 12.5px; background: rgba(0,0,0,.25); padding: 1px 6px; border-radius: 5px; }
  .grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(320px, 1fr)); gap: 16px; }
  section { padding: 20px; border-radius: 16px; background: var(--bg-raised); }
  section.wide { grid-column: 1 / -1; }
  h2 { margin: 0 0 14px; font-size: 15px; font-weight: 600; display: flex; align-items: center; gap: 10px; }
  h2 :global(svg) { color: var(--accent); }
  dl { margin: 0; display: grid; grid-template-columns: max-content 1fr; gap: 10px 18px; font-size: 13px; }
  dt { color: var(--muted); }
  dd { margin: 0; color: var(--text-2); word-break: break-word; }
  .roots { list-style: none; margin: 0; padding: 0; display: flex; flex-direction: column; gap: 8px; font-size: 13px; }
  .roots li { display: flex; gap: 12px; align-items: center; }
  .tag { flex: none; width: 110px; font-size: 12px; font-weight: 600; color: var(--accent); }
  .p { color: var(--text-2); word-break: break-all; user-select: text; }
</style>
