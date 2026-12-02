// Equivalence tables (docs/equivalence/): cell tooltips and row filters.
// Works with Material's instant navigation (document$) and without it.
(function () {
  function tip() {
    var t = document.getElementById("eq-tip");
    if (!t) { t = document.createElement("div"); t.id = "eq-tip"; t.setAttribute("role", "tooltip"); document.body.appendChild(t); }
    return t;
  }
  function show(c, x, y) {
    var t = tip(); t.textContent = c.dataset.tip; t.style.display = "block";
    var w = t.offsetWidth, h = t.offsetHeight;
    var px = x + 14, py = y + 14;
    if (px + w > innerWidth - 8) px = x - w - 14;
    if (py + h > innerHeight - 8) py = y - h - 14;
    t.style.left = Math.max(4, px) + "px"; t.style.top = Math.max(4, py) + "px";
  }
  function hide() { var t = document.getElementById("eq-tip"); if (t) t.style.display = "none"; }
  document.addEventListener("mousemove", function (e) {
    var c = e.target.closest && e.target.closest(".eq [data-tip]");
    if (c) show(c, e.clientX, e.clientY); else hide();
  });
  document.addEventListener("focusin", function (e) {
    var c = e.target.closest && e.target.closest(".eq [data-tip]");
    if (c) { var r = c.getBoundingClientRect(); show(c, r.right, r.bottom); } else hide();
  });
  function apply(root) {
    var q = (root.querySelector(".eq-q") || {}).value || "";
    q = q.toLowerCase();
    var gaps = (root.querySelector(".eq-gaps") || {}).checked;
    var src = (root.querySelector(".eq-src") || {}).value || "";
    root.querySelectorAll("tbody tr.r").forEach(function (tr) {
      var on = (!q || tr.textContent.toLowerCase().indexOf(q) >= 0) && !(gaps && tr.dataset.full === "1") && (!src || tr.dataset.src === src);
      tr.classList.toggle("hidden", !on);
    });
    // Hide source and group headings with no visible rows below them.
    root.querySelectorAll("tbody tr.src, tbody tr.grp").forEach(function (h) {
      var isSrc = h.classList.contains("src"), n = h.nextElementSibling, any = false;
      while (n && !n.classList.contains("src") && !(isSrc ? false : n.classList.contains("grp"))) {
        if (n.classList.contains("r") && !n.classList.contains("hidden")) { any = true; break; }
        n = n.nextElementSibling;
      }
      h.classList.toggle("hidden", !any);
    });
  }
  function init() {
    document.querySelectorAll(".eq[data-eq]").forEach(function (root) {
      if (root.dataset.ready) return;
      root.dataset.ready = "1";
      root.querySelectorAll(".eq-q, .eq-gaps, .eq-src").forEach(function (el) {
        el.addEventListener("input", function () { apply(root); });
      });
    });
  }
  if (window.document$ && window.document$.subscribe) window.document$.subscribe(init);
  else if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", init);
  else init();
})();
