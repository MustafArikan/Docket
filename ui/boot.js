// Apply saved appearance before the first paint so the window never flashes the default palette.
(() => {
  "use strict";
  try {
    const root = document.documentElement;
    if (localStorage.getItem("docket.light") === "true") root.dataset.theme = "light";
    const palette = localStorage.getItem("docket.palette");
    if (palette === "amber" || palette === "signal" || palette === "moss") root.dataset.palette = palette;
  } catch {}
})();
