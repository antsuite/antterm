// Enlaza cada botón con su archivo de la última versión. Si algo falla, quedan los enlaces a la lista de versiones.
(async () => {
  const lang = document.documentElement.lang;
  const text = {
    es: { none: 'Todavía no hay ninguna versión publicada', preview: ', preliminar' },
    en: { none: 'No version has been published yet', preview: ', preview' },
  }[lang];
  const links = [...document.querySelectorAll('[data-archivo]')];
  const system = /Mac/.test(navigator.userAgent) && !navigator.maxTouchPoints ? 'mac' : /Linux/.test(navigator.userAgent) && !/Android/.test(navigator.userAgent) ? 'linux' : '';
  links.forEach(a => a.classList.toggle('tuyo', a.dataset.sistema === system));
  const label = document.getElementById('version');
  try {
    // `releases/latest` no incluye las versiones preliminares.
    const r = await fetch('https://api.github.com/repos/antsuite/antterm/releases?per_page=5');
    if (!r.ok) return;
    const release = (await r.json()).find(v => !v.draft && v.assets.length);
    if (!release) { label.textContent = text.none; return; }
    const date = new Date(release.published_at).toLocaleDateString(lang, { day: 'numeric', month: 'long', year: 'numeric' });
    label.textContent = `${release.tag_name.replace(/^v/, '')}${release.prerelease ? text.preview : ''} · ${date}`;
    // Los instaladores se incorporaron después de los ZIP y TAR.GZ.
    const installers = [...document.querySelectorAll('[data-installer]')];
    const files = installers.map(a => release.assets.find(f => f.name.endsWith(a.dataset.installer)));
    if (files.every(Boolean)) {
      installers.forEach((a, i) => {
        a.href = files[i].browser_download_url;
        a.parentElement.hidden = false;
      });
    }
    for (const a of links) {
      const file = release.assets.find(f => f.name.endsWith(a.dataset.archivo));
      if (!file) continue;
      a.href = file.browser_download_url;
      a.querySelector('.peso').textContent = `${(file.size / 1e6).toLocaleString(lang, { maximumFractionDigits: 1 })} MB`;
    }
  } catch { /* sin red o con el límite de GitHub agotado */ }
})();
