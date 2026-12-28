"""Offline stdio smoke test. Does not open apps, browse or use a provider."""
import json
import subprocess
import sys

def rpc(number, method, **params):
    message = dict(jsonrpc="2.0", method=method, params=params)
    if number is not None:
        message["id"] = number
    return json.dumps(message) + "\n"

def call(number, name, **arguments):
    return rpc(number, "tools/call", name="moonfall_" + name, arguments=arguments)

def main(executable):
    requests = (
        rpc(1, "initialize", protocolVersion="2025-06-18", capabilities={},
            clientInfo={"name": "check-mcp", "version": "1"})
        + rpc(None, "notifications/initialized")
        + rpc(2, "tools/list")
        + call(3, "preview", request="abra o perfil @brianrhudy no X")
        + call(4, "preview", request="abra o vídeo Me at the zoo no YouTube")
        + call(5, "open_app", app="cmd.exe")
        + call(6, "open_media", request="file:///blocked")
    )
    data = subprocess.run([executable, "--mcp"], input=requests.encode(),
                          stdout=subprocess.PIPE, timeout=15, check=True)
    packets = [json.loads(line) for line in data.stdout.splitlines()]
    assert [item["id"] for item in packets] == list(range(1, 7))
    init, catalog, profile, video, shell, local = [item["result"] for item in packets]
    assert init["serverInfo"]["name"] == "moonfall"
    assert len(catalog["tools"]) >= 7
    assert profile["content"][0]["text"] == "https://x.com/brianrhudy"
    assert video["content"][0]["text"] == "https://www.youtube.com/watch?v=jNQXAC9IVRw"
    assert shell["isError"] and local["isError"]
    print("MCP smoke test passed")

if __name__ == "__main__":
    main(sys.argv[1])
