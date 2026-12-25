/* B3 Harness — minimal vanilla JS progressive enhancements.
 * Zero dependencies. All essential content remains readable without JS.
 */
(function () {
  "use strict";

  var root = document.documentElement;
  var THEME_KEY = "b3-site-theme";
  var reducedMotion =
    window.matchMedia && window.matchMedia("(prefers-reduced-motion: reduce)").matches;

  /* 1. Theme toggle */
  var themeBtn = document.getElementById("theme-toggle");
  function applyTheme(theme) {
    var next = theme === "light" ? "light" : "dark";
    root.setAttribute("data-theme", next);
    if (themeBtn) {
      themeBtn.setAttribute("aria-pressed", String(next === "light"));
      themeBtn.setAttribute(
        "aria-label",
        next === "light" ? "Switch to dark theme" : "Switch to light theme"
      );
    }
  }
  applyTheme(root.getAttribute("data-theme") || "dark");
  if (themeBtn) {
    themeBtn.addEventListener("click", function () {
      var next = root.getAttribute("data-theme") === "light" ? "dark" : "light";
      applyTheme(next);
      try { localStorage.setItem(THEME_KEY, next); } catch (_e) {}
    });
  }

  /* 2. Mobile navigation drawer */
  var menuBtn = document.getElementById("menu-toggle");
  var mobileNav = document.getElementById("mobile-nav");
  if (menuBtn && mobileNav) {
    function setMenu(open) {
      mobileNav.classList.toggle("is-open", open);
      menuBtn.setAttribute("aria-expanded", String(open));
      menuBtn.setAttribute(
        "aria-label",
        open ? "Close navigation menu" : "Open navigation menu"
      );
    }
    menuBtn.addEventListener("click", function () {
      setMenu(!mobileNav.classList.contains("is-open"));
    });
    mobileNav.addEventListener("click", function (ev) {
      if (ev.target && ev.target.closest("a")) setMenu(false);
    });
    document.addEventListener("keydown", function (ev) {
      if (ev.key === "Escape" && mobileNav.classList.contains("is-open")) {
        setMenu(false);
        menuBtn.focus();
      }
    });
  }

  /* 3. Cursor-responsive spotlight lighting on key frames */
  if (!reducedMotion && window.matchMedia && window.matchMedia("(pointer: fine)").matches) {
    document.querySelectorAll(".spotlight").forEach(function (el) {
      el.addEventListener("pointermove", function (ev) {
        var rect = el.getBoundingClientRect();
        el.style.setProperty("--mx", (ev.clientX - rect.left).toFixed(1) + "px");
        el.style.setProperty("--my", (ev.clientY - rect.top).toFixed(1) + "px");
      });
    });
  }

  /* 4. Signature 3-Layer Canonical Lifecycle Visualizer */
  var lcFrame = document.getElementById("lifecycle-viz");
  if (lcFrame) {
    var layerTabs = Array.prototype.slice.call(lcFrame.querySelectorAll("[data-layer-tab]"));
    var layerPanels = Array.prototype.slice.call(lcFrame.querySelectorAll(".lc-layer-panel"));
    var cycleBtn = document.getElementById("lc-cycle-toggle");
    var activeLayer = "core";
    var paused = reducedMotion;
    var timer = null;
    var drawerOpen = false;
    var layerState = {};

    layerPanels.forEach(function (lp) {
      var key = lp.getAttribute("data-layer");
      var nodes = Array.prototype.slice.call(lp.querySelectorAll(".lc-node"));
      var panels = Array.prototype.slice.call(lp.querySelectorAll(".lc-stage-panel"));
      var order = nodes.map(function (n) { return n.getAttribute("data-stage"); });
      var startIdx = key === "core" ? 4 : 0; /* Layer A highlights Verify by default */
      layerState[key] = {
        nodes: nodes,
        panels: panels,
        order: order,
        activeIdx: startIdx
      };

      panels.forEach(function (p) {
        var det = p.querySelector(".lc-details");
        if (det) {
          det.addEventListener("toggle", function () {
            if (!p.hidden) drawerOpen = det.open;
          });
        }
      });
    });

    function renderStage(layerKey, idx) {
      var st = layerState[layerKey];
      if (!st || !st.order.length) return;
      st.activeIdx = (idx + st.order.length) % st.order.length;
      var activeStage = st.order[st.activeIdx];

      st.nodes.forEach(function (node, i) {
        var isActive = i === st.activeIdx;
        var isComplete = layerKey === "core" && i < st.activeIdx;
        node.classList.toggle("is-active", isActive);
        node.classList.toggle("is-complete", isComplete);
        node.setAttribute("aria-selected", String(isActive));
        node.setAttribute("tabindex", isActive ? "0" : "-1");
        if (layerKey === "core") {
          var tag = node.querySelector(".lc-node-tag");
          if (tag) {
            tag.textContent = isActive ? "ACTIVE" : (isComplete ? "VERIFIED" : "QUEUED");
          }
        }
      });

      st.panels.forEach(function (panel) {
        var match = panel.getAttribute("data-stage-panel") === activeStage;
        panel.hidden = !match;
        if (match) {
          var det = panel.querySelector(".lc-details");
          if (det && det.open !== drawerOpen) det.open = drawerOpen;
        }
      });
    }

    function updateCycleBtn() {
      var isCore = activeLayer === "core";
      lcFrame.classList.toggle("is-paused", paused || !isCore);
      if (cycleBtn) {
        cycleBtn.hidden = !isCore;
        cycleBtn.setAttribute("aria-pressed", String(paused));
        cycleBtn.textContent = paused ? "Play cycle" : "Pause cycle";
      }
    }

    function stopTimer() {
      if (timer) { window.clearInterval(timer); timer = null; }
    }
    function startTimer() {
      stopTimer();
      if (!paused && activeLayer === "core") {
        timer = window.setInterval(function () {
          renderStage("core", layerState.core.activeIdx + 1);
        }, 3800);
      }
    }

    function selectLayer(layerKey, focusTab) {
      if (!layerState[layerKey]) return;
      activeLayer = layerKey;
      if (layerKey !== "core") {
        paused = true;
        stopTimer();
      }
      layerTabs.forEach(function (tab) {
        var sel = tab.getAttribute("data-layer-tab") === layerKey;
        tab.setAttribute("aria-selected", String(sel));
        tab.setAttribute("tabindex", sel ? "0" : "-1");
        if (sel && focusTab) tab.focus();
      });
      layerPanels.forEach(function (lp) {
        lp.hidden = lp.getAttribute("data-layer") !== layerKey;
      });
      renderStage(layerKey, layerState[layerKey].activeIdx);
      updateCycleBtn();
    }

    layerTabs.forEach(function (tab, idx) {
      tab.addEventListener("click", function () {
        selectLayer(tab.getAttribute("data-layer-tab"), false);
      });
      tab.addEventListener("keydown", function (ev) {
        var next = -1;
        if (ev.key === "ArrowRight") next = (idx + 1) % layerTabs.length;
        if (ev.key === "ArrowLeft") next = (idx - 1 + layerTabs.length) % layerTabs.length;
        if (ev.key === "Home") next = 0;
        if (ev.key === "End") next = layerTabs.length - 1;
        if (next >= 0) {
          ev.preventDefault();
          selectLayer(layerTabs[next].getAttribute("data-layer-tab"), true);
        }
      });
    });

    Object.keys(layerState).forEach(function (layerKey) {
      var st = layerState[layerKey];
      st.nodes.forEach(function (node, idx) {
        node.addEventListener("click", function () {
          if (layerKey === "core") {
            paused = true;
            stopTimer();
            updateCycleBtn();
          }
          renderStage(layerKey, idx);
        });
        node.addEventListener("keydown", function (ev) {
          var next = -1;
          if (ev.key === "ArrowRight") next = (idx + 1) % st.nodes.length;
          if (ev.key === "ArrowLeft") next = (idx - 1 + st.nodes.length) % st.nodes.length;
          if (ev.key === "Home") next = 0;
          if (ev.key === "End") next = st.nodes.length - 1;
          if (next >= 0) {
            ev.preventDefault();
            if (layerKey === "core") {
              paused = true;
              stopTimer();
              updateCycleBtn();
            }
            renderStage(layerKey, next);
            st.nodes[next].focus();
          }
        });
      });
      renderStage(layerKey, st.activeIdx);
    });

    if (cycleBtn) {
      cycleBtn.addEventListener("click", function () {
        if (activeLayer !== "core") return;
        paused = !paused;
        updateCycleBtn();
        if (paused) stopTimer(); else startTimer();
      });
    }

    selectLayer("core", false);
    startTimer();
  }

  /* 5. Interactive 8-Node Architecture Graph */
  var archShell = document.getElementById("arch-shell");
  if (archShell) {
    var archNodes = Array.prototype.slice.call(archShell.querySelectorAll(".arch-node"));
    var archEdges = Array.prototype.slice.call(archShell.querySelectorAll("[data-from][data-to]"));
    var archDetails = Array.prototype.slice.call(archShell.querySelectorAll(".arch-detail-item"));

    function selectArchNode(nodeId) {
      var connected = {};
      connected[nodeId] = true;
      archEdges.forEach(function (edge) {
        var f = edge.getAttribute("data-from");
        var t = edge.getAttribute("data-to");
        var hit = f === nodeId || t === nodeId;
        edge.classList.toggle("is-highlighted", hit);
        edge.classList.toggle("is-dimmed", !hit);
        if (hit) { connected[f] = true; connected[t] = true; }
      });
      archNodes.forEach(function (n) {
        var id = n.getAttribute("data-node");
        var sel = id === nodeId;
        var rel = !!connected[id] && !sel;
        n.classList.toggle("is-selected", sel);
        n.classList.toggle("is-connected", rel);
        n.classList.toggle("is-dimmed", !connected[id]);
        n.setAttribute("aria-pressed", String(sel));
      });
      archDetails.forEach(function (d) {
        d.hidden = d.getAttribute("data-detail") !== nodeId;
      });
    }

    archNodes.forEach(function (n, idx) {
      n.addEventListener("click", function () {
        selectArchNode(n.getAttribute("data-node"));
      });
      n.addEventListener("keydown", function (ev) {
        if (ev.key === "Enter" || ev.key === " ") {
          ev.preventDefault();
          selectArchNode(n.getAttribute("data-node"));
        } else if (ev.key === "ArrowRight" || ev.key === "ArrowDown") {
          ev.preventDefault();
          archNodes[(idx + 1) % archNodes.length].focus();
        } else if (ev.key === "ArrowLeft" || ev.key === "ArrowUp") {
          ev.preventDefault();
          archNodes[(idx - 1 + archNodes.length) % archNodes.length].focus();
        }
      });
    });

    selectArchNode("orchestration");
  }

  /* 6. Interactive 7-Workflow Terminal + Generic Tab Groups */
  document.querySelectorAll("[data-tab-group]").forEach(function (group) {
    var tabs = Array.prototype.slice.call(group.querySelectorAll('[role="tab"]'));
    var panels = Array.prototype.slice.call(group.querySelectorAll('[role="tabpanel"]'));
    if (!tabs.length || !panels.length) return;

    function selectTab(target, focusTab) {
      var id = target.getAttribute("aria-controls");
      tabs.forEach(function (t) {
        var sel = t === target;
        t.setAttribute("aria-selected", String(sel));
        t.setAttribute("tabindex", sel ? "0" : "-1");
      });
      panels.forEach(function (p) { p.hidden = p.id !== id; });
      var docLink = group.querySelector("[data-wf-doc-link]");
      if (docLink && target.getAttribute("data-doc-href")) {
        docLink.setAttribute("href", target.getAttribute("data-doc-href"));
        docLink.textContent = target.getAttribute("data-doc-label") || "View spec";
      }
      var copyBtn = group.querySelector("[data-wf-copy]");
      if (copyBtn && target.getAttribute("data-copy-id")) {
        copyBtn.setAttribute("data-copy-target", target.getAttribute("data-copy-id"));
      }
      if (focusTab) target.focus();
    }

    selectTab(tabs[0], false);
    tabs.forEach(function (tab, idx) {
      tab.addEventListener("click", function () { selectTab(tab, false); });
      tab.addEventListener("keydown", function (ev) {
        var next = -1;
        if (ev.key === "ArrowRight" || ev.key === "ArrowDown") next = (idx + 1) % tabs.length;
        if (ev.key === "ArrowLeft" || ev.key === "ArrowUp") next = (idx - 1 + tabs.length) % tabs.length;
        if (ev.key === "Home") next = 0;
        if (ev.key === "End") next = tabs.length - 1;
        if (next >= 0) { ev.preventDefault(); selectTab(tabs[next], true); }
      });
    });
  });

  /* 7. Commands Category Filter */
  var filterBtns = Array.prototype.slice.call(document.querySelectorAll(".filter-btn"));
  var cmdRows = Array.prototype.slice.call(document.querySelectorAll(".cmd-row"));
  if (filterBtns.length && cmdRows.length) {
    filterBtns.forEach(function (btn) {
      btn.addEventListener("click", function () {
        var cat = btn.getAttribute("data-filter") || "all";
        filterBtns.forEach(function (b) { b.setAttribute("aria-pressed", String(b === btn)); });
        cmdRows.forEach(function (row) {
          row.hidden = cat !== "all" && row.getAttribute("data-category") !== cat;
        });
      });
    });
  }

  /* 8. Copy Buttons */
  var statusRegion = document.getElementById("copy-status");
  function fallbackCopy(text) {
    var ta = document.createElement("textarea");
    ta.value = text;
    ta.setAttribute("readonly", "");
    ta.style.position = "fixed";
    ta.style.top = "-9999px";
    document.body.appendChild(ta);
    ta.select();
    var ok = false;
    try { ok = document.execCommand("copy"); } catch (_e) { ok = false; }
    document.body.removeChild(ta);
    return ok;
  }

  document.querySelectorAll(".copy-btn").forEach(function (btn) {
    var orig = btn.textContent;
    btn.addEventListener("click", function () {
      var targetId = btn.getAttribute("data-copy-target");
      var el = targetId ? document.getElementById(targetId) : null;
      if (!el) return;
      var text = (el.getAttribute("data-copy-text") || el.textContent || "").trim();
      function done(ok) {
        btn.classList.toggle("is-copied", ok);
        btn.textContent = ok ? "Copied" : "Failed";
        if (statusRegion) {
          statusRegion.textContent = ok
            ? "Copied command snippet to clipboard."
            : "Copy failed. Please copy manually.";
        }
        window.setTimeout(function () {
          btn.classList.remove("is-copied");
          btn.textContent = orig;
        }, 1800);
      }
      if (navigator.clipboard && navigator.clipboard.writeText) {
        navigator.clipboard.writeText(text).then(
          function () { done(true); },
          function () { done(fallbackCopy(text)); }
        );
      } else {
        done(fallbackCopy(text));
      }
    });
  });

  /* 9. Subtle Scroll-Triggered Reveals */
  var reveals = document.querySelectorAll(".reveal");
  if (reveals.length && !reducedMotion && "IntersectionObserver" in window) {
    var io = new IntersectionObserver(
      function (entries) {
        entries.forEach(function (entry) {
          if (entry.isIntersecting) {
            entry.target.classList.add("is-visible");
            io.unobserve(entry.target);
          }
        });
      },
      { threshold: 0.08, rootMargin: "0px 0px -32px 0px" }
    );
    reveals.forEach(function (el) { io.observe(el); });
  } else {
    reveals.forEach(function (el) { el.classList.add("is-visible"); });
  }
})();
