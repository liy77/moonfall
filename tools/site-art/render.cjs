// Regenerate the social card and the two reusable layers in site/assets/share.
// Run npm ci and node render.cjs from tools/site-art.
const fs = require('node:fs');
const path = require('node:path');
const {Resvg} = require('@resvg/resvg-js');
const opentype = require('opentype.js');
const woff = require('wawoff2');
const assets = path.resolve(__dirname, '../../site/assets');
const out = path.join(assets,'share');
fs.mkdirSync(out,{recursive:true});
let seed = 370;
const rand = () => ((seed = Math.imul(1664525,seed)+1013904223 >>> 0) / 4294967296);
const svg = body => '<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" width="1200" height="630" viewBox="0 0 1200 630">'+body+'</svg>';
const glint = (x,y,r,c='#ffe6a4',turn=0) => '<path transform="translate('+x+' '+y+') rotate('+turn+') scale('+r/10+')" fill="'+c+'" d="M0 -13Q1 -2 10 0Q1 1 0 13Q-1 2 -10 0Q-1 -2 0 -13Z"/>';
const sky = `<defs>
<linearGradient id="night" x2="0" y2="1"><stop stop-color="#10112f"/><stop offset=".65" stop-color="#292354"/><stop offset="1" stop-color="#6663a1"/></linearGradient>
<radialGradient id="dawn"><stop stop-color="#e984b9" stop-opacity=".59"/><stop offset="1" stop-color="#7960fb" stop-opacity="0"/></radialGradient>
<radialGradient id="aura"><stop stop-color="#becfff" stop-opacity=".75"/><stop offset="1" stop-color="#8284ff" stop-opacity="0"/></radialGradient>
<linearGradient id="clouds" x2="0" y2="1"><stop stop-color="#454277"/><stop offset="1" stop-color="#222048"/></linearGradient>
<linearGradient id="streak" x2="1" y2="1"><stop stop-color="#bdbdfe" stop-opacity="0"/><stop offset="1" stop-color="#f5eaff"/></linearGradient>
</defs>
<path fill="url(#night)" d="M0 0H1200V630H0Z"/>
<ellipse cx="780" cy="675" rx="780" ry="420" fill="url(#dawn)"/>
<circle cx="898" cy="297" r="399" fill="url(#aura)"/>` +
Array.from({length:246},()=>{
  const x=Math.round(rand()*1200), y=Math.round(rand()*602);
  const quiet = x>88 && x<645 && y>161 && y<454;
  return '<circle cx="'+x+'" cy="'+y+'" r="'+(.4+rand()**3*1.6).toFixed(1)+'" fill="#e7e2ff" opacity="'+((quiet ? .24 : .9)*(.27+.73*rand())).toFixed(2)+'"/>';
}).join('')+
`<g fill="url(#streak)">
<path d="M244 -10Q342 48 444 97Q353 58 244 -10Z"/>
<path d="M555 0Q651 69 718 135Q627 55 555 0Z"/>
<path d="M-24 260L63 312L-24 264Z"/></g>`+
[[444,97,6],[718,134,8],[63,312,4],[133,148,11],[152,124,3],[294,86,4],[561,168,7],[60,422,10],[394,483,5],[636,331,7],[684,419,14],[1045,103,12],[1065,84,4],[1154,287,6],[898,71,5],[995,484,4]].map(([x,y,r],i)=>glint(x,y,r,i%3===1?'#e9eeff':'#ffe6a4',i%2===0?12:-10)).join('')+
`<path d="M0 469Q75 452 103 523Q165 497 210 554Q266 529 311 581Q359 544 415 577Q459 523 515 551Q596 476 670 541Q747 505 805 560Q846 511 897 531Q952 462 1027 505Q1086 419 1138 448Q1153 408 1200 403V630H0" fill="#9f8bc6" stroke="#d5b1de" stroke-width="3"/>
<path d="M0 436Q80 427 95 511Q143 483 181 544Q214 525 250 551Q298 530 357 584Q393 578 430 593Q522 551 588 587Q643 560 693 582Q748 541 807 584Q877 528 946 551Q990 482 1044 510Q1078 454 1121 478Q1131 396 1200 396V630H0" fill="#635991" stroke="#a49dd8" stroke-width="3"/>
<path d="M0 490Q53 478 81 536C123 524 154 540 165 573Q247 533 307 601Q365 580 414 623Q461 572 541 611Q589 603 623 624Q705 590 757 616Q805 562 870 594Q898 554 954 567Q1001 510 1066 534Q1118 467 1167 488Q1170 454 1200 451V630H0" fill="url(#clouds)" stroke="#8883bb" stroke-width="3"/>
<path d="M0 537Q33 530 60 573Q108 557 137 611Q196 588 244 630H0ZM1200 523Q1143 504 1112 571Q1062 553 1018 599Q965 593 937 630H1200Z" fill="#191939"/>
<g fill="none" stroke="#bebaf3" stroke-opacity=".52" stroke-width="2" stroke-linecap="round"><path d="M25 506Q56 504 69 532M190 578Q231 565 261 586M1043 541Q1089 541 1105 567M684 599Q713 585 748 604"/></g>`+
glint(1086,436,13)+glint(1108,408,4)+glint(224,501,8);
async function font(family,weight) {
 const f = require.resolve('@fontsource/'+family+'/files/'+family+'-latin-'+weight+'-normal.woff2');
 const ttf = await woff.decompress(fs.readFileSync(f));
 return opentype.parse(Uint8Array.from(ttf).buffer);
}
function lettering(font,str,x,y,width,color) {
 const size=width/font.getAdvanceWidth(str,100)*100;
 return '<path fill="'+color+'" d="'+font.getPath(str,x,y,size).toPathData(1)+'"/>';
}
async function render(){
 const title = await font('caveat',700);
 const hand = await font('patrick-hand',400);
 const name = '<g transform="rotate(-5 324 276)">'+lettering(title,'MoonFall',88,328,526,'#191738')+
 lettering(title,'MoonFall',88,320,526,'#fff8eb')+
 '<path d="M115 358Q301 316 556 347Q557 351 552 351Q329 333 123 367Q107 367 115 358" fill="#ffb5c7"/>'+
 '<path d="M442 360Q481 357 525 363" stroke="#ffb5c7" stroke-width="4" fill="none" stroke-linecap="round"/></g>';
 const word = name + lettering(hand,'Fale com seu PC. A Luna faz o resto.',117,437,479,'#e7e8ff');
 const orbit = '<g transform="rotate(-22 895 296)" fill="none" stroke="#ffe2ad" stroke-linecap="round">'+
 '<ellipse cx="895" cy="296" rx="250" ry="85" stroke-width="2.4" opacity=".87"/>'+
 '<ellipse cx="895" cy="296" rx="271" ry="100" stroke-width="1.4" stroke-dasharray="2 11" opacity=".7"/></g>';
 const luna = fs.readFileSync(path.join(assets,'luna/gaze-12.png')).toString('base64');
 const body = '<image xlink:href="data:image/png;base64,'+luna+'" x="695" y="95" width="380" height="380" transform="rotate(9 895 296)"/>';
 const front = '<g transform="rotate(-22 895 296)"><path d="M645 296A250 85 0 0 0 1145 296" stroke="#fff0c1" fill="none" stroke-width="3"/><circle cx="992" cy="374" r="7" fill="#fff0c1"/></g>'+glint(777,434,16)+glint(787,455,4)+glint(1055,159,21)+glint(1084,167,6);
 fs.writeFileSync(path.join(out,'title.svg'),svg(name).replace('1200" height="630" viewBox="0 0 1200 630','578" height="235" viewBox="78 168 578 235'));
 fs.writeFileSync(path.join(out,'night.svg'),svg(sky));
 fs.writeFileSync(path.join(out,'moonfall.png'),new Resvg(svg(sky+word+orbit+body+front)).render().asPng());
}
render().catch(err=>{console.error(err);process.exitCode=1});
