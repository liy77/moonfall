// The page and the small embeddable card share one timeline in CSS pixels.
const stage = document.querySelector("#intro");
const canvas = stage.querySelector("canvas");
const sky = stage.querySelector(".intro-space");
const title = stage.querySelector(".intro-title");
const skip = stage.querySelector(".intro-hint");
const replay = document.querySelector("[data-replay]");
const host = document.querySelector("[data-arrival-target]");
const card = document.body.hasAttribute("data-card");
const motion = matchMedia("(prefers-reduced-motion: reduce)");
const tau = Math.PI * 2;
const clamp = t => Math.max(0, Math.min(t, 1));
const smooth = t => (t = clamp(t), t*t*(3-2*t));
const lerp = (a,b,t) => a+(b-a)*t;
const ctx = canvas.getContext("2d");
let active = false, frame = 0, timer = 0, width = 0, height = 0, ratio = 1;
let start, lastFocus, previousInert, wind, pop;
const content = document.querySelector("[data-content]");

function resize() {
  width = stage.clientWidth;
  height = stage.clientHeight;
  ratio = Math.min(2, devicePixelRatio || 1, Math.sqrt(4000000 / Math.max(1,width*height)));
  canvas.width = Math.max(1,Math.round(width*ratio));
  canvas.height = Math.max(1,Math.round(height*ratio));
  ctx.setTransform(ratio,0,0,ratio,0,0);
}
function ellipse(x,y,rx,ry,color) {
  ctx.fillStyle = color;
  ctx.beginPath();
  ctx.ellipse(x,y,rx,ry,0,0,tau);
  ctx.fill();
}
function star(x,y,r,angle,color) {
  ctx.save();
  ctx.translate(x,y);
  ctx.rotate(angle);
  ctx.scale(r,r);
  ctx.beginPath();
  ctx.moveTo(0,-1.25);
  for(let i=0;i<4;i++) {
    ctx.quadraticCurveTo(.12,-.1,1.25,0);
    ctx.rotate(Math.PI/2);
  }
  ctx.fillStyle = color;
  ctx.fill();
  ctx.restore();
}
function glow(x,y,r,a) {
  const g = ctx.createRadialGradient(x,y,0,x,y,r);
  g.addColorStop(0,"rgba(255,244,202,"+a+")");
  g.addColorStop(.44,"rgba(201,208,255,"+(.7*a)+")");
  g.addColorStop(1,"rgba(159,166,255,0)");
  ellipse(x,y,r,r,g);
}

// Craters follow the sphere. Eyelids, pupils, smile and cheek tint have
// separate timing, so the moon can wake up before flying to its place.
function moon(x,y,r,turn,time) {
  const wake = smooth((time-1280)/310);
  const smile = smooth((time-1390)/250);
  const blink = smooth((time-1720)/110) - smooth((time-2000)/140);
  const landing = Math.max(0,(time-1250)/1000);
  const spring = Math.sin(landing*22)*Math.exp(-landing*6)*.16;
  ctx.save();
  ctx.translate(x,y);
  ctx.rotate(turn);
  ctx.scale(r/160*(1+spring),r/160/(1+spring));
  ellipse(0,0,160,160,"#191a36");
  ellipse(0,0,151,151,"#a2addf");
  ellipse(-8,-12,140,140,"#eef0ff");
  for (const [cx,cy,s] of [[-83,-73,19],[-44,-104,9],[72,88,16],[101,56,9],[122,-46,6]]) {
    ellipse(cx,cy,s,s,"#adb7db");
    ellipse(cx-1,cy-2,s*.8,s*.7,"#a5b0d6");
  }
  ctx.globalAlpha *= wake;
  if (wake > 0) {
    for (const side of [-1,1]) {
      const u = side*53;
      const opening = wake*(1-blink);
      ellipse(side*91,35,21,9,"#ffb4c9");
      if (opening > .15) {
        ellipse(u,-10,22,35*opening,"#171934");
        ellipse(u-5,-27*opening-2,8,10*opening,"#fff");
      } else {
        ctx.lineWidth=10; ctx.lineCap="round";ctx.strokeStyle="#171934";
        ctx.beginPath();ctx.moveTo(u-21,-6);
        ctx.quadraticCurveTo(u,-38,u+21,-6);ctx.stroke();
      }
    }
    ctx.lineWidth=11;ctx.lineCap="round";ctx.strokeStyle="#171934";
    ctx.beginPath();ctx.moveTo(-21,38);
    ctx.bezierCurveTo(-16,38+22*smile,16,38+22*smile,21,38);ctx.stroke();
  }
  ctx.restore();
}

function trajectory(p,rad) {
  // A broad curved approach accelerates under gravity, then the moon rebounds.
  const u = clamp(p);
  const f = .42*u+.58*u*u;
  return {
    x:lerp(-rad,width*.5,1-(1-u)**1.28),
    y:lerp(-rad*.72,height*.401,f),
    r:rad*(.23+.77*u*u)
  };
}
function flight(p,rad) {
  const head=trajectory(p,rad);
  const gone=1-smooth((p-1)/.22);
  if (gone<=0) return;
  ctx.save();
  const from=Math.max(0,p-.64);
  const tail=trajectory(from,rad);
  // Each ribbon has one continuous gradient, even on high-DPI screens.
  for (const [offset,spread,color,alpha] of [
    [0,.78,"#aab3ff",.53],[-.31,.155,"#fff2c7",.95],[.36,.12,"#ffbbda",.92]
  ]) {
    ctx.beginPath();
    for (const side of [-1,1]) {
      for(let i=0;i<=32;i++) {
        const u=side<0 ? i/32 : 1-i/32;
        const pt=trajectory(lerp(from,clamp(p),u),rad);
        const off=pt.r*(offset+spread*side*u);
        ctx.lineTo(pt.x+off,pt.y-off*.60);
      }
    }
    ctx.closePath();
    const gradient=ctx.createLinearGradient(tail.x,tail.y,head.x,head.y);
    gradient.addColorStop(0,color+"00");
    gradient.addColorStop(1,color);
    ctx.fillStyle=gradient;
    ctx.globalAlpha=alpha*gone;
    ctx.fill();
  }
  for(let j=0;j<25;j++) {
    const age=((j*.618+p*1.6)%1);
    const a=trajectory(p-age*.53,rad);
    ctx.globalAlpha=gone*(1-age);
    star(a.x+Math.sin(j*73)*a.r*1.4,a.y+Math.cos(j*41)*a.r*1.55,2+(j%5)*1.25,age,"#fff3c5");
  }
  ctx.restore();
}

// Sample the real destination late, after web fonts have settled. For a deep
// link, leave the requested section in place and dissolve the moon in the sky.
function target(rad) {
  const box=host.getBoundingClientRect();
  if (card) {
    const k=Math.min(box.width/1200,box.height/630);
    return {x:box.left+box.width/2+293*k,y:box.top+box.height/2-30*k,r:159*k};
  }
  if (box.width<1 || box.top<0 || box.bottom>height || document.querySelector(".stage.is-empty")) {
    return {x:width*.5,y:height*.4,r:rad*.85};
  }
  return {x:box.left+box.width*.54,y:box.top+box.height*.54,r:box.width*.445};
}

function draw(now) {
  if (!active) return;
  if (start===undefined) start=now;
  const time=now-start;
  const p=clamp(time/1250);
  const rad=Math.min(width*.213,height*.184,152);
  const land=trajectory(p,rad);
  const dest=time<2090 ? land : target(rad);
  const settle=smooth((time-2090)/570);
  const reveal=smooth((time-2190)/710);
  const age=Math.max(0,(time-1250)/1000);
  const x=lerp(land.x,dest.x,settle);
  const y=lerp(land.y-rad*.20*Math.sin(Math.min(1,age/.45)*Math.PI),dest.y,settle)
      -Math.sin(settle*Math.PI)*rad*.32;
  const r=lerp(land.r,dest.r,settle);
  const swap=smooth((time-2660)/270);
  sky.style.opacity=1-(card ? swap : reveal);
  if (!card && time>=2190) host.style.opacity=String(swap);
  title.style.opacity=smooth((time-1300)/420)*(1-smooth((time-2040)/290));
  skip.style.opacity=1-reveal;
  ctx.clearRect(0,0,width,height);
  ctx.globalAlpha=1-reveal;
  for(let i=0;i<26;i++) {
    const phase=i*7+time/475;
    star(((i*137.51)%100)*width/100,((i*67.3)%89)*height/100,
      (1.1+Math.sin(phase))*(1.4+i%3),.2*Math.cos(phase),i%2?"#fff2b6":"#e0d9ff");
  }
  flight(time/1250,rad);
  glow(x,y,r*(2.2+Math.exp(-age*5)*1.2),.37+Math.max(0,1-Math.abs(time-1250)/255)*.57);
  if(time>=1250 && age<.95) {
    if (pop) { pop.play().catch(()=>{}); pop=null; }
    for(let i=0;i<28;i++) {
      const angle=i*tau/28;
      const d=rad*(.76+(1-Math.exp(-4*age))*(.53+(i%5)*.24));
      ctx.globalAlpha=(1-age/.95)**1.6;
      star(land.x+Math.cos(angle)*d,land.y+Math.sin(angle)*d+rad*age*age*.34,
        (i%4+1)*rad*.04,angle+age,i%3?"#ffe49f":"#ffbed7");
    }
  }
  ctx.globalAlpha=1-swap;
  moon(x,y,r,(p-1)*2.65+Math.sin(age*7)*Math.exp(-age*2)*.18,time);
  ctx.globalAlpha=1;
  if(time>=2950) finish();
  else frame=requestAnimationFrame(draw);
}

function finish() {
  if(!active) return;
  active=false;
  clearTimeout(timer);
  cancelAnimationFrame(frame);
  if(wind) wind.pause();
  wind=pop=null;
  stage.hidden=true;
  if (!card) host.style.removeProperty("opacity");
  content.inert=previousInert;
  document.body.classList.remove("intro-lock");
  document.documentElement.classList.remove("intro-lock");
  if (lastFocus?.isConnected) lastFocus.focus({preventScroll:true});
  lastFocus=null;
  window.dispatchEvent(new Event("moonfall:landed"));
}
function play(manual) {
  if(active || !ctx || (motion.matches && !manual)) return;
  active=true;
  start=undefined;
  lastFocus=manual ? document.activeElement : null;
  previousInert=content.inert;
  content.inert=true;
  stage.hidden=false;
  document.body.classList.add("intro-lock");
  document.documentElement.classList.add("intro-lock");
  skip.style.opacity=sky.style.opacity=1;
  title.style.opacity=0;
  if (manual) skip.focus({preventScroll:true});
  resize();
  // Recover even if a device loses its canvas mid-flight.
  timer=setTimeout(finish,5000);
  if (motion.matches) {
    // Manual replay becomes a still title card for reduced motion.
    start=0;
    draw(1850);
    cancelAnimationFrame(frame);
    clearTimeout(timer);
    timer=setTimeout(finish,1600);
    return;
  }
  if (manual && !card) {
    wind=new Audio("assets/meteor.wav");wind.volume=.24;
    pop=new Audio("assets/explosion.wav");pop.volume=.16;
    wind.play().catch(()=>{});
  }
  frame=requestAnimationFrame(draw);
}

stage.addEventListener("click",finish);
replay.addEventListener("click",()=>play(true));
addEventListener("resize",()=>{if(active) resize()});
addEventListener("keydown",e=>{
  if (!active) return;
  if (["Escape","Enter"," ","Tab"].includes(e.key)) {
    e.preventDefault();
    finish();
  }
});
motion.addEventListener("change",finish);
addEventListener("pagehide",finish);
if (document.hidden) {
  document.addEventListener("visibilitychange",()=>play(false),{once:true});
} else play(false);
