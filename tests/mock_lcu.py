"""Run the Slint controls against a temporary HTTPS fixture. No League session is used."""
import base64
import json
import os
from pathlib import Path
import shutil
import ssl
import subprocess
import tempfile
import threading
from http.server import BaseHTTPRequestHandler, HTTPServer

HERE = Path(__file__).resolve().parent.parent
ME = "/lol-summoner/v1/current-summoner"
CHAT = "/lol-chat/v1/me"
seen = []

class Fixture(BaseHTTPRequestHandler):
    def respond(self, status, data):
        body = json.dumps(data).encode() if data is not None else b""
        self.send_response(status)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def handle_request(self):
        if self.headers.get("Authorization") != "Basic " + base64.b64encode(b"riot:fixture").decode():
            return self.respond(401, {})
        payload = self.rfile.read(int(self.headers.get("Content-Length", 0)))
        seen.append((self.command, self.path, json.loads(payload) if payload else None))
        if self.path == ME:
            return self.respond(200, {"summonerId": 7})
        if self.path == "/lol-champions/v1/inventories/7/champions":
            return self.respond(200, [{"name": "Ahri", "alias": "", "ownership":{"owned":True},
                "purchased": 1234567890000, "skins":[
                {"name":"Zeta", "id":103001, "chromas":[{"id":103008}],
                 "ownership":{"owned":True,"rental":{"purchaseDate":1234567891000}}},
                {"name":"Zeta (Amethyst)", "id":103008,
                 "ownership":{"owned":True,"rental":{"purchaseDate":1234567892000}}}
            ]}])
        if self.path == "/test":
            return self.respond(200, {"result": "ok"})
        if self.path == "/rejected":
            return self.respond(400, {"message": "Bad input"})
        self.respond(204, None)

    do_PUT = do_GET = do_POST = do_DELETE = do_PATCH = handle_request

def run():
    openssl = shutil.which("openssl") or r"C:\Program Files\Git\usr\bin\openssl.exe"
    with tempfile.TemporaryDirectory() as work, HTTPServer(("127.0.0.1", 0), Fixture) as server:
        path = Path(work)
        cert, key = path / "test.crt", path / "test.key"
        subprocess.run([openssl, "req", "-x509", "-newkey", "rsa:2048", "-nodes", "-days", "1",
            "-subj", "/CN=localhost", "-keyout", key, "-out", cert], check=True, capture_output=True)
        ctx = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
        ctx.load_cert_chain(cert, key)
        server.socket = ctx.wrap_socket(server.socket,server_side=True)
        (path / "lockfile").write_text(f"Fixture:1:{server.server_port}:fixture:https", encoding="utf8")
        threading.Thread(target=server.serve_forever, daemon=True).start()
        try:
            subprocess.run(["cargo","test","--offline","--locked","render_screens","--","--nocapture"],
                cwd=HERE,env={**os.environ, "LPT_FIXTURE":work},check=True)
        finally:
            server.shutdown()
        assert ("PUT", CHAT, {"statusMessage":"Test status"}) in seen
        assert ("PUT", ME+"/icon", {"profileIconId":29}) in seen
        assert any(p == CHAT and b.get("lol",{}).get("rankedLeagueTier")=="GOLD" for _,p,b in seen)
        assert any(p == "/lol-lobby/v2/lobby" and b["customGameLobby"]["lobbyName"]=="Practice Tool" for _,p,b in seen)
        assert ("PUT", CHAT, {"icon":11}) in seen
        assert ("POST", ME+"/summoner-profile", {"key":"backgroundSkinId","value":103000}) in seen
        assert {verb for verb,p,_ in seen if p=="/test"} == {"GET","POST","PUT","DELETE","PATCH"}
        print(f"OK: {len(seen)} HTTPS requests to isolated fixture")

if __name__=="__main__":
    run()
