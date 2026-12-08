(() => {
  const root = document.documentElement;
  root.classList.add("js");

  let theme = "dark";
  try {
    const stored = localStorage.getItem("lahak-theme");
    if (stored === "light" || stored === "dark") theme = stored;
  } catch (_) {}

  root.dataset.theme = theme;

  const meta = document.querySelector('meta[name="theme-color"]');
  if (meta) {
    meta.setAttribute("content", theme === "light" ? "#f7f4ee" : "#0a0c10");
  }
})();
