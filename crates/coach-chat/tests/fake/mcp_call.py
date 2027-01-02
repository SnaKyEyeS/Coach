#!/usr/bin/env python3
"""A call of the app's own MCP server over Streamable HTTP, as an agent makes it, for the
stand-ins. `mcp_call.py call URL AUTHORIZATION TOOL ARGUMENTS` prints the text of the answer
and ends with 1 where the tool refused.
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
    return result["result"]["content"][0]["text"], result["result"].get("isError", False)


def main():
    url, authorization, name, arguments = sys.argv[2:]
    text, refused = call(url, authorization, name, json.loads(arguments))
    print(text)
    sys.exit(1 if refused else 0)


main()
