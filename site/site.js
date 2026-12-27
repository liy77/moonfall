const hero = document.querySelector("#hero-luna");
const notebook = document.querySelector("#notebook");
const scaleBox = document.querySelector("#notebook-scale");
const status = document.querySelector("#notebook-status");
const demo = document.querySelector("#demo-video");

const copy = {
  en: {
    introHint: "click to skip",
    look: "What she does",
    book: "Notebook",
    download: "Download",
    theme: "Switch theme",
    greet: "Hi. I'm Luna.",
    lead: "Talk to your PC. I listen, look at the screen and do it. I open things, click, type, drag files and even play for you.",
    windows: "Download for Windows",
    shortcut: "Free and open source. Talk with <kbd>Alt</kbd> + <kbd>Space</kbd>.",
    leftToFollow: "she left to follow you",
    following: "following you",
    yay: "yay!",
    yayDownload: "yay, let's download!",
    eyes: "she's looking at you",
    sound: "▶  Watch with sound",
    client: "Three fields and Save in about 2 seconds. Real speed.",
    report: "She finds the report, attaches it and asks before sending.",
    osu: "60 notes out of 60, just by watching the screen.",
    setup: "Set her up your way",
    voiceShot: "Voice on this PC, or in the cloud with your key",
    notesShot: "Her notes stay on this PC",
    audioFail: "Could not play the recording. Try again.",
    meta: "Say it, and Luna does it. She listens, looks at the screen, and works on your PC.",
    heroTitle: "Say it, and she does it",
    promptClient: "“Add Emma Stone as a client.”",
    promptReport: "“Send the Q3 report to Emma.”",
    promptOsu: "“Play this osu! map for me.”",
    speakTitle: "Stops when you talk",
    speakBody: "Speak over her and she goes quiet and listens. Transcription can run on your own PC, with NVIDIA Parakeet.",
    appsTitle: "Knows your apps",
    appsBody: "She finds buttons and fields by name, drags files between windows and sends messages after asking you.",
    remembersTitle: "Remembers",
    remembersBody: "She writes notes on her own, which you can edit, and finds a page you already visited.",
    asksTitle: "Asks first",
    asksBody: "Paying, buying and deleting for good always need your click.",
    filmAria: "MoonFall film. Click to play with sound.",
    takeTitle: "Take her home",
    winBody: "Windows 10 and 11. One file, nothing to install.",
    debName: "Ubuntu, Debian",
    debBody: "Ubuntu 24.04, Debian 13 and newer.",
    tarName: "Other Linux",
    tarBody: "Unpack it and run ./install.sh. No root needed.",
    smartscreen: "Windows may show SmartScreen, because the program is not signed yet: choose “More info”, then “Run anyway”. macOS is still experimental.",
    fromCode: "Install from the code",
    notebookTitle: "Luna's notebook",
    notebookLead: "This page of hers is drawn by MocidaUI, the same library that draws the app.",
    notebookIdle: "What are we doing today?",
    notebookOpen: "opening the notebook…",
    notebookFail: "The notebook did not open in this browser.",
    notebookReady: "Made with MocidaUI and Mikasa",
    footer: "MoonFall is made by <a href=\"https://github.com/liy77\">Liy77</a>, with MocidaUI and Mikasa",
    sayHi: "Say hi",
    ask: "Ask me",
    hi: "Hi!",
    question: "What do you want to know?",
  },
  pt: {
    introHint: "clique para pular",
    look: "O que ela faz",
    book: "Caderno",
    download: "Baixar",
    theme: "Trocar tema",
    greet: "Oi. Sou a Luna.",
    lead: "Fale com seu PC. Eu escuto, olho a tela e faço o que você pede. Abro programas, clico, digito, arrasto arquivos e até jogo por você.",
    windows: "Baixar para Windows",
    shortcut: "Grátis e de código aberto. Fale com <kbd>Alt</kbd> + <kbd>Espaço</kbd>.",
    leftToFollow: "ela saiu pra te seguir",
    following: "te seguindo",
    yay: "eba!",
    yayDownload: "eba, vamos baixar!",
    eyes: "ela está de olho em você",
    sound: "▶  Assistir com som",
    client: "Três campos e um clique em Salvar em cerca de 2 segundos. Velocidade real.",
    report: "Ela encontra o relatório, anexa e pergunta antes de enviar.",
    osu: "60 notas de 60, só de olhar para a tela.",
    setup: "Deixe a Luna do seu jeito",
    voiceShot: "Voz neste PC ou na nuvem com a sua chave",
    notesShot: "As anotações ficam neste PC",
    audioFail: "Não foi possível tocar a gravação. Tente de novo.",
    meta: "Diga, e a Luna faz. Ela escuta, olha a tela e trabalha no seu PC.",
    heroTitle: "Diga, e ela faz",
    promptClient: "“Adiciona a Emma Stone como cliente.”",
    promptReport: "“Manda o relatório do terceiro trimestre pra Emma.”",
    promptOsu: "“Joga este mapa de osu! pra mim.”",
    speakTitle: "Para quando você fala",
    speakBody: "Fale por cima e ela fica quieta e escuta. A transcrição pode rodar no seu PC, com o NVIDIA Parakeet.",
    appsTitle: "Conhece seus apps",
    appsBody: "Acha botões e campos pelo nome, arrasta arquivos entre janelas e manda mensagem depois de te perguntar.",
    remembersTitle: "Lembra",
    remembersBody: "Anota sozinha, você pode editar, e acha uma página que você já visitou.",
    asksTitle: "Pergunta antes",
    asksBody: "Pagar, comprar e apagar de vez sempre precisam do seu clique.",
    filmAria: "Filme do MoonFall. Clique para tocar com som.",
    takeTitle: "Leve ela pra casa",
    winBody: "Windows 10 e 11. Um arquivo, nada para instalar.",
    debName: "Ubuntu, Debian",
    debBody: "Ubuntu 24.04, Debian 13 e mais novos.",
    tarName: "Outro Linux",
    tarBody: "Descompacte e rode ./install.sh. Sem root.",
    smartscreen: "O Windows pode mostrar o SmartScreen, porque o programa ainda não está assinado: escolha “Mais informações” e depois “Executar assim mesmo”. O macOS ainda é experimental.",
    fromCode: "Instalar pelo código",
    notebookTitle: "Caderno da Luna",
    notebookLead: "Esta página dela é desenhada pelo MocidaUI, a mesma biblioteca que desenha o app.",
    notebookIdle: "O que vamos fazer hoje?",
    notebookOpen: "abrindo o caderno…",
    notebookFail: "O caderno não abriu neste navegador.",
    notebookReady: "Feito com MocidaUI e Mikasa",
    footer: "O MoonFall é feito por <a href=\"https://github.com/liy77\">Liy77</a>, com MocidaUI e Mikasa",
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
let pointerX = innerWidth * 0.7;
let pointerY = innerHeight * 0.3;
const stage = document.querySelector(".stage");
const heroNote = document.querySelector("#hero-note");
const follower = document.querySelector("#follower");
const face = document.querySelector("#follower-face");
const mouseMotion = matchMedia("(min-width: 851px) and (hover: hover) and (pointer: fine) and (prefers-reduced-motion: no-preference)");
const LEAVE_AT = 72;
let followX = 0, followY = 0, flight = 0;
let mode = "hero", scheduled = false, happy = false, blink = false;
let pointerInside = false;

function t(key) {
  return copy[lang][key];
}

function applyLang(next) {
  silence();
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
  document.querySelectorAll("[data-i18n-aria]").forEach((el) => {
    el.setAttribute("aria-label", t(el.dataset.i18nAria));
  });
  document.querySelectorAll("[data-i18n-content]").forEach((el) => {
    el.setAttribute("content", t(el.dataset.i18nContent));
  });
  document.querySelector("#lang-label").textContent = lang === "pt" ? "English" : "Português";
  const line = document.querySelector("#notebook-line");
  if (line) {
    if (line.textContent === copy.en.hi || line.textContent === copy.pt.hi) line.textContent = t("hi");
    else if (line.textContent === copy.en.question || line.textContent === copy.pt.question) line.textContent = t("question");
    else line.textContent = t("notebookIdle");
  }
  if (status) status.textContent = notebookReady ? t("notebookReady") : t("notebookOpen");
  if (notebookReady) refreshNotebook();
  scheduleFollow();
}

let compactBook = notebook.clientWidth < 490;
function refreshNotebook() {
  if (mounting) return mounting;
  const requested = lang;
  const wasCompact = compactBook;
  mounting = mountNotebook().catch((error) => {
    // Static controls keep the local recordings accessible on a failed module
    // fetch or in browsers that disable WebAssembly.
    console.warn("Notebook renderer unavailable", error);
    notebookView?.destroy();
    notebookView = null;
    const panel = document.createElement("div");
    panel.className = "notebook-basic";
    const heading = document.createElement("strong");
    heading.textContent = t("notebookTitle");
    panel.append(heading);
    for (const name of ["sayHi", "ask"]) {
      const button = document.createElement("button");
      button.type = "button";
      button.textContent = t(name);
      panel.append(button);
    }
    scaleBox.replaceChildren(panel);
    notebookReady = true;
    fitNotebook();
    status.textContent = lang === "pt" ? "Ouça a Luna" : "Hear Luna";
  }).finally(() => {
    mounting = null;
    if (requested !== lang || wasCompact !== compactBook) refreshNotebook();
  });
  return mounting;
}

const frames = Array.from({ length: 25 }, (_, i) => `assets/luna/gaze-${String(i).padStart(2, "0")}.png`);
frames.forEach((src) => { const img = new Image(); img.src = src; });

function clamp(n, a, b) {
  return Math.max(a, Math.min(b, n));
}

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


for (const name of ["happy", "blink"]) {
  const img = new Image();
  img.src = "assets/luna/" + name + ".png";
}

function paintGaze() {
  const target = mode === "hero" ? hero : face;
  const image = happy ? "assets/luna/happy.png" : blink ? "assets/luna/blink.png" :
    frames[gazeCell(target, pointerX, pointerY)];
  if (target.getAttribute("src") !== image) target.src = image;
  const faceArt = document.querySelector("#notebook-face");
  if (faceArt && !notebook.classList.contains("is-talking")) {
    const src = frames[gazeCell(faceArt, pointerX, pointerY)];
    if (faceArt.getAttribute("src") !== src) faceArt.src = src;
  }
}

function fitNotebook() {
  const width = notebook.clientWidth;
  const compact = width < 490;
  if (compact !== compactBook) {
    compactBook = compact;
    refreshNotebook();
  }
  notebook.classList.toggle("compact", compact);
  const scale = width / (compact ? 320 : 560);
  scaleBox.style.transform = `scale(${scale})`;
  notebook.style.height = `${(compact ? 194 : 280) * scale}px`;
  const faceArt = document.querySelector("#notebook-face");
  if (faceArt) {
    faceArt.style.left = `${(compact ? 14 : 28) * scale}px`;
    faceArt.style.top = `${(compact ? 22 : 72) * scale}px`;
    faceArt.style.width = `${(compact ? 80 : 128) * scale}px`;
    faceArt.style.height = `${(compact ? 80 : 128) * scale}px`;
  }
  const line = document.querySelector("#notebook-line");
  if (line) {
    line.style.fontSize = Math.max(15, (compact ? 18 : 24) * scale) + "px";
    line.style.width = ((compact ? 201 : 365) * scale) + "px";
    line.style.left = `${(compact ? 105 : 176) * scale}px`;
    line.style.top = `${(compact ? 62 : 108) * scale}px`;
  }
}

async function mountNotebook() {
  const file = (lang === "pt" ? "luna" : "luna-en") + (compactBook ? "-compact" : "") + ".mui?v=25";
  const [{ mount }, source] = await Promise.all([
    import("./play/host.js?v=24"),
    fetch(file).then((res) => {
      if (!res.ok) throw Error(file + " HTTP " + res.status);
      return res.text();
    }),
  ]);
  notebookView?.destroy();
  scaleBox.replaceChildren();
  notebookView = await mount(scaleBox, source);
  notebookReady = true;
  status.textContent = t("notebookReady");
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
      speakLuna("hi");
    } else if (label === t("ask") || label === "Ask me" || label === "Ask" || label === "Pergunta") {
      line.textContent = t("question");
      speakLuna("ask");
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


function stopTalking() {
  clearInterval(talkTimer);
  talkTimer = 0;
  notebook.classList.remove("is-talking");
  paintGaze();
}

function startTalking() {
  stopTalking();
  notebook.classList.add("is-talking");
  const faceArt = document.querySelector("#notebook-face");
  let step = 0;
  talkTimer = setInterval(() => {
    step = (step + 1) % talkFrames.length;
    if (faceArt) faceArt.src = talkFrames[step];
  }, 120);
}


// Rendered once with Kokoro af_heart at the film's 1.1x speed.
const lines = new Map(["en-hi", "en-ask", "pt-hi", "pt-ask"].map(key =>
  [key, new Audio("assets/audio/" + key + ".mp3")]));
let playing = null;
function silence() {
  if (!playing) return;
  playing.onplaying = playing.onended = playing.onerror = null;
  playing.pause();
  playing.currentTime = 0;
  playing = null;
  stopTalking();
}
function speakLuna(key) {
  silence();
  demo.pause();
  status.textContent = t("notebookReady");
  const sample = lines.get(lang + "-" + key);
  playing = sample;
  const fail = () => {
    if (playing !== sample || sample.onerror !== fail) return;
    silence();
    status.textContent = t("audioFail");
  };
  sample.onplaying = startTalking;
  sample.onended = silence;
  sample.onerror = fail;
  sample.play().catch(fail);
}
const reduceMotion = matchMedia("(prefers-reduced-motion: reduce)").matches;
const clip = document.querySelector("#clip");
const prompts = document.querySelectorAll("[data-example]");
for (const button of prompts) {
  button.onclick = () => {
    for (const item of prompts) item.setAttribute("aria-pressed", String(item === button));
    const key = button.dataset.example;
    const caption = document.querySelector("#clip-note");
    caption.dataset.i18n = key;
    caption.textContent = t(key);
    clip.src = "media/" + key + ".mp4";
    clip.play().catch(() => { clip.controls = true; });
  };
}
clip.controls = reduceMotion;
const sound = document.querySelector("#sound");
demo.onplay = () => { if (!demo.muted) silence(); };
demo.onvolumechange = () => {
  sound.hidden = !demo.muted;
  if (!demo.muted && !demo.paused) silence();
};
sound.onclick = () => {
  silence();
  demo.muted = false;
  demo.currentTime = 0;
  demo.play().catch(() => { demo.controls = true; });
};
const observer = new IntersectionObserver(entries => {
  for (const {target, isIntersecting} of entries) {
    if (!isIntersecting) target.pause();
    else if (!reduceMotion && target.muted && !playing) target.play().catch(() => {});
  }
}, {threshold: 0.32});
observer.observe(demo);
observer.observe(clip);
const theme = document.querySelector("#theme-btn");
function applyTheme(value) {
  document.documentElement.dataset.theme = value;
  theme.firstElementChild.textContent = value === "dark" ? "☼" : "☾";
  localStorage.setItem("luna-theme", value);
}
theme.onclick = () => applyTheme(document.documentElement.dataset.theme === "dark" ? "light" : "dark");
applyTheme(document.documentElement.dataset.theme);

function setFollowerSize(size) {
  follower.style.setProperty("--luna-size", `${size}px`);
}

function placeFollower(x, y) {
  followX = x;
  followY = y;
  follower.style.transform = `translate(${x}px, ${y}px)`;
}

function setHeroAway(away) {
  stage.classList.toggle("is-empty", away);
  heroNote.textContent = away ? t("leftToFollow") : t("eyes");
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

  fly({ left: rect.left, top: rect.top, width: rect.width }, followerSize(), () => {
    mode = "follow";
    follower.classList.add("is-following");
    setFollowerSize(followerSize());
    syncScroll();
    scheduleFollow();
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
    scheduleFollow();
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
  if (!mouseMotion.matches) return;
  if (document.body.classList.contains("intro-lock")) {
    if (scrollY) scrollTo(0, 0);
    return;
  }
  if (mode === "leaving" || mode === "returning") return;
  if (scrollY > LEAVE_AT && mode === "hero") leaveHero();
  else if (scrollY <= LEAVE_AT && mode === "follow") returnHome();
}


function followerSize() {
  return innerWidth <= 820 ? 72 : 108;
}
function followTarget(size) {
  const left = pointerX + size + 60 > innerWidth ? pointerX - size - 42 : pointerX + 48;
  const top = pointerY + size + 86 > innerHeight ? pointerY - size - 56 : pointerY + 44;
  return {x:clamp(left, 8, innerWidth-size-8), y:clamp(top, 8, innerHeight-size-32)};
}
function scheduleFollow() {
  if (scheduled) return;
  scheduled = true;
  requestAnimationFrame(updateFollower);
}
function updateFollower() {
  scheduled = false;
  const el = pointerInside ? document.elementFromPoint(pointerX,pointerY) : null;
  happy = (touchSmile || Boolean(el?.closest(".actions a, #baixar a"))) && !document.body.classList.contains("intro-lock");
  stage.classList.toggle("is-happy", happy && mode === "hero");
  follower.classList.toggle("is-happy", happy && mode === "follow");
  follower.classList.toggle("is-clear", !happy && Boolean(el?.closest("video, #notebook")));
  const tag = follower.querySelector("span");
  const caption = t(happy ? "yay" : "following");
  if (tag.textContent !== caption) tag.textContent = caption;
  const note = t(mode !== "hero" ? "leftToFollow" : happy ? "yayDownload" : "eyes");
  if (heroNote.textContent !== note) heroNote.textContent = note;
  if (mode === "follow") {
    const {x,y} = followTarget(followerSize());
    const dx = x-followX, dy = y-followY;
    if (Math.abs(dx)+Math.abs(dy) > 0.7) {
      placeFollower(followX+dx*.14, followY+dy*.14);
      scheduleFollow();
    } else placeFollower(x,y);
  }
  paintGaze();
}
// Rotate around the actual click point. Only animate the tail, so the
// pointer tip stays at the exact event coordinates even during a fast drag.
const dart = new Image(64, 64);
dart.className = "moon-dart";
dart.alt = "";
dart.draggable = false;
dart.setAttribute("aria-hidden", "true");
dart.src = new URL("assets/cursor/dart.png", import.meta.url).href;
const finePointer = matchMedia("(any-pointer:fine) and (forced-colors:none)");
const reduceDart = matchMedia("(prefers-reduced-motion:reduce)");
let dartReady = false, dartFrame = 0, lastMove = 0, lean = 0, pressedAt = -Infinity;
function hideDart() {
  document.documentElement.classList.remove("dart-on");
  cancelAnimationFrame(dartFrame);
  dartFrame = lastMove = lean = 0;
  pressedAt = -Infinity;
}
function paintDart(now) {
  dartFrame = 0;
  const age = Math.max(0, now - lastMove);
  const swing = lean * Math.max(0, 1 - age / 150) ** 2;
  const t = Math.min(1, Math.max(0, (now - pressedAt) / 300));
  const scale = t < .35 ? 1 - .12 * t / .35 : .88 + .12 * (t - .35) / .65;
  dart.style.transform = `translate3d(${pointerX - 22}px,${pointerY - 22}px,0) rotate(${swing}rad) scale(${scale})`;
  if (Math.abs(swing) > .001 || t < 1) dartFrame = requestAnimationFrame(paintDart);
}
function showDart(event) {
  if (event.pointerType !== "mouse" || !finePointer.matches || document.fullscreenElement) {
    hideDart();
    return;
  }
  if (!dartReady) return;
  const now = performance.now();
  const dx = event.clientX - pointerX, dy = event.clientY - pointerY;
  if (!reduceDart.matches && lastMove && now - lastMove < 100 && (dx || dy)) {
    const angle = Math.atan2(-dy, -dx) - .87;
    const behind = Math.max(-1.1, Math.min(1.1, Math.atan2(Math.sin(angle), Math.cos(angle))));
    lean = lean * .65 + behind * .35 * Math.min(1, Math.hypot(dx,dy) / 45);
  } else lean = 0;
  lastMove = now;
  if (event.type === "pointerdown" && event.button === 0 && !reduceDart.matches) pressedAt = now;
  if (!document.documentElement.classList.contains("dart-on")) {
    dart.style.transform = `translate3d(${event.clientX - 22}px,${event.clientY - 22}px,0)`;
    document.documentElement.classList.add("dart-on");
  }
  if (!dartFrame) dartFrame = requestAnimationFrame(paintDart);
}
dart.decode().then(() => {
  document.body.append(dart);
  dartReady = true;
}).catch(hideDart);
for (const type of ["blur", "pagehide", "dragstart", "pointercancel"]) addEventListener(type, hideDart);
document.addEventListener("fullscreenchange", hideDart);
document.addEventListener("visibilitychange", hideDart);
document.documentElement.addEventListener("pointerleave", hideDart);
finePointer.addEventListener("change", hideDart);
reduceDart.addEventListener("change", hideDart);
let touchSmile = false, smileTimer;
function track(event) {
  showDart(event);
  pointerX = event.clientX;
  pointerY = event.clientY;
  pointerInside = true;
  scheduleFollow();
}
addEventListener("pointermove", track, {passive:true});
addEventListener("pointerdown", event => {
  track(event);
  if (!mouseMotion.matches && event.target.closest(".stage, .actions a, #notebook button")) {
    touchSmile = true;
    clearTimeout(smileTimer);
    smileTimer = setTimeout(() => { touchSmile = false; pointerInside = false; scheduleFollow(); }, 950);
    scheduleFollow();
  }
  if (!mouseMotion.matches || event.pointerType !== "mouse" || event.button !== 0 || document.fullscreenElement) return;
  const tap = document.createElement("i");
  tap.className = "dart-tap";
  tap.style.left = event.clientX + "px";
  tap.style.top = event.clientY + "px";
  tap.addEventListener("animationend", () => tap.remove(), {once:true});
  document.body.append(tap);
}, {passive:true});
document.documentElement.addEventListener("pointerleave", () => { pointerInside = false; scheduleFollow(); });
addEventListener("scroll", () => { syncScroll(); scheduleFollow(); }, {passive:true});
addEventListener("resize", () => {
  if (mode === "follow") setFollowerSize(followerSize());
  scheduleFollow();
});
mouseMotion.addEventListener("change", () => {
  ++flight;
  mode = "hero";
  follower.classList.remove("is-on", "is-following", "is-happy");
  setHeroAway(false);
  syncScroll();
  scheduleFollow();
});
function blinkOnce() {
  if (!document.hidden && mouseMotion.matches && !happy) {
    blink = true;
    scheduleFollow();
    setTimeout(() => { blink = false; scheduleFollow(); }, 140);
  }
  setTimeout(blinkOnce, 3700 + Math.random()*2600);
}
setTimeout(blinkOnce, 4800);
setFollowerSize(followerSize());
if (scrollY > LEAVE_AT && mouseMotion.matches) snapFollow();

document.querySelector("#lang-btn").addEventListener("click", () => {
  applyLang(lang === "pt" ? "en" : "pt");
});

applyLang(lang);
openNotebook();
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
    finishIntro();
    return;
  }
  if (["ArrowDown", "ArrowUp", "PageDown", "PageUp", "Home", "End", " ", "Spacebar"].includes(event.key)) {
    event.preventDefault();
  }
});


if (!reduceMotion && !location.hash && !sessionStorage.getItem("landed")) {
  sessionStorage.setItem("landed", "1");
  intro.hidden = false;
  document.body.classList.add("is-intro");
  lockIntroScroll();
  intro.addEventListener("click", finishIntro);
  introTimer = setTimeout(finishIntro, 3100);
  meteorSound.play().catch(() => {});
  flyMeteor();
} else intro.remove();
