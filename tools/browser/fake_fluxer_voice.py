# A pretend Fluxer instance for tools/browser/fluxer_voice_check.js; standard library only.
#
# It answers discovery and runs a small gateway: the bot signs in, sees one community with one
# voice channel where the followed person sits, and when it asks to join gets the voice grant
# of a LiveKit server in development mode (key "devkey", secret "secret").
#
# Usage: python3 -I tools/browser/fake_fluxer_voice.py <port> <LiveKit ws address> <followed id>
import base64, hashlib, hmac, json, struct, sys, time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

PORT = int(sys.argv[1])
LIVEKIT = sys.argv[2]
FOLLOWED = sys.argv[3]
BOT = "900"

def b64(raw):
    return base64.urlsafe_b64encode(raw).rstrip(b"=").decode()

def livekit_token(identity):
    now = int(time.time())
    head = b64(json.dumps({"alg": "HS256", "typ": "JWT"}).encode())
    body = b64(json.dumps({"iss": "devkey", "sub": identity, "nbf": now - 10, "exp": now + 3600,
        "video": {"room": "r", "roomJoin": True, "canPublish": True, "canSubscribe": True}}).encode())
    sign = b64(hmac.new(b"secret", f"{head}.{body}".encode(), hashlib.sha256).digest())
    return f"{head}.{body}.{sign}"

def voice_state(user, connection):
    return {"guild_id": "1", "channel_id": "10", "user_id": user, "connection_id": connection,
            "session_id": "s" if user == BOT else "o", "version": 1, "mute": False, "deaf": False,
            "self_mute": False, "self_deaf": False}

def send(conn, obj):
    data = json.dumps(obj).encode()
    n = len(data)
    head = bytes([0x81]) + (bytes([n]) if n < 126 else bytes([126]) + struct.pack(">H", n)
                            if n < 65536 else bytes([127]) + struct.pack(">Q", n))
    conn.sendall(head + data)

def read_exactly(conn, n):
    data = b""
    while len(data) < n:
        part = conn.recv(n - len(data))
        if not part:
            return None
        data += part
    return data

def recv(conn):
    h = read_exactly(conn, 2)
    if h is None:
        return None
    n = h[1] & 0x7F
    if n == 126:
        n = struct.unpack(">H", read_exactly(conn, 2))[0]
    elif n == 127:
        n = struct.unpack(">Q", read_exactly(conn, 8))[0]
    mask = read_exactly(conn, 4) if h[1] & 0x80 else b"\0\0\0\0"
    data = read_exactly(conn, n) or b""
    if h[0] & 0x0F == 8:
        return None
    return bytes(b ^ mask[i % 4] for i, b in enumerate(data))

class Handler(BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"

    def log_message(self, *args):
        pass

    def do_GET(self):
        if self.path == "/.well-known/fluxer":
            body = json.dumps({"endpoints": {"gateway": f"ws://127.0.0.1:{PORT}/gateway",
                "api": f"http://127.0.0.1:{PORT}", "webapp": "https://chat.example/"}}).encode()
            self.send_response(200)
            self.send_header("Content-Type", "application/json")
            self.send_header("Content-Length", str(len(body)))
            self.end_headers()
            self.wfile.write(body)
            return
        if self.path.startswith("/gateway"):
            self.gateway()
            return
        self.send_response(404)
        self.send_header("Content-Length", "0")
        self.end_headers()

    def gateway(self):
        key = self.headers["Sec-WebSocket-Key"]
        accept = base64.b64encode(hashlib.sha1((key + "258EAFA5-E914-47DA-95CA-C5AB0DC85B11").encode()).digest()).decode()
        self.send_response(101)
        self.send_header("Upgrade", "websocket")
        self.send_header("Connection", "Upgrade")
        self.send_header("Sec-WebSocket-Accept", accept)
        self.end_headers()
        self.wfile.flush()
        conn = self.connection
        send(conn, {"op": 10, "d": {"heartbeat_interval": 30000}})
        seq = 0
        def dispatch(kind, data):
            nonlocal seq
            seq += 1
            send(conn, {"op": 0, "t": kind, "s": seq, "d": data})
        while True:
            data = recv(conn)
            if data is None:
                return
            frame = json.loads(data)
            op = frame.get("op")
            if op == 1:
                send(conn, {"op": 11})
            elif op == 2:
                dispatch("READY", {"session_id": "s", "user": {"id": BOT, "username": "FluxTuber"},
                                   "guilds": [{"id": "1", "unavailable": True}]})
                dispatch("GUILD_CREATE", {"id": "1", "properties": {"name": "Test"},
                    "channels": [{"id": "10", "name": "Voice"}], "voice_states": [voice_state(FOLLOWED, "a")]})
            elif op == 4 and (frame.get("d") or {}).get("channel_id") == "10":
                dispatch("VOICE_STATE_UPDATE", voice_state(BOT, "b"))
                dispatch("VOICE_SERVER_UPDATE", {"token": livekit_token(f"user_{BOT}_1"), "endpoint": LIVEKIT,
                    "connection_id": "b", "channel_id": "10", "guild_id": "1"})

ThreadingHTTPServer(("127.0.0.1", PORT), Handler).serve_forever()
