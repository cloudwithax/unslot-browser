// Pauses endless CSS animations while their element is off screen.
//
// Each tick of any animation makes the engine rebuild and repaint the whole
// page. A loading spinner below the fold, as every endless list has, would keep
// a handheld's CPU full for something nobody sees.
(function () {
  if (typeof IntersectionObserver !== "function") return;
  var MARGIN = 200;
  var paused = new WeakMap();

  var observer = new IntersectionObserver(function (entries) {
    entries.forEach(function (entry) {
      if (!entry.isIntersecting) return;
      var el = entry.target;
      observer.unobserve(el);
      el.style.animationPlayState = paused.get(el) || "";
      paused.delete(el);
    });
  }, { rootMargin: MARGIN + "px" });

  function offScreen(el) {
    var r = el.getBoundingClientRect();
    return r.bottom < -MARGIN || r.right < -MARGIN ||
      r.top > innerHeight + MARGIN || r.left > innerWidth + MARGIN;
  }

  function check(event) {
    // A pseudo-element's animation cannot be paused through its element.
    var el = event.target;
    if (event.pseudoElement || !el.style || paused.has(el) || !offScreen(el)) return;
    // A finite animation has an end the page may be waiting for.
    var counts = getComputedStyle(el).animationIterationCount.split(",");
    if (!counts.every(function (c) { return c.trim() === "infinite"; })) return;
    paused.set(el, el.style.animationPlayState);
    el.style.animationPlayState = "paused";
    observer.observe(el);
  }

  // Each turn also asks, which catches what was scrolled away since it started.
  addEventListener("animationstart", check, true);
  addEventListener("animationiteration", check, true);
})();
