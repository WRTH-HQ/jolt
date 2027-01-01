(function () {
  const root = document.documentElement;
  function esc(s) {
    return String(s)
      .replace(/&/g, "&amp;")
      .replace(/</g, "&lt;")
      .replace(/>/g, "&gt;")
      .replace(/"/g, "&quot;");
  }

  let savedTheme = null;
  try {
    savedTheme = localStorage.getItem("jolt-theme");
  } catch {}
  if (savedTheme === "light" || savedTheme === "dark") {
    root.setAttribute("data-theme", savedTheme);
  }

  const themeBtn = document.getElementById("theme-toggle");
  if (themeBtn) {
    themeBtn.addEventListener("click", () => {
      const next = root.getAttribute("data-theme") === "light" ? "dark" : "light";
      root.setAttribute("data-theme", next);
      try {
        localStorage.setItem("jolt-theme", next);
      } catch {}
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
    unix: "curl -fsSL https://raw.githubusercontent.com/WRTH-HQ/jolt/main/scripts/install.sh | bash",
    windows: 'powershell -c "irm https://raw.githubusercontent.com/WRTH-HQ/jolt/main/scripts/install.ps1 | iex"',
    agent: "Install Jolt from https://github.com/WRTH-HQ/jolt and read docs/tutorials/01-first-program.md and docs/explanation/coming-from-typescript.md.",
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
      if (installPrompt) {
        installPrompt.textContent = key === "windows" ? "PS>" : key === "agent" ? ">" : "$";
      }
    });
  });

  /* Zed-style editor tabs + live Run */
  const editorTabs = document.querySelectorAll("[data-file-tab]");
  const editorPanels = document.querySelectorAll("[data-file-panel]");
  const termArea = document.getElementById("term-area");
  const termCmd = document.getElementById("term-cmd");
  const termStatus = document.getElementById("term-status");
  const termOut = document.getElementById("term-out");
  const termMetrics = document.getElementById("term-metrics");
  const runBtn = document.getElementById("run-btn");
  let runTimers = [];

  function clearRunTimers() {
    runTimers.forEach((id) => clearTimeout(id));
    runTimers = [];
  }

  function getActivePanel(key) {
    let found = null;
    editorPanels.forEach((p) => {
      const on = p.getAttribute("data-file-panel") === key;
      p.style.display = on ? "block" : "none";
      if (on) found = p;
    });
    return found;
  }

  function renderMetrics(panel) {
    const rawMetrics = panel.getAttribute("data-metrics") || "";
    if (termMetrics && rawMetrics) {
      termMetrics.innerHTML = rawMetrics
        .split("|")
        .map((pair) => {
          const [v, k] = pair.split("::");
          return '<div class="tm"><span class="tm-v">' + v + '</span><span class="tm-k">' + k + "</span></div>";
        })
        .join("");
    }
  }

  function setIdleState(key) {
    clearRunTimers();
    const panel = getActivePanel(key);
    if (!panel) return;
    const fileName = panel.getAttribute("data-file") || "main.jt";
    if (termArea) termArea.classList.add("is-collapsed");
    if (termCmd) termCmd.textContent = panel.getAttribute("data-cmd") || "";
    if (termStatus) {
      termStatus.setAttribute("data-state", "idle");
      termStatus.textContent = "idle";
    }
    if (termOut) {
      termOut.classList.add("is-idle");
      termOut.innerHTML = 'Press Run to execute ' + fileName + '<span class="term-cursor" aria-hidden="true"></span>';
    }
    if (termMetrics) {
      renderMetrics(panel);
      termMetrics.classList.add("is-hidden");
    }
    if (runBtn) {
      runBtn.disabled = false;
      runBtn.textContent = "▶ Run";
    }
  }

  function runActiveFile(key) {
    clearRunTimers();
    const panel = getActivePanel(key);
    if (!panel) return;
    const fileName = panel.getAttribute("data-file") || "main.jt";
    const lines = (panel.getAttribute("data-out") || "").split("\n");

    if (termArea) termArea.classList.remove("is-collapsed");
    if (termCmd) termCmd.textContent = panel.getAttribute("data-cmd") || "";
    if (termStatus) {
      termStatus.setAttribute("data-state", "running");
      termStatus.textContent = "running";
    }
    if (termMetrics) {
      renderMetrics(panel);
      termMetrics.classList.add("is-hidden");
    }
    if (runBtn) {
      runBtn.disabled = true;
      runBtn.textContent = "Running...";
    }
    if (termOut) {
      termOut.classList.remove("is-idle");
      termOut.innerHTML = 'compiling ' + fileName + '...<span class="term-cursor" aria-hidden="true"></span>';
    }

    let delay = 150;
    const shown = [];
    lines.forEach((line, idx) => {
      runTimers.push(
        setTimeout(() => {
          shown.push(line);
          if (termOut) {
            termOut.textContent = shown.join("\n");
            if (idx < lines.length - 1) {
              const cur = document.createElement("span");
              cur.className = "term-cursor";
              cur.setAttribute("aria-hidden", "true");
              termOut.appendChild(cur);
            }
          }
        }, delay),
      );
      delay += 120;
    });

    runTimers.push(
      setTimeout(() => {
        if (termStatus) {
          termStatus.setAttribute("data-state", "ok");
          termStatus.textContent = "ok";
        }
        if (termMetrics) termMetrics.classList.remove("is-hidden");
        if (runBtn) {
          runBtn.disabled = false;
          runBtn.textContent = "▶ Run";
        }
      }, delay - 30),
    );
  }

  let activeFileKey = "http";
  if (editorTabs.length > 0) {
    editorTabs.forEach((tab) => {
      tab.addEventListener("click", () => {
        activeFileKey = tab.getAttribute("data-file-tab");
        editorTabs.forEach((t) => t.setAttribute("aria-selected", t === tab ? "true" : "false"));
        setIdleState(activeFileKey);
      });
    });
    if (runBtn) {
      runBtn.addEventListener("click", () => runActiveFile(activeFileKey));
    }
  }

  /* Generic editorial tab switchers */
  function wireTabs(tabAttr, viewAttr, onSwitch) {
    const tabs = document.querySelectorAll("[" + tabAttr + "]");
    const views = document.querySelectorAll("[" + viewAttr + "]");
    tabs.forEach((tab) => {
      tab.addEventListener("click", () => {
        const key = tab.getAttribute(tabAttr);
        tabs.forEach((t) => t.setAttribute("aria-selected", t === tab ? "true" : "false"));
        views.forEach((v) => {
          const active = v.getAttribute(viewAttr) === key;
          v.style.display = active ? "block" : "none";
          if (active && onSwitch) onSwitch(v);
        });
      });
    });
  }

  function replayLanes(container) {
    container.querySelectorAll(".lane-bar").forEach((bar) => {
      bar.style.animation = "none";
      void bar.offsetWidth;
      bar.style.animation = "";
    });
  }

  wireTabs("data-bench-tab", "data-bench-view");
  wireTabs("data-own-tab", "data-own-view");
  wireTabs("data-err-tab", "data-err-view");
  wireTabs("data-async-tab", "data-async-view", replayLanes);
  wireTabs("data-std-tab", "data-std-view");

  document.querySelectorAll("[data-replay-async]").forEach((btn) => {
    btn.addEventListener("click", () => {
      const box = btn.closest("[data-async-view]");
      if (box) replayLanes(box);
    });
  });

  /* Interactive CLI commands */
  const cliMap = {
    build: "$ jolt build --release\n✓ compiled 14 modules in 0.42s\n✓ dist/app (102 KB · stripped)",
    test: "$ jolt test --check-memory\n✓ 48 passed in 118ms (0 leaks)",
    fmt: "$ jolt fmt\n✓ formatted 14 files in 9ms",
    init: "$ jolt init my-api\n✓ created my-api/jolt.json\n✓ created my-api/src/main.jt",
    check: "$ jolt check\n✓ checked 14 modules in 18ms (0 errors)",
  };
  const cliOut = document.getElementById("cli-out");
  document.querySelectorAll("[data-cli]").forEach((btn) => {
    btn.addEventListener("click", () => {
      const k = btn.getAttribute("data-cli");
      document.querySelectorAll("[data-cli]").forEach((b) => b.setAttribute("aria-selected", b === btn ? "true" : "false"));
      if (cliOut && cliMap[k]) cliOut.textContent = cliMap[k];
    });
  });

  /* Search modal */
  const searchBackdrop = document.getElementById("search-backdrop");
  const searchInput = document.getElementById("search-input");
  const searchResults = document.getElementById("search-results");
  const searchTrigger = document.getElementById("search-trigger");
  const searchClose = document.getElementById("search-close");
  const searchKbd = document.getElementById("search-kbd");
  const baseUrl = root.getAttribute("data-base") || "./";
  let searchIndex = null;
  let activeResult = 0;

  if (searchKbd) {
    const isApple = /Mac|iPhone|iPad|iPod/i.test(navigator.platform || navigator.userAgent || "");
    searchKbd.textContent = isApple ? "⌘K" : "Ctrl K";
  }

  async function ensureSearchIndex() {
    if (searchIndex !== null) return searchIndex;
    if (Array.isArray(window.__JOLT_SEARCH__)) {
      searchIndex = window.__JOLT_SEARCH__;
      return searchIndex;
    }
    try {
      const res = await fetch(baseUrl + "search-index.json");
      if (res.ok) {
        const data = await res.json();
        if (Array.isArray(data)) {
          searchIndex = data;
          return searchIndex;
        }
      }
    } catch {}
    return [];
  }

  function renderSearch(query) {
    if (!searchResults || !searchIndex) return;
    const q = query.trim().toLowerCase();
    const matches = !q
      ? searchIndex.slice(0, 8)
      : searchIndex
          .map((item) => {
            const title = (item.title || "").toLowerCase();
            const headings = (item.headings || "").toLowerCase();
            const text = ((item.section || "") + " " + headings + " " + (item.excerpt || "")).toLowerCase();
            let score = 0;
            if (title.includes(q)) score += 10;
            if (headings.includes(q)) score += 5;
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
          '<a class="search-result' + (idx === 0 ? " selected" : "") + '" href="' + esc(baseUrl + m.url) + '">' +
          '<span class="search-result-title">' + esc(m.title) + "</span>" +
          '<span class="search-result-meta">' + esc(m.section) + " · " + esc(m.excerpt) + "</span>" +
          "</a>",
      )
      .join("");
  }

  async function openSearch() {
    if (!searchBackdrop || !searchInput) return;
    searchBackdrop.classList.add("open");
    searchInput.value = "";
    searchInput.focus();
    requestAnimationFrame(() => searchInput.focus());
    const idx = await ensureSearchIndex();
    if (searchIndex === null) searchIndex = idx;
    renderSearch(searchInput.value);
  }

  function closeSearch() {
    if (searchBackdrop) searchBackdrop.classList.remove("open");
  }

  if (searchTrigger) searchTrigger.addEventListener("click", openSearch);
  if (searchClose) searchClose.addEventListener("click", closeSearch);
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
        items[activeResult].scrollIntoView({ block: "nearest" });
      } else if (e.key === "ArrowUp" && items.length) {
        e.preventDefault();
        activeResult = (activeResult - 1 + items.length) % items.length;
        items.forEach((el, i) => el.classList.toggle("selected", i === activeResult));
        items[activeResult].scrollIntoView({ block: "nearest" });
      } else if (e.key === "Enter" && items[activeResult]) {
        e.preventDefault();
        window.location.href = items[activeResult].getAttribute("href");
      }
    });
  }

  window.addEventListener(
    "keydown",
    (e) => {
      const isK = e.code === "KeyK" || (typeof e.key === "string" && e.key.toLowerCase() === "k");
      if ((e.metaKey || e.ctrlKey) && !e.altKey && isK) {
        e.preventDefault();
        e.stopPropagation();
        if (searchBackdrop && searchBackdrop.classList.contains("open")) closeSearch();
        else openSearch();
      } else if (e.key === "Escape" && searchBackdrop && searchBackdrop.classList.contains("open")) {
        e.preventDefault();
        closeSearch();
      } else if (
        e.key === "/" &&
        !e.metaKey &&
        !e.ctrlKey &&
        !e.altKey &&
        document.activeElement?.tagName !== "INPUT" &&
        document.activeElement?.tagName !== "TEXTAREA" &&
        !document.activeElement?.isContentEditable
      ) {
        e.preventDefault();
        openSearch();
      }
    },
    { capture: true },
  );

  /* Docs scroll shell & TOC scroll-spy */
  const docsScroll = document.getElementById("docs-scroll");
  if (docsScroll) {
    if (!document.activeElement || document.activeElement === document.body) {
      docsScroll.focus({ preventScroll: true });
    }
    const activeSidebarLink = document.querySelector(".docs-sidebar a.active");
    if (activeSidebarLink) {
      activeSidebarLink.scrollIntoView({ block: "nearest" });
    }
  }

  const tocLinks = Array.from(document.querySelectorAll(".toc-list a"));
  if (tocLinks.length > 0) {
    const headings = tocLinks
      .map((a) => document.getElementById(a.getAttribute("href").slice(1)))
      .filter(Boolean);
    const setActiveToc = (id) => {
      tocLinks.forEach((a) => a.classList.toggle("active", a.getAttribute("href") === "#" + id));
    };
    const updateActiveToc = () => {
      if (headings.length === 0) return;
      const topEdge = docsScroll ? docsScroll.getBoundingClientRect().top : 56;
      const atBottom = docsScroll
        ? docsScroll.scrollTop + docsScroll.clientHeight >= docsScroll.scrollHeight - 8
        : window.scrollY + window.innerHeight >= document.documentElement.scrollHeight - 8;
      if (atBottom) {
        setActiveToc(headings[headings.length - 1].id);
        return;
      }
      let current = headings[0].id;
      for (const h of headings) {
        if (h.getBoundingClientRect().top <= topEdge + 96) current = h.id;
        else break;
      }
      setActiveToc(current);
    };
    let tocRaf = 0;
    const onTocScroll = () => {
      if (tocRaf) return;
      tocRaf = requestAnimationFrame(() => {
        tocRaf = 0;
        updateActiveToc();
      });
    };
    (docsScroll || window).addEventListener("scroll", onTocScroll, { passive: true });
    tocLinks.forEach((a) => {
      a.addEventListener("click", () => setActiveToc(a.getAttribute("href").slice(1)));
    });
    updateActiveToc();
  }

  /* Workload Explorer */
  const explorer = document.getElementById("bench-explorer");
  const benchData = window.__JOLT_BENCHMARKS__;
  if (explorer && benchData && Array.isArray(benchData.workloads)) {
    const rail = document.getElementById("exp-rail");
    const nameEl = document.getElementById("exp-name");
    const metaEl = document.getElementById("exp-meta");
    const descEl = document.getElementById("exp-desc");
    const sourcesEl = document.getElementById("exp-sources");
    const barLabelEl = document.getElementById("exp-bar-label");
    const barSummaryEl = document.getElementById("exp-bar-summary");
    const barsEl = document.getElementById("exp-bars");
    const latHdrEl = document.getElementById("exp-lat-hdr");
    const tbodyEl = document.getElementById("exp-tbody");
    const tierBtns = Array.from(explorer.querySelectorAll("[data-exp-tier]"));
    const metricBtns = Array.from(explorer.querySelectorAll("[data-exp-metric]"));

    let activeTier = "all";
    let activeMetric = "time";
    let activeId = benchData.workloads[0].id;

    function fmtNum(v) {
      return Number(v).toLocaleString("en-US", {
        minimumFractionDigits: 2,
        maximumFractionDigits: 2,
      });
    }

    function isJoltLang(lang) {
      return lang === "Jolt" || lang.startsWith("Jolt ");
    }

    function filteredWorkloads() {
      if (activeTier === "all") return benchData.workloads;
      return benchData.workloads.filter((w) => w.tier === activeTier);
    }

    function renderRail() {
      const list = filteredWorkloads();
      if (!list.some((w) => w.id === activeId) && list.length > 0) {
        activeId = list[0].id;
      }
      rail.innerHTML = list
        .map((w) => {
          const jolt = w.rows.find((r) => isJoltLang(r.lang));
          const rank = jolt ? jolt.rank : 0;
          const selected = w.id === activeId ? "true" : "false";
          return (
            '<button type="button" class="explorer-item" role="tab" data-exp-id="' +
            esc(w.id) +
            '" aria-selected="' +
            selected +
            '">' +
            '<span class="explorer-item-name">' +
            esc(w.id) +
            "</span>" +
            '<span class="explorer-item-rank' +
            (rank === 1 ? " is-win" : "") +
            '">#' +
            rank +
            "</span></button>"
          );
        })
        .join("");
    }

    function renderDetail() {
      const w = benchData.workloads.find((item) => item.id === activeId) || benchData.workloads[0];
      if (!w) return;
      const jolt = w.rows.find((r) => isJoltLang(r.lang));

      nameEl.textContent = w.id;
      metaEl.textContent = w.tier;
      descEl.textContent = w.description;
      if (sourcesEl) {
        const prefix = w.tier + "_";
        const slug = w.id.startsWith(prefix) ? w.id.slice(prefix.length) : w.id;
        const base = "https://github.com/WRTH-HQ/jolt/blob/main/bench/" + encodeURIComponent(w.tier) + "/" + encodeURIComponent(slug) + "/" + encodeURIComponent(slug);
        const langs = [
          ["Jolt", "jt"],
          ["C", "c"],
          ["Rust", "rs"],
          ["Go", "go"],
        ];
        sourcesEl.innerHTML =
          '<span class="explorer-sources-label">Source:</span> ' +
          langs
            .map(([label, ext]) => '<a href="' + base + "." + ext + '" target="_blank" rel="noopener noreferrer">' + label + "</a>")
            .join(" · ");
      }

      const isRam = activeMetric === "ram";
      const key = isRam ? "ram_mb" : "time_ms";
      const unit = isRam ? " MB" : " ms";
      const sorted = w.rows.slice().sort((a, b) => a[key] - b[key]);
      const bestVal = sorted[0][key];
      const maxVal = Math.max(...sorted.map((r) => r[key]), 0.01);
      const joltIdx = sorted.findIndex((r) => isJoltLang(r.lang));
      const joltMetricRank = joltIdx >= 0 ? joltIdx + 1 : 0;
      const ratio = jolt && bestVal > 0 ? jolt[key] / bestVal : 1;

      barLabelEl.textContent = isRam
        ? "Peak RAM (MB) · lower is better"
        : "Median time (ms) · lower is better";
      barSummaryEl.innerHTML =
        joltMetricRank === 1
          ? "<strong>Jolt #1</strong>" + (isRam ? " lowest RAM" : " fastest")
          : "<strong>Jolt #" +
            joltMetricRank +
            "</strong> · " +
            ratio.toFixed(2) +
            "× of #1";

      barsEl.innerHTML = sorted
        .map((r) => {
          const pct = Math.max(4, (r[key] / maxVal) * 100);
          return (
            '<div class="exp-row' +
            (isJoltLang(r.lang) ? " is-jolt" : "") +
            '">' +
            '<div class="exp-lang">' +
            esc(r.lang) +
            "</div>" +
            '<div class="exp-track"><div class="exp-fill" style="width:' +
            pct.toFixed(1) +
            '%"></div></div>' +
            '<div class="exp-val">' +
            fmtNum(r[key]) +
            unit +
            "</div></div>"
          );
        })
        .join("");

    function fmtCpu(raw) {
      const m = String(raw).match(/^([^\s(]+)\s*\(([^)]+)\)$/);
      if (!m) return esc(raw);
      return esc(m[1]) + '<span class="cell-sub">' + esc(m[2]) + "</span>";
    }

    function fmtLatency(raw) {
      const parts = String(raw).split(" / ");
      if (parts.length === 4) {
        return esc(parts[0] + " / " + parts[1]) + '<span class="cell-sub">' + esc(parts[2] + " / " + parts[3]) + "</span>";
      }
      return esc(raw);
    }

      if (latHdrEl) {
        const sample = w.rows[0] ? String(w.rows[0].latency || "") : "";
        const latParts = sample.split(" / ").length;
        if (latParts === 4) {
          latHdrEl.innerHTML = 'Latency<span class="cell-sub">p50/p95 · p99/p99.9</span>';
        } else if (latParts === 3) {
          latHdrEl.innerHTML = 'Latency<span class="cell-sub">p50 / p95 / p99</span>';
        } else {
          latHdrEl.textContent = "Latency";
        }
      }

      tbodyEl.innerHTML = w.rows
        .map(
          (r) =>
            '<tr' +
            (isJoltLang(r.lang) ? ' class="is-jolt"' : "") +
            ">" +
            '<td class="num">#' +
            r.rank +
            "</td>" +
            "<td>" +
            esc(r.lang) +
            "</td>" +
            '<td class="num">' +
            fmtNum(r.time_ms) +
            " ms</td>" +
            '<td class="num">' +
            fmtNum(r.ram_mb) +
            " MB</td>" +
            '<td class="num">' +
            esc(r.throughput) +
            "</td>" +
            '<td class="num">' +
            fmtCpu(r.cpu) +
            "</td>" +
            '<td class="num">' +
            fmtLatency(r.latency) +
            "</td>" +
            '<td class="num">' +
            esc(r.dropped) +
            "/" +
            esc(r.errors) +
            "</td></tr>",
        )
        .join("");
    }

    function selectWorkload(id, updateHash) {
      activeId = id;
      rail.querySelectorAll(".explorer-item").forEach((btn) => {
        btn.setAttribute("aria-selected", btn.getAttribute("data-exp-id") === id ? "true" : "false");
      });
      renderDetail();
      if (updateHash && window.history && window.history.replaceState) {
        window.history.replaceState(null, "", "#" + id);
      }
    }

    rail.addEventListener("click", (e) => {
      const btn = e.target.closest("[data-exp-id]");
      if (!btn) return;
      selectWorkload(btn.getAttribute("data-exp-id"), true);
    });

    tierBtns.forEach((btn) => {
      btn.addEventListener("click", () => {
        activeTier = btn.getAttribute("data-exp-tier");
        tierBtns.forEach((b) => b.setAttribute("aria-selected", b === btn ? "true" : "false"));
        renderRail();
        renderDetail();
      });
    });

    metricBtns.forEach((btn) => {
      btn.addEventListener("click", () => {
        activeMetric = btn.getAttribute("data-exp-metric");
        metricBtns.forEach((b) => b.setAttribute("aria-selected", b === btn ? "true" : "false"));
        renderDetail();
      });
    });

    explorer.addEventListener("keydown", (e) => {
      if (e.key !== "ArrowDown" && e.key !== "ArrowUp") return;
      const list = filteredWorkloads();
      if (!list.length) return;
      e.preventDefault();
      const idx = Math.max(0, list.findIndex((w) => w.id === activeId));
      const nextIdx = e.key === "ArrowDown" ? (idx + 1) % list.length : (idx - 1 + list.length) % list.length;
      selectWorkload(list[nextIdx].id, true);
      const activeBtn = rail.querySelector('[data-exp-id="' + list[nextIdx].id + '"]');
      if (activeBtn) {
        activeBtn.focus({ preventScroll: true });
        activeBtn.scrollIntoView({ block: "nearest", inline: "nearest" });
      }
    });

    const initialHash = window.location.hash ? window.location.hash.slice(1) : "";
    if (initialHash && benchData.workloads.some((w) => w.id === initialHash)) {
      activeId = initialHash;
      renderRail();
      renderDetail();
    }
  }
})();
