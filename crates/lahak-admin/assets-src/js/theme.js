(() => {
  const root = document.documentElement;
  const storageKey = "lahak-theme";
  const media = window.matchMedia
    ? window.matchMedia("(prefers-color-scheme: dark)")
    : null;

  root.classList.add("js");

  function readStoredTheme() {
    try {
      const stored = localStorage.getItem(storageKey);
      if (stored === "light" || stored === "dark") return stored;
    } catch (_) {}
    return null;
  }

  function systemTheme() {
    return media && media.matches ? "dark" : "light";
  }

  function effectiveTheme() {
    return root.dataset.theme || systemTheme();
  }

  function syncToggles() {
    const isLight = effectiveTheme() === "light";
    document.querySelectorAll("[data-theme-toggle]").forEach((toggle) => {
      const label = isLight
        ? toggle.dataset.themeLabelDark || "Switch to dark theme"
        : toggle.dataset.themeLabelLight || "Switch to light theme";
      toggle.setAttribute("aria-label", label);
      toggle.setAttribute("title", label);
    });
  }

  function applyStoredTheme() {
    const stored = readStoredTheme();
    if (stored) {
      root.dataset.theme = stored;
    } else {
      delete root.dataset.theme;
    }
    syncToggles();
  }

  function toggleTheme() {
    const next = effectiveTheme() === "light" ? "dark" : "light";
    root.dataset.theme = next;
    try {
      localStorage.setItem(storageKey, next);
    } catch (_) {}
    syncToggles();
  }

  function onDocumentClick(event) {
    const target = event.target;
    const toggle = target instanceof Element
      ? target.closest("[data-theme-toggle]")
      : null;
    if (toggle) toggleTheme();
  }

  function wireToggles() {
    syncToggles();
    document.addEventListener("click", onDocumentClick);
    document.addEventListener("htmx:afterSwap", syncToggles);
    document.addEventListener("htmx:afterSettle", syncToggles);
  }

  applyStoredTheme();

  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", wireToggles, { once: true });
  } else {
    wireToggles();
  }

  if (media) {
    const onSchemeChange = () => {
      if (!root.dataset.theme) syncToggles();
    };
    if (media.addEventListener) {
      media.addEventListener("change", onSchemeChange);
    } else if (media.addListener) {
      media.addListener(onSchemeChange);
    }
  }

  window.addEventListener("storage", (event) => {
    if (event.key === storageKey) applyStoredTheme();
  });
})();
