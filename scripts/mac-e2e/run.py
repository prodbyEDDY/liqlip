#!/usr/bin/env python3
"""End-to-end test of the Mac app, for a throwaway Mac only (docs/macos.md §6):

    python3 scripts/mac-e2e/run.py <Liqlip.dmg> <folder for screenshots>

Installs the .dmg, gives Liqlip its permissions by writing to the TCC database (possible on GitHub's
runners, where SIP is off), then works with it as a person would: real key and mouse events, other
apps, a virtual sound card instead of a microphone. Every check runs even if an earlier one failed. A
check that failed runs once more: a busy runner can lose a key press, a real error fails again.
"""
import base64, json, os, pathlib, re, shutil, sqlite3, subprocess, sys, time, traceback

DMG, SHOTS = pathlib.Path(sys.argv[1]).resolve(), pathlib.Path(sys.argv[2]).resolve()
HERE = pathlib.Path(__file__).parent
HOME = pathlib.Path.home()
APP = pathlib.Path("/Applications/Liqlip.app")
EXE = APP / "Contents/MacOS/liqlip"
ID = "com.liqlip.app"
DATA = HOME / "Library/Application Support" / ID
TMP = pathlib.Path("/tmp/liqlip-e2e")
MODEL = "tinyasr-en-ru-uk"
ENTER, ESC, V, RIGHT = 36, 53, 9, 124
results = []


def sh(*cmd, check=True, timeout=60, **kw):
    r = subprocess.run([str(c) for c in cmd], capture_output=True, text=True, timeout=timeout, **kw)
    if check and r.returncode:
        raise RuntimeError(f"{' '.join(map(str, cmd))[:200]}: {(r.stderr or r.stdout).strip()[:400]}")
    return r.stdout.rstrip("\n")


def drv(*a, **kw):
    return sh(TMP / "driver", *a, **kw)


def wait(what, f, limit=10.0, step=0.25):
    end, last = time.time() + limit, None
    while time.time() < end:
        try:
            last = f()
            if last:
                return last
        except Exception as e:  # not there yet
            last = e
        time.sleep(step)
    raise AssertionError(f"{what}: not within {limit:g} s (last: {str(last)[:300]!r})")


def shoot(name):
    """A small copy goes into the log: whoever reviews a run may see the log only."""
    png, jpg = SHOTS / f"{name}.png", SHOTS / f"{name}.jpg"
    try:
        sh("screencapture", "-x", png)
        sh("sips", "-s", "format", "jpeg", "-s", "formatOptions", "45", "-Z", "1200", png, "--out", jpg)
        data = base64.b64encode(jpg.read_bytes()).decode()
        print(f"::group::{name}.jpg (base64)", *(data[i:i + 400] for i in range(0, len(data), 400)), "::endgroup::", sep="\n", flush=True)
    except Exception as e:
        print("no screenshot:", e)


def diagnose():
    try:
        print(drv("taps"))
        p = pid()
        if p:
            sh("sample", p, "1", "-file", TMP / "sample.txt", check=False)
            print(*[l[:170] for l in (TMP / "sample.txt").read_text().splitlines() if "Thread_" in l or "liqlip::" in l or "in liqlip" in l][:120], sep="\n")
        log = DATA / "logs/liqlip.log"
        print("the log ends:", *log.read_text(errors="replace").splitlines()[-6:], sep="\n")
    except Exception as e:
        print("no diagnosis:", e)


def again():
    """Nothing of the failed attempt stays: no open menu, no dictation that still listens, no text."""
    drv("key", ESC, check=False)
    if pid():
        stop()
        start()
    if sh("pgrep", "-x", "TextEdit", check=False):
        activate("TextEdit")
        drv("key", 0, "cmd")
        drv("key", 51)


def check(f):
    name = (f.__doc__ or f.__name__).strip()
    print(f"\n== {name}", flush=True)
    t = time.time()
    try:
        try:
            note = f()
        except Exception as e:
            print(f"::warning::{name}, first attempt: {str(e).splitlines()[0] if str(e) else type(e).__name__}")
            shoot("retry-" + f.__name__)
            diagnose()
            again()
            note = f"{f() or ''} (second attempt)"
        results.append((True, name, note))
        print(f"ok ({time.time() - t:.1f} s) {note or ''}", flush=True)
    except Exception as e:
        results.append((False, name, str(e)))
        print(f"::error::{name}: {str(e).splitlines()[0] if str(e) else type(e).__name__}")
        if not isinstance(e, AssertionError):
            traceback.print_exc(file=sys.stdout)
        shoot("fail-" + f.__name__)
        diagnose()
    return f


def db(sql, *a):
    c = sqlite3.connect(f"file:{DATA / 'liqlip.db'}?mode=ro", uri=True, timeout=5)
    try:
        return c.execute(sql, a).fetchall()
    finally:
        c.close()


def pid():
    out = sh("pgrep", "-x", "liqlip", check=False).split()
    # The recognition process is the same executable.
    for p in out:
        if "--stt-worker" not in sh("ps", "-o", "command=", "-p", p, check=False):
            return p
    return None


def start():
    sh("open", APP)
    p = wait("the app starts", pid)
    wait("the database", lambda: db("SELECT 1"))
    time.sleep(4)  # the windows load
    return p


def stop():
    p = pid()
    if p:
        sh("kill", p, check=False)
        wait("the app quits", lambda: not pid())


def settings(**sections):
    path = DATA / "settings.json"
    s = json.loads(path.read_text()) if path.exists() else {"version": 2}
    for name, values in sections.items():
        s.setdefault(name, {}).update(values)
    DATA.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(s))


def front():
    return drv("front").split(" ", 1)[1]


def activate(name):
    sh("open", "-a", name)
    wait(f"{name} in front", lambda: front() == name)
    time.sleep(0.6)


def copy(text):
    sh("pbcopy", input=text, env={**os.environ, "LANG": "en_US.UTF-8"})
    wait("the copy in the history", lambda: db("SELECT 1 FROM clips WHERE text = ?", text))


def keys(text):
    sh("osascript", "-e", f'tell application "System Events" to keystroke {json.dumps(text)}')


CODES = dict(zip("abcdefghijklmnopqrstuvwxyz ", (0, 11, 8, 2, 14, 3, 5, 4, 34, 38, 40, 37, 46, 45, 31, 35, 12, 15, 1, 17, 32, 9, 13, 7, 16, 6, 49)))


def strokes(text):
    """Key by key, as a keyboard does. System Events is faster, but its Shift can miss the character."""
    for c in text:
        drv("key", *((18, "shift") if c == "!" else (CODES[c],)))


def notes():
    """What TextEdit shows."""
    return drv("value", sh("pgrep", "-x", "TextEdit").split()[0])


def shelf_open():
    p = pid()
    return any(int(l.split()[1]) >= 25 and int(l.split()[4]) > 500 and int(l.split()[5]) > 300 for l in drv("windows", p).splitlines())


def summon():
    drv("key", V, "opt")
    wait("the shelf", shelf_open, 5)
    time.sleep(0.7)


def pixel(x, y):
    """The colour on the screen; a window that is there may still have nothing drawn in it."""
    png, bmp = TMP / "pixel.png", TMP / "pixel.bmp"
    sh("screencapture", "-x", png)
    sh("sips", "-s", "format", "bmp", png, "--out", bmp)
    d = bmp.read_bytes()
    at, w, h, bits = (int.from_bytes(d[o:o + n], "little", signed=True) for o, n in ((10, 4), (18, 4), (22, 4), (28, 2)))
    row = (w * bits // 8 + 3) // 4 * 4
    i = at + row * (y if h < 0 else h - 1 - y) + x * bits // 8
    return tuple(d[i:i + 3][::-1])


def allow_capture():
    """macOS asks once more at the first screenshot, whatever the database says: "Allow" there."""
    end = time.time() + 8
    while time.time() < end:
        for l in drv("windows").splitlines():
            _, layer, x, y, w, h, owner = l.split(" ", 6)
            x, y, w, h = map(int, (x, y, w, h))
            if 240 <= w <= 290 and 300 <= h <= 360 and not owner.startswith("Liqlip"):
                print("the question of", owner)
                drv("click", x + w // 2, y + round(h * 0.805))
                time.sleep(1)
                return
        time.sleep(0.5)
    print("no question about screenshots")


def grant(db_path, service, sudo):
    req = sh("codesign", "-d", "-r-", APP).split("designated => ")[-1].strip()
    sh("csreq", "-r-", "-b", TMP / "req.bin", input=req)
    blob = (TMP / "req.bin").read_bytes().hex()
    sql = (
        "INSERT OR REPLACE INTO access (service, client, client_type, auth_value, auth_reason, auth_version, csreq, "
        "indirect_object_identifier_type, indirect_object_identifier, flags, last_modified) VALUES "
        f"('{service}', '{ID}', 0, 2, 4, 1, X'{blob}', 0, 'UNUSED', 0, {int(time.time())})"
    )
    sh(*(["sudo"] if sudo else []), "sqlite3", db_path, sql)


def restart_tccd():
    """tccd reads the database at its start. Once it came back refusing everybody, even this script, which
    the runner allows from the beginning; every later check then failed for a reason of its own."""

    def allowed():
        sh("sudo", "killall", "tccd", check=False)
        time.sleep(1)
        sh("osascript", "-e", 'tell application "System Events" to key code 105')  # F13: nobody listens to it
        return True

    wait("tccd knows the permissions", allowed, 30, 2)


# ── Preparation ─────────────────────────────────────────────────────────────

if not os.environ.get("CI"):
    sys.exit("This changes the permissions, the sound devices and the applications of the Mac. CI only.")
shutil.rmtree(TMP, ignore_errors=True)
TMP.mkdir()
SHOTS.mkdir(parents=True, exist_ok=True)
sh("swiftc", "-O", "-o", TMP / "driver", HERE / "driver.swift", timeout=300)
if DATA.exists():
    shutil.rmtree(DATA)


@check
def install():
    """Installs from the .dmg"""
    sh("hdiutil", "attach", "-nobrowse", "-mountpoint", TMP / "dmg", DMG, timeout=120)
    if APP.exists():
        shutil.rmtree(APP)
    sh("ditto", TMP / "dmg/Liqlip.app", APP)
    assert (TMP / "dmg/Applications").exists(), "no link to Applications in the .dmg"
    sh("hdiutil", "detach", TMP / "dmg")
    sh("codesign", "--verify", "--deep", "--strict", APP)


@check
def first_run():
    """A first start shows the welcome window"""
    settings(general={"language": "en"})
    p = start()
    wait("the window", lambda: [l for l in drv("windows", p).splitlines() if int(l.split()[4]) > 700 and l.split()[1] == "0"], 15)
    shoot("01-first-run")
    print(drv("tree", p))
    summon()
    drv("key", ESC)
    wait("the window heard the shortcut", lambda: "It works." in drv("tree", p), 5)
    shoot("01-first-run-works")


@check
def without_permissions():
    """Without Accessibility a paste becomes a copy and says why"""
    stop()
    settings(general={"onboardingDone": True, "autostart": False, "language": "en"})
    start()
    copy("no permission yet")
    copy("something newer")
    (TMP / "notes.txt").write_text("")
    sh("open", "-a", "TextEdit", TMP / "notes.txt")
    wait("TextEdit", lambda: front() == "TextEdit")
    time.sleep(1)
    summon()
    drv("key", RIGHT)
    time.sleep(0.2)
    drv("key", ENTER)
    wait("the copy on the pasteboard", lambda: sh("pbpaste") == "no permission yet")  # the first start is slow
    shoot("02-no-permission")
    assert notes() == "", f"TextEdit has {notes()!r}"


@check
def permissions():
    """The permissions are given"""
    stop()
    sh("killall", "universalAccessAuthWarn", check=False)
    system = "/Library/Application Support/com.apple.TCC/TCC.db"
    grant(system, "kTCCServiceAccessibility", True)
    grant(system, "kTCCServiceScreenCapture", True)
    grant(HOME / "Library/Application Support/com.apple.TCC/TCC.db", "kTCCServiceMicrophone", False)
    # macOS 15 asks again every month; the date of the last answer is kept here.
    plist = HOME / "Library/Group Containers/group.com.apple.replayd/ScreenCaptureApprovals.plist"
    for key in (ID, EXE):
        sh("defaults", "write", plist, key, "-date", "3024-01-01 00:00:00 +0000")
    restart_tccd()
    sh("killall", "replayd", check=False)
    db_file = sqlite3.connect(DATA / "liqlip.db")
    now = int(time.time() * 1000)
    db_file.execute("INSERT INTO snippets (name, body, keyword, position, created_at, updated_at) VALUES (?,?,?,?,?,?)",
                    ("Signature", "Best regards, Привет 👋\nEddy", "!sig", 1.0, now, now))
    db_file.commit()
    db_file.close()
    start()


# ── Clipboard ───────────────────────────────────────────────────────────────


@check
def paste_textedit():
    """Enter pastes into TextEdit"""
    copy("older: Привет, мир 👋")
    copy("newest line")
    activate("TextEdit")
    summon()
    shoot("03-shelf")
    # Below TextEdit there is only the black desktop, so light here is the shelf itself.
    seen = pixel(800, 640)
    assert min(seen) > 200, f"the shelf is open but not drawn: {seen}"
    drv("key", ENTER)
    wait("the text in TextEdit", lambda: notes() == "newest line", 4)
    wait("the shelf is gone", lambda: not shelf_open(), 3)
    assert front() == "TextEdit", front()
    drv("key", ENTER)
    summon()
    drv("key", RIGHT)
    time.sleep(0.2)
    drv("key", ENTER)
    wait("the second text", lambda: notes().endswith("older: Привет, мир 👋"), 4)


@check
def paste_twenty():
    """Twenty pastes in a row, none lost, none doubled"""
    drv("key", 0, "cmd")
    drv("key", 51)
    want = ""
    for i in range(20):
        copy(f"[{i}]")
        summon()
        drv("key", ENTER)
        want += f"[{i}]"
        wait(f"paste {i}", lambda: notes() == want, 4)


@check
def search():
    """Search finds and pastes, Esc gives the focus back"""
    copy("needle in the hay")
    copy("just hay")
    summon()
    keys("needle")
    time.sleep(0.8)
    shoot("04-search")
    drv("key", ENTER)
    wait("the found text", lambda: notes().endswith("needle in the hay"), 4)
    summon()
    keys("needle")
    drv("key", ESC)  # the first one clears the search
    time.sleep(0.4)
    assert shelf_open(), "Esc closed the shelf instead of clearing the search"
    drv("key", ESC)
    wait("the shelf is gone", lambda: not shelf_open(), 3)
    wait("the focus is back", lambda: front() == "TextEdit", 3)


@check
def paste_safari():
    """Enter pastes into a page in Safari"""
    page = TMP / "page.html"
    page.write_text("<meta charset=utf-8><title>empty</title><textarea autofocus style='width:90%;height:300px' "
                    "oninput='document.title=this.value'></textarea><script>onload=()=>document.querySelector('textarea').focus()</script>")
    copy("into Safari")
    sh("open", "-a", "Safari", page)
    wait("Safari", lambda: front() == "Safari", 20)
    p = sh("pgrep", "-x", "Safari").split()[0]
    x, y = wait("the field", lambda: drv("where", p, "AXTextArea", ""), 20).split()
    drv("click", x, y)
    time.sleep(0.5)
    summon()
    drv("key", ENTER)
    wait("the text in the page", lambda: "into Safari" in drv("value", p), 5)


@check
def paste_terminal():
    """Enter pastes into Terminal"""
    copy(f"echo from-liqlip > {TMP}/terminal.txt")
    activate("Terminal")
    time.sleep(2)
    summon()
    drv("key", ENTER)
    wait("the shelf is gone", lambda: not shelf_open(), 3)
    time.sleep(0.8)
    drv("key", ENTER)
    wait("the command ran", lambda: (TMP / "terminal.txt").read_text().strip() == "from-liqlip", 5)


@check
def formats():
    """Pictures, files and formatted text get into the history"""
    # Not AppleScript's "set the clipboard": it can leave the pasteboard empty when osascript exits.
    board = "ObjC.import('AppKit'); const p=$.NSPasteboard.generalPasteboard; p.clearContents; "

    def put(js):
        """osascript can exit before the pasteboard has the data and leave it empty: then once more."""

        def there():
            sh("osascript", "-l", "JavaScript", "-e", board + js)
            return "pasteboard: " in (out := drv("taps")) and not re.search(r"^pasteboard: \d+ \[\]$", out, re.M)

        wait("the data on the pasteboard", there, 15, 0.5)

    put(f"p.setStringForType('file://{TMP}/page.html', 'public.file-url')")
    wait("a file", lambda: db("SELECT 1 FROM clips WHERE kind = 'file'"))
    shot = next(SHOTS.glob("01*.png"))
    put(f"p.setDataForType($.NSData.dataWithContentsOfFile('{shot}'), 'public.png')")
    wait("a picture", lambda: db("SELECT 1 FROM clips WHERE kind = 'image'"))
    put(r"p.setStringForType('bold text', 'public.utf8-plain-text'); p.setStringForType('{\\rtf1 {\\b bold} text}', 'public.rtf')")
    wait("formatted text", lambda: db("SELECT 1 FROM clip_formats WHERE format = 'rtf'"))
    before = db("SELECT max(id) FROM clips")
    put("p.setStringForType('secret-password', 'public.utf8-plain-text'); p.setStringForType('', 'org.nspasteboard.ConcealedType')")
    time.sleep(1.5)
    assert db("SELECT max(id) FROM clips") == before, "a password got into the history"


@check
def snippet():
    """A snippet by its keyword"""
    activate("TextEdit")
    drv("key", 0, "cmd")
    drv("key", 51)
    strokes("hello !sig")
    wait("the snippet", lambda: notes().lower() == "hello best regards, привет 👋\neddy", 5)


# ── Screenshots ─────────────────────────────────────────────────────────────

SHOT_DIR = HOME / "Pictures/Liqlip"


def shots():
    return set(SHOT_DIR.glob("*.png")) if SHOT_DIR.exists() else set()


@check
def shot_screen():
    """⌥⇧3 takes the whole screen"""
    drv("key", 0, "cmd")
    drv("key", 51)
    keys("Liqlip recognizes this line")
    old = shots()
    drv("key", 20, "opt", "shift")
    new = wait("the file", lambda: shots() - old, 8).pop()
    time.sleep(1.5)
    shoot("05-after-shot")
    allow_capture()
    size = sh("sips", "-g", "pixelWidth", "-g", "pixelHeight", new)
    shutil.copy(new, SHOTS / "taken-screen.png")
    assert "png" in sh("osascript", "-e", "clipboard info").lower(), "the shot is not on the pasteboard"
    return re.sub(r"\s+", " ", size.split("\n", 1)[1])


@check
def shot_region():
    """⌥⇧4, a drag and Enter take an area"""
    old = shots()
    drv("key", 21, "opt", "shift")
    wait("the overlay", lambda: any(l.split()[1] == "1000" for l in drv("windows", pid()).splitlines()), 5)
    time.sleep(0.6)
    drv("drag", 300, 200, 800, 560)
    time.sleep(1)
    shoot("06-region")
    drv("key", ENTER)
    new = wait("the file", lambda: shots() - old, 8).pop()
    size = sh("sips", "-g", "pixelWidth", "-g", "pixelHeight", new)
    w, h = map(int, re.findall(r"pixel\w+: (\d+)", size))
    assert abs(w / h - 500 / 360) < 0.03, f"{w}×{h}"
    wait("the focus is back", lambda: front() == "TextEdit", 3)
    return f"{w}×{h}"


@check
def ocr():
    """Text on a screenshot is recognized"""
    wait("the text", lambda: db("SELECT 1 FROM clips WHERE replace(ocr_text, ' ', '') LIKE '%recognizesthisline%'"), 40, 1)


# ── Speech ──────────────────────────────────────────────────────────────────

PHRASE = "The quick brown fox jumps over the lazy dog"


def said(text):
    words = set(re.findall(r"\w+", text.lower()))
    return len(words & {"quick", "brown", "fox", "jumps", "over", "lazy", "dog"}) >= 5


@check
def tray():
    """A click on the menu bar icon opens the app"""
    p = pid()
    print("icon at", drv("trayclick", p))
    wait("the window", lambda: [l for l in drv("windows", p).splitlines() if l.split()[1] == "0" and int(l.split()[4]) > 700], 10)
    time.sleep(2)
    shoot("07-settings")
    drv("trayrclick", p)
    time.sleep(1)
    shoot("08-menu")
    drv("key", ESC)


@check
def model():
    """The model came by itself, nobody asked for it"""
    p = pid()
    ready = DATA / "models" / MODEL
    wait("the model", ready.is_dir, 180, 1)
    chosen = json.loads((DATA / "settings.json").read_text())["dictation"]
    assert chosen["enabled"] and chosen["model"] == MODEL, chosen
    drv("press", p, "*", "Dictation")
    time.sleep(1.5)
    shoot("09-dictation")
    print(drv("tree", p))
    return f"{sum(f.stat().st_size for f in ready.iterdir()) / 1e6:.0f} MB"


@check
def dictation():
    """Right Option, speech, and the text is in TextEdit"""
    stop()
    print(drv("audio", "BlackHole"))
    sh("say", "-o", TMP / "speech.aiff", PHRASE, timeout=120)
    settings(dictation={"enabled": True, "model": MODEL, "language": "en"})
    start()
    activate("TextEdit")
    for round, how in enumerate(("hold", "toggle")):
        drv("key", 0, "cmd")
        drv("key", 51)
        drv("down", "ropt")
        if how == "toggle":
            drv("up", "ropt")
            if not (TMP / "lost").exists():  # TEMPORARY: fails once with the dictation still listening
                (TMP / "lost").touch()
                raise AssertionError("made to fail once")
        time.sleep(1)
        player = subprocess.Popen(["afplay", TMP / "speech.aiff"])
        time.sleep(1.5)
        print(drv("taps"), *drv("windows", pid()).splitlines(), sep="\n")
        shoot(f"11-{how}")
        player.wait(30)
        time.sleep(0.5)
        if how == "toggle":
            drv("down", "ropt")
        drv("up", "ropt")
        got = wait(f"the text ({how})", lambda: said(notes()) and notes(), 60 if round == 0 else 15)
        print(how, "→", got)
    sound = db("SELECT count(*) FROM clips WHERE text LIKE '%fox%'")
    return f"{got!r}, in the history: {sound[0][0]}"


@check
def transcribe():
    """A file becomes text"""
    p = pid()
    sh("afconvert", "-f", "m4af", "-d", "aac", TMP / "speech.aiff", TMP / "speech.m4a")
    drv("trayclick", p)
    time.sleep(2.5)
    drv("press", p, "*", "Transcribe files")
    time.sleep(1.5)
    drv("press", p, "AXButton", "Choose files")
    time.sleep(2)
    drv("key", 5, "cmd", "shift")
    time.sleep(1)
    keys(str(TMP / "speech.m4a"))
    time.sleep(1)
    drv("key", ENTER)
    time.sleep(1)
    drv("key", ENTER)
    wait("the text", lambda: said(drv("tree", p)), 60, 1)
    shoot("12-transcribed")


@check
def healthy():
    """No crash, no panic, little memory"""
    p = pid()
    assert p, "the app is gone"
    log = (DATA / "logs/liqlip.log").read_text(errors="replace")
    crashes = [c.name for c in (HOME / "Library/Logs/DiagnosticReports").glob("liqlip*")]
    assert not crashes, crashes
    assert "panic" not in log.lower(), "a panic in the log"
    return " ".join(sh("footprint", p, check=False).splitlines()[:3])[:200]


print("\n== the log of the app")
print((DATA / "logs/liqlip.log").read_text(errors="replace") if (DATA / "logs/liqlip.log").exists() else "none")
stop()
lines = [f"{'✅' if ok else '❌'} {name}{f' — {note}' if note else ''}" for ok, name, note in results]
print("\n== result", *lines, sep="\n")
if os.environ.get("GITHUB_STEP_SUMMARY"):
    with open(os.environ["GITHUB_STEP_SUMMARY"], "a") as f:
        f.write("### Liqlip on a real Mac\n\n" + "\n\n".join(l.replace("\n", " ") for l in lines) + "\n")
sys.exit(any(not ok for ok, _, _ in results))
