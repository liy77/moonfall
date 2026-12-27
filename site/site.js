const hero = document.querySelector("#hero-luna");
const stage = document.querySelector(".stage");
const heroNote = document.querySelector("#hero-note");
const follower = document.querySelector("#follower");
const face = document.querySelector("#follower-face");
const notebook = document.querySelector("#notebook");
const scaleBox = document.querySelector("#notebook-scale");
const status = document.querySelector("#notebook-status");
const reduceMotion = matchMedia("(prefers-reduced-motion: reduce)").matches;

const copy = {
  en: {
    meta: "Luna is the MoonFall moon. Talk to the PC: she listens, looks at the screen, and does the request.",
    introHint: "click for the meteor to fall with sound",
    noteLanded: "landed here",
    noteOrbit: "low orbit",
    noteLog: "ship's log",
    noteSky: "sky",
    navDoes: "what she does",
    navDownload: "download",
    navNotebook: "notebook",
    themeLight: "light theme",
    themeDark: "dark theme",
    kicker: "logbook · drawn by hand",
    heroTitle: "Hi. I'm Luna.",
    heroLead: "Tell me what you need. I can find a page you visited, fill out a form or drag a file into a chat. Move your mouse and watch my eyes.",
    heroHint: "default shortcut: <b>Alt</b> + <b>Space</b>",
    downloadWin: "download for Windows",
    watch: "Watch Luna in action",
    release: "What's new in 0.3.0",
    tryNotebook: "Try the two buttons to hear Luna speak in your browser.",
    heroAlt: "Luna looking at the mouse",
    looking: "she is looking at you",
    scribble: "landing spot · full phase",
    missionNote: "mission constellation",
    doesTitle: "What she does on the PC",
    tagMission: "note 01 · mission",
    listenTitle: "Listens and answers.",
    listenBody: "Wake word, continuous conversation, and interruption: if you talk over her, she stops and listens. Local transcription with Parakeet, or your own cloud key.",
    deskTitle: "Works on the desktop.",
    deskBody: "Opens apps and sites, clicks buttons by name, fills forms, scrolls until you say stop, and reads whole pages.",
    dragTitle: "Moves things between apps.",
    dragBody: "Finds the file you name and drags it into a chat or an upload page. Sends a message after checking the conversation and asking you.",
    playTitle: "Plays rhythm games.",
    playBody: "Watches the screen and plays circles, sliders, and falling lanes in time, on Windows and Linux.",
    memoryTitle: "Remembers what matters.",
    memoryBody: "Takes notes on her own, shows them under the bar, and finds “that site about…” in the history.",
    riskTitle: "Asks before anything risky.",
    riskBody: "Payment, purchase, and permanent deletion always need a click. Passwords and cards never enter memory.",
    trySaying: "Try saying:",
    quoteYoutube: "“Open YouTube in my browser”",
    quoteScroll: "“Open the last site about Rust I visited”",
    quoteMemory: "“Drag the contract PDF into WhatsApp”",
    quotePlay: "“Tell João on Discord I'll be 10 minutes late”",
    orbitNote: "orbit log",
    demoTitle: "Luna at work",
    tagLog: "note 02 · log",
    demoLead: "She opens NASA on X, drags a report into a chat, fills in a form, and plays a rhythm game. Everything on the screens is MoonFall acting. The pages and the game are a stage made for the film.",
    demoAria: "MoonFall film",
    saveFilm: "Download the film · MP4",
    notebookTitle: "Luna's notebook",
    tagNotebook: "note 03 · logbook",
    notebookIdle: "Move the mouse. I follow you.",
    notebookOpen: "opening the notebook…",
    notebookFail: "The notebook did not open in this browser.",
    screensTitle: "The app screens",
    tagScreens: "note 04 · screen map",
    voiceAlt: "MoonFall voice settings",
    voiceCaption: "voice: local Parakeet, or the cloud with your own key",
    memoryAlt: "MoonFall memory settings",
    memoryCaption: "memory: notes stay on this PC",
    downloadTitle: "Download",
    tagLand: "note 05 · landing",
    downloadLead: "Run the .exe on Windows. On Linux, choose the .deb for Ubuntu or Debian, or the .tar.gz for other distributions.",
    sourceZip: "source code · .zip",
    howBuild: "how to build",
    experimental: "macOS is still experimental: use the code and the build notes.",
    footer: "Luna is MoonFall's mascot, made by <a href=\"https://github.com/liy77\">liy77</a>. Interface in MocidaUI. Code in Mikasa.",
    following: "following you",
    yay: "yay!",
    yayDownload: "yay, let's download!",
    leftToFollow: "she left to follow you",
    sayHi: "Say hi",
    ask: "Ask",
    hi: "Hi!",
    question: "What do you want to know?",
  },
  pt: {
    meta: "Luna é a lua do MoonFall. Fale com o PC: ela escuta, olha a tela e faz o pedido.",
    introHint: "clique para o meteoro cair com som",
    noteLanded: "caiu aqui",
    noteOrbit: "órbita baixa",
    noteLog: "diário de bordo",
    noteSky: "céu",
    navDoes: "o que ela faz",
    navDownload: "baixar",
    navNotebook: "caderno",
    themeLight: "tema claro",
    themeDark: "tema escuro",
    kicker: "caderno de bordo · desenhado à mão",
    heroTitle: "Oi. Eu sou a Luna.",
    heroLead: "Me diz o que você precisa. Posso encontrar uma página que você visitou, preencher um formulário ou arrastar um arquivo para o chat. Mexe o mouse e olha nos meus olhos.",
    heroHint: "atalho padrão: <b>Alt</b> + <b>Espaço</b>",
    downloadWin: "baixar para Windows",
    watch: "Veja a Luna em ação",
    release: "Novidades da versão 0.3.0",
    tryNotebook: "Use os dois botões para ouvir a Luna falar no navegador.",
    heroAlt: "Luna olhando para o mouse",
    looking: "ela está te olhando",
    scribble: "ponto de queda · fase cheia",
    missionNote: "constelação da missão",
    doesTitle: "O que ela faz no PC",
    tagMission: "anotação 01 · missão",
    listenTitle: "Escuta e responde.",
    listenBody: "Palavra de ativação, conversa contínua e interrupção: se você falar por cima, ela para e escuta. Transcrição local com Parakeet, ou a sua chave na nuvem.",
    deskTitle: "Mexe na área de trabalho.",
    deskBody: "Abre apps e sites, clica em botões pelo nome, preenche formulários, rola até você mandar parar e lê páginas inteiras.",
    dragTitle: "Leva coisas de um app para outro.",
    dragBody: "Acha o arquivo que você pediu e arrasta para um chat ou uma página de envio. Manda mensagem depois de conferir a conversa e te perguntar.",
    playTitle: "Joga jogos de ritmo.",
    playBody: "Olha a tela e joga círculos, sliders e pistas que caem no tempo, no Windows e no Linux.",
    memoryTitle: "Lembra do que importa.",
    memoryBody: "Anota sozinha, mostra as notas sob a barra e acha “aquele site sobre…” no histórico.",
    riskTitle: "Pede antes do que é arriscado.",
    riskBody: "Pagamento, compra e exclusão permanente sempre precisam de um clique. Senha e cartão não entram na memória.",
    trySaying: "Experimenta dizer:",
    quoteYoutube: "“Abre o YouTube no meu navegador”",
    quoteScroll: "“Abre o último site sobre Rust que eu visitei”",
    quoteMemory: "“Arrasta o PDF do contrato para o WhatsApp”",
    quotePlay: "“Diz pro João no Discord que eu atraso 10 minutos”",
    orbitNote: "registro da órbita",
    demoTitle: "A Luna trabalhando",
    tagLog: "anotação 02 · registro",
    demoLead: "Ela abre a NASA no X, arrasta um relatório para um chat, preenche um formulário e joga um jogo de ritmo. O que aparece na tela é o MoonFall agindo. As páginas e o jogo são um palco feito para o filme.",
    demoAria: "Filme do MoonFall",
    saveFilm: "Baixar o filme · MP4",
    notebookTitle: "O caderno da Luna",
    tagNotebook: "anotação 03 · caderno de bordo",
    notebookIdle: "Mexe o mouse. Eu te acompanho.",
    notebookOpen: "abrindo o caderno…",
    notebookFail: "O caderno não abriu neste navegador.",
    screensTitle: "As telas do app",
    tagScreens: "anotação 04 · mapa das telas",
    voiceAlt: "Ajustes de voz do MoonFall",
    voiceCaption: "voz: Parakeet local, ou a nuvem com a sua chave",
    memoryAlt: "Ajustes de memória do MoonFall",
    memoryCaption: "memória: notas ficam neste PC",
    downloadTitle: "Baixar",
    tagLand: "anotação 05 · pouso",
    downloadLead: "No Windows, abra o .exe. No Linux, use o .deb no Ubuntu ou Debian e o .tar.gz nas demais distribuições.",
    sourceZip: "código-fonte · .zip",
    howBuild: "como compilar",
    experimental: "macOS ainda é experimental: use o código e as instruções de build.",
    footer: "Luna é a mascote do MoonFall, feito por <a href=\"https://github.com/liy77\">liy77</a>. Interface em MocidaUI. Código em Mikasa.",
    following: "te seguindo",
    yay: "eba!",
    yayDownload: "eba, vamos baixar!",
    leftToFollow: "ela saiu pra te seguir",
    sayHi: "Diz oi",
    ask: "Pergunta",
    hi: "Oi!",
    question: "O que você quer saber?",
  },
};

let lang = document.documentElement.dataset.lang === "pt" ? "pt" : "en";
let notebookReady = false;
let notebookView;
let mounting;
function refreshNotebook() {
  if (mounting) return mounting;
  const requested = lang;
  mounting = mountNotebook().catch(error => {
    console.error(error);
    status.textContent = t("notebookFail");
  }).finally(() => {
    mounting = null;
    if (requested !== lang) refreshNotebook();
  });
  return mounting;
}

function t(key) {
  return copy[lang][key];
}

function applyLang(next) {
  lang = next === "pt" ? "pt" : "en";
  localStorage.setItem("luna-lang", lang);
  document.documentElement.lang = lang === "pt" ? "pt-BR" : "en";
  document.documentElement.dataset.lang = lang;
  document.querySelectorAll("[data-i18n]").forEach((el) => {
    el.textContent = t(el.dataset.i18n);
  });
  document.querySelectorAll("[data-i18n-html]").forEach((el) => {
    el.innerHTML = t(el.dataset.i18nHtml);
  });
  document.querySelectorAll("[data-i18n-alt]").forEach((el) => {
    el.alt = t(el.dataset.i18nAlt);
  });
  document.querySelectorAll("[data-i18n-aria]").forEach((el) => {
    el.setAttribute("aria-label", t(el.dataset.i18nAria));
  });
  document.querySelectorAll("[data-i18n-content]").forEach((el) => {
    el.setAttribute("content", t(el.dataset.i18nContent));
  });
  document.querySelector("#lang-label").textContent = lang === "pt" ? "English" : "PT-BR";
  const line = document.querySelector("#notebook-line");
  if (line && (line.textContent === copy.en.notebookIdle || line.textContent === copy.pt.notebookIdle || line.textContent === copy.en.hi || line.textContent === copy.pt.hi || line.textContent === copy.en.question || line.textContent === copy.pt.question)) {
    if (line.textContent === copy.en.hi || line.textContent === copy.pt.hi) line.textContent = t("hi");
    else if (line.textContent === copy.en.question || line.textContent === copy.pt.question) line.textContent = t("question");
    else line.textContent = t("notebookIdle");
  }
  if (status) status.textContent = notebookReady ? "Powered by MocidaUI and Mikasa" : t("notebookOpen");
  if (heroNote && mode === "hero") heroNote.textContent = t("looking");
  else if (heroNote && mode !== "hero") heroNote.textContent = t("leftToFollow");
  const tag = follower.querySelector("span");
  if (tag) tag.textContent = t("following");
  applyTheme(document.documentElement.dataset.theme === "light" ? "light" : "dark");
  if (notebookReady) refreshNotebook();
}

const frames = Array.from({ length: 25 }, (_, i) => {
  const src = `assets/luna/gaze-${String(i).padStart(2, "0")}.png`;
  const img = new Image();
  img.src = src;
  return src;
});

const LEAVE_AT = 72;
let pointerX = innerWidth * 0.72;
let pointerY = innerHeight * 0.28;
let followX = 0;
let followY = 0;
let heroCell = 12;
let followCell = 12;
let mode = "hero";
let flight = 0;

function clamp(n, a, b) {
  return Math.max(a, Math.min(b, n));
}

function followerSize() {
  return matchMedia("(max-width: 820px)").matches ? 72 : 108;
}

function setFollowerSize(size) {
  follower.style.setProperty("--luna-size", `${size}px`);
}

// Same 5x5 gaze the app uses: gx/gy in -2..2, cell = (gy + 2) * 5 + (gx + 2).
function gazeCell(el, x, y) {
  const rect = el.getBoundingClientRect();
  if (!rect.width) return 12;
  const cx = rect.left + rect.width / 2;
  const cy = rect.top + rect.height / 2;
  const radius = Math.max(180, rect.width * 1.15);
  const gx = clamp(Math.round(((x - cx) / radius) * 2), -2, 2);
  const gy = clamp(Math.round(((y - cy) / radius) * 2), -2, 2);
  return (gy + 2) * 5 + (gx + 2);
}

function paintGaze() {
  if (mode === "hero") {
    const nextHero = gazeCell(hero, pointerX, pointerY);
    if (nextHero !== heroCell) {
      heroCell = nextHero;
      hero.src = frames[heroCell];
    }
    return;
  }
  const nextFollow = gazeCell(face, pointerX, pointerY);
  if (nextFollow !== followCell) {
    followCell = nextFollow;
    face.src = frames[followCell];
    hero.src = frames[followCell];
  }
}

function followTarget(size) {
  return {
    x: clamp(pointerX + 58, 8, innerWidth - size - 8),
    y: clamp(pointerY + 52, 8, innerHeight - size - 28),
  };
}

function hitElement() {
  return document.elementsFromPoint(pointerX, pointerY).find((node) => node.closest?.(".sheet, .follower")) || null;
}

function pointerOnDownload() {
  const el = hitElement();
  return Boolean(el && el.closest(".downloads a, #baixar a"));
}

function pointerOnControl() {
  if (pointerOnDownload()) return false;
  const el = hitElement();
  return Boolean(el && el.closest("a, button, video, #notebook"));
}

function placeFollower(x, y) {
  followX = x;
  followY = y;
  follower.style.transform = `translate(${x}px, ${y}px)`;
}

function setHeroAway(away) {
  stage.classList.toggle("is-empty", away);
  heroNote.textContent = away ? t("leftToFollow") : t("looking");
}

function easeOut(t) {
  return 1 - (1 - t) ** 3;
}

function fly(from, toSize, done) {
  const start = performance.now();
  const duration = reduceMotion ? 1 : 720;
  const token = ++flight;
  follower.classList.add("is-on");
  follower.classList.remove("is-following");

  function step(now) {
    if (token !== flight) return;
    const t = clamp((now - start) / duration, 0, 1);
    const e = easeOut(t);
    const size = from.width + (toSize - from.width) * e;
    const target = mode === "returning"
      ? { x: hero.getBoundingClientRect().left, y: hero.getBoundingClientRect().top }
      : followTarget(size);
    const end = mode === "returning"
      ? { x: target.x, y: target.y }
      : target;
    setFollowerSize(size);
    placeFollower(
      from.left + (end.x - from.left) * e,
      from.top + (end.y - from.top) * e,
    );
    paintGaze();
    if (t < 1) requestAnimationFrame(step);
    else done();
  }
  requestAnimationFrame(step);
}

function leaveHero() {
  if (mode !== "hero") return;
  const rect = hero.getBoundingClientRect();
  mode = "leaving";
  setHeroAway(true);
  face.src = hero.src;
  followCell = heroCell;
  fly({ left: rect.left, top: rect.top, width: rect.width }, followerSize(), () => {
    mode = "follow";
    follower.classList.add("is-following");
    setFollowerSize(followerSize());
    syncScroll();
  });
}

function returnHome() {
  if (mode !== "follow") return;
  mode = "returning";
  const size = follower.offsetWidth || followerSize();
  fly({ left: followX, top: followY, width: size }, hero.getBoundingClientRect().width, () => {
    mode = "hero";
    follower.classList.remove("is-on", "is-following");
    setHeroAway(false);
    setFollowerSize(followerSize());
    syncScroll();
  });
}

function snapFollow() {
  mode = "follow";
  setHeroAway(true);
  const size = followerSize();
  const target = followTarget(size);
  setFollowerSize(size);
  placeFollower(target.x, target.y);
  follower.classList.add("is-on", "is-following");
  face.src = hero.src;
}

function syncScroll() {
  if (document.body.classList.contains("intro-lock")) {
    if (scrollY) scrollTo(0, 0);
    return;
  }
  if (mode === "leaving" || mode === "returning") return;
  if (scrollY > LEAVE_AT && mode === "hero") leaveHero();
  else if (scrollY <= LEAVE_AT && mode === "follow") returnHome();
}

function tick() {
  const happy = pointerOnDownload() && !document.body.classList.contains("intro-lock");
  follower.classList.toggle("is-happy", happy && mode === "follow");
  stage.classList.toggle("is-happy", happy && mode === "hero");
  const tag = follower.querySelector("span");
  const caption = happy ? t("yay") : t("following");
  if (tag && tag.textContent !== caption) tag.textContent = caption;
  const note = happy ? t("yayDownload") : t("looking");
  if (mode === "hero" && heroNote.textContent !== note) heroNote.textContent = note;
  if (mode === "follow") {
    follower.classList.toggle("is-clear", !happy && pointerOnControl());
    const size = followerSize();
    setFollowerSize(size);
    if (reduceMotion) {
      const parked = { x: innerWidth - size - 18, y: innerHeight - size - 36 };
      placeFollower(parked.x, parked.y);
    } else {
      const target = followTarget(size);
      placeFollower(
        followX + (target.x - followX) * 0.14,
        followY + (target.y - followY) * 0.14,
      );
    }
  }
  if (happy) {
    if (face.getAttribute("src") !== frames[12]) face.src = frames[12];
    if (hero.getAttribute("src") !== frames[12]) hero.src = frames[12];
  } else {
    paintGaze();
  }
  requestAnimationFrame(tick);
}

addEventListener("pointermove", (event) => {
  pointerX = event.clientX;
  pointerY = event.clientY;
}, { passive: true });

addEventListener("pointerdown", (event) => {
  pointerX = event.clientX;
  pointerY = event.clientY;
}, { passive: true });

addEventListener("scroll", syncScroll, { passive: true });
addEventListener("resize", () => {
  if (mode === "follow") setFollowerSize(followerSize());
});

function fitNotebook() {
  const width = notebook.clientWidth;
  const scale = Math.min(1, width / 560);
  scaleBox.style.transform = `scale(${scale})`;
  notebook.style.setProperty("--scale", scale);
  notebook.style.height = `${280 * scale}px`;
  const faceArt = document.querySelector("#notebook-face");
  if (faceArt) {
    faceArt.style.left = `${32 * scale}px`;
    faceArt.style.top = `${58 * scale}px`;
    faceArt.style.width = `${150 * scale}px`;
    faceArt.style.height = `${150 * scale}px`;
  }
}

async function mountNotebook() {
  const file = lang === "pt" ? "luna.mui?v=9" : "luna-en.mui?v=9";
  const [{ mount }, source] = await Promise.all([
    import("./play/host.js"),
    fetch(file).then((res) => {
      if (!res.ok) throw Error(file + " HTTP " + res.status);
      return res.text();
    }),
  ]);
  notebookView?.destroy();
  notebookView = await mount(scaleBox, source);
  notebookReady = true;
  status.textContent = "Powered by MocidaUI and Mikasa";
  fitNotebook();
}

async function openNotebook() {
  fitNotebook();
  new ResizeObserver(fitNotebook).observe(notebook);
  notebook.addEventListener("click", (event) => {
    const button = event.target.closest("button");
    if (!button) return;
    const label = button.textContent.trim();
    const line = document.querySelector("#notebook-line");
    if (label === t("sayHi") || label === "Say hi" || label === "Diz oi") {
      line.textContent = t("hi");
      speakLuna(t("hi"));
    } else if (label === t("ask") || label === "Ask" || label === "Pergunta") {
      line.textContent = t("question");
      speakLuna(t("question"));
    }
  });
  await refreshNotebook();
}

const talkFrames = [
  "assets/luna/talk-closed.png",
  "assets/luna/talk-half.png",
  "assets/luna/talk-open.png",
  "assets/luna/talk-half.png",
];
let talkTimer = 0;
let talkToken = 0;

function notebookFace() {
  return document.querySelector("#notebook-face");
}

function stopTalking() {
  clearInterval(talkTimer);
  talkTimer = 0;
  const faceArt = notebookFace();
  if (faceArt) faceArt.src = "assets/luna/gaze-12.png";
  notebook.classList.remove("is-talking");
}

function startTalking() {
  stopTalking();
  notebook.classList.add("is-talking");
  const faceArt = notebookFace();
  let step = 0;
  talkTimer = setInterval(() => {
    step = (step + 1) % talkFrames.length;
    if (faceArt) faceArt.src = talkFrames[step];
  }, 120);
}

function femaleVoice() {
  const prefix = lang === "pt" ? "pt" : "en";
  const voices = speechSynthesis.getVoices().filter((item) => item.lang.toLowerCase().startsWith(prefix));
  const female = lang === "pt"
    ? /maria|francisca|luciana|helena|female/i
    : /zira|aria|jenny|susan|samantha|hazel|female/i;
  const local = voices.find((item) => female.test(item.name))
    || voices.find((item) => !/daniel|david|mark|male/i.test(item.name))
    || voices[0];
  if (local) return local;
  const anyFemale = speechSynthesis.getVoices().find((item) => /maria|zira|aria|jenny|susan|samantha|hazel|francisca|luciana|helena|female/i.test(item.name));
  return anyFemale || null;
}

function speakLuna(line) {
  if (!window.speechSynthesis) return;
  const speak = () => {
    const token = ++talkToken;
    speechSynthesis.cancel();
    stopTalking();
    const utter = new SpeechSynthesisUtterance(line);
    utter.lang = lang === "pt" ? "pt-BR" : "en-US";
    utter.rate = 0.94;
    utter.pitch = 1;
    const chosen = femaleVoice();
    if (chosen) utter.voice = chosen;
    notebook.dataset.voice = chosen ? chosen.name : "";
    utter.onstart = () => { if (token === talkToken) startTalking(); };
    utter.onend = () => { if (token === talkToken) stopTalking(); };
    utter.onerror = () => { if (token === talkToken) stopTalking(); };
    speechSynthesis.speak(utter);
  };
  if (speechSynthesis.getVoices().length) speak();
  else speechSynthesis.addEventListener("voiceschanged", speak, { once: true });
}

const demo = document.querySelector("#demo-video");
new IntersectionObserver(([entry]) => {
  if (!entry.isIntersecting) demo.pause();
}).observe(demo);

const themeBtn = document.querySelector("#theme-btn");

function applyTheme(theme) {
  document.documentElement.dataset.theme = theme;
  localStorage.setItem("luna-theme", theme);
  document.querySelector("#theme-label").textContent = theme === "dark" ? t("themeLight") : t("themeDark");
}

applyLang(lang);
themeBtn.addEventListener("click", () => {
  applyTheme(document.documentElement.dataset.theme === "dark" ? "light" : "dark");
});
document.querySelector("#lang-btn").addEventListener("click", () => {
  applyLang(lang === "pt" ? "en" : "pt");
});

const intro = document.querySelector("#intro");
const introHint = document.querySelector("#intro-hint");
const meteorSound = new Audio("assets/meteor.wav");
const boomSound = new Audio("assets/explosion.wav");
meteorSound.preload = "auto";
boomSound.preload = "auto";
meteorSound.volume = 0.82;
boomSound.volume = 0.95;
meteorSound.addEventListener("playing", () => {
  if (intro) intro.dataset.sound = "on";
});

let meteorRun = 0;
let introTimer = 0;
let waitingForSound = false;
let leavingSpace = false;

function fadeMeteorSound() {
  const startVolume = meteorSound.volume;
  const started = performance.now();
  function step(now) {
    const t = Math.min(1, (now - started) / 700);
    meteorSound.volume = startVolume * (1 - t);
    if (t < 1 && !meteorSound.paused) requestAnimationFrame(step);
    else meteorSound.pause();
  }
  requestAnimationFrame(step);
}

function heroSpot() {
  const rect = hero.getBoundingClientRect();
  if (!rect.width) {
    return { x: innerWidth * 0.5, y: innerHeight * 0.46, left: innerWidth * 0.5 - 110, top: innerHeight * 0.46 - 110, width: 220 };
  }
  return {
    x: rect.left + rect.width / 2,
    y: rect.top + rect.height / 2,
    left: rect.left,
    top: rect.top,
    width: rect.width,
  };
}

function placeIntroLuna() {
  const luna = document.querySelector("#intro-luna");
  const spot = heroSpot();
  luna.style.left = `${spot.left}px`;
  luna.style.top = `${spot.top}px`;
  luna.style.width = `${spot.width}px`;
  const flash = document.querySelector("#intro-flash");
  if (flash) {
    flash.style.background = `radial-gradient(circle at ${spot.x}px ${spot.y}px, #fff6d8 0, #f0b15a55 18%, transparent 42%)`;
  }
}

function playBoom() {
  boomSound.currentTime = 0;
  boomSound.play().then(() => {
    if (intro) intro.dataset.boom = "on";
  }).catch(() => {});
}

function lockIntroScroll() {
  scrollTo(0, 0);
  document.documentElement.classList.add("intro-lock");
  document.body.classList.add("intro-lock");
}

function unlockIntroScroll() {
  document.documentElement.classList.remove("intro-lock");
  document.body.classList.remove("intro-lock");
}

function blockIntroScroll(event) {
  if (document.body.classList.contains("intro-lock")) event.preventDefault();
}

function finishIntro() {
  if (!intro || leavingSpace) return;
  leavingSpace = true;
  meteorRun += 1;
  clearTimeout(introTimer);
  placeIntroLuna();
  const landed = document.querySelector("#intro-luna");
  landed.classList.add("is-in");
  document.querySelector("#meteor").style.opacity = "0";
  document.body.classList.add("is-leaving");
  document.body.classList.remove("is-intro");
  intro.classList.add("is-leaving");
  fadeMeteorSound();
  leaveSpace();
  setTimeout(() => {
    intro.remove();
    document.body.classList.remove("is-leaving");
    unlockIntroScroll();
  }, 1250);
}

function logoPoint(cx, cy, size, scale, rot, nx, ny) {
  const rad = (rot * Math.PI) / 180;
  const lx = (nx - 0.5) * size * scale;
  const ly = (ny - 0.5) * size * scale;
  return {
    x: cx + lx * Math.cos(rad) - ly * Math.sin(rad),
    y: cy + lx * Math.sin(rad) + ly * Math.cos(rad),
  };
}

function drawSky(canvas, trail, sparks) {
  const ctx = canvas.getContext("2d");
  const dpr = devicePixelRatio || 1;
  if (canvas.width !== Math.floor(innerWidth * dpr) || canvas.height !== Math.floor(innerHeight * dpr)) {
    canvas.width = Math.floor(innerWidth * dpr);
    canvas.height = Math.floor(innerHeight * dpr);
  }
  ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
  ctx.clearRect(0, 0, innerWidth, innerHeight);
  ctx.fillStyle = "#f7edd8";
  for (let i = 0; i < 90; i++) {
    const x = (i * 89) % innerWidth;
    const y = (i * 47) % innerHeight;
    ctx.globalAlpha = 0.22 + (i % 6) * 0.08;
    ctx.fillRect(x, y, i % 7 === 0 ? 2 : 1.2, i % 7 === 0 ? 2 : 1.2);
  }
  ctx.globalAlpha = 1;
  if (trail.length) {
    const tip = trail[trail.length - 1];
    const pulse = 0.55 + 0.45 * Math.sin(performance.now() / 90);
    ctx.lineCap = "round";
    for (let i = 0; i < 5; i++) {
      const along = 0.15 + i * 0.18;
      const gx = tip.moonX + (tip.x - tip.moonX) * along;
      const gy = tip.moonY + (tip.y - tip.moonY) * along;
      const radius = (16 + i * 5) * pulse;
      const glow = ctx.createRadialGradient(gx, gy, 0, gx, gy, radius);
      glow.addColorStop(0, `rgba(236, 242, 255, ${0.28 + i * 0.08})`);
      glow.addColorStop(0.55, `rgba(168, 190, 255, ${0.16 + i * 0.04})`);
      glow.addColorStop(1, "rgba(150, 176, 255, 0)");
      ctx.fillStyle = glow;
      ctx.beginPath();
      ctx.arc(gx, gy, radius, 0, Math.PI * 2);
      ctx.fill();
    }
  }
  for (const spark of sparks) {
    ctx.strokeStyle = `rgba(220, 230, 255, ${spark.a})`;
    ctx.lineWidth = spark.w;
    ctx.beginPath();
    ctx.moveTo(spark.x, spark.y);
    ctx.lineTo(spark.x - spark.dx, spark.y - spark.dy);
    ctx.stroke();
  }
}

function flyMeteor() {
  const run = ++meteorRun;
  const meteor = document.querySelector("#meteor");
  const luna = document.querySelector("#intro-luna");
  const flash = document.querySelector("#intro-flash");
  const canvas = document.querySelector("#intro-sky");
  const start = performance.now();
  const fallMs = 2000;
  const trail = [];
  const sparks = [];
  flash.classList.remove("is-on");
  intro.classList.remove("is-hit");
  luna.classList.remove("is-in");
  meteor.style.opacity = "1";
  meteor.style.transition = "none";

  function frame(now) {
    if (run !== meteorRun || !intro || leavingSpace) return;
    const t = Math.min(1, (now - start) / fallMs);
    const ease = t * t * (3 - 2 * t);
    const size = meteor.offsetWidth || 220;
    const land = heroSpot();
    const x = innerWidth * 0.1 + (land.x - innerWidth * 0.1) * ease;
    const y = innerHeight * 0.08 + (land.y - innerHeight * 0.08) * ease + Math.sin(ease * Math.PI) * 18;
    const scale = 0.55 + 0.5 * ease;
    const rot = -22 + 16 * ease;
    meteor.style.left = `${x}px`;
    meteor.style.top = `${y}px`;
    meteor.style.transform = `translate(-50%, -50%) rotate(${rot}deg) scale(${scale})`;

    const tip = logoPoint(x, y, size, scale, rot, 0.077, 0.086);
    const moon = logoPoint(x, y, size, scale, rot, 0.6, 0.609);
    const axisX = tip.x - moon.x;
    const axisY = tip.y - moon.y;
    const axisLen = Math.hypot(axisX, axisY) || 1;
    trail.push({
      x: tip.x,
      y: tip.y,
      moonX: moon.x,
      moonY: moon.y,
    });
    if (trail.length > 2) trail.shift();
    drawSky(canvas, trail, sparks);

    if (t < 1) {
      requestAnimationFrame(frame);
      return;
    }

    meteor.style.transition = "opacity 0.35s ease, transform 0.35s ease";
    meteor.style.opacity = "0";
    flash.classList.add("is-on");
    intro.classList.add("is-hit");
    placeIntroLuna();
    luna.classList.add("is-in");
    playBoom();
    const burst = performance.now();
    const debris = Array.from({ length: 18 }, () => ({
      x: land.x,
      y: land.y,
      vx: (Math.random() - 0.5) * 9,
      vy: (Math.random() - 0.7) * 8,
      a: 1,
    }));
    function impact(nowImpact) {
      if (run !== meteorRun || !intro || leavingSpace) return;
      const age = (nowImpact - burst) / 700;
      for (const bit of debris) {
        bit.x += bit.vx;
        bit.y += bit.vy;
        bit.vy += 0.18;
        bit.a = Math.max(0, 1 - age);
      }
      drawSky(canvas, [], debris.map((bit) => ({
        x: bit.x, y: bit.y, dx: bit.vx * 3.2, dy: bit.vy * 3.2, w: 2.6, a: bit.a,
      })));
      if (age < 1) requestAnimationFrame(impact);
      else drawSky(canvas, [], []);
    }
    requestAnimationFrame(impact);
  }
  requestAnimationFrame(frame);
}

function beginMeteor() {
  waitingForSound = false;
  if (introHint) introHint.hidden = true;
  meteorSound.currentTime = 0;
  meteorSound.play().catch(() => {});
  flyMeteor();
  clearTimeout(introTimer);
  introTimer = setTimeout(finishIntro, 3400);
}

function leaveSpace() {
  const canvas = document.querySelector("#intro-sky");
  if (!canvas) return;
  const started = performance.now();
  const stars = Array.from({ length: 70 }, (_, i) => ({
    x: (i * 89) % innerWidth,
    y: (i * 47) % innerHeight,
    s: i % 7 === 0 ? 2 : 1.2,
  }));
  function frame(now) {
    if (!intro || !intro.isConnected) return;
    const t = Math.min(1, (now - started) / 1000);
    const ctx = canvas.getContext("2d");
    const dpr = devicePixelRatio || 1;
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    ctx.clearRect(0, 0, innerWidth, innerHeight);
    ctx.fillStyle = "#f7edd8";
    for (const star of stars) {
      star.y -= 2.4 + t * 10;
      ctx.globalAlpha = (1 - t) * 0.8;
      ctx.fillRect(star.x, star.y, star.s, star.s + t * 16);
    }
    ctx.globalAlpha = 1;
    if (t < 1) requestAnimationFrame(frame);
  }
  requestAnimationFrame(frame);
}

addEventListener("wheel", blockIntroScroll, { passive: false });
addEventListener("touchmove", blockIntroScroll, { passive: false });
addEventListener("keydown", (event) => {
  if (!document.body.classList.contains("intro-lock")) return;
  if (event.key === "Escape") return finishIntro();
  if (["Enter", " "].includes(event.key)) {
    event.preventDefault();
    if (waitingForSound) beginMeteor(); else finishIntro();
    return;
  }
  if (["ArrowDown", "ArrowUp", "PageDown", "PageUp", "Home", "End", " ", "Spacebar"].includes(event.key)) {
    event.preventDefault();
  }
});

if (!reduceMotion && intro && !location.hash) {
  intro.hidden = false;
  introTimer = setTimeout(finishIntro, 4500);
  lockIntroScroll();
  document.body.classList.add("is-intro");
  meteorSound.play().then(() => {
    if (leavingSpace) return;
    clearTimeout(introTimer);
    flyMeteor();
    introTimer = setTimeout(finishIntro, 3400);
  }).catch(() => {
    if (leavingSpace) return;
    waitingForSound = true;
    if (introHint) introHint.hidden = false;
    drawSky(document.querySelector("#intro-sky"), [], []);
    clearTimeout(introTimer);
    introTimer = setTimeout(() => {
      waitingForSound = false;
      if (introHint) introHint.hidden = true;
      flyMeteor();
      introTimer = setTimeout(finishIntro, 2550);
    }, 1150);
  });
  intro.addEventListener("click", () => {
    if (waitingForSound) beginMeteor();
    else finishIntro();
  });
} else {
  intro?.remove();
  unlockIntroScroll();
}

setFollowerSize(followerSize());
if (scrollY > LEAVE_AT) snapFollow();
tick();
openNotebook();
