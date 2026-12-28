(() => {
  "use strict";
  const $ = id => document.getElementById(id);
  window.addEventListener("DOMContentLoaded", () => {
    const form = $("proxy-settings");
    const mode = $("proxy-mode"), url = $("proxy-url"), bypass = $("proxy-bypass");
    const status = $("proxy-status"), save = $("proxy-save");
    const updateFields = () => {
      const global = mode.value === "global";
      $("proxy-global-fields").classList.toggle("hidden", !global);
      $("proxy-system-help").classList.toggle("hidden", global);
      url.disabled = bypass.disabled = !global;
    };
    const render = settings => {
      mode.value = settings.proxy_url ? "global" : "system";
      url.value = settings.proxy_url || "";
      bypass.value = settings.bypass;
      $("proxy-summary").textContent = settings.proxy_url || "System proxy settings";
      updateFields();
      save.disabled = false;
    };
    async function load() {
      const user = window.pbsgui.user;
      form.classList.toggle("hidden", user?.role !== "admin");
      save.disabled = true;
      if (user?.role !== "admin") return;
      try {
        const settings = await window.pbsgui.invoke("get_proxy_settings");
        if (window.pbsgui.user !== user) return;
        render(settings);
        status.textContent = "";
        window.HeaderStatus?.section("settings", "proxy", null);
        window.SettingsEditors?.loaded(form.id);
      } catch (error) { if (window.pbsgui.user === user) status.textContent = String(error); }
    }
    mode.onchange = updateFields;
    form.onsubmit = async event => {
      event.preventDefault();
      if (save.disabled || window.pbsgui.user?.role !== "admin") return;
      const user = window.pbsgui.user;
      save.disabled = true;
      try {
        const settings = await window.pbsgui.invoke("save_proxy_settings", {
          proxyUrl: mode.value === "global" ? url.value.trim() : null,
          bypass: bypass.value.trim()
        });
        if (window.pbsgui.user !== user) return;
        render(settings);
        status.textContent = "Proxy settings saved. New outbound requests use this configuration.";
        window.HeaderStatus?.section("settings", "proxy", null);
        window.SettingsEditors?.saved(form.id);
      } catch (error) {
        if (window.pbsgui.user === user) {
          status.textContent = String(error);
          window.HeaderStatus?.section("settings", "proxy", "error", "Proxy settings could not be saved", String(error));
        }
      }
      finally { if (window.pbsgui.user === user) save.disabled = false; }
    };
    window.pbsgui.ready.then(load);
    window.addEventListener("pbsgui-signed-in", load);
  });
})();
