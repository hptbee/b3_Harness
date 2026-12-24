/* B3 Harness — minimal vanilla JS progressive enhancements.
 * Core content and navigation remain fully readable without JavaScript.
 */
(function () {
  "use strict";

  var root = document.documentElement;
  var THEME_KEY = "b3-site-theme";

  /* Theme toggle */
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
      var current = root.getAttribute("data-theme") === "light" ? "light" : "dark";
      var next = current === "light" ? "dark" : "light";
      applyTheme(next);
      try {
        localStorage.setItem(THEME_KEY, next);
      } catch (_err) {
        /* Storage unavailable in restricted browsing modes. */
      }
    });
  }

  /* Mobile navigation drawer */
  var menuBtn = document.getElementById("menu-toggle");
  var mobileNav = document.getElementById("mobile-nav");
  if (menuBtn && mobileNav) {
    function setMenuOpen(open) {
      mobileNav.classList.toggle("is-open", open);
      menuBtn.setAttribute("aria-expanded", String(open));
      menuBtn.setAttribute(
        "aria-label",
        open ? "Close navigation menu" : "Open navigation menu"
      );
    }

    menuBtn.addEventListener("click", function () {
      setMenuOpen(!mobileNav.classList.contains("is-open"));
    });

    mobileNav.addEventListener("click", function (ev) {
      if (ev.target && ev.target.closest("a")) {
        setMenuOpen(false);
      }
    });

    document.addEventListener("keydown", function (ev) {
      if (ev.key === "Escape" && mobileNav.classList.contains("is-open")) {
        setMenuOpen(false);
        menuBtn.focus();
      }
    });
  }

  /* Quick Start tabs (progressive enhancement; all panels stay visible without JS) */
  var tabGroups = document.querySelectorAll("[data-tab-group]");
  tabGroups.forEach(function (group) {
    var tabs = Array.prototype.slice.call(group.querySelectorAll('[role="tab"]'));
    var panels = Array.prototype.slice.call(group.querySelectorAll('[role="tabpanel"]'));
    if (!tabs.length || !panels.length) return;

    function selectTab(targetTab, focusTab) {
      var targetId = targetTab.getAttribute("aria-controls");
      tabs.forEach(function (tab) {
        var selected = tab === targetTab;
        tab.setAttribute("aria-selected", String(selected));
        tab.setAttribute("tabindex", selected ? "0" : "-1");
      });
      panels.forEach(function (panel) {
        panel.hidden = panel.id !== targetId;
      });
      if (focusTab) targetTab.focus();
    }

    selectTab(tabs[0], false);

    tabs.forEach(function (tab, idx) {
      tab.addEventListener("click", function () {
        selectTab(tab, false);
      });
      tab.addEventListener("keydown", function (ev) {
        var nextIdx = -1;
        if (ev.key === "ArrowRight") nextIdx = (idx + 1) % tabs.length;
        if (ev.key === "ArrowLeft") nextIdx = (idx - 1 + tabs.length) % tabs.length;
        if (ev.key === "Home") nextIdx = 0;
        if (ev.key === "End") nextIdx = tabs.length - 1;
        if (nextIdx >= 0) {
          ev.preventDefault();
          selectTab(tabs[nextIdx], true);
        }
      });
    });
  });

  /* Commands category filter */
  var filterBtns = Array.prototype.slice.call(document.querySelectorAll(".filter-btn"));
  var cmdRows = Array.prototype.slice.call(document.querySelectorAll(".cmd-row"));
  if (filterBtns.length && cmdRows.length) {
    filterBtns.forEach(function (btn) {
      btn.addEventListener("click", function () {
        var cat = btn.getAttribute("data-filter") || "all";
        filterBtns.forEach(function (b) {
          b.setAttribute("aria-pressed", String(b === btn));
        });
        cmdRows.forEach(function (row) {
          var rowCat = row.getAttribute("data-category") || "";
          row.hidden = cat !== "all" && rowCat !== cat;
        });
      });
    });
  }

  /* Copy buttons for terminal snippets */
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
    try {
      ok = document.execCommand("copy");
    } catch (_err) {
      ok = false;
    }
    document.body.removeChild(ta);
    return ok;
  }

  document.querySelectorAll(".copy-btn").forEach(function (btn) {
    var origLabel = btn.textContent;
    btn.addEventListener("click", function () {
      var targetId = btn.getAttribute("data-copy-target");
      var el = targetId ? document.getElementById(targetId) : null;
      if (!el) return;
      var text = (el.textContent || "").trim();

      function mark(ok) {
        btn.classList.toggle("is-copied", ok);
        btn.textContent = ok ? "Copied" : "Failed";
        if (statusRegion) {
          statusRegion.textContent = ok
            ? "Command copied to clipboard."
            : "Copy failed. Please copy the command manually.";
        }
        window.setTimeout(function () {
          btn.classList.remove("is-copied");
          btn.textContent = origLabel;
        }, 1800);
      }

      if (navigator.clipboard && navigator.clipboard.writeText) {
        navigator.clipboard.writeText(text).then(
          function () { mark(true); },
          function () { mark(fallbackCopy(text)); }
        );
      } else {
        mark(fallbackCopy(text));
      }
    });
  });
})();
