(() => {
  const root = document.documentElement;
  const themeToggle = document.querySelector("[data-theme-toggle]");
  const themeMeta = document.querySelector('meta[name="theme-color"]');

  function syncThemeToggle() {
    if (!themeToggle) return;
    const isLight = root.dataset.theme === "light";
    const label = isLight ? "Switch to dark theme" : "Switch to light theme";
    themeToggle.setAttribute("aria-label", label);
    themeToggle.setAttribute("title", label);
  }

  if (themeToggle) {
    themeToggle.addEventListener("click", () => {
      const next = root.dataset.theme === "light" ? "dark" : "light";
      root.dataset.theme = next;
      try {
        localStorage.setItem("lahak-theme", next);
      } catch (_) {}
      if (themeMeta) {
        themeMeta.setAttribute(
          "content",
          next === "light" ? "#f7f4ee" : "#0a0c10",
        );
      }
      syncThemeToggle();
    });
    syncThemeToggle();
  }

  const navToggle = document.querySelector("[data-nav-toggle]");
  const nav = document.querySelector("#site-nav");

  function closeNav() {
    if (!nav || !navToggle) return;
    nav.classList.remove("is-open");
    navToggle.setAttribute("aria-expanded", "false");
    navToggle.setAttribute("aria-label", "Open menu");
  }

  if (navToggle && nav) {
    navToggle.addEventListener("click", () => {
      const open = nav.classList.toggle("is-open");
      navToggle.setAttribute("aria-expanded", String(open));
      navToggle.setAttribute("aria-label", open ? "Close menu" : "Open menu");
    });

    nav.addEventListener("click", (event) => {
      if (event.target.closest("a")) closeNav();
    });

    document.addEventListener("keydown", (event) => {
      if (event.key === "Escape") closeNav();
    });
  }

  const copyStatus = document.getElementById("copy-status");

  document.querySelectorAll("[data-copy-target]").forEach((button) => {
    button.addEventListener("click", async () => {
      const target = document.querySelector(
        button.getAttribute("data-copy-target"),
      );
      if (!target) return;

      const text = target.textContent.replace(/\s+$/, "");

      try {
        await navigator.clipboard.writeText(text);
      } catch (_) {
        const area = document.createElement("textarea");
        area.value = text;
        area.setAttribute("readonly", "");
        area.className = "copy-fallback";
        document.body.appendChild(area);
        area.select();
        try {
          document.execCommand("copy");
        } catch (_) {}
        area.remove();
      }

      if (copyStatus) copyStatus.textContent = "Copied to clipboard";

      const original = button.textContent;
      button.textContent = "Copied";
      button.classList.add("is-copied");
      window.setTimeout(() => {
        button.textContent = original;
        button.classList.remove("is-copied");
        if (copyStatus) copyStatus.textContent = "";
      }, 1800);
    });
  });

  const reveals = Array.from(document.querySelectorAll("[data-reveal]"));
  if (!reveals.length) return;

  const reduceMotion = window.matchMedia(
    "(prefers-reduced-motion: reduce)",
  ).matches;
  if (reduceMotion || !("IntersectionObserver" in window)) {
    reveals.forEach((element) => element.classList.add("is-visible"));
    return;
  }

  const observer = new IntersectionObserver(
    (entries) => {
      entries.forEach((entry) => {
        if (entry.isIntersecting) {
          entry.target.classList.add("is-visible");
          observer.unobserve(entry.target);
        }
      });
    },
    { rootMargin: "0px 0px -8% 0px", threshold: 0.08 },
  );

  reveals.forEach((element) => {
    if (element.getBoundingClientRect().top < window.innerHeight * 0.92) {
      element.classList.add("is-visible");
    } else {
      element.classList.add("will-reveal");
      observer.observe(element);
    }
  });
})();
