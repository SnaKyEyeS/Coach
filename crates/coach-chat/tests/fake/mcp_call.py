#!/usr/bin/env python3
"""A call of the app's own MCP server over Streamable HTTP, as an agent makes it, for the
stand-ins. `mcp_call.py call URL AUTHORIZATION TOOL ARGUMENTS` prints the text of the answer.
`mcp_call.py claude CONFIG LINE` is for the stand-in of Claude Code: it reads the server from
the file that Claude Code is given and the proposal from the line of the message, and prints
the lines of a turn that calls `propose`.
"""

import http.client
import json
import os
import signal
import sys
import urllib.parse

FOR_EVER = 600


def call(url, authorization, name, arguments):
    url = urllib.parse.urlparse(url)
    headers = {
        "Authorization": authorization,
        "Content-Type": "application/json",
        "Accept": "application/json, text/event-stream",
    }

    def post(message):
        connection = http.client.HTTPConnection(url.hostname, url.port, timeout=FOR_EVER)
        connection.request("POST", url.path, json.dumps({"jsonrpc": "2.0", **message}), headers)
        response = connection.getresponse()
        if session := response.getheader("Mcp-Session-Id"):
            headers["Mcp-Session-Id"] = session
        found = None
        while line := response.readline():
            line = line.decode().strip().removeprefix("data:").strip()
            if line.startswith("{"):
                found = json.loads(line)
                if found.get("id") == message.get("id"):
                    break
        connection.close()
        return found

    hello = {"protocolVersion": "2025-06-18", "capabilities": {}}
    hello["clientInfo"] = {"name": "stand-in", "version": "0"}
    post({"id": 1, "method": "initialize", "params": hello})
    post({"method": "notifications/initialized"})
    def give_up(_number, _frame):
        # As a client of the protocol does with a call that it no longer waits for.
        post({"method": "notifications/cancelled", "params": {"requestId": 2}})
        os._exit(0)

    signal.signal(signal.SIGTERM, give_up)
    result = post({"id": 2, "method": "tools/call", "params": {"name": name, "arguments": arguments}})
    return result["result"]["content"][0]["text"]


def say(line):
    print(json.dumps(line, separators=(",", ":")), flush=True)


def main():
    if sys.argv[1] == "call":
        url, authorization, name, arguments = sys.argv[2:]
        print(call(url, authorization, name, json.loads(arguments)))
        return
    config, line = sys.argv[2:]
    with open(config, encoding="utf-8") as file:
        server = json.load(file)["mcpServers"]["coach"]
    text = json.loads(line)["message"]["content"]
    arguments = json.loads(text.split("fake:proposal", 1)[1])
    use = {"type": "tool_use", "id": "p1", "name": "mcp__coach__propose", "input": {}}
    say({"type": "assistant", "message": {"content": [use]}})
    answer = call(server["url"], server["headers"]["Authorization"], "propose", arguments)
    result = {"type": "tool_result", "tool_use_id": "p1", "content": answer}
    say({"type": "user", "message": {"content": [result]}})
    say({"type": "stream_event", "event": {"delta": {"type": "text_delta", "text": answer}}})


main()
