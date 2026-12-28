"""Writes the AltStore source from the package that people will install.

    python tools/altstore-source.py MoonFall.ipa DOWNLOAD_URL site/altstore.json [NOTES]

AltStore refuses an app whose permissions differ from the ones that its source lists, so they are
read from the package, like the versions. Older versions stay in the list.
"""
import datetime
import json
import pathlib
import plistlib
import re
import sys
import zipfile

SITE = "https://liy77.github.io/moonfall/"
# What an Apple certificate adds by itself; AltStore does not want them listed.
SIGNING = {"application-identifier", "com.apple.developer.team-identifier", "get-task-allow", "keychain-access-groups"}


def entitlements(program: bytes) -> set[str]:
    """The keys in the signature of a program: a property list that is stored as text."""
    found = set()
    for text in re.findall(rb"<\?xml.*?</plist>", program, re.S):
        try:
            value = plistlib.loads(text)
        except Exception:
            continue
        # A program may hold other lists; the one of the signature has only such names.
        if isinstance(value, dict) and value and all(k.startswith("com.apple.") or k in SIGNING for k in value):
            found |= set(value)
    return found - SIGNING


def read(package: str) -> dict:
    with zipfile.ZipFile(package) as files:
        names = files.namelist()
        main = next(n for n in names if re.fullmatch(r"Payload/[^/]+\.app/Info\.plist", n))
        info = plistlib.loads(files.read(main))
        privacy, rights = {}, set()
        for name in names:
            if not re.fullmatch(r"Payload/[^/]+\.app/(PlugIns/[^/]+\.appex/)?Info\.plist", name):
                continue
            part = plistlib.loads(files.read(name))
            privacy |= {k: v for k, v in part.items() if k.endswith("UsageDescription")}
            rights |= entitlements(files.read(name.removesuffix("Info.plist") + part["CFBundleExecutable"]))
    return {"info": info, "privacy": privacy, "entitlements": sorted(rights)}


def main() -> None:
    package, url, target = sys.argv[1:4]
    notes = sys.argv[4] if len(sys.argv) > 4 else ""
    app = read(package)
    info = app["info"]
    output = pathlib.Path(target)
    before = json.loads(output.read_text("utf-8"))["apps"][0]["versions"] if output.exists() else []
    this = {
        "version": info["CFBundleShortVersionString"],
        "buildVersion": info["CFBundleVersion"],
        "date": datetime.date.today().isoformat(),
        "localizedDescription": notes or "Luna " + info["CFBundleShortVersionString"],
        "downloadURL": url,
        "size": pathlib.Path(package).stat().st_size,
        "minOSVersion": info["MinimumOSVersion"],
    }
    same = lambda v: (v["version"], v["buildVersion"]) == (this["version"], this["buildVersion"])
    pictures = sorted((output.parent / "media").glob("iphone-*.png"))
    source = {
        "name": "MoonFall",
        "subtitle": "Luna no seu iPhone",
        "description": "Fale ou escreva para a Luna: ela conversa e faz coisas no iPhone.",
        "iconURL": SITE + "assets/iphone.png",
        "website": SITE,
        "tintColor": "#4C62FF",
        "featuredApps": [info["CFBundleIdentifier"]],
        "apps": [{
            "name": info["CFBundleDisplayName"],
            "bundleIdentifier": info["CFBundleIdentifier"],
            "developerName": "Liy77",
            "subtitle": "A Luna conversa e faz coisas no iPhone",
            "localizedDescription":
                "Fale ou escreva para a Luna. Ela liga, manda mensagens, marca compromissos e lembretes, cria timers, "
                "acha fotos pelo que aparece nelas e abre apps. Com um modelo à sua escolha, conversa sobre qualquer assunto.\n\n"
                "Talk or write to Luna. She calls, texts, adds events and reminders, sets timers, finds photos by what is in "
                "them and opens apps. With a model of your choice she talks about anything.",
            "iconURL": SITE + "assets/iphone.png",
            "tintColor": "#4C62FF",
            "category": "utilities",
            "screenshots": [SITE + "media/" + p.name for p in pictures],
            "versions": [this] + [v for v in before if not same(v)],
            "appPermissions": {"entitlements": app["entitlements"], "privacy": app["privacy"]},
        }],
        "news": [],
    }
    output.write_text(json.dumps(source, ensure_ascii=False, indent=2) + "\n", "utf-8", newline="\n")


if __name__ == "__main__":
    main()
