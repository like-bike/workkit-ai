"""Build a local release ZIP from a tested host binary. Does not publish."""
import hashlib
import json
from pathlib import Path
import posixpath
import re
import subprocess
import zipfile


def run(*args):
    return subprocess.check_output(args, text=True, encoding="utf-8").strip()


def notices(packages):
    for pkg in sorted(packages, key=lambda p: (p["name"], p["version"])):
        if not pkg["source"]:
            continue
        root = Path(pkg["manifest_path"]).parent
        docs = sorted(p for p in root.iterdir() if p.is_file() and
                      re.match(r"^(licen[cs]e|copying|notice|unlicense|copyright)", p.name, re.I))
        if not docs:
            raise RuntimeError(f"Review license for {pkg['name']}")
        yield f"## {pkg['name']} {pkg['version']} ({pkg['license']})"
        for doc in docs:
            yield f"--- {doc.name} ---\n{doc.read_text(encoding='utf-8').strip()}"


def check_archive(archive):
    with zipfile.ZipFile(archive) as z:
        bad = z.testzip()
        if bad:
            raise ValueError(f"Corrupt ZIP entry: {bad}")
        names = set(z.namelist())
        for name in sorted(names):
            if not name.endswith(".md"):
                continue
            for link in re.findall(r"\]\(([^)]+)\)", z.read(name).decode("utf-8")):
                if "://" in link or link.startswith("#"):
                    continue
                path = posixpath.join(posixpath.dirname(name), link.split("#")[0])
                if posixpath.normpath(path) not in names:
                    raise ValueError(f"Broken link in {name}: {link}")


def main():
    host = next(line.split()[1] for line in run("rustc", "-vV").splitlines()
                if line.startswith("host: "))
    meta = json.loads(run("cargo", "metadata", "--locked", "--offline", "--format-version", "1"))
    version = next(p["version"] for p in meta["packages"] if p["id"] == meta["resolve"]["root"])
    binary = Path(meta["target_directory"]) / "release" / ("workkit.exe" if "windows" in host else "workkit")
    if run(str(binary), "--version") != f"workkit {version}":
        raise ValueError("Rebuild the release binary")
    licenses = "\n\n".join(notices(meta["packages"])) + "\n"
    out = Path("dist")
    out.mkdir(exist_ok=True)
    archive = out / f"workkit-ai-{version}-{host}.zip"
    with zipfile.ZipFile(archive, "w", zipfile.ZIP_DEFLATED) as z:
        z.write(binary, binary.name)
        for name in ("LICENSE", "README.md", "README.zh-CN.md", "docs/agents.md",
                     "CONTRIBUTING.md", "SECURITY.md",
                     "docs/commands.md", "scripts/demo.py", "examples/notes.txt",
                     "examples/timings.txt", "examples/trials.json"):
            z.write(name)
        z.writestr("THIRD-PARTY-NOTICES.txt", licenses)
    check_archive(archive)
    digest = hashlib.sha256(archive.read_bytes()).hexdigest()
    line = f"{digest}  {archive.name}"
    archive.with_suffix(".zip.sha256").write_text(line + "\n", encoding="ascii")
    print(line)


if __name__ == "__main__":
    main()
