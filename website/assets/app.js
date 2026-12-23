(function () {
  const root = document.documentElement;
  const savedTheme = localStorage.getItem("jolt-theme");
  if (savedTheme === "light" || savedTheme === "dark") {
    root.setAttribute("data-theme", savedTheme);
  }

  const themeBtn = document.getElementById("theme-toggle");
  if (themeBtn) {
    themeBtn.addEventListener("click", () => {
      const next = root.getAttribute("data-theme") === "light" ? "dark" : "light";
      root.setAttribute("data-theme", next);
      localStorage.setItem("jolt-theme", next);
    });
  }

  const mobileBtn = document.getElementById("mobile-menu-btn");
  const sidebar = document.getElementById("docs-sidebar");
  if (mobileBtn && sidebar) {
    mobileBtn.addEventListener("click", () => sidebar.classList.toggle("open"));
    document.addEventListener("click", (e) => {
      if (sidebar.classList.contains("open") && !sidebar.contains(e.target) && !mobileBtn.contains(e.target)) {
        sidebar.classList.remove("open");
      }
    });
  }

  function wireCopy(btn, getText) {
    btn.addEventListener("click", async () => {
      const text = getText();
      try {
        await navigator.clipboard.writeText(text);
      } catch {
        const area = document.createElement("textarea");
        area.value = text;
        document.body.appendChild(area);
        area.select();
        document.execCommand("copy");
        area.remove();
      }
      const prev = btn.textContent;
      btn.textContent = "Copied";
      btn.classList.add("copied");
      setTimeout(() => {
        btn.textContent = prev;
        btn.classList.remove("copied");
      }, 1400);
    });
  }

  document.querySelectorAll("[data-copy-target]").forEach((btn) => {
    const id = btn.getAttribute("data-copy-target");
    wireCopy(btn, () => {
      const el = document.getElementById(id);
      return el ? el.getAttribute("data-raw") || el.textContent.trim() : "";
    });
  });

  document.querySelectorAll(".code-block .copy-btn").forEach((btn) => {
    wireCopy(btn, () => {
      const pre = btn.closest(".code-block")?.querySelector("pre");
      return pre ? pre.textContent.trimEnd() : "";
    });
  });

  /* Install OS switcher */
  const installCmds = {
    unix: "curl -fsSL https://raw.githubusercontent.com/rink3y/jolt/main/scripts/install.sh | bash",
    windows: 'powershell -c "irm https://raw.githubusercontent.com/rink3y/jolt/main/scripts/install.ps1 | iex"',
  };
  const installTabs = document.querySelectorAll("[data-install-tab]");
  const installEl = document.getElementById("install-command");
  const installPrompt = document.getElementById("install-prompt");
  installTabs.forEach((tab) => {
    tab.addEventListener("click", () => {
      const key = tab.getAttribute("data-install-tab");
      installTabs.forEach((t) => t.setAttribute("aria-selected", t === tab ? "true" : "false"));
      if (installEl && installCmds[key]) {
        installEl.setAttribute("data-raw", installCmds[key]);
        installEl.textContent = installCmds[key];
      }
      if (installPrompt) installPrompt.textContent = key === "windows" ? "PS>" : "$";
    });
  });

  /* Zed-style editor tabs + live Run */
  const editorTabs = document.querySelectorAll("[data-file-tab]");
  const editorPanels = document.querySelectorAll("[data-file-panel]");
  const termCmd = document.getElementById("term-cmd");
  const termStatus = document.getElementById("term-status");
  const termOut = document.getElementById("term-out");
  const termMetrics = document.getElementById("term-metrics");
  const runBtn = document.getElementById("run-btn");

  function syncEditor(key, animate) {
    let activePanel = null;
    editorPanels.forEach((p) => {
      const on = p.getAttribute("data-file-panel") === key;
      p.style.display = on ? "block" : "none";
      if (on) activePanel = p;
    });
    if (!activePanel) return;
    if (termCmd) termCmd.textContent = activePanel.getAttribute("data-cmd") || "";
    const rawMetrics = activePanel.getAttribute("data-metrics") || "";
    if (termMetrics && rawMetrics) {
      termMetrics.innerHTML = rawMetrics
        .split("|")
        .map((pair) => {
          const [v, k] = pair.split("::");
          return '<div class="tm"><span class="tm-v">' + v + '</span><span class="tm-k">' + k + "</span></div>";
        })
        .join("");
    }
    const output = activePanel.getAttribute("data-out") || "";
    if (animate && termStatus && termOut) {
      termStatus.textContent = "building...";
      termOut.textContent = "compiling native binary...";
      setTimeout(() => {
        termStatus.textContent = "ok";
        termOut.textContent = output;
      }, 220);
    } else {
      if (termStatus) termStatus.textContent = "ok";
      if (termOut) termOut.textContent = output;
    }
  }

  let activeFileKey = "http";
  if (editorTabs.length > 0) {
    editorTabs.forEach((tab) => {
      tab.addEventListener("click", () => {
        activeFileKey = tab.getAttribute("data-file-tab");
        editorTabs.forEach((t) => t.setAttribute("aria-selected", t === tab ? "true" : "false"));
        syncEditor(activeFileKey, false);
      });
    });
    if (runBtn) {
      runBtn.addEventListener("click", () => syncEditor(activeFileKey, true));
    }
  }

  /* Kinetic Benchmarks switcher */
  const benchTabs = document.querySelectorAll("[data-bench-tab]");
  const benchViews = document.querySelectorAll("[data-bench-view]");
  benchTabs.forEach((tab) => {
    tab.addEventListener("click", () => {
      const key = tab.getAttribute("data-bench-tab");
      benchTabs.forEach((t) => t.setAttribute("aria-selected", t === tab ? "true" : "false"));
      benchViews.forEach((v) => {
        v.style.display = v.getAttribute("data-bench-view") === key ? "block" : "none";
      });
    });
  });

  /* Interactive CLI & Stdlib chips */
  const cliMap = {
    build: "$ jolt build --release\n✓ compiled 14 modules in 0.42s\n✓ dist/app (1.05 MB · stripped)",
    test: "$ jolt test\n✓ 48 passed (0 failed, 0 leaks) in 118ms",
    fmt: "$ jolt fmt\n✓ formatted 14 files in 9ms",
    init: "$ jolt init my-api\n✓ created my-api/jolt.json\n✓ created my-api/src/main.jt",
  };
  const cliOut = document.getElementById("cli-out");
  document.querySelectorAll("[data-cli]").forEach((btn) => {
    btn.addEventListener("click", () => {
      const k = btn.getAttribute("data-cli");
      document.querySelectorAll("[data-cli]").forEach((b) => b.setAttribute("aria-selected", b === btn ? "true" : "false"));
      if (cliOut && cliMap[k]) cliOut.textContent = cliMap[k];
    });
  });

  const stdMap = {
    http: 'import { serve, Response } from "std/http";\nawait serve(":8080", () => Response.text("hello"));',
    json: 'import { parse, stringify } from "std/json";\nconst user = try parse<User>(raw);',
    crypto: 'import { Sha256 } from "std/crypto";\nconst sig = Sha256.hmac(secret, payload);',
    regex: 'import { Regex } from "std/regex";\nconst re = try Regex.compile("^[a-z0-9_]+$");',
    fs: 'import { readText } from "std/fs";\nconst text = try readText("config.json");',
  };
  const stdOut = document.getElementById("std-out");
  document.querySelectorAll("[data-std]").forEach((btn) => {
    btn.addEventListener("click", () => {
      const k = btn.getAttribute("data-std");
      document.querySelectorAll("[data-std]").forEach((b) => b.setAttribute("aria-selected", b === btn ? "true" : "false"));
      if (stdOut && stdMap[k]) stdOut.textContent = stdMap[k];
    });
  });

  /* Search modal */
  const searchBackdrop = document.getElementById("search-backdrop");
  const searchInput = document.getElementById("search-input");
  const searchResults = document.getElementById("search-results");
  const searchTrigger = document.getElementById("search-trigger");
  const baseUrl = root.getAttribute("data-base") || "./";
  let searchIndex = null;
  let activeResult = 0;

  async function ensureSearchIndex() {
    if (searchIndex !== null) return searchIndex;
    if (Array.isArray(window.__JOLT_SEARCH__)) {
      searchIndex = window.__JOLT_SEARCH__;
      return searchIndex;
    }
    try {
      const res = await fetch(baseUrl + "search-index.json");
      searchIndex = await res.json();
    } catch {
      searchIndex = [];
    }
    return searchIndex;
  }

  function renderSearch(query) {
    if (!searchResults || !searchIndex) return;
    const q = query.trim().toLowerCase();
    const matches = !q
      ? searchIndex.slice(0, 8)
      : searchIndex
          .map((item) => {
            const title = item.title.toLowerCase();
            const text = (item.section + " " + item.headings + " " + item.excerpt).toLowerCase();
            let score = 0;
            if (title.includes(q)) score += 10;
            if (item.headings.toLowerCase().includes(q)) score += 5;
            if (text.includes(q)) score += 1;
            return { item, score };
          })
          .filter((entry) => entry.score > 0)
          .sort((a, b) => b.score - a.score)
          .slice(0, 12)
          .map((entry) => entry.item);

    activeResult = 0;
    if (matches.length === 0) {
      searchResults.innerHTML = '<div class="search-empty">No matching documentation pages found.</div>';
      return;
    }
    searchResults.innerHTML = matches
      .map(
        (m, idx) =>
          '<a class="search-result' + (idx === 0 ? " selected" : "") + '" href="' + baseUrl + m.url + '">' +
          '<span class="search-result-title">' + m.title + "</span>" +
          '<span class="search-result-meta">' + m.section + " · " + m.excerpt + "</span>" +
          "</a>",
      )
      .join("");
  }

  async function openSearch() {
    if (!searchBackdrop || !searchInput) return;
    searchBackdrop.classList.add("open");
    searchInput.value = "";
    searchInput.focus();
    await ensureSearchIndex();
    renderSearch("");
  }

  function closeSearch() {
    if (searchBackdrop) searchBackdrop.classList.remove("open");
  }

  if (searchTrigger) searchTrigger.addEventListener("click", openSearch);
  if (searchBackdrop) {
    searchBackdrop.addEventListener("click", (e) => {
      if (e.target === searchBackdrop) closeSearch();
    });
  }
  if (searchInput) {
    searchInput.addEventListener("input", () => renderSearch(searchInput.value));
    searchInput.addEventListener("keydown", (e) => {
      const items = searchResults ? Array.from(searchResults.querySelectorAll(".search-result")) : [];
      if (e.key === "ArrowDown" && items.length) {
        e.preventDefault();
        activeResult = (activeResult + 1) % items.length;
        items.forEach((el, i) => el.classList.toggle("selected", i === activeResult));
      } else if (e.key === "ArrowUp" && items.length) {
        e.preventDefault();
        activeResult = (activeResult - 1 + items.length) % items.length;
        items.forEach((el, i) => el.classList.toggle("selected", i === activeResult));
      } else if (e.key === "Enter" && items[activeResult]) {
        e.preventDefault();
        window.location.href = items[activeResult].getAttribute("href");
      }
    });
  }

  document.addEventListener("keydown", (e) => {
    if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === "k") {
      e.preventDefault();
      if (searchBackdrop && searchBackdrop.classList.contains("open")) closeSearch();
      else openSearch();
    } else if (e.key === "Escape") {
      closeSearch();
    } else if (
      e.key === "/" &&
      document.activeElement?.tagName !== "INPUT" &&
      document.activeElement?.tagName !== "TEXTAREA"
    ) {
      e.preventDefault();
      openSearch();
    }
  });

  /* Docs TOC scroll-spy */
  const tocLinks = Array.from(document.querySelectorAll(".toc-list a"));
  if (tocLinks.length > 0 && "IntersectionObserver" in window) {
    const headings = tocLinks
      .map((a) => document.getElementById(a.getAttribute("href").slice(1)))
      .filter(Boolean);
    const observer = new IntersectionObserver(
      (entries) => {
        for (const entry of entries) {
          if (entry.isIntersecting) {
            const id = entry.target.id;
            tocLinks.forEach((a) => a.classList.toggle("active", a.getAttribute("href") === "#" + id));
          }
        }
      },
      { rootMargin: "-72px 0px -70% 0px" },
    );
    headings.forEach((h) => observer.observe(h));
  }
})();
