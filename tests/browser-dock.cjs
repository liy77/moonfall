// Exercise the actual frame script with a small, deterministic document.
const assert = require("node:assert/strict");
const vm = require("node:vm");
const source = require("node:fs").readFileSync(require.resolve("../host/gecko.js"), "utf8");
const url = "https://example.org/";
let clicks = 0, covered = false;
const link = {
  innerText: "Learn more", href: url + "help", protocol: "https:",
  getAttribute: () => null, hasAttribute: () => false, closest: () => null,
  checkVisibility: () => true, scrollIntoView() {}, contains: el => el === link,
  getBoundingClientRect: () => ({x:10, y:12, width:60, height:20}),
  click() { clicks++; }
};
const links = [link];
const content = {
  performance: {timeOrigin: 15}, innerWidth: 200, innerHeight: 110,
  document: {
    location: {href:url}, body:{innerText:"Example"}, querySelector: () => null,
    querySelectorAll: () => links, elementFromPoint: () => covered ? null : link
  }
};
content.top = content;
const inspect = vm.runInNewContext("(" + source.slice(source.indexOf("function inspectPage"), source.indexOf("  let generation =")) + ")", {content});
const request = {url, name:link.innerText, expires:Date.now()+3000};
assert.equal(inspect({...request, op:"read"}).text, "Example");
const resolved = inspect({...request, op:"resolve"});
const click = {...request, op:"click", document:resolved.document, target:resolved.href};
assert.equal(inspect({...click, op:"point"}).x, .2);
for (const wrong of [{document:"16"}, {url:url+"other"}, {target:url}, {expires:0}])
  assert.ok(inspect({...click,...wrong}).error);
links.push(link);
assert.ok(inspect(click).error);
links.pop();
covered = true;
assert.ok(inspect(click).error);
covered = false;
assert.equal(clicks,0);
assert.equal(inspect(click).clicked,true);
assert.equal(clicks,1);
console.log("Gecko page, link, expiry and hit testing passed");

const events = [];
const field = {
  localName:"input", type:"text", placeholder:"Cidade", value:"", maxLength:80,
  getAttribute:()=>null, matches:()=>false, closest:()=>null, checkVisibility:()=>true,
  scrollIntoView(){}, contains:node=>node===field, getBoundingClientRect:link.getBoundingClientRect,
  dispatchEvent:e=>events.push(e.type)
};
const doc = content.document;
doc.querySelectorAll = () => [field];
doc.getElementById = () => null;
doc.elementFromPoint = () => field;
content.Event = class {constructor(type){this.type=type}};
const query = {...request,op:"identify",target:"fill",name:"cidade"};
const identity = inspect(query);
assert.equal(identity.label,"Cidade");
const fill = {...query,op:"fill",action:"fill",document:identity.document,
  target:JSON.stringify({token:identity.token,value:"São Paulo"})};
field.id = "changed";
assert.ok(inspect(fill).error);
delete field.id;
for(const type of ["password","hidden","file"]) {
  field.type=type;
  assert.ok(inspect(query).error);
}
field.type="text";
field.autocomplete="cc-number";
assert.ok(inspect(query).error);
field.autocomplete="";
assert.equal(field.value,"");
assert.ok(inspect(fill).result);
assert.equal(field.value,"São Paulo");
assert.deepEqual(events,["input","change"]);
content.scrollY=0;
content.scrollTo=({top})=>content.scrollY=top;
doc.scrollingElement={scrollHeight:800};
assert.ok(inspect({...request,op:"scroll",name:"down"}).result);
assert.equal(content.scrollY,88);
console.log("Control identity, sensitive fields, input events and scrolling passed");
