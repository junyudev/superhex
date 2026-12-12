// ?lang=zh or ?lang=en, else the remembered switch, else Chinese for browsers
// that prefer it and English otherwise.
(() => {
  const root = document.documentElement;
  const remembered = () => {
    try {
      return localStorage.getItem("lang");
    } catch {
      return null;
    }
  };
  const apply = (lang) => {
    root.lang = lang === "zh" ? "zh-CN" : "en";
  };
  const linked = new URLSearchParams(location.search).get("lang");
  const preferred = (navigator.languages && navigator.languages[0]) || navigator.language || "";
  apply(linked || remembered() || (/^zh\b/i.test(preferred) ? "zh" : "en"));
  document.addEventListener("click", (event) => {
    if (!event.target.closest("[data-switch-lang]")) return;
    const next = root.lang.startsWith("zh") ? "en" : "zh";
    apply(next);
    try {
      localStorage.setItem("lang", next);
    } catch {}
  });
})();
