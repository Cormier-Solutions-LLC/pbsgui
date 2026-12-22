// Shared sign-in help and email recovery for browser and desktop.
(() => {
  "use strict";
  const $ = id => document.getElementById(id);
  const dialog = $("signin-recovery"), help = $("admin-token-help");
  let available = false, mode = "request", reset = false, token = null, busy = false, epoch = 0;
  // Fragments never reach HTTP logs. Remove the capability from history before
  // awaiting session discovery; keep it only in this page's closure.
  let callback = null;
  if ((location.hash || "").startsWith("#pbsgui-recovery=")) {
    callback = location.hash.slice("#pbsgui-recovery=".length);
    history.replaceState(null, "", location.pathname + location.search);
  }
  function clearPasswords() { $("signin-recovery-password").value = $("signin-recovery-confirm").value = ""; }
  function render() {
    const request = mode === "request", done = mode === "done";
    $("signin-recovery-title").textContent = done ? "Check your email" : reset ? "Reset your password" : "Magic login link";
    $("signin-recovery-help").textContent = request ? "Enter a local username or the recovery email saved by your administrator. Links are sent only to that saved address and open the configured web GUI. Proxmox accounts use Proxmox password recovery and sign-in." : done ? "If you do not see the message, check junk mail or contact your administrator. You can continue using password sign-in." : reset ? "Choose a new local application password. Completing the reset revokes previous sessions and recovery links." : "Select Sign in to use this one-time link. It expires 10 minutes after it was requested.";
    $("signin-recovery-identifier-label").classList.toggle("hidden", !request);
    $("signin-recovery-identifier").required = request;
    const passwords = mode === "reset";
    $("signin-recovery-passwords").classList.toggle("hidden", !passwords);
    $("signin-recovery-password").required = $("signin-recovery-confirm").required = passwords;
    $("signin-recovery-submit").classList.toggle("hidden", done);
    $("signin-recovery-submit").textContent = request ? reset ? "Send reset link" : "Send magic login link" : reset ? "Reset password" : "Sign in";
    $("signin-recovery-cancel").textContent = done ? "Back to sign in" : "Cancel";
  }
  function openRequest(isReset) {
    if (!available) return;
    epoch++; mode = "request"; reset = isReset; token = null; clearPasswords();
    $("signin-recovery-submit").disabled = $("signin-recovery-cancel").disabled = false;
    $("signin-recovery-identifier").value = $("app-username").value;
    $("signin-recovery-status").textContent = ""; render(); dialog.showModal(); $("signin-recovery-identifier").focus();
  }
  $("forgot-password").onclick = () => openRequest(true);
  $("magic-login").onclick = () => openRequest(false);
  $("admin-token-help-open").onclick = () => help.showModal();
  $("admin-token-help-close").onclick = () => help.close();
  $("signin-recovery-cancel").onclick = () => { if (!busy) dialog.close(); };
  dialog.addEventListener("cancel", event => { if (busy) event.preventDefault(); });
  dialog.addEventListener("close", () => { epoch++; token = null; clearPasswords(); $("signin-recovery-identifier").value = ""; });
  $("signin-recovery-form").onsubmit = async event => {
    event.preventDefault();
    if (busy || mode === "done") return;
    const generation = epoch;
    $("signin-recovery-status").textContent = "";
    try {
      if (!available) throw new Error("Email sign-in is unavailable. Use password sign-in or local admin recovery.");
      let data;
      if (mode === "request") {
        const username = $("signin-recovery-identifier").value.trim();
        if (!username) throw new Error("Enter your local username or saved recovery email.");
        data = {username, reset_password:reset};
      } else {
        if (reset && $("signin-recovery-password").value !== $("signin-recovery-confirm").value) throw new Error("Passwords do not match.");
        data = {token, reset_password:reset, password:reset ? $("signin-recovery-password").value : ""};
      }
      busy = true; $("signin-recovery-submit").disabled = $("signin-recovery-cancel").disabled = true;
      const result = await window.pbsgui.emailAuth(mode === "request" ? "email_start" : "email_finish", data);
      if (generation !== epoch) return;
      if (mode === "request") {
        mode = "done"; $("signin-recovery-status").textContent = result.message; render();
      } else if (reset) {
        token = null; dialog.close();
        await window.pbsgui.signOut();
      } else {
        if (!result.authenticated || !result.user) throw new Error("Sign-in was not confirmed. Request another link.");
        token = null; location.reload();
      }
    } catch (error) { if (generation === epoch) $("signin-recovery-status").textContent = error?.message || String(error); }
    finally { clearPasswords(); busy = false; $("signin-recovery-submit").disabled = $("signin-recovery-cancel").disabled = false; }
  };
  window.LoginRecovery = {
    availability(enabled) { available = enabled; $("email-signin-links").classList.toggle("hidden", !enabled); },
    callback() {
      if (callback === null) return;
      const match = /^(reset|login)\.([a-f0-9]{64})$/.exec(callback); callback = null;
      epoch++; reset = match?.[1] === "reset"; token = match?.[2] || null; mode = reset ? "reset" : "login";
      clearPasswords(); render(); dialog.showModal();
      if (!available || !match || location.protocol !== "https:") {
        token = null; $("signin-recovery-submit").disabled = true;
        $("signin-recovery-status").textContent = "This link is unavailable or invalid. Open the configured HTTPS site and request another link, or use password sign-in.";
      } else $("signin-recovery-status").textContent = "";
    },
  };
})();
