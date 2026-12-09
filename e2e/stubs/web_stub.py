"""Reference web stub server for Milestone 8 conformance tests (`04-CONNECTOR-HOOKS.md §9.3`).

Starts two HTTP servers on ephemeral loopback ports (or --port / --port2):
  primary server:
    /list/paged?page=N&pageSize=M        (WB-01: 60 rows: 25 + 25 + 10)
    /list/nextlink?p=1|2                 (WB-02: page 2 links to secondary origin)
    /list/cursor?cursor=X                (WB-03: cursor paging; ?repeat=1 tests repeated cursor)
    /list/many?page=N                    (WB-04: 50 pages x 25 = 1250 rows -> 500 cap)
    /list/csv                            (WB-05: UTF-8 BOM + semicolon + quotes)
    /list/tables                         (WB-06: 2 HTML tables + links -> second table auto-matched)
    /list/links                          (WB-07: main links + offsite + javascript: + duplicate)
    /auth/check                          (WB-08 / EM-17: checks Authorization header == Bearer secret-ok)
    /redirect/cross-origin               (WB-09: 302 to secondary origin /echo-auth)
    /redirect/downgrade                  (WB-10: 302 to http://example.com/plain)
    /rate/retry2                         (WB-11: first call 429 Retry-After: 1, second call 200)
    /rate/retry120                       (WB-12: 429 Retry-After: 120)
    /huge                                (WB-13: 12 MB JSON body)
    /mail/messages                       (EM-13: cursor-paged email list, isRead inversion)
    /mail/messages/<id>                  (EM-14: email get object, 404 on unknown)
    /mail/attachments/bin                (EM-15: binary with Content-Disposition filename)
    /mail/attachments/huge               (EM-15: 55 MB binary -> exceeds 50 MB cap)
    /mail/attachments/b64                (EM-16: json-base64 attachment)
    /msg/conversations                   (MS-10: conversations list with type translation & docMap me.id)
    /msg/conversations/<id>/messages     (MS-11 / MS-12: messages per conv, c-44 -> 404, c-45 -> sleep 6s)
    /msg/directory?q=...                 (MS-13: directory search)
    /msg/photos/u-2                      (MS-14: valid 1x1 PNG)
    /msg/photos/u-3                      (MS-14: 404 -> none)
    /msg/photos/u-4                      (MS-14: text/plain not an image -> .fail)
    /health                              (200 ok)
  secondary server (different origin):
    /echo-auth                           (returns whether Authorization header was received)
    /offsite-att                         (returns offsite attachment + whether Authorization was received)
"""

import base64
import http.server
import json
import socketserver
import sys
import threading
import time
import urllib.parse

# Valid 1x1 transparent PNG
PNG_1X1 = base64.b64decode(
    "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNkYAAAAAYAAjCB0C8AAAAASUVORK5CYII="
)

STATE = {
    "retry2_hits": 0,
    "offsite_saw_auth": False,
    "last_since": "",
    "email_extra_unread": False,
}


class ReusableServer(socketserver.ThreadingMixIn, http.server.HTTPServer):
    allow_reuse_address = True
    daemon_threads = True


def make_secondary_handler():
    class SecondaryHandler(http.server.BaseHTTPRequestHandler):
        def log_message(self, fmt, *args):
            pass

        def do_GET(self):
            auth = self.headers.get("Authorization")
            if auth:
                STATE["offsite_saw_auth"] = True
            if self.path.startswith("/echo-auth"):
                body = json.dumps({"items": [{"id": "echo", "title": "echo", "sawAuth": bool(auth)}]}).encode("utf-8")
                self.send_response(200)
                self.send_header("Content-Type", "application/json")
                self.send_header("Content-Length", str(len(body)))
                self.end_headers()
                self.wfile.write(body)
                return
            if self.path.startswith("/offsite-att"):
                data = b"OFFSITE-OK-NO-AUTH" if not auth else b"OFFSITE-LEAKED-AUTH"
                self.send_response(200)
                self.send_header("Content-Type", "application/octet-stream")
                self.send_header("Content-Disposition", 'attachment; filename="offsite.txt"')
                self.send_header("Content-Length", str(len(data)))
                self.end_headers()
                self.wfile.write(data)
                return
            self.send_response(404)
            self.end_headers()

    return SecondaryHandler


def make_primary_handler(secondary_port: int):
    class PrimaryHandler(http.server.BaseHTTPRequestHandler):
        def log_message(self, fmt, *args):
            pass

        def send_json(self, code: int, obj, extra_headers=None):
            body = json.dumps(obj).encode("utf-8")
            self.send_response(code)
            self.send_header("Content-Type", "application/json; charset=utf-8")
            self.send_header("Content-Length", str(len(body)))
            if extra_headers:
                for k, v in extra_headers.items():
                    self.send_header(k, v)
            self.end_headers()
            self.wfile.write(body)

        def do_GET(self):
            parsed = urllib.parse.urlsplit(self.path)
            path = parsed.path
            qs = urllib.parse.parse_qs(parsed.query)

            if path == "/health":
                self.send_json(200, {"ok": True, "account": "stub@local", "message": "Stub healthy"})
                return

            if path == "/control/add-unread":
                STATE["email_extra_unread"] = True
                self.send_json(200, {"added": True})
                return

            if path == "/list/paged":
                page = int(qs.get("page", ["1"])[0])
                size = int(qs.get("pageSize", ["25"])[0])
                start = (page - 1) * size
                total = 60
                rows = [
                    {"id": f"P-{i+1}", "title": f"Paged item {i+1}", "status": "Open"}
                    for i in range(start, min(start + size, total))
                ]
                self.send_json(200, {"items": rows})
                return

            if path == "/list/nextlink":
                p = int(qs.get("p", ["1"])[0])
                if p == 1:
                    self.send_json(
                        200,
                        {
                            "items": [{"id": "NL-1", "title": "Page 1 item"}],
                            "next": f"http://127.0.0.1:{secondary_port}/echo-auth",
                        },
                    )
                else:
                    self.send_json(200, {"items": []})
                return

            if path == "/list/cursor":
                cur = qs.get("cursor", [""])[0]
                repeat = qs.get("repeat", ["0"])[0] == "1"
                if cur == "":
                    self.send_json(200, {"items": [{"id": "C-1", "title": "Cursor 1"}], "nextCursor": "tok-2"})
                elif cur == "tok-2":
                    nxt = "tok-2" if repeat else ""
                    self.send_json(200, {"items": [{"id": "C-2", "title": "Cursor 2"}], "nextCursor": nxt})
                else:
                    self.send_json(200, {"items": [], "nextCursor": ""})
                return

            if path == "/list/many":
                page = int(qs.get("page", ["1"])[0])
                if page > 50:
                    self.send_json(200, {"items": []})
                    return
                rows = [
                    {"id": f"M-{(page-1)*25 + i + 1}", "title": f"Many {(page-1)*25 + i + 1}"}
                    for i in range(25)
                ]
                self.send_json(200, {"items": rows})
                return

            if path == "/list/csv":
                csv_text = (
                    "\ufeffid;title;owner\r\n"
                    'CSV-1;"Quoted; Title";Ada\r\n'
                    'CSV-2;"Second ""Item""";Lin\r\n'
                ).encode("utf-8")
                self.send_response(200)
                self.send_header("Content-Type", "text/csv; charset=utf-8")
                self.send_header("Content-Length", str(len(csv_text)))
                self.end_headers()
                self.wfile.write(csv_text)
                return

            if path == "/list/tables":
                html = (
                    "<html><body>"
                    "<table><tr><th>Key</th><th>Val</th></tr><tr><td>Meta</td><td>1</td></tr></table>"
                    "<table><thead><tr><th>ID</th><th>Title</th><th>Owner</th></tr></thead>"
                    "<tbody>"
                    '<tr><td>TB-1</td><td><a href="/items/TB-1">Alpha Row</a></td><td>Ada</td></tr>'
                    '<tr><td>TB-2</td><td><a href="/items/TB-2">Beta Row</a></td><td>Lin</td></tr>'
                    '<tr><td>TB-3</td><td><a href="/items/TB-3">Gamma Row</a></td><td>Sam</td></tr>'
                    "</tbody></table></body></html>"
                ).encode("utf-8")
                self.send_response(200)
                self.send_header("Content-Type", "text/html; charset=utf-8")
                self.send_header("Content-Length", str(len(html)))
                self.end_headers()
                self.wfile.write(html)
                return

            if path == "/list/links":
                html = (
                    "<html><body><main>"
                    '<a href="/doc/1">Doc One</a>'
                    '<a href="/doc/2">Doc Two</a>'
                    '<a href="/doc/1">Doc One Dup</a>'
                    '<a href="/doc/3">Doc Three</a>'
                    '<a href="https://offsite.example/x">Offsite</a>'
                    '<a href="javascript:alert(1)">Bad JS</a>'
                    "</main></body></html>"
                ).encode("utf-8")
                self.send_response(200)
                self.send_header("Content-Type", "text/html; charset=utf-8")
                self.send_header("Content-Length", str(len(html)))
                self.end_headers()
                self.wfile.write(html)
                return

            if path == "/auth/check":
                if self.headers.get("Authorization") == "Bearer secret-ok":
                    self.send_json(200, {"items": [{"id": "A-1", "title": "Authed item"}]})
                else:
                    self.send_json(401, {"error": "unauthorized"})
                return

            if path == "/redirect/cross-origin":
                self.send_response(302)
                self.send_header("Location", f"http://127.0.0.1:{secondary_port}/echo-auth")
                self.end_headers()
                return

            if path == "/redirect/downgrade":
                self.send_response(302)
                self.send_header("Location", "http://example.com/insecure")
                self.end_headers()
                return

            if path == "/rate/retry2":
                STATE["retry2_hits"] += 1
                if STATE["retry2_hits"] == 1:
                    self.send_json(429, {"error": "slow down"}, {"Retry-After": "1"})
                else:
                    self.send_json(200, {"items": [{"id": "R-1", "title": "After retry"}]})
                return

            if path == "/rate/retry120":
                self.send_json(429, {"error": "too many requests"}, {"Retry-After": "120"})
                return

            if path == "/huge":
                chunk = b"A" * (1024 * 1024)
                self.send_response(200)
                self.send_header("Content-Type", "application/json")
                self.send_header("Content-Length", str(12 * len(chunk)))
                self.end_headers()
                try:
                    for _ in range(12):
                        self.wfile.write(chunk)
                except BrokenPipeError:
                    pass
                return

            # ---- Web Email routes (EM-13..20) ----
            if path == "/mail/messages":
                if self.headers.get("X-Require-Auth") == "1" and self.headers.get("Authorization") != "Bearer secret-ok":
                    self.send_json(401, {"error": "unauthorized"})
                    return
                since = qs.get("since", [""])[0]
                if since:
                    STATE["last_since"] = since
                cur = qs.get("cursor", [""])[0]
                if cur == "":
                    msgs = [
                        {
                            "id": "m-1",
                            "subject": "Quarterly roadmap review",
                            "sender": {"name": "Ada Lovelace", "email": "ada@example.test"},
                            "receivedAt": "2026-12-08T14:00:00Z",
                            "isRead": False,
                            "preview": "Please review Q1 milestones",
                            "hasAttachments": True,
                        },
                        {
                            "id": "m-2",
                            "subject": "Automatic reply: Out of office",
                            "sender": {"name": "Linus", "email": "linus@example.test"},
                            "receivedAt": "2026-12-08T12:00:00Z",
                            "isRead": False,
                            "preview": "Back Monday",
                            "hasAttachments": False,
                        },
                    ]
                    if STATE["email_extra_unread"]:
                        msgs.insert(
                            0,
                            {
                                "id": "m-new-99",
                                "subject": "Urgent deployment notice",
                                "sender": {"name": "Grace Hopper", "email": "grace@example.test"},
                                "receivedAt": "2026-12-09T09:00:00Z",
                                "isRead": False,
                                "preview": "Ready to deploy",
                                "hasAttachments": False,
                            },
                        )
                    self.send_json(
                        200,
                        {
                            "me": {"addresses": ["me@example.test"]},
                            "messages": msgs,
                            "nextCursor": "p2",
                        },
                    )
                else:
                    self.send_json(
                        200,
                        {
                            "me": {"addresses": ["me@example.test"]},
                            "messages": [
                                {
                                    "id": "m-3",
                                    "subject": "Lunch notes",
                                    "sender": {"name": "Sam", "email": "sam@example.test"},
                                    "receivedAt": "2026-12-07T16:30:00Z",
                                    "isRead": True,
                                    "preview": "Notes attached",
                                    "hasAttachments": False,
                                }
                            ],
                            "nextCursor": "",
                        },
                    )
                return

            if path.startswith("/mail/messages/"):
                mid = path.split("/")[-1]
                if mid == "m-1":
                    self.send_json(
                        200,
                        {
                            "id": "m-1",
                            "subject": "Quarterly roadmap review",
                            "sender": {"name": "Ada Lovelace", "email": "ada@example.test"},
                            "receivedAt": "2026-12-08T14:00:00Z",
                            "to": [{"name": "Me", "address": "me@example.test"}],
                            "body": {
                                "html": '<div onclick="alert(1)"><script>evil()</script><p>Hello team! <img src="https://remote.example/px.png" /><a href="https://example.test/doc" target="_blank">Spec</a></p></div>',
                                "text": "Hello team! Please review Q1 milestones.",
                            },
                            "attachments": [
                                {
                                    "id": "att-1",
                                    "name": "roadmap.txt",
                                    "size": 19,
                                    "contentType": "text/plain",
                                    "url": f"http://127.0.0.1:{secondary_port}/offsite-att",
                                }
                            ],
                        },
                    )
                elif mid == "m-new-99":
                    self.send_json(
                        200,
                        {
                            "id": "m-new-99",
                            "subject": "Urgent deployment notice",
                            "sender": {"name": "Grace Hopper", "email": "grace@example.test"},
                            "receivedAt": "2026-12-09T09:00:00Z",
                            "body": {"text": "Ready to deploy v1.0"},
                            "attachments": [],
                        },
                    )
                else:
                    self.send_json(404, {"error": "not found"})
                return

            if path == "/mail/attachments/bin":
                data = b"BINARY-ATTACHMENT-DATA"
                self.send_response(200)
                self.send_header("Content-Type", "application/octet-stream")
                self.send_header("Content-Disposition", 'attachment; filename="CON.txt"')
                self.send_header("Content-Length", str(len(data)))
                self.end_headers()
                self.wfile.write(data)
                return

            if path == "/mail/attachments/huge":
                chunk = b"Z" * (1024 * 1024)
                self.send_response(200)
                self.send_header("Content-Type", "application/octet-stream")
                self.send_header("Content-Length", str(55 * len(chunk)))
                self.end_headers()
                try:
                    for _ in range(55):
                        self.wfile.write(chunk)
                except BrokenPipeError:
                    pass
                return

            if path == "/mail/attachments/b64":
                self.send_json(
                    200,
                    {
                        "name": "summary.txt",
                        "contentType": "text/plain",
                        "contentBytes": base64.b64encode(b"DECODED-B64-PAYLOAD").decode("ascii"),
                    },
                )
                return

            # ---- Web Messaging routes (MS-10..14) ----
            if path == "/msg/conversations":
                self.send_json(
                    200,
                    {
                        "me": {"id": "u-me", "name": "Kenny"},
                        "complete": False,
                        "conversations": [
                            {"id": "c-1", "title": "Release Room", "kind": "room", "lastActivity": "2026-12-08T15:00:00Z"},
                            {"id": "c-2", "title": "Ada Lovelace", "kind": "direct", "lastActivity": "2026-12-08T14:30:00Z"},
                            {"id": "c-44", "title": "Deleted Chat", "kind": "room", "lastActivity": "2026-12-08T10:00:00Z"},
                            {"id": "c-45", "title": "Slow Chat", "kind": "room", "lastActivity": "2026-12-08T09:00:00Z"},
                        ],
                    },
                )
                return

            if path.startswith("/msg/conversations/") and path.endswith("/messages"):
                cid = path.split("/")[3]
                if cid == "c-44":
                    self.send_json(404, {"error": "conversation deleted"})
                    return
                if cid == "c-45":
                    time.sleep(4.0)
                    self.send_json(200, {"messages": []})
                    return
                self.send_json(
                    200,
                    {
                        "messages": [
                            {
                                "id": f"{cid}-1",
                                "time": "2026-12-08T14:55:00Z",
                                "from": {"id": "u-2", "name": "Ada"},
                                "text": "Build looks good!",
                            },
                            {
                                "id": f"{cid}-2",
                                "time": "2026-12-08T14:56:00Z",
                                "from": {"id": "u-me", "name": "Kenny"},
                                "text": "Thanks, shipping now.",
                            },
                        ]
                    },
                )
                return

            if path == "/msg/directory":
                q = qs.get("q", [""])[0]
                self.send_json(
                    200,
                    {
                        "entries": [
                            {"id": "u-2", "name": "Ada Lovelace", "queryEcho": q},
                        ]
                    },
                )
                return

            if path == "/msg/photos/u-2":
                self.send_response(200)
                self.send_header("Content-Type", "image/png")
                self.send_header("Content-Length", str(len(PNG_1X1)))
                self.end_headers()
                self.wfile.write(PNG_1X1)
                return

            if path == "/msg/photos/u-3":
                self.send_response(404)
                self.end_headers()
                return

            if path == "/msg/photos/u-4":
                body = b"this is plain text not an image"
                self.send_response(200)
                self.send_header("Content-Type", "image/png")
                self.send_header("Content-Length", str(len(body)))
                self.end_headers()
                self.wfile.write(body)
                return

            self.send_json(404, {"error": f"unknown path {path}"})

    return PrimaryHandler


def main() -> int:
    p1 = 0
    p2 = 0
    args = sys.argv[1:]
    for i in range(len(args)):
        if args[i] == "--port" and i + 1 < len(args):
            p1 = int(args[i + 1])
        if args[i] == "--port2" and i + 1 < len(args):
            p2 = int(args[i + 1])

    s2 = ReusableServer(("127.0.0.1", p2), make_secondary_handler())
    port2 = s2.server_address[1]
    s1 = ReusableServer(("127.0.0.1", p1), make_primary_handler(port2))
    port1 = s1.server_address[1]

    t2 = threading.Thread(target=s2.serve_forever, daemon=True)
    t2.start()

    print(json.dumps({"port": port1, "port2": port2}), flush=True)
    try:
        s1.serve_forever()
    except KeyboardInterrupt:
        pass
    finally:
        s1.shutdown()
        s2.shutdown()
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
