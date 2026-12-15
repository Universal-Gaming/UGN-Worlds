#!/usr/bin/env python3
"""Collect license text for the selected Android Cargo closure and resolved Maven artifacts.

Private input/cache paths never enter the generated Android assets. No binaries,
credentials, worlds or game resources are copied.
"""
from __future__ import annotations

import argparse
import hashlib
import io
import json
import os
from pathlib import Path
import re
import subprocess
import urllib.parse
import urllib.request
import urllib.error
import xml.etree.ElementTree as ET
from zipfile import ZipFile

ROOT = Path(__file__).resolve().parents[2]
TEXT_LIMIT = 2 * 1024 * 1024
LICENSE_NAME = re.compile(r"^(?:LICENSE|LICENCE|NOTICE|COPYING|COPYRIGHT)(?:[._-].*)?$|^(?:AL2\.0|LGPL2\.1)$", re.I)
TOKEN = re.compile(r"-----BEGIN (?:[A-Z ]+ )?PRIVATE KEY-----|gh[pousr]_[A-Za-z0-9]{30,}|github_pat_[A-Za-z0-9_]{30,}")
SPDX_TEXT = "https://raw.githubusercontent.com/spdx/license-list-data/v3.27.0/text/{}.txt"
FETCHED: dict[str, bytes] = {}
SOURCE_LICENSES: dict[tuple[str, str, str], list[tuple[str, bytes]]] = {}


def require(ok: bool, message: str) -> None:
    if not ok:
        raise ValueError(message)


def command(arguments: list[str]) -> str:
    result = subprocess.run(arguments, cwd=ROOT, capture_output=True, text=True, encoding="utf8",
                            timeout=120, creationflags=subprocess.CREATE_NO_WINDOW if os.name == "nt" else 0)
    require(result.returncode == 0, f"Dependency inspection failed: {arguments[0]}")
    return result.stdout


def public_url(value: str | None) -> str | None:
    if not value:
        return None
    parts = urllib.parse.urlsplit(value.removeprefix("git+"))
    if parts.scheme not in {"http", "https", "git", "ssh"} or not parts.hostname:
        return None
    if parts.hostname in {"localhost", "127.0.0.1", "169.254.169.254"}:
        return None
    return urllib.parse.urlunsplit(("https", parts.hostname, parts.path.removesuffix(".git"), "", ""))


def fetch(url: str, limit: int = TEXT_LIMIT) -> bytes:
    # Callers construct these from pinned dependency coordinates or fixed SPDX URLs;
    # no arbitrary license URL from a POM is requested.
    if url in FETCHED:
        return FETCHED[url]
    request = urllib.request.Request(url, headers={"User-Agent": "UGN-Android-License-Audit/1"})
    with urllib.request.urlopen(request, timeout=30) as response:
        require(response.status == 200, "License source unavailable")
        data = response.read(limit + 1)
    require(0 < len(data) <= limit, "License text exceeded bounds")
    FETCHED[url] = data
    return data


def pinned_cargo_licenses(package: dict, base: Path) -> list[tuple[str, bytes]]:
    vcs = base / ".cargo_vcs_info.json"
    if not vcs.is_file() or vcs.stat().st_size > 16384:
        return []
    info = json.loads(vcs.read_text())
    revision = info.get("git", {}).get("sha1", "")
    if not re.fullmatch(r"[a-f0-9]{40}", revision):
        return []
    repository = public_url(package.get("repository"))
    if not repository and package["name"].startswith(("cranelift-", "pulley-", "wasmtime-")):
        repository = "https://github.com/bytecodealliance/wasmtime"
    if not repository and package["name"].startswith("zune-"):
        repository = "https://github.com/etemesi254/zune-image"
    if not repository or not repository.startswith("https://github.com/"):
        return []
    repo_parts = repository.removeprefix("https://github.com/").strip("/").split("/")
    if len(repo_parts) < 2:
        return []
    repo = "/".join(repo_parts[:2])
    path = info.get("path_in_vcs", "").strip("/")
    require(".." not in path.split("/") and "\\" not in path, "Invalid public source path")
    key = (repo, revision, path)
    if key not in SOURCE_LICENSES:
        tree = json.loads(fetch(f"https://api.github.com/repos/{repo}/git/trees/{revision}?recursive=1", 16 * 1024 * 1024))
        require(not tree.get("truncated"), "Pinned source tree was truncated")
        ancestors = {""}
        parts = path.split("/") if path else []
        ancestors.update("/".join(parts[:i]) for i in range(1, len(parts) + 1))
        licenses = []
        for entry in tree["tree"]:
            name = entry["path"]
            parent, _, leaf = name.rpartition("/")
            if entry["type"] == "blob" and parent in ancestors and LICENSE_NAME.fullmatch(leaf):
                url = f"https://raw.githubusercontent.com/{repo}/{revision}/{urllib.parse.quote(name)}"
                licenses.append((url, fetch(url)))
        SOURCE_LICENSES[key] = licenses
    return SOURCE_LICENSES[key]


class Notices:
    def __init__(self, destination: Path):
        self.destination = destination
        destination.mkdir(parents=True, exist_ok=True)
        self.texts: dict[str, str] = {}

    def add(self, content: bytes) -> str:
        require(0 < len(content) <= TEXT_LIMIT, "License text exceeded bounds")
        text = content.decode("utf-8-sig").replace("\r\n", "\n")
        require("\0" not in text and not TOKEN.search(text), "Nonpublic/binary material refused from notices")
        require("<html" not in text[:1000].lower(), "HTML is not a license text")
        digest = hashlib.sha256(text.encode("utf8")).hexdigest()
        filename = "LICENSE-" + digest + ".txt"
        self.texts[filename] = text
        return filename

    def publish(self) -> None:
        for filename, text in self.texts.items():
            (self.destination / filename).write_text(text, encoding="utf8", newline="\n")


def local_license_files(base: Path, explicit: str | None = None) -> list[Path]:
    candidates = [file for file in base.iterdir() if file.is_file() and LICENSE_NAME.fullmatch(file.name)]
    if explicit:
        candidate = Path(explicit)
        candidate = candidate if candidate.is_absolute() else base / candidate
        if candidate.is_file() and candidate.resolve().is_relative_to(base.resolve()):
            candidates.append(candidate)
    return sorted(set(file for file in candidates if not file.is_symlink()), key=lambda item: item.name)


def cargo_notices(notices: Notices) -> tuple[list[dict], list[dict]]:
    metadata = json.loads(command(["cargo", "metadata", "--format-version", "1", "--filter-platform",
                                   "aarch64-linux-android", "--locked", "--offline"]))
    tree = command(["cargo", "tree", "-p", "ugn-worlds-android", "--target", "aarch64-linux-android",
                    "--edges", "normal", "--prefix", "none", "--format", "{p}", "--locked", "--offline"])
    selected = set()
    for line in tree.splitlines():
        matched = re.match(r"([^\s]+) v([^\s]+)", line)
        if matched:
            selected.add(matched.groups())
    require(selected and ("ugn-worlds-android", "0.1.0") in selected, "Selected Android dependency closure missing")
    packages = [package for package in metadata["packages"] if (package["name"], package["version"]) in selected]
    require(len({(p["name"], p["version"]) for p in packages}) == len(selected), "Cargo closure and metadata differ")
    result, missing = [], []
    for package in sorted(packages, key=lambda value: (value["name"], value["version"])):
        base = Path(package["manifest_path"]).parent
        first_party = base.resolve().is_relative_to(ROOT / "crates") or base.resolve() == ROOT / "android/native"
        item = {"name": package["name"], "version": package["version"], "license": package.get("license"),
                "repository": public_url(package.get("repository")), "first_party": first_party,
                "notice_files": []}
        if first_party:
            item["notice_reference"] = "../LICENSES.txt"
        else:
            for file in local_license_files(base, package.get("license_file")):
                require(file.stat().st_size <= TEXT_LIMIT, "Cargo license exceeded bounds")
                item["notice_files"].append(notices.add(file.read_bytes()))
            item["notice_files"] = sorted(set(item["notice_files"]))
            if not item["notice_files"]:
                try:
                    sources = pinned_cargo_licenses(package, base)
                    item["license_sources"] = [url for url, _ in sources]
                    item["notice_files"] = sorted(set(notices.add(data) for _, data in sources))
                except Exception:
                    # Keep the exact dependency unresolved rather than inventing a license.
                    pass
            item["source"] = ("https://crates.io/crates/" + package["name"] + "/" + package["version"]
                              if package.get("source", "") and package["source"].startswith("registry+")
                              else public_url(package.get("repository")))
            if not item["notice_files"]:
                missing.append({"ecosystem": "cargo", "coordinate": package["name"] + "@" + package["version"],
                                "license": item["license"], "reason": "No package license/NOTICE text found"})
        if package["name"] == "android-activity" and base.resolve() == ROOT / "third_party/android-activity":
            item["source_archive_sha256"] = "0f2a1bb052857d5dd49572219344a7332b31b76405648eabac5bc68978251bcd"
            item["source_revision"] = "b4ddf059b77be12cdb955d394e65a92e7568d936"
            item["source_archive_url"] = "https://static.crates.io/crates/android-activity/android-activity-0.6.1.crate"
            item["ugn_patch"] = "Native activity game-thread stack reservation; see third_party/android-activity/UGN-PATCH.md in corresponding source."
        result.append(item)
    return result, missing


def archive_licenses(data: bytes, notices: Notices, depth: int = 0) -> list[str]:
    found = []
    with ZipFile(io.BytesIO(data)) as archive:
        require(len(archive.infolist()) <= 100000, "Dependency archive has too many entries")
        for entry in archive.infolist():
            if entry.is_dir():
                continue
            basename = entry.filename.rsplit("/", 1)[-1]
            if LICENSE_NAME.fullmatch(basename):
                require(entry.file_size <= TEXT_LIMIT, "Embedded license exceeded bounds")
                found.append(notices.add(archive.read(entry)))
            elif depth == 0 and (entry.filename == "classes.jar" or entry.filename.startswith("libs/")) and basename.endswith(".jar"):
                require(entry.file_size <= 128 * 1024 * 1024, "Nested dependency archive exceeded bounds")
                found += archive_licenses(archive.read(entry), notices, depth + 1)
    return sorted(set(found))


def pom_data(artifact: dict, depth: int = 0) -> tuple[list[dict], str | None]:
    group, name, version = (artifact[key] for key in ("group", "artifact", "version"))
    require(all(re.fullmatch(r"[A-Za-z0-9_.+\-]+", value) for value in (group, name, version)), "Invalid Maven coordinate")
    local = artifact.get("pom")
    if local and Path(local).is_file():
        file = Path(local)
        require(file.suffix == ".pom" and not file.is_symlink() and file.stat().st_size <= TEXT_LIMIT, "Invalid cached POM")
        data = file.read_bytes()
    else:
        path = group.replace(".", "/") + "/" + name + "/" + version + "/" + name + "-" + version + ".pom"
        source = "https://dl.google.com/dl/android/maven2/" if group.startswith(("androidx.", "com.android.")) else "https://repo.maven.apache.org/maven2/"
        data = fetch(source + path)
    pom = ET.fromstring(data)
    namespace = {"m": "http://maven.apache.org/POM/4.0.0"}
    licenses = []
    for license in pom.findall("m:licenses/m:license", namespace):
        licenses.append({"name": license.findtext("m:name", namespaces=namespace),
                         "url": public_url(license.findtext("m:url", namespaces=namespace))})
    repository = public_url(pom.findtext("m:scm/m:url", namespaces=namespace))
    if not licenses and depth < 4:
        parent = pom.find("m:parent", namespace)
        if parent is not None:
            inherited = {key: parent.findtext("m:" + tag, namespaces=namespace)
                         for key, tag in (("group", "groupId"), ("artifact", "artifactId"), ("version", "version"))}
            if all(inherited.values()):
                licenses, inherited_repository = pom_data(inherited, depth + 1)
                repository = repository or inherited_repository
    return licenses, repository


def fallback_license(artifact: dict, licenses: list[dict], notices: Notices) -> list[str]:
    names = " ".join((item.get("name") or "") + " " + (item.get("url") or "") for item in licenses).lower()
    group, version = artifact["group"], artifact["version"]
    if group == "com.microsoft.identity.client":
        url = f"https://raw.githubusercontent.com/AzureAD/microsoft-authentication-library-for-android/v{version}/LICENSE"
    elif group == "com.microsoft.identity":
        url = f"https://raw.githubusercontent.com/AzureAD/microsoft-authentication-library-common-for-android/v{version}/LICENSE"
    elif "apache" in names and ("2.0" in names or "2" in names):
        url = SPDX_TEXT.format("Apache-2.0")
    elif "cc0" in names or "public domain" in names:
        url = SPDX_TEXT.format("CC0-1.0")
    elif "android software development kit license" in names:
        url = "https://dl.google.com/android/repository/repository2-3.xml"
        repository = ET.fromstring(fetch(url, 16 * 1024 * 1024))
        text = next((element.text for element in repository
                     if element.tag.rsplit("}", 1)[-1] == "license"
                     and element.attrib.get("id") == "android-sdk-license"), None)
        require(bool(text), "Official Android SDK license text missing")
        return [notices.add(text.encode("utf8"))]
    else:
        return []
    return [notices.add(fetch(url))]


def maven_notices(input_path: Path, notices: Notices) -> tuple[list[dict], list[dict]]:
    artifacts = json.loads(input_path.read_text(encoding="utf8"))
    require(isinstance(artifacts, list) and 0 < len(artifacts) < 1000, "Invalid Maven runtime input")
    result, missing = [], []
    for artifact in artifacts:
        coordinate = ":".join(artifact[key] for key in ("group", "artifact", "version"))
        item = {"coordinate": coordinate, "type": artifact["type"], "notice_files": []}
        try:
            file = Path(artifact["file"])
            require(file.is_file() and not file.is_symlink() and file.suffix in {".jar", ".aar"}
                    and 0 < file.stat().st_size <= 512 * 1024 * 1024, "Invalid resolved Maven artifact")
            data = file.read_bytes()
            item["artifact_sha256"] = hashlib.sha256(data).hexdigest()
            item["notice_files"] = archive_licenses(data, notices)
            item["licenses"], item["repository"] = pom_data(artifact)
            if not item["notice_files"]:
                item["notice_files"] = fallback_license(artifact, item["licenses"], notices)
                if item["notice_files"]:
                    item["text_origin"] = "Pinned publisher license or declared SPDX license text"
            else:
                item["text_origin"] = "Resolved artifact embedded license/NOTICE"
            if not item["notice_files"]:
                missing.append({"ecosystem": "maven", "coordinate": coordinate,
                                "licenses": item["licenses"], "reason": "Original or recognized full license text missing"})
        except Exception as error:
            # Do not publish local cache paths or exception strings.
            missing.append({"ecosystem": "maven", "coordinate": coordinate,
                            "reason": "License inspection failed: " + type(error).__name__})
        result.append(item)
    return sorted(result, key=lambda value: value["coordinate"]), missing


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--maven-input", type=Path, required=True)
    parser.add_argument("--out", type=Path, default=ROOT / "android/app/src/main/assets/third-party-notices")
    parser.add_argument("--report", type=Path, default=ROOT / ".local/ugn-auth/android-license-report.json")
    args = parser.parse_args()
    output = args.out.resolve()
    require(output.is_relative_to(ROOT / "android/app/src/main/assets"), "Notices output must remain in Android assets")
    notices = Notices(output)
    cargo, missing_cargo = cargo_notices(notices)
    maven, missing_maven = maven_notices(args.maven_input, notices)
    missing = missing_cargo + missing_maven
    report = {"passed": not missing, "cargo_packages": len(cargo), "maven_artifacts": len(maven),
              "unique_license_texts": len(notices.texts), "missing": missing,
              "public_paths_removed": True, "binaries_or_credentials_copied": False}
    args.report.parent.mkdir(parents=True, exist_ok=True)
    args.report.write_text(json.dumps(report, indent=2) + "\n", encoding="utf8")
    if missing:
        # Network/cache failures must not replace complete release notices with
        # a partial manifest. The private report still records every blocker.
        print(json.dumps(report))
        return 1
    manifest = {"schema": 1, "version": (ROOT / "packaging/ugn-worlds-version.txt").read_text().strip(),
                "cargo_lock_sha256": hashlib.sha256((ROOT / "Cargo.lock").read_bytes()).hexdigest(),
                "cargo_target": "aarch64-linux-android", "cargo_selection": "ugn-worlds-android normal dependency closure (includes audio)",
                "cargo": cargo, "maven": maven, "missing": missing}
    notices.publish()
    (output / "manifest.json").write_text(json.dumps(manifest, indent=2) + "\n", encoding="utf8")
    lines = ["UGN Worlds Android dependency notices", "", "Existing UGN/Horizon notices: ../LICENSES.txt", "Microsoft SDK notice: ../MSAL-NOTICE.txt", ""]
    for ecosystem, items in (("Cargo", cargo), ("Maven", maven)):
        lines += [ecosystem + " dependencies", ""]
        for item in items:
            label = item.get("coordinate") or item["name"] + "@" + item["version"]
            license = item.get("license") or "; ".join(value.get("name") or "Unspecified" for value in item.get("licenses", []))
            lines += [label + " — " + (license or "See package license"),
                      item.get("repository") or item.get("source") or "", *item["notice_files"]]
            if item.get("notice_reference"):
                lines += [item["notice_reference"]]
            lines += [""]
    (output / "LICENSE-index.txt").write_text("\n".join(lines) + "\n", encoding="utf8")
    print(json.dumps(report))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
