let saved = null;
try { saved = localStorage.getItem("luna-lang"); } catch {}
const pt = saved ? saved === "pt" : navigator.language.startsWith("pt");
document.documentElement.dataset.lang = pt ? "pt" : "en";
document.documentElement.lang = pt ? "pt-BR" : "en";

document.addEventListener("DOMContentLoaded", () => {
  const button = document.querySelector("button");
  button.addEventListener("click", async () => {
    try {
      await navigator.clipboard.writeText(document.querySelector("code").textContent);
      button.textContent = pt ? "Copiado" : "Copied";
    } catch {
      getSelection().selectAllChildren(document.querySelector("code"));
    }
  });

  const install = document.getElementById("install-ipa");
  if (!install) return;

  // Keep the source link available even when the release feed is offline.
  fetch("../altstore.json")
    .then(response => {
      if (!response.ok) throw new Error("Source unavailable");
      return response.json();
    })
    .then(source => {
      const app = source.apps.find(entry => entry.bundleIdentifier === "org.moonfall.luna");
      const url = new URL(app.versions[0].downloadURL);
      if (url.origin !== "https://github.com" || url.username || url.password ||
          !/^\/liy77\/moonfall\/releases\/download\/[^/]+\/MoonFall\.ipa$/.test(url.pathname)) return;
      install.href = "sidestore://install?url=" + encodeURIComponent(url.href);
      install.hidden = false;
    })
    .catch(() => { /* The source and manual instructions work without the IPA link. */ });
});
