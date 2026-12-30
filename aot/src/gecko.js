// MoonFall's embedded engine. The first line of an autoconfig file is skipped.
(function () {
  const port = Number(Services.env.get("MOONFALL_ENGINE_PORT"));
  const key = Services.env.get("MOONFALL_ENGINE_KEY");
  if (!port || !key) return;
  Services.env.set("MOONFALL_ENGINE_KEY", "");
  Services.env.set("MOONFALL_ENGINE_PORT", "");

  const HOME = "https://www.google.com/";
  const pref = Services.prefs;
  const set = (name, value) => {
    try {
      if (typeof value === "boolean") pref.setBoolPref(name, value);
      else if (typeof value === "number") pref.setIntPref(name, value);
      else pref.setStringPref(name, value);
    } catch (e) {}
  };
  const prefs = {
    "toolkit.legacyUserProfileCustomizations.stylesheets": true,
    "browser.startup.homepage": HOME,
    "browser.newtabpage.enabled": false,
    "browser.tabs.closeWindowWithLastTab": false,
    "browser.tabs.closeTabByDblclick": false,
    "browser.tabs.warnOnClose": false,
    "browser.tabs.warnOnCloseOtherTabs": false,
    "browser.warnOnQuit": false,
    "browser.warnOnQuitShortcut": false,
    "browser.sessionstore.resume_from_crash": false,
    "browser.shell.checkDefaultBrowser": false,
    "browser.aboutwelcome.enabled": false,
    "browser.startup.homepage_override.mstone": "ignore",
    "browser.startup.page": 0,
    "browser.link.open_newwindow": 3,
    "browser.link.open_newwindow.restriction": 0,
    "browser.link.open_newwindow.override.external": 3,
    "dom.disable_window_open_feature.close": true,
    "full-screen-api.enabled": false,
    "browser.fullscreen.autohide": false,
    "sidebar.revamp": false,
    "sidebar.verticalTabs": false,
    "sidebar.visibility": "hide-sidebar",
    "browser.ml.chat.enabled": false,
    "browser.translations.enable": false,
    "media.videocontrols.picture-in-picture.enabled": false,
    "extensions.pocket.enabled": false,
    "app.update.auto": false,
    "app.update.staging.enabled": false,
    "app.update.checkInstallTime": false,
    "browser.promo.pin.enabled": false,
    "identity.fxaccounts.enabled": false,
    "signon.rememberSignons": true,
    "signon.autofillForms": true,
    "signon.generation.enabled": true,
    "signon.management.page.breach-alerts.enabled": false,
    "browser.cache.disk.enable": true,
    "browser.cache.memory.enable": true,
    "browser.cache.disk.smart_size.enabled": true,
    "browser.cache.disk_cache_ssl": true,
    "network.cookie.cookieBehavior": 0,
    "network.cookie.lifetimePolicy": 0,
    "privacy.sanitize.sanitizeOnShutdown": false,
    "privacy.clearOnShutdown.cookies": false,
    "privacy.clearOnShutdown.cache": false,
    "privacy.clearOnShutdown.offlineApps": false,
    "privacy.clearOnShutdown.sessions": false,
    "places.history.enabled": true,
    "browser.download.autohideButton": true,
    "browser.download.alwaysOpenPanel": false,
    "devtools.policy.disabled": true,
    "ui.systemUsesDarkTheme": 1,
    "layout.css.prefers-color-scheme.content-override": 0,
    "browser.theme.toolbar-theme": 0,
    "widget.windows.mica": false,
    "browser.tabs.inTitlebar": 0,
    "browser.zoom.siteSpecific": false,
    "browser.startup.windowsLaunchOnLogin.enabled": false,
    "browser.privacySegmentation.enabled": false,
    "browser.taskbarTabs.enabled": false,
    "browser.startup.blankWindow": false,
    "browser.sessionstore.max_resumed_crashes": 0,
    "toolkit.startup.max_resumed_crashes": -1,
    "termsofuse.bypassNotification": true,
    "datareporting.policy.dataSubmissionEnabled": false,
    "datareporting.policy.dataSubmissionPolicyBypassNotification": true,
    "toolkit.telemetry.enabled": false,
    "toolkit.telemetry.unified": false,
    "app.normandy.enabled": false,
    "app.shield.optoutstudies.enabled": false,
    "browser.newtabpage.activity-stream.asrouter.userprefs.cfr.features": false,
    "browser.newtabpage.activity-stream.asrouter.userprefs.cfr.addons": false,
    "browser.aboutwelcome.didSeeFinalScreen": true,
    "browser.messaging-system.whatsNewPanel.enabled": false,
    "browser.backup.preferences.ui.enabled": false,
    "browser.backup.archive.enabled": false,
    "browser.backup.restore.enabled": false,
    "browser.ml.enable": false,
    "sidebar.animation.enabled": false,
    "browser.privatebrowsing.autostart": false,
    "extensions.formautofill.addresses.enabled": false,
    "extensions.formautofill.creditCards.enabled": false,
    "network.captive-portal-service.enabled": false,
    "browser.tabs.animate": false,
    "browser.download.useDownloadDir": true,
    "dom.disable_beforeunload": true,
  };
  for (const name in prefs) set(name, prefs[name]);

  const css = `
    @-moz-document url("chrome://browser/content/browser.xhtml") {
      #navigator-toolbox {
        position: fixed !important; top: -400px !important; left: 0 !important; width: 100vw !important;
        opacity: 0 !important; pointer-events: none !important;
      }
      #sidebar-box, #sidebar-splitter, #sidebar-main, #sidebar-container,
      .titlebar-buttonbox-container, .titlebar-spacer, #browser-border-start,
      #browser-border-end, #statuspanel, #a11y-announcement { display: none !important; }
      /* Password, permission and cookie prompts live in the hidden toolbar. Keep them on the page. */
      #notification-popup, .popup-notification-panel, panel[type="arrow"] {
        position: fixed !important; top: 12px !important; left: 12px !important;
      }
      :root { min-width: 0 !important; min-height: 0 !important; background: #11141e !important; }
      #browser, #tabbrowser-tabbox, #tabbrowser-tabpanels, .browserContainer, .browserStack, browser {
        margin: 0 !important; padding: 0 !important; border: 0 !important; border-radius: 0 !important;
        outline: 0 !important; box-shadow: none !important; min-width: 0 !important; min-height: 0 !important;
      }
      #tabbrowser-tabbox { background: #11141e !important; }
    }`;
  const sheets = Cc["@mozilla.org/content/style-sheet-service;1"].getService(Ci.nsIStyleSheetService);
  const sheet = Services.io.newURI("data:text/css;charset=utf-8," + encodeURIComponent(css));
  sheets.loadAndRegisterSheet(sheet, sheets.USER_SHEET);

  let win = null;
  let out = null;
  let last = "";
  let timer = null;
  const ids = new WeakMap();
  const seen = new WeakMap();
  let next = 1;
  const id = (tab) => {
    if (!ids.has(tab)) ids.set(tab, next++);
    return ids.get(tab);
  };

  // Autoconfig has no text codecs: JSON stays ASCII this way.
  const encode = (text) => text.replace(/[\u007f-\uffff]/g, (c) => "\\u" + c.charCodeAt(0).toString(16).padStart(4, "0"));
  const decode = (bytes) => {
    try { return decodeURIComponent(escape(bytes)); } catch (e) { return bytes; }
  };

  const send = (message) => {
    if (!out) return;
    try {
      const text = encode(JSON.stringify(message)) + "\n";
      out.write(text, text.length);
    } catch (e) { gone(); }
  };

  const gone = () => {
    out = null;
    try { if (timer) timer.cancel(); } catch (e) {}
    try { Services.startup.quit(Ci.nsIAppStartup.eForceQuit); } catch (e) {}
  };

  const web = (url) => typeof url === "string" && /^https?:\/\//i.test(url);
  const principal = () => Services.scriptSecurityManager.getSystemPrincipal();
  const find = (n) => win.gBrowser.tabs.find((t) => id(t) === n);
  const select = (tab) => {
    if (!tab || tab.closing) return;
    const g = win.gBrowser;
    g.selectedTab = tab;
    if (g.selectedTab !== tab) g.tabbox.selectedTab = tab;
    focus();
  };
  const open = (url) => {
    select(win.gBrowser.addTrustedTab(web(url) ? url : HOME, { inBackground: false }));
  };
  const go = (url) => {
    if (!web(url)) return;
    win.gBrowser.selectedBrowser.fixupAndLoadURIString(url, { triggeringPrincipal: principal() });
    focus();
  };
  const focus = () => {
    try { win.gBrowser.selectedBrowser.focus(); } catch (e) {}
  };

  // Runs in the selected document. The host never supplies executable code.
  function inspectPage(m) {
    const doc = content.document;
    if (doc.location.href !== m.url || Date.now() > m.expires || content !== content.top)
      return { error: "Page changed" };
    if (m.op === "read") return { text: (doc.body?.innerText || "").slice(0, 6000) };
    if (m.op === "scroll") {
      const y = content.scrollY, h = Math.round(content.innerHeight * .8);
      const top = {up:y-h, down:y+h, top:0, bottom:doc.scrollingElement.scrollHeight}[m.name];
      if (!Number.isFinite(top)) return {error:"Invalid scroll direction"};
      content.scrollTo({top, behavior:"instant"});
      return {result:content.scrollY === y ? "Limite da página." : "Página rolada · " + Math.round(content.scrollY) + " px"};
    }
    if (m.op === "identify" || m.action) {
      const action = m.action || m.target;
      const fill = action === "fill";
      if (!fill && action !== "press") return {error:"Invalid action"};
      const norm = s => s.normalize("NFD").replace(/[\u0300-\u036f]/g,"").toLowerCase().replace(/[^a-z0-9]+/g," ").trim();
      const wanted = norm(m.name);
      if (!wanted) return {error:"Indique o nome do controle."};
      const list = doc.querySelectorAll(fill ? "input,textarea" :
        "button,[role=button],input[type=button],input[type=submit],input[type=checkbox],input[type=radio]");
      const hits = [];
      let index = 0;
      for (const el of list) {
        index++;
        if (el.matches(":disabled") || el.closest('[hidden],[inert],[aria-hidden="true"],[aria-disabled="true"],[contenteditable]') ||
            !el.checkVisibility({opacityProperty:true,visibilityProperty:true})) continue;
        const type = el.type || "";
        if (fill && (el.readOnly || !["text","email","search","url","textarea","tel"].includes(type))) continue;
        if (!fill && (el.closest("a[href]") || el.formTarget && el.formTarget !== "_self" ||
            el.form?.target && el.form.target !== "_self" || el.type === "reset" || (el.localName === "input" && !["button","submit","checkbox","radio"].includes(type)))) continue;
        const names = [el.getAttribute("aria-label"),
          (el.getAttribute("aria-labelledby") || "").split(/\s+/).map(id => doc.getElementById(id)?.innerText).join(" "),
          ...Array.from(el.labels || [], l => l.innerText), el.innerText, el.placeholder, el.title,
          !fill && el.localName === "input" && ["button","submit"].includes(type) ? el.value : "",el.name]
          .filter(Boolean).map(s => s.trim().replace(/\s+/g," ")).filter(Boolean);
        if (fill && /password|senha|secret|token|one.time|cc-|credit|cartao|cvv|cvc|otp|pin\b|cpf|security.code/i.test(
            [el.id,el.autocomplete,...names].join(" ").normalize("NFD").replace(/[\u0300-\u036f]/g,""))) continue;
        const score = Math.max(0,...names.map(n => norm(n) === wanted ? 2 :
          wanted.length >= 3 && (" "+norm(n)+" ").includes(" "+wanted+" ") ? 1 : 0));
        if (score) hits.push({el,score,index,label:names[0]});
      }
      hits.sort((a,b)=>b.score-a.score);
      if (!hits.length || hits[0].score === hits[1]?.score) return {error:"Não encontrei um único controle com esse nome."};
      const {el,index:i,label} = hits[0];
      const document = String(content.performance.timeOrigin);
      const token = JSON.stringify([i,el.localName,el.type,el.id,el.name,label,el.form?.action,el.formAction,el.checked]);
      if (m.op === "identify") {
        el.scrollIntoView({block:"center",behavior:"instant"});
        return {document,token,label};
      }
      const target = JSON.parse(m.target);
      if (target.token !== token || document !== m.document) return {error:"O controle mudou."};
      const r = el.getBoundingClientRect(), x = r.x+r.width/2, y = r.y+r.height/2;
      if (!r.width || !r.height || !el.contains(doc.elementFromPoint(x,y))) return {error:"Controle encoberto."};
      if (m.op === "point") return {x:x/content.innerWidth,y:y/content.innerHeight};
      if (m.op !== action) return {error:"Invalid action"};
      if (!fill) {
        el.click();
        return {result:"Cliquei em " + label};
      }
      if (!target.value || (el.maxLength >= 0 && target.value.length > el.maxLength)) return {error:"Valor inválido."};
      el.value = target.value;
      el.dispatchEvent(new content.Event("input",{bubbles:true}));
      el.dispatchEvent(new content.Event("change",{bubbles:true}));
      return el.value === target.value ? {result:"Preenchi " + label} : {error:"O campo recusou o valor."};
    }
    const matches = [];
    for (const a of doc.querySelectorAll("a[href]")) {
      if (a.hasAttribute("download") || a.closest('[hidden],[inert],[aria-hidden="true"]')) continue;
      if ((a.getAttribute("aria-label") || a.innerText || "").trim() !== m.name) continue;
      if (!a.checkVisibility({opacityProperty:true,visibilityProperty:true})) continue;
      matches.push(a);
    }
    if (matches.length !== 1) return {error:"Expected one visible link"};
    const a = matches[0];
    if (m.op === "resolve") a.scrollIntoView({block:"nearest", behavior:"instant"});
    const r = a.getBoundingClientRect();
    const x = r.x + r.width / 2, y = r.y + r.height / 2;
    if (!r.width || !r.height || !a.contains(doc.elementFromPoint(x, y))) return {error:"Link obscured"};
    const document = String(content.performance.timeOrigin);
    if (a.protocol !== "https:" || a.username || a.password || (a.target && a.target !== "_self") ||
        doc.querySelector("base[target]")) return {error:"Expected an HTTPS link in this tab"};
    if (m.op === "resolve") return {href:a.href, document};
    if (m.document !== document || a.href !== m.target) return {error:"Link changed"};
    if (m.op === "point") return {x:x/content.innerWidth, y:y/content.innerHeight};
    if (m.op !== "click") return {error:"Unknown command"};
    a.click();
    return {clicked:true};
  }

  let generation = 0;
  const dock = (browser, m) => {
    const started = generation;
    if (m.op === "press" || m.op === "fill") m.action = m.op;
    const current = browser.browsingContext.currentWindowGlobal;
    const same = () => generation === started && current && current === browser.browsingContext.currentWindowGlobal && win.gBrowser.selectedBrowser === browser && id(win.gBrowser.selectedTab) === m.tab &&
      browser.currentURI.spec === m.url && !browser.webProgress.isLoadingDocument && Date.now() <= m.expires;
    const step = (op) => {
      if (!same()) return send({dock:m.id,error:"Page changed"});
      const channel = "MoonFall:Dock:" + m.id + ":" + op;
      const manager = browser.messageManager;
      let finished = false;
      const reply = ({data}) => {
        if (finished) return;
        finished = true;
        manager.removeMessageListener(channel, reply);
        if (op === "point" && !data.error) {
          if (!same()) return send({dock:m.id,error:"Page changed"});
          const r = browser.getBoundingClientRect();
          const x = (r.left + data.x*r.width)/win.innerWidth, y = (r.top + data.y*r.height)/win.innerHeight;
          if (!act({do:"agent-pointer",x,y})) return send({dock:m.id,error:"Outside viewport"});
          win.setTimeout(() => step(m.op), 180);
          return;
        }
        send({dock:m.id,...data});
      };
      manager.addMessageListener(channel, reply);
      const source = "(()=>{let result;try{result=(" + inspectPage.toString() + ")(" +
        JSON.stringify({...m,op}) + ")}catch(e){result={error:String(e)}}sendAsyncMessage(" +
        JSON.stringify(channel) + ",result)})()";
      win.setTimeout(() => reply({data:{error:"Page timed out"}}), 2400);
      manager.loadFrameScript("data:application/javascript;charset=utf-8," + encodeURIComponent(source), false);
    };
    step(m.action || m.op === "click" ? "point" : m.op);
  };

  // The visible text of the page, read inside the page's own process.
  const reader = "data:application/javascript;charset=utf-8," + encodeURIComponent(`
    let body = "";
    try { body = (content.document.body ? content.document.body.innerText : "").slice(0, 2800); } catch (e) {}
    sendAsyncMessage("MoonFall:Page", body);
  `);
  const page = (browser, id) => {
    let done = false;
    const finish = (body) => {
      if (done) return;
      done = true;
      send({ page: id, body: typeof body === "string" ? body : "" });
    };
    try {
      const manager = browser.messageManager;
      const heard = (message) => {
        try { manager.removeMessageListener("MoonFall:Page", heard); } catch (e) {}
        finish(message.data);
      };
      manager.addMessageListener("MoonFall:Page", heard);
      manager.loadFrameScript(reader, false);
      win.setTimeout(() => finish(""), 2500);
    } catch (e) { finish(""); }
  };

  let closing = false;
  const act = (m) => {
    if (!win) return;
    const g = win.gBrowser;
    const browser = g.selectedBrowser;
    switch (m.do) {
      case "go": go(m.url); break;
      case "new": open(m.url); break;
      case "back": if (browser.canGoBack) browser.goBack(); focus(); break;
      case "forward": if (browser.canGoForward) browser.goForward(); focus(); break;
      case "reload":
        if (browser.webProgress.isLoadingDocument) browser.stop(); else g.reloadTab(g.selectedTab);
        focus(); break;
      case "select": select(find(m.tab)); break;
      case "close": {
        const t = find(m.tab);
        if (!t) break;
        if (g.tabs.length === 1) { closing = true; send({ end: true }); break; }
        g.removeTab(t, { animate: false, skipPermitUnload: true });
        focus(); break;
      }
      case "site":
      case "site-permissions":
      case "site-info": {
        const uri = browser.currentURI;
        const url = uri && uri.spec ? uri.spec : "";
        let host = "";
        try { host = uri.host; } catch (e) {}
        let cookies = 0;
        try {
          const bare = host.replace(/^www\./, "");
          for (const cookie of Services.cookies.cookies) {
            const cookieHost = (cookie.host || "").replace(/^\./, "");
            if (cookieHost === host || cookieHost === bare || cookieHost.endsWith("." + bare)) cookies++;
          }
        } catch (e) {}
        let logins = 0;
        try {
          const found = Services.logins.getAllLogins();
          if (found && found.length) logins = found.filter((login) => (login.hostname || "").includes(host)).length;
        } catch (e) {}
        send({ site: 1, url: url.slice(0, 300), secure: url.startsWith("https://"), cookies, logins });
        break;
      }
      case "dock-cancel":
        generation++;
        win.document.getElementById("moonfall-agent-pointer")?.remove();
        break;
      case "dock": dock(browser,m); break;
      case "page": page(browser, m.id); break;
      case "agent-pointer": {
        if (![m.x, m.y].every(v => Number.isFinite(v) && v >= 0 && v < 1)) break;
        const x = win.innerWidth * m.x, y = win.innerHeight * m.y;
        const page = browser.getBoundingClientRect();
        if (x < page.left || x >= page.right || y < page.top || y >= page.bottom) break;
        const doc = win.document;
        doc.getElementById("moonfall-agent-pointer")?.remove();
        const marker = doc.createElementNS("http://www.w3.org/1999/xhtml", "span");
        marker.id = "moonfall-agent-pointer";
        marker.textContent = "➤";
        marker.style.cssText = "position:fixed;z-index:2147483647;pointer-events:none;color:#95caff;"
          + "text-shadow:0 1px 4px #101423;font:24px system-ui;transform:rotate(-116deg);"
          + "left:" + x + "px;top:" + y + "px;";
        doc.documentElement.appendChild(marker);
        win.setTimeout(() => marker.remove(), 850);
        return true;
      }
      case "stop": gone(); break;
    }
    report();
  };

  const report = () => {
    if (!win || closing) return;
    // No browser promos over the page.
    if (win.document.documentElement.hasAttribute("window-modal-open") && win.document.querySelector(".spotlightBox")) {
      try { win.gDialogBox.closeDialog(); } catch (e) {}
    }
    const g = win.gBrowser;
    const browser = g.selectedBrowser;
    const tabs = g.tabs.filter((t) => !t.closing).map((t) => {
      const b = t.linkedBrowser;
      let url = b.currentURI.spec;
      let title = (t.label || "").slice(0, 160);
      const before = seen.get(t);
      // The engine passes through blank pages while it swaps processes.
      if (url === "about:blank") {
        url = before ? before.url : "";
        if (before) title = before.title;
        else title = "";
      } else seen.set(t, { url, title });
      return { id: id(t), title, url: url.slice(0, 4096), active: t === g.selectedTab };
    });
    const state = { tabs, back: !!browser.canGoBack, forward: !!browser.canGoForward, loading: !!browser.webProgress?.isLoadingDocument };
    const text = JSON.stringify(state);
    if (text === last) return;
    last = text;
    send(state);
  };

  const keys = (e) => {
    const k = (e.key || "").toLowerCase();
    const ctrl = e.ctrlKey || e.metaKey;
    let handled = true;
    if (ctrl && k === "t" && !e.shiftKey) open(HOME);
    else if (ctrl && (k === "w" || k === "f4")) act({ do: "close", tab: id(win.gBrowser.selectedTab) });
    else if (ctrl && k === "tab") win.gBrowser.tabContainer.advanceSelectedTab(e.shiftKey ? -1 : 1, true);
    else if ((ctrl && k === "r") || (k === "f5")) win.gBrowser.reloadTab(win.gBrowser.selectedTab);
    else if (e.altKey && k === "arrowleft") act({ do: "back" });
    else if (e.altKey && k === "arrowright") act({ do: "forward" });
    else if (ctrl && ["+", "=", "-", "_", "0"].includes(k)) {
      manual = k !== "0";
      const b = win.gBrowser.selectedBrowser;
      b.fullZoom = k === "0" ? fitted : Math.max(0.3, Math.min(3, b.fullZoom + (k === "+" || k === "=" ? 0.1 : -0.1)));
    }
    else handled = false;
    // Plain typing and in-page keys stay with the page; the browser's own commands are off.
    if (handled) { e.preventDefault(); e.stopImmediatePropagation(); }
  };

  const prepare = (w) => {
    if (win) {
      // A page that still made a window of its own becomes a tab here.
      const g = w.gBrowser;
      w.setTimeout(() => {
        try {
          for (const t of [...g.tabs]) win.gBrowser.adoptTab(t, { selectTab: true });
        } catch (e) {}
        try { w.close(); } catch (e) {}
      }, 0);
      return;
    }
    win = w;
    bare(w);
    w.addEventListener("resize", () => w.setTimeout(fit, 0));
    w.addEventListener("wheel", (e) => { if (e.ctrlKey) manual = true; }, true);
    for (const set of w.document.querySelectorAll("keyset")) set.remove();
    w.addEventListener("keydown", keys, true);
    for (const type of ["TabOpen", "TabClose", "TabSelect", "TabAttrModified", "TabPinned", "TabMove"]) {
      w.gBrowser.tabContainer.addEventListener(type, () => w.setTimeout(report, 0));
    }
    timer = Cc["@mozilla.org/timer;1"].createInstance(Ci.nsITimer);
    timer.initWithCallback(() => { fit(); report(); }, 200, Ci.nsITimer.TYPE_REPEATING_SLACK);
    report();
  };

  // A bare window: no frame of its own and no remembered place on the screen.
  const bare = (w) => {
    try {
      const root = w.document.documentElement;
      root.setAttribute("hidechrome", "true");
      root.removeAttribute("persist");
      const store = Services.xulStore;
      for (const name of ["screenX", "screenY", "width", "height", "sizemode"]) {
        store.removeValue("chrome://browser/content/browser.xhtml", "main-window", name);
      }
    } catch (e) {}
  };
  Services.obs.addObserver((w) => {
    try {
      w.addEventListener("DOMContentLoaded", () => {
        if (w.location.href === "chrome://browser/content/browser.xhtml") bare(w);
      }, { once: true });
    } catch (e) {}
  }, "domwindowopened");

  // Narrow panels show whole pages: sites are scaled down until the user picks a zoom.
  let fitted = 1;
  let manual = false;
  const fit = () => {
    if (!win || manual) return;
    try {
      const browser = win.gBrowser.selectedBrowser;
      const now = browser.fullZoom;
      if (Math.abs(now - fitted) > 0.02 && Math.abs(now - 1) > 0.02) { manual = true; return; }
      const want = Math.max(0.6, Math.min(1, Math.round(win.innerWidth / 720 * 20) / 20));
      fitted = want;
      if (Math.abs(now - want) > 0.01) browser.fullZoom = want;
    } catch (e) {}
  };

  Services.obs.addObserver((w) => {
    try { if (w.gBrowser && w.document.documentElement.getAttribute("windowtype") === "navigator:browser") prepare(w); }
    catch (e) { send({ error: String(e) }); }
  }, "browser-delayed-startup-finished");

  const connect = () => {
    const service = Cc["@mozilla.org/network/socket-transport-service;1"].getService(Ci.nsISocketTransportService);
    const transport = service.createTransport([], "127.0.0.1", port, null, null);
    out = transport.openOutputStream(0, 0, 0);
    const input = transport.openInputStream(0, 0, 0);
    const reader = Cc["@mozilla.org/scriptableinputstream;1"].createInstance(Ci.nsIScriptableInputStream);
    reader.init(input);
    let buffer = "";
    const pump = Cc["@mozilla.org/network/input-stream-pump;1"].createInstance(Ci.nsIInputStreamPump);
    pump.init(input, 0, 0, false);
    pump.asyncRead({
      QueryInterface: ChromeUtils.generateQI(["nsIStreamListener", "nsIRequestObserver"]),
      onStartRequest() {},
      onDataAvailable(request, stream, offset, count) {
        buffer += reader.readBytes(count);
        let at;
        while ((at = buffer.indexOf("\n")) >= 0) {
          const line = decode(buffer.slice(0, at));
          buffer = buffer.slice(at + 1);
          try { act(JSON.parse(line)); } catch (e) { send({ error: String(e) }); }
        }
      },
      onStopRequest() { gone(); },
    });
    send({ hello: key });
  };

  const search = async () => {
    try {
      const { SearchService } = ChromeUtils.importESModule("moz-src:///toolkit/components/search/SearchService.sys.mjs");
      await SearchService.init();
      const google = SearchService.visibleEngines.find((e) => (e.id || "").startsWith("google") || e.name === "Google");
      if (google) {
        await SearchService.setDefault(google, SearchService.CHANGE_REASON.USER);
        await SearchService.setDefaultPrivate(google, SearchService.CHANGE_REASON.USER);
      }
    } catch (e) { send({ error: "search " + e }); }
  };

  Services.obs.addObserver(() => {
    try { connect(); } catch (e) { gone(); }
    search();
  }, "final-ui-startup");
})();
