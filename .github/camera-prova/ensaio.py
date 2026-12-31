"""Runs deploy/media (compose service and mediamtx.yml, unchanged) on two mediamtx versions, with a fake
of the API's /internal/media/auth that decides as `authorize.rs` does. Every id and secret is made here."""

import base64, difflib, hmac, json, os, re, secrets, socket, subprocess, sys, threading, time, uuid
import urllib.error, urllib.request
from datetime import datetime, timedelta, timezone
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from urllib.parse import parse_qs, urljoin, urlsplit

IMAGES = {
    "1.21.4": "bluenviron/mediamtx:1.21.4-ffmpeg@sha256:1fa0abbefb6f181bf0da075c65a75505ee43bb9996e4a4b5fd30a4ab7dea01e6",
    "1.22.0": "bluenviron/mediamtx:1.22.0-ffmpeg@sha256:5c14c9e1edb5fd2a4f6b60c94d219966e06294161d809ca4d87105d14107ad54",
}
CAM = str(uuid.uuid4())
KEY, WRONG, VIEWER, AUTH, REMUX = (secrets.token_urlsafe(32) for _ in range(5))
ORIGIN = "https://app.example.test"
HLS = f"http://127.0.0.1:8888/cam/{CAM}/index.m3u8"
RTC = "http://127.0.0.1:8889"
API = "http://127.0.0.1:9997"
CADDY_HLS = re.compile(rf"^/cam/{CAM}/[A-Za-z0-9_.-]+\.(m3u8|mp4)$")
CADDY_WHEP = re.compile(rf"^/cam/{CAM}/whep(/[^/]+)?$")

DECISIONS = []
failures = []
shape = {}
version = ""


def redact(text):
    for name, value in (("<key>", KEY), ("<wrong>", WRONG), ("<viewer>", VIEWER), ("<auth>", AUTH), ("<remux>", REMUX), ("<cam>", CAM)):
        text = text.replace(value, name)
    return re.sub(r"session=[0-9a-f-]{36}", "session=<session>", text)


def say(text):
    print(redact(str(text)), flush=True)


def check(name, ok, detail=""):
    say(f"{'ok  ' if ok else 'FAIL'} [{version}] {name}" + (f": {detail}" if detail and not ok else ""))
    if not ok:
        failures.append(f"{version}: {name}")
    return ok


class Auth(BaseHTTPRequestHandler):
    def log_message(self, *args):
        pass

    def do_POST(self):
        body = json.loads(self.rfile.read(int(self.headers.get("Content-Length", 0))) or b"{}")
        basic = "Basic " + base64.b64encode(f"mediamtx:{AUTH}".encode()).decode()
        status = 401 if self.headers.get("Authorization") != basic else decide(body)
        DECISIONS.append({**body, "status": status, "basic": self.headers.get("Authorization") == basic})
        data = b""
        if status == 200:
            expire = datetime.now(timezone.utc) + timedelta(minutes=15)
            viewer = body.get("action") == "read" and body.get("protocol") in ("hls", "webrtc")
            data = json.dumps({"expireAt": expire.strftime("%Y-%m-%dT%H:%M:%SZ")} if viewer else {}).encode()
        self.send_response(status)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)


def decide(body):
    def same(a, b):
        return hmac.compare_digest(a.encode(), b.encode())

    action, protocol, path = (body.get(k, "") for k in ("action", "protocol", "path"))
    user, password, token = (body.get(k, "") for k in ("user", "password", "token"))
    query = parse_qs(body.get("query", ""))
    credential = bool(user or password or token or query.get("vt") or query.get("pass"))
    deny = 403 if credential else 401
    live = path == f"cam/{CAM}"
    ingest = re.fullmatch(rf"in/{CAM}(?:/([A-Za-z0-9_-]{{43}}))?", path)
    remuxer = protocol == "rtsp" and user == "remux" and same(password, REMUX) and body.get("ip") in ("127.0.0.1", "::1")
    if action == "publish" and protocol == "rtmp" and ingest:
        presented = ingest[1] or password
        return 200 if presented and same(presented, KEY) else (403 if ingest[1] else deny)
    if action == "publish" and protocol == "rtsp" and live:
        return 200 if remuxer else deny
    if action == "read" and protocol in ("hls", "webrtc") and live:
        return 200 if same(token or query.get("vt", [""])[0], VIEWER) else 403
    if action == "read" and protocol == "rtsp" and ingest:
        return 200 if remuxer else deny
    if action == "read" and protocol in ("rtsp", "rtmp") and live:
        return deny
    return 403


def run(args, timeout=90, env=None):
    try:
        done = subprocess.run(args, capture_output=True, text=True, timeout=timeout, env=env, errors="replace")
        return done.returncode, done.stdout + done.stderr
    except subprocess.TimeoutExpired:
        return None, "timeout"


def compose(*args, timeout=180):
    env = {
        **os.environ,
        "MEDIA_AUTH_SECRET": AUTH,
        "MEDIA_REMUX_SECRET": REMUX,
        "MEDIA_API_AUTH_HOST": "172.30.10.1",
        "MEDIA_PUBLIC_IP": "127.0.0.1",
        "MEDIA_TAILSCALE_IP": "127.0.0.1",
        "MEDIA_DOMAIN": "media.example.test",
        "WEB_PUBLIC_URL": ORIGIN,
    }
    return run(["docker", "compose", "-f", "deploy/media/docker-compose.yml", "-f", "camera.override.yml", *args], timeout, env)


def http(url, method="GET", bearer=None, headers=None, body=None):
    headers = dict(headers or {})
    if bearer:
        headers["Authorization"] = f"Bearer {bearer}"
    request = urllib.request.Request(url, data=body, method=method, headers=headers)
    try:
        with urllib.request.urlopen(request, timeout=15) as answer:
            return answer.status, answer.headers, answer.read(), answer.url
    except urllib.error.HTTPError as error:
        return error.code, error.headers, error.read(), url
    except OSError as error:
        return None, {}, str(error).encode(), url


def wait(what, seconds=40):
    until = time.time() + seconds
    while True:
        value = what()
        if value or time.time() > until:
            return value
        time.sleep(1)


def offer(direction):
    fingerprint = ":".join(f"{b:02X}" for b in secrets.token_bytes(32))
    lines = [
        "v=0", "o=- 1 1 IN IP4 127.0.0.1", "s=-", "t=0 0", "a=group:BUNDLE 0",
        "m=video 9 UDP/TLS/RTP/SAVPF 96", "c=IN IP4 0.0.0.0", "a=mid:0",
        "a=ice-ufrag:rehearsal", "a=ice-pwd:rehearsalrehearsalrehearsal", f"a=fingerprint:sha-256 {fingerprint}",
        "a=setup:actpass", f"a={direction}", "a=rtcp-mux", "a=rtpmap:96 H264/90000",
        "a=fmtp:96 level-asymmetry-allowed=1;packetization-mode=1;profile-level-id=42e01f",
    ]
    return ("\r\n".join(lines) + "\r\n").encode()


def whep(bearer, path=f"cam/{CAM}/whep", direction="recvonly"):
    return http(f"{RTC}/{path}", "POST", bearer, {"Content-Type": "application/sdp", "Origin": ORIGIN}, offer(direction))


def refused(name, protocol, action, attempt):
    """The attempt fails and it is the fake that said no, so a missing stream can't pass for a refusal."""
    start = len(DECISIONS)
    failed, detail = attempt()
    asked = wait(lambda: [d for d in DECISIONS[start:] if d.get("protocol") == protocol and d.get("action") == action], 5) or []
    ok = failed and bool(asked) and all(d["status"] != 200 for d in asked)
    check(f"refused: {name}", ok, f"failed={failed} decisions={[d['status'] for d in asked]} {detail[-300:]}")
    shape[f"refused {name}"] = sorted({d["status"] for d in asked})


def encoder(image):
    _, out = run(["docker", "run", "--rm", "--entrypoint", "ffmpeg", image, "-hide_banner", "-encoders"])
    if "libx264" in out:
        return ["-c:v", "libx264", "-preset", "ultrafast", "-tune", "zerolatency"]
    return ["-c:v", "libopenh264"]


def source(codec):
    return ["-re", "-f", "lavfi", "-i", "testsrc=size=640x360:rate=30", "-re", "-f", "lavfi", "-i", "sine",
            *codec, "-g", "30", "-pix_fmt", "yuv420p", "-c:a", "aac"]


def host_ffmpeg(image, args):
    name = f"probe-{secrets.token_hex(4)}"
    code, out = run(["docker", "run", "--rm", "--name", name, "--network", "host", "--entrypoint", "ffmpeg", image,
                     "-nostdin", "-hide_banner", "-loglevel", "error", *args], 40)
    if code is None:
        run(["docker", "rm", "-f", name])
    return code not in (0, None), out


def inside_ffmpeg(args):
    code, out = compose("exec", "-T", "mediamtx", "ffmpeg", "-nostdin", "-hide_banner", "-loglevel", "error", *args, timeout=40)
    return code not in (0, None), out


def api_list(path):
    status, _, body, _ = http(f"{API}{path}?page=0&itemsPerPage=100")
    return json.loads(body) if status == 200 else {"status": status}


def both_paths_live():
    items = api_list("/v3/paths/list").get("items", [])
    live = [i for i in items if i.get("name") == f"cam/{CAM}" and (i.get("online", i.get("ready")))]
    ingest = [i for i in items if i.get("name", "").startswith(f"in/{CAM}") and (i.get("online", i.get("ready")))]
    return (live[0], ingest[0]) if live and ingest else None


def publish(image, codec, url, label):
    run(["docker", "rm", "-f", "cam-pub"])
    start = len(DECISIONS)
    code, out = run(["docker", "run", "-d", "--name", "cam-pub", "--network", "host", "--entrypoint", "ffmpeg", image,
                     "-nostdin", "-hide_banner", "-loglevel", "error", *source(codec), "-f", "flv", url])
    check(f"publisher started ({label})", code == 0, out)
    live = wait(both_paths_live)
    check(f"camera with the right key ({label}): authorized and remuxed to cam/<id>",
          bool(live) and any(d["protocol"] == "rtmp" and d["status"] == 200 for d in DECISIONS[start:]),
          run(["docker", "logs", "--tail", "20", "cam-pub"])[1])
    return live


def hls_flow(label, url, bearer):
    index = wait(lambda: (lambda r: r if r[0] == 200 else None)(http(url, bearer=bearer)), 40)
    if not check(f"HLS index answers the authorized viewer ({label})", bool(index), str(http(url, bearer=bearer)[:1])):
        return None
    _, _, body, final = index
    variants = [l for l in body.decode().splitlines() if l and not l.startswith("#")]
    if not check(f"HLS index lists a variant ({label})", bool(variants), body.decode()):
        return None
    playlist_url = urljoin(final, variants[0])

    def media():
        status, _, data, _ = http(playlist_url, bearer=bearer)
        text = data.decode(errors="replace")
        parts = re.findall(r'#EXT-X-PART:[^\n]*URI="([^"]+)"', text)
        segments = [l for l in text.splitlines() if l and not l.startswith("#") and "gap" not in l]
        init = re.search(r'#EXT-X-MAP:URI="([^"]+)"', text)
        sound = status == 200 and init and (parts or segments)
        return (text, init[1], (parts or segments)[-1]) if sound else None

    got = wait(media, 40)
    if not check(f"HLS media playlist has segments ({label})", bool(got), playlist_url):
        return None
    text, init, newest = got
    listed = [variants[0], *re.findall(r'URI="([^"]+)"', text), *(l for l in text.splitlines() if l and not l.startswith("#"))]
    names = [urlsplit(urljoin(playlist_url, u)).path for u in listed]
    check(f"HLS file names pass the Caddyfile's matcher ({label})", all(CADDY_HLS.match(n) for n in names),
          str([n for n in names if not CADDY_HLS.match(n)]))
    for kind, uri in (("init", init), ("newest piece", newest)):
        status, _, data, _ = http(urljoin(playlist_url, uri), bearer=bearer)
        check(f"HLS {kind} downloads ({label})", status == 200 and len(data) > 0, f"{status} {uri}")
    return playlist_url


def cors(label, url, method):
    status, headers, _, _ = http(url, "OPTIONS", headers={"Origin": ORIGIN, "Access-Control-Request-Method": method,
                                                          "Access-Control-Request-Headers": "authorization,content-type"})
    origin = headers.get("Access-Control-Allow-Origin")
    allowed = (headers.get("Access-Control-Allow-Headers") or "").lower()
    check(f"CORS preflight of {label} lets the web app send Authorization",
          status in (200, 204) and origin == ORIGIN and "authorization" in allowed, f"{status} {origin} {allowed}")


def control_api():
    paths, conns = api_list("/v3/paths/list"), api_list("/v3/rtmp/conns/list")
    say(f"paths/list: {json.dumps(paths, indent=1)}")
    say(f"rtmp/conns/list: {json.dumps(conns, indent=1)}")
    check("Control API answers pageCount and items", all("pageCount" in x and "items" in x for x in (paths, conns)))
    live = both_paths_live()
    conn = next((c for c in conns.get("items", []) if c.get("state") == "publish"), None)
    if not check("Control API shows the camera's paths and connection", bool(live and conn)):
        return None
    ingest = live[1]
    for item in live:
        missing = [n for n in ("name",) if n not in item]
        missing += [f"{a}|{b}" for a, b in (("online", "ready"), ("onlineTime", "readyTime"), ("tracks2", "tracks")) if a not in item and b not in item]
        check("path item has the fields monitoring reads", not missing, str(missing))
    codecs = [t.get("codec") for t in ingest.get("tracks2") or []] or ingest.get("tracks") or []
    check("video codec is spelled H264 and audio is listed", "H264" in codecs and len(codecs) > 1, str(codecs))
    missing = [n for n in ("id", "created", "path", "remoteAddr", "state") if not conn.get(n)]
    check("RTMP connection has the fields monitoring reads", not missing, str(missing))
    check("connection id is a UUID and its path is the ingest path",
          bool(re.fullmatch(r"[0-9a-f-]{36}", conn.get("id", ""))) and conn.get("path", "").startswith(f"in/{CAM}"), str(conn))
    shape["path item fields"] = sorted(ingest)
    shape["rtmp conn fields"] = sorted(conn)
    shape["track codecs"] = codecs
    return conn.get("id")


def rehearse(image):
    with open("camera.override.yml", "w") as out:
        out.write(f"services:\n  mediamtx:\n    image: {image}\n    restart: 'no'\n    logging:\n      driver: json-file\n"
                  "    ports:\n      - '127.0.0.1:8888:8888'\n      - '127.0.0.1:8889:8889'\n")

    code, out = run(["docker", "pull", image], 240)
    check("image pulled by its digest", code == 0, out)
    _, buildconf = run(["docker", "run", "--rm", "--entrypoint", "ffmpeg", image, "-hide_banner", "-buildconf"])
    _, ffversion = run(["docker", "run", "--rm", "--entrypoint", "ffmpeg", image, "-version"])
    say(f"--- ffmpeg -version\n{ffversion}--- ffmpeg -buildconf\n{buildconf}---")
    check("FFmpeg built without --enable-nonfree", "--enable-" in buildconf and "--enable-nonfree" not in buildconf)
    shape["buildconf"] = sorted(l.strip() for l in buildconf.splitlines() if l.strip().startswith("--"))

    code, out = compose("up", "-d", "mediamtx", timeout=240)
    check("compose service starts", code == 0, out)
    up = wait(lambda: http(f"{API}/v3/paths/list")[0] == 200, 30)
    startup = compose("logs", "--no-color", "mediamtx")[1]
    say(f"--- startup log\n{startup}---")
    bad = [l for l in startup.splitlines() if re.search(r" (ERR|WAR) |unknown|deprecat", l, re.IGNORECASE)]
    check("server up with our mediamtx.yml, no error, warning or unknown setting", bool(up) and not bad, "\n".join(bad))

    config = json.loads(http(f"{API}/v3/config/global/get")[2] or b"{}")
    check("the MTX_ variables reached the configuration",
          config.get("authHTTPAddress", "").endswith(":8082/internal/media/auth")
          and config.get("webrtcAdditionalHosts") == ["127.0.0.1"]
          and config.get("hlsAllowOrigins") == [ORIGIN] and config.get("webrtcAllowOrigins") == [ORIGIN],
          json.dumps(config))
    shape["global config"] = config
    shape["listening"] = sorted({re.sub(r"\s+", " ", l).split(" ")[0] + " " + l.split()[3]
                                 for l in compose("exec", "-T", "mediamtx", "netstat", "-tuln")[1].splitlines()
                                 if l.startswith(("tcp", "udp")) and "127.0.0.11" not in l})
    with socket.socket() as probe:
        probe.settimeout(3)
        check("RTSP is not reachable from outside", probe.connect_ex(("127.0.0.1", 8554)) != 0)

    codec = encoder(image)
    with_password = f"rtmp://127.0.0.1:1935/in/{CAM}?user=camera&pass={KEY}"
    publish(image, codec, with_password, "key as the password")
    run(["docker", "rm", "-f", "cam-pub"])
    check("path goes offline after the camera leaves", wait(lambda: not both_paths_live()))
    time.sleep(3)
    publish(image, codec, f"rtmp://127.0.0.1:1935/in/{CAM}/{KEY}", "key in the path")

    playlist = hls_flow("Bearer, as the player sends", HLS, VIEWER)
    hls_flow("?vt=", f"{HLS}?vt={VIEWER}", None)
    status, headers, body, _ = wait(lambda: (lambda r: r if r[0] == 201 else None)(whep(VIEWER)), 20) or whep(VIEWER)
    location = headers.get("Location", "")
    check("WHEP answers the authorized viewer", status == 201 and b"m=video" in body, f"{status} {body[:200]}")
    check("WHEP session address passes the Caddyfile's matcher", bool(CADDY_WHEP.match(urlsplit(location).path)), location)
    shape["whep response headers"] = sorted(k.lower() for k in headers.keys())
    cors("HLS", HLS, "GET")
    cors("WHEP", f"{RTC}/cam/{CAM}/whep", "POST")

    conn_id = control_api()

    fail = lambda result: (result[0] in (401, 403), f"status={result[0]}")
    for label, token in (("without a token", None), ("with a wrong token", WRONG)):
        refused(f"HLS viewer {label}", "hls", "read", lambda: fail(http(HLS, bearer=token)))
        refused(f"WHEP viewer {label}", "webrtc", "read", lambda: fail(whep(token)))
    refused("HLS viewer with a wrong ?vt=", "hls", "read", lambda: fail(http(f"{HLS}?vt={WRONG}")))
    if playlist:
        status = http(playlist.split("?")[0])[0]
        check("HLS media playlist without its session or a token is not served", status != 200, str(status))
        shape["playlist without session"] = status
    for label, auth in (("without credentials", ""), ("with wrong credentials", f"?user=x&pass={WRONG}")):
        refused(f"RTMP viewer {label}", "rtmp", "read",
                lambda: host_ffmpeg(image, ["-i", f"rtmp://127.0.0.1:1935/cam/{CAM}{auth}", "-t", "3", "-f", "null", "-"]))
    for label, auth in (("without credentials", ""), ("with wrong credentials", f"x:{WRONG}@")):
        refused(f"RTSP viewer {label}", "rtsp", "read",
                lambda: inside_ffmpeg(["-rtsp_transport", "tcp", "-i", f"rtsp://{auth}127.0.0.1:8554/cam/{CAM}", "-t", "3", "-f", "null", "-"]))
    for label, url in (("wrong key in the path", f"rtmp://127.0.0.1:1935/in/{CAM}/{WRONG}"),
                       ("wrong password", f"rtmp://127.0.0.1:1935/in/{CAM}?user=camera&pass={WRONG}"),
                       ("no key", f"rtmp://127.0.0.1:1935/in/{CAM}")):
        refused(f"RTMP camera, {label}", "rtmp", "publish",
                lambda: host_ffmpeg(image, [*source(codec), "-t", "5", "-f", "flv", url]))
    for label, url in (("wrong key", f"rtsp://127.0.0.1:8554/in/{CAM}/{WRONG}"),
                       ("wrong remux secret", f"rtsp://remux:{WRONG}@127.0.0.1:8554/cam/{CAM}")):
        refused(f"RTSP publisher, {label}", "rtsp", "publish",
                lambda: inside_ffmpeg([*source(codec), "-t", "5", "-f", "rtsp", "-rtsp_transport", "tcp", url]))
    refused("WHIP camera, wrong key", "webrtc", "publish", lambda: fail(whep(WRONG, f"in/{CAM}/{WRONG}/whip", "sendonly")))
    check("the right camera is still live after every refusal", bool(both_paths_live()))

    if conn_id:
        status = http(f"{API}/v3/rtmp/conns/kick/{conn_id}", "POST")[0]
        check("kick closes the camera's connection", status == 200 and wait(lambda: not both_paths_live(), 15), str(status))
        again = http(f"{API}/v3/rtmp/conns/kick/{conn_id}", "POST")[0]
        check("kicking a connection that is gone answers 404", again == 404, str(again))

    wanted = {"user", "password", "token", "ip", "action", "path", "protocol", "query"}
    check("every authorization call carries the secret as Basic", all(d["basic"] for d in DECISIONS) and bool(DECISIONS))
    missing = sorted({k for d in DECISIONS for k in wanted - d.keys()})
    check("authorization body keeps the fields the API reads", not missing, str(missing))
    shape["authorization body fields"] = sorted({k for d in DECISIONS for k in d} - {"status", "basic"})
    say(f"--- whole server log\n{compose('logs', '--no-color', 'mediamtx')[1]}---")


threading.Thread(target=ThreadingHTTPServer(("0.0.0.0", 8082), Auth).serve_forever, daemon=True).start()
shapes = {}
for version, image in IMAGES.items():
    say(f"::group::mediamtx {version}")
    DECISIONS.clear()
    shape = {}
    try:
        rehearse(image)
    except Exception as error:
        check("rehearsal ran to the end", False, repr(error))
        say(compose("logs", "--no-color", "mediamtx")[1])
    finally:
        run(["docker", "rm", "-f", "cam-pub"])
        compose("down", "--volumes")
        shapes[version] = redact(json.dumps(shape, indent=1, sort_keys=True)).splitlines()
        say("::endgroup::")

say("=== What changed from 1.21.4 to 1.22.0 (to read, not a failure)")
say("\n".join(difflib.unified_diff(shapes["1.21.4"], shapes["1.22.0"], "1.21.4", "1.22.0", lineterm="")) or "nothing")
say("=== Failed checks")
say("\n".join(failures) or "none")
sys.exit(1 if failures else 0)
