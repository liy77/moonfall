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
