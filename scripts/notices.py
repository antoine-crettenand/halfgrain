"""Generate macOS notices offline from the locked dependency tree."""
from collections import defaultdict
import json
from pathlib import Path
import subprocess
import sys


NOTICES = Path(__file__).resolve().parents[1] / "notices"
FONT_FILES = ("Hack-Regular.txt", "UFL.txt", "OFL.txt", "egui-icons.txt",
              "emoji-icon-font-mit-license.txt")


def cargo(command, *args):
    return subprocess.check_output(
        ["cargo", command, "--offline", "--locked", *args], text=True
    )


def read(path):
    text = path.read_text(encoding="utf-8-sig").strip()
    if not text:
        raise ValueError(f"Empty notice: {path}")
    return text


def reviewed_notice(package, root, reviewed):
    name = f"{package['name']} v{package['version']}"
    repo = (package["repository"] or "").split("/tree/")[0].replace("http://", "https://")
    group = reviewed.get(repo, {})
    record = group.get("packages", {}).get(name)
    if not record or record[0] != package["license"]:
        raise ValueError(f"Unreviewed license for {name} in {repo}")
    revision = json.loads(read(root / ".cargo_vcs_info.json"))["git"]["sha1"]
    if record[1] != revision:
        raise ValueError(f"Unreviewed revision for {name}")
    terms = group["terms"]
    if terms not in ("MIT", "Apache-2.0") or terms not in record[0].strip("()").split():
        raise ValueError(f"Unexpected license selection for {name}")
    label = f"{name} / {terms} / {repo}/tree/{revision}\n{group['credit']}"
    return read(NOTICES / f"{terms}.txt"), label


def collect(package, reviewed, texts):
    root = Path(package["manifest_path"]).parent
    name = f"{package['name']} v{package['version']}"
    if not package["license"]:
        raise ValueError(f"Missing license declaration for {name}")
    files = []
    for path in sorted(root.iterdir()):
        if path.name.lower().startswith(("license", "licence", "copying")):
            files.extend(sorted(path.rglob("*")) if path.is_dir() else [path])
    files = [p for p in files if p.is_file()]
    if package["name"] == "self_cell" and package["license"] == "Apache-2.0 OR GPL-2.0-only":
        files = [root / "LICENSE-APACHE"]
    if not files:
        text, label = reviewed_notice(package, root, reviewed)
        texts[text].append(label)
    files.extend(p for p in sorted(root.iterdir()) if p.is_file()
                 and p.name.lower().startswith(("notice", "copyright")))
    if (root / "src").is_dir():
        files.extend(sorted((root / "src").rglob("LICENSE")))
    if package["name"] == "epaint_default_fonts":
        files.extend(root / "fonts" / file for file in FONT_FILES)
    for path in files:
        texts[read(path)].append(f"{name} / {path.relative_to(root)}")


def generate(target):
    metadata = json.loads(cargo("metadata", "--format-version", "1", "--filter-platform", target))
    tree = cargo("tree", "--target", target, "--edges", "normal,no-proc-macro",
                 "--prefix", "none", "--format", "{p}")
    dependencies = {tuple(line.split()[:2]) for line in tree.splitlines()}
    reviewed = json.loads(read(NOTICES / "reviewed.json"))
    texts = defaultdict(list)
    texts[read(NOTICES / "Rust-MIT.txt")].append("Rust standard library / MIT")
    inventory = []
    for package in sorted(metadata["packages"], key=lambda p: (p["name"], p["version"])):
        key = (package["name"], "v" + package["version"])
        if key not in dependencies:
            continue
        dependencies.remove(key)
        if package["id"] == metadata["resolve"]["root"]:
            continue
        collect(package, reviewed, texts)
        inventory.append(f"{' '.join(key)} — {package['license']} {package['repository'] or ''}")
    if dependencies:
        raise ValueError(f"Missing dependency metadata: {dependencies}")
    print("Halfgrain — third-party notices")
    print("Unscii bitmap subsets by viznut (public domain) — https://viznut.fi/unscii/")
    print("Ubuntu Light — Copyright 2011 Canonical Ltd. Ubuntu Font Licence 1.0")
    print("Hack Regular — Source Foundry Authors and Bitstream, Inc.")
    print("egui icons — emoji-icon-font subset, Copyright (c) 2014 John Slegers")
    print("The font package also supplies Noto Emoji — Copyright 2013 Google Inc. All Rights Reserved.")
    print("self_cell is used under Apache-2.0.")
    print(f"\nCargo license declarations for {target} ({len(inventory)} packages)")
    print("\n".join(inventory))
    for text, sources in texts.items():
        print("\n" + "-" * 72)
        print("\n".join(sources))
        print("\n" + text)


if __name__ == "__main__":
    generate(sys.argv[1])
