// Exercise the Gecko command handler with a local, synthetic DOM.
const assert = require("node:assert/strict");
const fs = require("node:fs");
const vm = require("node:vm");
const source = fs.readFileSync(require.resolve("../src/gecko.js"), "utf8");
const code = source.slice(source.indexOf("  function inspectDock"), source.indexOf("  let closing"));
const url = "https://example.org/";
const target = url + "docs";
function link(name, href) {
  return {
    href, innerText: name, getAttribute: () => null, hasAttribute: () => false,
    closest: () => null, contains: node => node === name,
    getBoundingClientRect: () => ({ x: 0, y: 0, width: 10, height: 20 })
  };
}
function run(anchors, changes = {}, beforeReply = () => {}) {
  const visited = [], packets = [];
  const document = {
    body: { innerText: "example" },
    querySelectorAll: () => anchors, elementFromPoint: () => "Docs"
  };
  let listener;
  const b = {
    webProgress: {}, currentURI: { spec: url },
    messageManager: {
      addMessageListener(channel, callback) { listener = callback; },
      removeMessageListener() { listener = null; },
      loadFrameScript(data) {
        vm.runInNewContext(decodeURIComponent(data.split(",").slice(1).join(",")), {
          content: { document },
          sendAsyncMessage(channel, body) { beforeReply(b); listener({ data: body }); }
        });
      }
    }
  };
  const win = { gBrowser: { selectedBrowser: b, selectedTab: 1 }, setTimeout: fn => fn() };
  const m = { name: "Docs", tab: 1, url, id: 2, target, expires: Date.now() + 3000, ...changes };
  vm.runInNewContext(code + "dock(b, m)", {
    win, b, m, id: t => t, go: t => visited.push(t), send: packet => packets.push(packet)
  });
  assert.equal(packets.length, 1);
  assert.equal(listener == null, true);
  return [visited, packets[0].body];
}
const docs = link("Docs", target);
assert.deepEqual(run([docs]), [[target], "ok"]);
assert.deepEqual(run([docs], { target: "" }), [[], target]);
assert.deepEqual(run([docs], { target: "", name: "" }), [[], "example"]);
assert.deepEqual(run([docs, docs]), [[], ""]);
assert.deepEqual(run([docs], { tab: 9 }), [[], ""]);
assert.deepEqual(run([docs], { expires: 0 }), [[], ""]);
assert.deepEqual(run([docs], {}, b => { b.currentURI.spec += "other"; }), [[], ""]);
assert.deepEqual(run([link("Docs", url + "other")]), [[], ""]);
assert.deepEqual(run([link("Docs", "file:///local")]), [[], ""]);
console.log("9 dock cases passed");
