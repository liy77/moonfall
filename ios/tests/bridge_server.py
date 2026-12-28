"""A model in the three formats and an MCP server, for bridge.m: python3 bridge_server.py PORT

The model says something, uses a tool of the phone and one of the server at once, then another of
the phone, and only then answers. Every request is checked the way the real APIs check it."""
import http.server
import json
import sys

ARGUMENTS = json.dumps({"to": "Ana", "text": "chegando já"}, ensure_ascii=False)


def need(ok, what):
    if not ok:
        raise ValueError(what)


def offered(body, wire):
    tools = body.get("tools") or []
    names = [t["function"]["name"] if wire == "openai" else t["name"] for t in tools]
    need(names[:2] == ["find_contact", "send_message"], f"tools {names}")
    need("web_search" in names, "the tools of the server are missing")
    for tool in tools:
        inner = tool["function"] if wire == "openai" else tool
        need(inner.get("input_schema" if wire == "claude" else "parameters", {}).get("type") == "object", "schema")


def outcome(first, second, third):
    need("Ana Souza | 11 91111" in first, f"result of the phone: {first}")
    need("three pages about the moon" in second, f"result of the server: {second}")
    if third is not None:
        need("did not allow" in third, f"refusal: {third}")


def openai(body):
    messages = body["messages"]
    need(messages[0]["role"] == "system" and messages[1]["role"] == "user", "system, then the person")
    if not body.get("tools"):
        return [{"choices": [{"delta": {"content": "Resumo: a Ana chega."}, "finish_reason": "stop"}]}]
    offered(body, "openai")
    results = [m for m in messages if m["role"] == "tool"]
    if not results:
        return [
            {"choices": [{"delta": {"content": "Vou ver.", "reasoning_content": "hmm"}}]},
            {"choices": [{"delta": {"tool_calls": [{"index": 0, "id": "a", "type": "function", "function": {"name": "find_contact", "arguments": ""}}]}}]},
            {"choices": [{"delta": {"tool_calls": [{"index": 0, "function": {"arguments": "{\"name\":"}}]}}]},
            {"choices": [{"delta": {"tool_calls": [{"index": 0, "function": {"arguments": "\"Ana\"}"}}, {"index": 1, "id": "b", "type": "function", "function": {"name": "web_search", "arguments": "{\"query\":\"moon\"}"}}]}}]},
            {"choices": [{"delta": {}, "finish_reason": "tool_calls"}]},
            {"choices": [], "usage": {"prompt_tokens": 4321, "completion_tokens": 5}}]
    at = next(i for i, m in enumerate(messages) if m.get("tool_calls"))
    call = messages[at]
    need(call["content"] == "Vou ver." and call["reasoning_content"] == "hmm", f"the message of the calls: {call}")
    need([c["id"] for c in call["tool_calls"]] == ["a", "b"] and "index" not in call["tool_calls"][0], "calls")
    need(json.loads(call["tool_calls"][0]["function"]["arguments"]) == {"name": "Ana"}, "joined arguments")
    need([m.get("tool_call_id") for m in messages[at + 1:at + 3]] == ["a", "b"], "results follow their calls")
    if len(results) == 2:
        outcome(results[0]["content"], results[1]["content"], None)
        return [{"choices": [{"delta": {"tool_calls": [{"index": 0, "id": "c", "type": "function", "function": {"name": "send_message", "arguments": ARGUMENTS}}]}, "finish_reason": "tool_calls"}]}]
    outcome(*[m["content"] for m in results])
    return [{"choices": [{"delta": {"content": "Não "}}]}, {"choices": [{"delta": {"content": "mandei."}, "finish_reason": "stop"}]}]


def claude(body):
    messages = body["messages"]
    need(body["max_tokens"] > 0 and isinstance(body["system"], str), "max_tokens and system")
    need([m["role"] for m in messages] == ["user", "assistant"] * (len(messages) // 2) + ["user"], "turns alternate")

    def reply(blocks, stop):
        out = [{"type": "message_start", "message": {"usage": {"input_tokens": 1000, "cache_read_input_tokens": 3000, "cache_creation_input_tokens": 321}}}]
        for i, block in enumerate(blocks):
            kind = block["type"]
            empty = {"text": {"type": "text", "text": ""}, "thinking": {"type": "thinking", "thinking": "", "signature": ""}}
            out.append({"type": "content_block_start", "index": i, "content_block": empty.get(kind) or {**block, "input": {}}})
            if kind == "text":
                out.append({"type": "content_block_delta", "index": i, "delta": {"type": "text_delta", "text": block["text"]}})
            elif kind == "thinking":
                out.append({"type": "content_block_delta", "index": i, "delta": {"type": "signature_delta", "signature": block["signature"]}})
            else:
                whole = json.dumps(block["input"], ensure_ascii=False)
                for piece in (whole[:7], whole[7:]):
                    out.append({"type": "content_block_delta", "index": i, "delta": {"type": "input_json_delta", "partial_json": piece}})
            out.append({"type": "content_block_stop", "index": i})
        return out + [{"type": "message_delta", "delta": {"stop_reason": stop}, "usage": {"output_tokens": 9}}, {"type": "message_stop"}]

    if not body.get("tools"):
        return reply([{"type": "text", "text": "Resumo: a Ana chega."}], "end_turn")
    offered(body, "claude")
    first = [{"type": "thinking", "thinking": "", "signature": "sig=="}, {"type": "text", "text": "Vou ver."},
             {"type": "tool_use", "id": "a", "name": "find_contact", "input": {"name": "Ana"}},
             {"type": "tool_use", "id": "b", "name": "web_search", "input": {"query": "moon"}}]
    used = [m for m in messages if m["role"] == "assistant" and isinstance(m["content"], list)]
    if not used:
        return reply(first, "tool_use")
    need(used[0]["content"] == first, f"the blocks come back as they were: {used[0]['content']}")
    results = [b for m in messages if m["role"] == "user" and isinstance(m["content"], list) for b in m["content"]]
    need([b["tool_use_id"] for b in results] == ["a", "b", "c"][:len(results)], "a result for each call")
    if len(results) == 2:
        outcome(results[0]["content"], results[1]["content"], None)
        return reply([{"type": "tool_use", "id": "c", "name": "send_message", "input": json.loads(ARGUMENTS)}], "tool_use")
    outcome(*[b["content"] for b in results])
    need(results[2]["is_error"] is True, "a refusal is an error")
    return reply([{"type": "text", "text": "Não mandei."}], "end_turn")


def responses(body):
    items = body["input"]
    need(body["store"] is False and body["instructions"], "store and instructions")

    def reply(*done):
        out = []
        for item in done:
            if item["type"] == "message":
                out.append({"type": "response.output_text.delta", "delta": item["content"][0]["text"]})
            out.append({"type": "response.output_item.done", "item": item})
        return out + [{"type": "response.completed", "response": {"usage": {"input_tokens": 4321}}}]

    def message(text):
        return {"type": "message", "id": "m1", "status": "completed", "role": "assistant", "content": [{"type": "output_text", "text": text}]}

    if not body.get("tools"):
        return reply(message("Resumo: a Ana chega."))
    offered(body, "responses")
    need(body["include"] == ["reasoning.encrypted_content"], "include")
    results = [i for i in items if i.get("type") == "function_call_output"]
    if not results:
        return reply({"type": "reasoning", "id": "r1", "summary": [], "encrypted_content": "enc"}, message("Vou ver."),
                     {"type": "function_call", "id": "f1", "status": "completed", "call_id": "a", "name": "find_contact", "arguments": "{\"name\":\"Ana\"}"},
                     {"type": "function_call", "id": "f2", "status": "completed", "call_id": "b", "name": "web_search", "arguments": "{\"query\":\"moon\"}"})
    kinds = [i.get("type") for i in items if i.get("type")]
    need(kinds[:6] == ["reasoning", "message", "function_call", "function_call", "function_call_output", "function_call_output"], f"items {kinds}")
    need(not any("id" in i or "status" in i for i in items), "ids of what is not stored")
    need(items[1].get("encrypted_content") == "enc", "the reasoning goes back")
    need([i["call_id"] for i in results] == ["a", "b", "c"][:len(results)], "a result for each call")
    if len(results) == 2:
        outcome(results[0]["output"], results[1]["output"], None)
        return reply({"type": "function_call", "id": "f3", "call_id": "c", "name": "send_message", "arguments": ARGUMENTS})
    outcome(*[i["output"] for i in results])
    return reply(message("Não mandei."))


class Handler(http.server.BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"
    sessions = 0

    def send(self, status, kind, data, **more):
        self.send_response(status)
        self.send_header("Content-Type", kind)
        self.send_header("Content-Length", str(len(data)))
        for name, value in more.items():
            self.send_header(name.replace("_", "-"), value)
        self.end_headers()
        self.wfile.write(data)

    def mcp(self, body):
        need("text/event-stream" in self.headers["Accept"] and "application/json" in self.headers["Accept"], "Accept")
        method = body["method"]
        if method == "initialize":
            Handler.sessions += 1
            answer = {"protocolVersion": "2025-06-18", "capabilities": {"tools": {}}, "serverInfo": {"name": "fake", "version": "1"}}
            return self.send(200, "application/json", json.dumps({"jsonrpc": "2.0", "id": body["id"], "result": answer}).encode(),
                             Mcp_Session_Id=f"s{Handler.sessions}")
        # The first session ends after its list, as when a server restarts.
        if method == "tools/call" and self.headers["Mcp-Session-Id"] == "s1":
            return self.send(404, "application/json", b"{}")
        need(self.headers["Mcp-Session-Id"] == f"s{Handler.sessions}" and self.headers["MCP-Protocol-Version"] == "2025-06-18", "session")
        if "id" not in body:
            return self.send(202, "text/plain", b"")
        if method == "tools/list":
            result = {"tools": [{"name": "web_search", "description": "Searches", "inputSchema": {"type": "object", "properties": {"query": {"type": "string"}}}}]}
        else:
            need(body["params"] == {"name": "web_search", "arguments": {"query": "moon"}}, f"call {body}")
            result = {"content": [{"type": "text", "text": "three pages about the moon"}]}
        event = "event: message\r\ndata: " + json.dumps({"jsonrpc": "2.0", "id": body["id"], "result": result}) + "\r\n\r\n"
        self.send(200, "text/event-stream", event.encode())

    def do_POST(self):
        body = json.loads(self.rfile.read(int(self.headers["Content-Length"])))
        try:
            if self.path == "/mcp":
                return self.mcp(body)
            events = {"/v1/chat/completions": openai, "/v1/messages": claude, "/v1/responses": responses}[self.path](body)
            data = "".join(f"data: {json.dumps(e, ensure_ascii=False)}\n\n" for e in events) + "data: [DONE]\n\n"
            self.send(200, "text/event-stream", data.encode())
        except Exception as error:
            print(self.path, repr(error), file=sys.stderr, flush=True)
            self.send(418, "application/json", json.dumps({"error": {"message": repr(error)}}).encode())

    def log_message(self, *_):
        pass


if __name__ == "__main__":
    http.server.ThreadingHTTPServer(("127.0.0.1", int(sys.argv[1])), Handler).serve_forever()
