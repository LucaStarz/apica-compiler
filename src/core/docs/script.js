(function () {
  var root = document.documentElement;
  var button = document.getElementById("theme");
  function store(value) { try { localStorage.setItem("apic-doc-theme", value); } catch (e) { /* not available */ } }
  button.addEventListener("click", function () {
    var theme = root.dataset.theme === "dark" ? "light" : "dark";
    root.dataset.theme = theme;
    store(theme);
  });

  var search = document.getElementById("search");
  var none = document.getElementById("none");
  // Only the declarations whose name (or the one of a member) holds the text stay visible.
  function filter() {
    var text = search.value.trim().toLowerCase();
    var found = 0;
    document.querySelectorAll("[data-names]").forEach(function (item) {
      item.hidden = text !== "" && item.dataset.names.indexOf(text) < 0;
      if (!item.hidden && item.tagName === "ARTICLE") found++;
    });
    document.querySelectorAll("[data-group]").forEach(function (group) {
      group.hidden = text !== "" && !group.querySelector("[data-names]:not([hidden])");
    });
    none.hidden = text === "" || found > 0;
  }
  search.addEventListener("input", filter);
  search.addEventListener("keydown", function (event) {
    if (event.key === "Escape") { search.value = ""; filter(); }
    if (event.key === "Enter") {
      var first = document.querySelector("nav li:not([hidden]) a");
      if (first && first.offsetParent !== null) location.hash = first.getAttribute("href");
    }
  });
  document.addEventListener("keydown", function (event) {
    if (event.key === "/" && document.activeElement !== search) { event.preventDefault(); search.focus(); }
  });
  // A link to a declaration hidden by the search shows everything again.
  window.addEventListener("hashchange", function () {
    var target = document.getElementById(decodeURIComponent(location.hash.slice(1)));
    if (target && target.offsetParent === null) { search.value = ""; filter(); target.scrollIntoView(); }
  });
  filter();
})();
