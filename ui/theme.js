// 主题：跟随系统（浅色=雾霭，深色=夜航），或手动固定为雾霭 / 夜航 / 青瓷。
// 在 <head> 里同步加载，避免先闪一下旧样式。主窗口改了主题，取词弹窗通过 storage 事件同步。
(function () {
  var KEY = "synapse-theme";
  var THEMES = ["auto", "mist", "night", "celadon"];
  var mq = window.matchMedia("(prefers-color-scheme: dark)");
  function pref() {
    try {
      var v = localStorage.getItem(KEY);
      return THEMES.indexOf(v) >= 0 ? v : "auto";
    } catch (e) {
      return "auto";
    }
  }
  function resolved(p) {
    return p === "auto" ? (mq.matches ? "night" : "mist") : p;
  }
  function apply() {
    var p = pref();
    var t = resolved(p);
    document.documentElement.setAttribute("data-theme", t);
    // 标题栏跟着深浅色走（跟随系统时交给系统）
    try {
      var w = window.__TAURI__ && window.__TAURI__.window && window.__TAURI__.window.getCurrentWindow();
      if (w && w.setTheme) w.setTheme(p === "auto" ? null : t === "night" ? "dark" : "light").catch(function () {});
    } catch (e) {}
  }
  apply();
  if (mq.addEventListener) mq.addEventListener("change", apply);
  window.addEventListener("storage", function (e) { if (e.key === KEY) apply(); });
  window.synapseTheme = {
    get: pref,
    set: function (v) {
      try { localStorage.setItem(KEY, v); } catch (e) {}
      apply();
    },
  };
})();
