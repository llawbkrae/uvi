#!/usr/bin/env python3
"""Sinh THIRD_PARTY_NOTICES.md cho các dependency runtime Windows của uvi.

Chạy tại thư mục gốc repo (script tự xác định gốc repo):
    python scripts/generate-third-party-notices.py
    python scripts/generate-third-party-notices.py --check

Phạm vi: dependency thường (normal) của crate uvi-app và toàn bộ dependency thường của chúng,
theo target Windows x64 (x86_64-pc-windows-msvc). Loại crate workspace, dependency build/dev
và target khác. Văn bản giấy phép đọc từ thư mục nguồn của package registry (cargo fetch/build
phải đã chạy); riêng AccessKit dùng bản giấy phép chính thức lưu trong third_party/accesskit/.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import re
import subprocess
import sys
from dataclasses import dataclass, field
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
OUTPUT = ROOT / "THIRD_PARTY_NOTICES.md"
TARGET = "x86_64-pc-windows-msvc"
APP_PACKAGE = "uvi-app"

CPUI_DIR = ROOT / "third_party" / "cpui"
CPUI_LICENSE = CPUI_DIR / "LICENSE"
CPUI_NOTICE = CPUI_DIR / "NOTICE"

# Tên tệp giấy phép/thông báo được lấy từ thư mục gốc của package registry.
LICENSE_PREFIXES = ("LICENSE", "LICENCE", "COPYING", "NOTICE", "UNLICENSE", "COPYRIGHT")

# AccessKit không đóng gói tệp giấy phép trong tarball crates.io của các phiên bản này.
# Văn bản dưới đây lấy nguyên văn từ repo chính thức tại commit trùng với các tag đã phát hành.
ACCESSKIT_REPO = "https://github.com/AccessKit/accesskit"
ACCESSKIT_COMMIT = "42e53b0d829e7a0b34dc8803bb06012db2e80cc6"
ACCESSKIT_TAGS = (
    "accesskit-v0.25.0",
    "accesskit_consumer-v0.39.0",
    "accesskit_windows-v0.35.0",
    "accesskit_winit-v0.34.0",
)
# crate -> ((nhãn tệp, đường dẫn tương đối trong repo, token SPDX bắt buộc có trong metadata license), ...)
ACCESSKIT_OVERRIDES = {
    "accesskit": (
        ("LICENSE-APACHE", "third_party/accesskit/LICENSE-APACHE", "Apache-2.0"),
        ("LICENSE-MIT", "third_party/accesskit/LICENSE-MIT", "MIT"),
    ),
    "accesskit_consumer": (
        ("LICENSE-APACHE", "third_party/accesskit/LICENSE-APACHE", "Apache-2.0"),
        ("LICENSE-MIT", "third_party/accesskit/LICENSE-MIT", "MIT"),
    ),
    "accesskit_windows": (
        ("LICENSE-APACHE", "third_party/accesskit/LICENSE-APACHE", "Apache-2.0"),
        ("LICENSE-MIT", "third_party/accesskit/LICENSE-MIT", "MIT"),
    ),
    "accesskit_winit": (
        ("LICENSE-APACHE", "third_party/accesskit/LICENSE-APACHE", "Apache-2.0"),
    ),
}

SPDX_OPERATORS = {"AND", "OR", "WITH"}


class NoticesError(Exception):
    """Lỗi làm script không thể sinh notices một cách đầy đủ."""


@dataclass
class Package:
    name: str
    version: str
    license: str
    repository: str
    license_file: str | None
    manifest_dir: Path


@dataclass
class LicenseFile:
    label: str
    origin: str  # "registry" hoặc "override"
    override_path: str | None
    group_id: str


@dataclass
class TextGroup:
    id: str
    text: str
    labels: set[str] = field(default_factory=set)


@dataclass
class CrateEntry:
    package: Package
    files: list[LicenseFile] = field(default_factory=list)


def normalize_text(raw: str) -> str:
    """Chuẩn hoá xuống dòng LF và bỏ khoảng trắng cuối dòng để gộp văn bản trùng nội dung."""
    text = raw.replace("\r\n", "\n").replace("\r", "\n")
    lines = [line.rstrip() for line in text.split("\n")]
    while lines and not lines[0]:
        lines.pop(0)
    while lines and not lines[-1]:
        lines.pop()
    return "\n".join(lines)


def read_license_text(path: Path) -> str:
    try:
        raw = path.read_bytes().decode("utf-8-sig")
    except UnicodeDecodeError as exc:
        raise NoticesError(f"Tệp giấy phép không phải UTF-8: {path}") from exc
    except OSError as exc:
        raise NoticesError(f"Không đọc được tệp giấy phép {path}: {exc}") from exc
    text = normalize_text(raw)
    if not text:
        raise NoticesError(f"Tệp giấy phép rỗng: {path}")
    return text


def spdx_tokens(expression: str) -> set[str]:
    return {
        token
        for token in re.split(r"[()\s]+", expression)
        if token and token not in SPDX_OPERATORS
    }


def run_cargo_metadata() -> dict:
    command = [
        "cargo",
        "metadata",
        "--locked",
        "--format-version",
        "1",
        "--filter-platform",
        TARGET,
    ]
    try:
        process = subprocess.run(
            command,
            cwd=ROOT,
            capture_output=True,
            text=True,
            encoding="utf-8",
            errors="replace",
            check=False,
        )
    except FileNotFoundError as exc:
        raise NoticesError("Không tìm thấy cargo trong PATH.") from exc
    if process.returncode != 0:
        raise NoticesError(
            "cargo metadata thất bại (cần Cargo.lock khớp Cargo.toml và registry khả dụng):\n"
            + (process.stderr.strip() or process.stdout.strip())
        )
    try:
        return json.loads(process.stdout)
    except json.JSONDecodeError as exc:
        raise NoticesError(f"cargo metadata trả về JSON không hợp lệ: {exc}") from exc


def load_runtime_packages() -> list[Package]:
    metadata = run_cargo_metadata()
    packages = {package["id"]: package for package in metadata["packages"]}
    members = set(metadata["workspace_members"])
    resolve = metadata.get("resolve") or {}
    nodes = {node["id"]: node for node in resolve.get("nodes", [])}

    apps = [pid for pid in members if packages[pid]["name"] == APP_PACKAGE]
    if len(apps) != 1:
        raise NoticesError(f"Không tìm thấy đúng một crate workspace {APP_PACKAGE}.")

    seen: set[str] = set()
    stack = [apps[0]]
    while stack:
        pid = stack.pop()
        if pid in seen:
            continue
        seen.add(pid)
        node = nodes.get(pid)
        if node is None:
            raise NoticesError(f"Thiếu node resolve cho {pid}; hãy chạy lại cargo metadata.")
        for dep in node.get("deps", []):
            dep_kinds = dep.get("dep_kinds", [])
            # kind = None là dependency thường; bỏ qua build/dev.
            if any(kind.get("kind") is None for kind in dep_kinds):
                stack.append(dep["pkg"])

    result: list[Package] = []
    for pid in seen:
        if pid in members:
            continue
        raw = packages[pid]
        source = raw.get("source") or ""
        if not source.startswith("registry+"):
            raise NoticesError(
                f"Dependency runtime {raw['name']} {raw['version']} không đến từ registry "
                f"({source or 'path'})."
            )
        manifest_path = Path(raw["manifest_path"])
        if not manifest_path.is_file():
            raise NoticesError(
                f"Không thấy manifest của {raw['name']} {raw['version']} tại {manifest_path}. "
                "Hãy chạy `cargo fetch --locked` để có nguồn registry."
            )
        license_expr = (raw.get("license") or "").strip()
        license_file = raw.get("license_file")
        if not license_expr and not license_file:
            raise NoticesError(
                f"{raw['name']} {raw['version']} thiếu cả metadata license và license-file."
            )
        result.append(
            Package(
                name=raw["name"],
                version=raw["version"],
                license=license_expr,
                repository=(raw.get("repository") or "").strip(),
                license_file=license_file,
                manifest_dir=manifest_path.parent,
            )
        )

    if not result:
        raise NoticesError("Không tìm thấy dependency bên thứ ba nào trong cây runtime.")
    return sorted(result, key=lambda p: (p.name.lower(), p.version, p.name))


def registry_license_files(package: Package) -> list[tuple[str, Path]]:
    root = package.manifest_dir
    if not root.is_dir():
        raise NoticesError(
            f"Không thấy thư mục nguồn của {package.name} {package.version} tại {root}. "
            "Hãy chạy `cargo fetch --locked`."
        )
    found: list[tuple[str, Path]] = []
    seen_paths: set[Path] = set()

    def add(label: str, path: Path) -> None:
        resolved = path.resolve()
        if resolved not in seen_paths:
            seen_paths.add(resolved)
            found.append((label, path))

    for entry in sorted(root.iterdir(), key=lambda p: p.name.lower()):
        if entry.is_file() and entry.name.upper().startswith(LICENSE_PREFIXES):
            add(entry.name, entry)

    if package.license_file:
        relative = Path(package.license_file)
        path = relative if relative.is_absolute() else root / relative
        if not path.is_file():
            raise NoticesError(
                f"{package.name} {package.version}: license_file "
                f"{package.license_file!r} không tồn tại trong package registry."
            )
        add(Path(package.license_file).as_posix(), path)

    found.sort(key=lambda item: (item[0].lower(), item[0]))
    return found


def fenced(text: str) -> str:
    runs = [len(match.group(0)) for match in re.finditer(r"`+", text)]
    fence = "`" * max(3, max(runs, default=0) + 1)
    return f"{fence}text\n{text}\n{fence}"


def markdown_cell(text: str) -> str:
    return text.replace("|", "\\|").replace("\r", " ").replace("\n", " ")


def render() -> str:
    packages = load_runtime_packages()

    groups_by_hash: dict[str, TextGroup] = {}
    groups: list[TextGroup] = []
    entries: list[CrateEntry] = []
    missing: list[str] = []

    def intern(text: str) -> TextGroup:
        digest = hashlib.sha256(text.encode("utf-8")).hexdigest()
        group = groups_by_hash.get(digest)
        if group is None:
            group = TextGroup(id=f"L{len(groups) + 1:03d}", text=text)
            groups_by_hash[digest] = group
            groups.append(group)
        return group

    for package in packages:
        entry = CrateEntry(package=package)
        registry_files = registry_license_files(package)
        if registry_files:
            for label, path in registry_files:
                text = read_license_text(path)
                group = intern(text)
                group.labels.add(label)
                entry.files.append(
                    LicenseFile(
                        label=label,
                        origin="registry",
                        override_path=None,
                        group_id=group.id,
                    )
                )
        else:
            override = ACCESSKIT_OVERRIDES.get(package.name)
            if not override:
                missing.append(
                    f"{package.name} {package.version} "
                    f"(license={package.license or 'khong ro'})"
                )
                entries.append(entry)
                continue
            declared = spdx_tokens(package.license)
            for label, relative_path, token in override:
                if token not in declared:
                    raise NoticesError(
                        f"{package.name} {package.version} khai báo license "
                        f"`{package.license}`, không có token `{token}` cần cho override "
                        f"{relative_path}."
                    )
                path = ROOT / relative_path
                if not path.is_file():
                    raise NoticesError(f"Thiếu tệp override giấy phép: {relative_path}.")
                text = read_license_text(path)
                group = intern(text)
                group.labels.add(label)
                entry.files.append(
                    LicenseFile(
                        label=label,
                        origin="override",
                        override_path=relative_path,
                        group_id=group.id,
                    )
                )
        entries.append(entry)

    if missing:
        raise NoticesError(
            "Các crate runtime sau không có văn bản giấy phép trong package registry và "
            "không có override hợp lệ:\n  - " + "\n  - ".join(missing)
        )

    # CPUI/Winc: third_party/cpui/LICENSE + NOTICE là bản chuẩn được đóng gói; phải khớp
    # nội dung tệp tương ứng trong các package cpui* mà cây runtime đang dùng.
    for path in (CPUI_LICENSE, CPUI_NOTICE):
        if not path.is_file():
            raise NoticesError(
                f"Thiếu tệp CPUI bắt buộc: {path.relative_to(ROOT).as_posix()}."
            )
    cpui_canonical = {
        "LICENSE": read_license_text(CPUI_LICENSE),
        "NOTICE": read_license_text(CPUI_NOTICE),
    }
    cpui_entries = [
        entry
        for entry in entries
        if entry.package.name == "cpui" or entry.package.name.startswith("cpui-")
    ]
    if not cpui_entries:
        raise NoticesError(
            "Không thấy crate CPUI (cpui/cpui-*) trong cây dependency runtime của uvi-app."
        )
    cpui_groups: dict[str, TextGroup] = {}
    for name, text in cpui_canonical.items():
        digest = hashlib.sha256(text.encode("utf-8")).hexdigest()
        group = groups_by_hash.get(digest)
        if group is None:
            raise NoticesError(
                f"Văn bản third_party/cpui/{name} không khớp tệp {name} của bất kỳ crate "
                "CPUI nào trong package registry; đồng bộ lại third_party/cpui trước khi "
                "sinh notices."
            )
        cpui_groups[name] = group
    for entry in cpui_entries:
        registry_by_name = {
            item.label.upper(): item
            for item in entry.files
            if item.origin == "registry"
        }
        for name, group in cpui_groups.items():
            item = registry_by_name.get(name)
            if item is None or item.group_id != group.id:
                raise NoticesError(
                    f"{entry.package.name} {entry.package.version}: tệp {name} khác "
                    f"`third_party/cpui/{name}`. Đồng bộ lại third_party/cpui từ package "
                    "registry trước khi sinh notices."
                )
    cpui_printed = {cpui_groups["LICENSE"].id, cpui_groups["NOTICE"].id}
    appendix_groups = [group for group in groups if group.id not in cpui_printed]

    total_crates = len(entries)
    total_groups = len(groups)
    appendix_count = len(appendix_groups)

    def group_ref(group_id: str) -> str:
        return f"{group_id} (Mục 2)" if group_id in cpui_printed else group_id

    # Mục 1 — phạm vi.
    intro_lines = [
        "# Giấy phép và thông báo bên thứ ba của uvi",
        "",
        "> Tệp này được sinh tự động bởi `scripts/generate-third-party-notices.py`. "
        "Không sửa tay; hãy sửa script hoặc các tệp nguồn giấy phép rồi chạy lại.",
        "",
        "## 1. Phạm vi và cách sinh",
        "",
        "Tệp này được đóng gói kèm `uvi.exe` (ZIP portable) và liệt kê giấy phép, thông báo "
        "bản quyền của các thư viện Rust bên thứ ba thực sự được link vào `uvi.exe` trên "
        "Windows x64 (`x86_64-pc-windows-msvc`).",
        "",
        "- Mã nguồn `uvi` theo giấy phép **MITNC-1.0 (MIT + NO CLAUDE)**, xem `LICENSE` ở "
        "thư mục gốc. MITNC-1.0 chỉ áp cho mã `uvi`, không áp cho CPUI/Winc hay dependency "
        "bên thứ ba; `LICENSE` gốc không nằm trong phạm vi tệp này.",
        "- Phạm vi: dependency thường (normal) của crate `uvi-app` và toàn bộ dependency "
        "thường của chúng, giới hạn cho target Windows x64; loại crate workspace, dependency "
        "`build`/`dev` và target khác. Nguồn: `cargo metadata --locked --format-version 1 "
        "--filter-platform x86_64-pc-windows-msvc`.",
        "- Với mỗi crate: tên, version, metadata giấy phép, repository và các tệp giấy "
        "phép/thông báo (`LICENSE*`, `LICENCE*`, `COPYING*`, `NOTICE*`, `UNLICENSE*`, "
        "`COPYRIGHT*`) lấy từ thư mục nguồn registry. Văn bản trùng nội dung sau khi chuẩn hoá "
        "xuống dòng và khoảng trắng cuối dòng chỉ in một lần; mỗi crate ánh xạ tới mã nhóm `Lxxx`.",
        f"- Kết quả hiện tại: **{total_crates} crate** bên thứ ba; **{total_groups} nhóm "
        f"văn bản** (2 nhóm CPUI/Winc in ở Mục 2, {appendix_count} nhóm còn lại in ở Mục 5).",
    ]
    intro_section = "\n".join(intro_lines)

    # Mục 2 — CPUI/Winc.
    cpui_versions = ", ".join(
        f"`{entry.package.name}` {entry.package.version}" for entry in cpui_entries
    )
    cpui_blocks = [
        "\n".join(
            [
                "## 2. CPUI / Winc — Apache-2.0",
                "",
                f"`uvi` dùng CPUI qua các crate {cpui_versions} (dependency thường của "
                "`uvi-settings`) theo giấy phép Apache License 2.0. Lớp render "
                "(`crates/cpui-render`) có nguồn gốc từ Winc (https://github.com/DEEIX-AI/Winc), "
                "được ghi công trong `NOTICE`. Bản sao chuẩn của `LICENSE` và `NOTICE` nằm tại "
                "`third_party/cpui/` và được đóng gói cùng ZIP phát hành; nội dung dưới đây "
                "lấy nguyên văn từ hai tệp đó.",
            ]
        )
    ]
    for name in ("LICENSE", "NOTICE"):
        group = cpui_groups[name]
        note = " (Apache-2.0)" if name == "LICENSE" else ""
        cpui_blocks.append(
            f"### {group.id} — `third_party/cpui/{name}`{note}\n\n{fenced(group.text)}"
        )
    cpui_section = "\n\n".join(cpui_blocks)

    # Mục 3 — AccessKit override.
    override_entries = [
        entry
        for entry in entries
        if any(item.origin == "override" for item in entry.files)
    ]
    if override_entries:
        override_rows = []
        for entry in override_entries:
            refs = ", ".join(
                f"`{item.label}` → {item.group_id}" for item in entry.files
            )
            override_rows.append(
                f"- `{entry.package.name}` {entry.package.version} "
                f"(`{entry.package.license}`): {refs}"
            )
        override_section = "\n".join(
            [
                "## 3. AccessKit — văn bản giấy phép bổ sung (override)",
                "",
                "Các crate AccessKit dưới đây không có tệp `LICENSE*` trong tarball crates.io, "
                "dù metadata khai báo giấy phép. Script dùng bản chính thức từ repo "
                f"{ACCESSKIT_REPO} tại commit `{ACCESSKIT_COMMIT}` (commit của các tag "
                + ", ".join(f"`{tag}`" for tag in ACCESSKIT_TAGS)
                + "), lưu nguyên văn tại `third_party/accesskit/LICENSE-APACHE` và "
                "`third_party/accesskit/LICENSE-MIT`. Override chỉ được dùng khi crate không "
                "có tệp giấy phép trong registry, và script kiểm tra token giấy phép của "
                "override có trong metadata `license` của crate.",
                "",
                *override_rows,
                "",
                "Toàn văn các văn bản này nằm ở Mục 5 theo mã nhóm tương ứng.",
            ]
        )
    else:
        override_section = "\n".join(
            [
                "## 3. AccessKit — văn bản giấy phép bổ sung (override)",
                "",
                "Không có override nào được dùng: mọi crate runtime đều có tệp giấy phép "
                "trong package registry.",
            ]
        )

    # Mục 4 — bảng crate.
    table_lines = [
        "## 4. Danh sách crate bên thứ ba",
        "",
        "| Crate | Version | License (metadata) | Repository | Tệp giấy phép → văn bản |",
        "|---|---|---|---|---|",
    ]
    for entry in entries:
        package = entry.package
        refs = []
        for item in entry.files:
            suffix = " (override)" if item.origin == "override" else ""
            refs.append(f"`{item.label}`{suffix} → {group_ref(item.group_id)}")
        license_cell = f"`{package.license}`" if package.license else "—"
        repository_cell = package.repository or "—"
        table_lines.append(
            f"| `{package.name}` | {package.version} | "
            f"{markdown_cell(license_cell)} | {markdown_cell(repository_cell)} | "
            f"{markdown_cell('; '.join(refs))} |"
        )
    table_section = "\n".join(table_lines)

    # Mục 5 — toàn văn các nhóm văn bản còn lại.
    appendix_blocks = [
        "\n".join(
            [
                "## 5. Toàn văn các văn bản giấy phép",
                "",
                "Mỗi nhóm dưới đây là toàn văn một văn bản giấy phép/thông báo (đã chuẩn hoá "
                "xuống dòng LF và bỏ khoảng trắng cuối dòng, không đổi nội dung). Tên tệp gặp "
                "trong các package registry được liệt kê dưới tiêu đề nhóm; ánh xạ crate → tệp "
                "→ mã nhóm nằm ở Mục 4.",
            ]
        )
    ]
    for group in appendix_groups:
        labels = ", ".join(
            f"`{label}`" for label in sorted(group.labels, key=lambda s: (s.lower(), s))
        )
        appendix_blocks.append(
            f"### {group.id}\n\nTệp (cùng nội dung): {labels}\n\n{fenced(group.text)}"
        )
    appendix_section = "\n\n".join(appendix_blocks)

    return (
        "\n\n".join(
            [intro_section, cpui_section, override_section, table_section, appendix_section]
        ).rstrip("\n")
        + "\n"
    )


def configure_stdio() -> None:
    for stream in (sys.stdout, sys.stderr):
        reconfigure = getattr(stream, "reconfigure", None)
        if reconfigure is not None:
            try:
                reconfigure(encoding="utf-8", errors="replace")
            except (AttributeError, ValueError, OSError):
                pass


def main() -> int:
    configure_stdio()
    parser = argparse.ArgumentParser(
        description="Sinh THIRD_PARTY_NOTICES.md từ cây dependency runtime Windows thực tế của uvi-app."
    )
    parser.add_argument(
        "--check",
        action="store_true",
        help="Chỉ kiểm tra THIRD_PARTY_NOTICES.md đã có khớp bản sinh lại; không ghi tệp.",
    )
    args = parser.parse_args()

    try:
        content = render()
    except NoticesError as exc:
        print(f"LỖI: {exc}", file=sys.stderr)
        return 1
    encoded = content.encode("utf-8")

    relative_output = OUTPUT.relative_to(ROOT).as_posix()
    if args.check:
        if not OUTPUT.is_file():
            print(
                f"LỖI: chưa có {relative_output}; hãy chạy "
                "`python scripts/generate-third-party-notices.py`.",
                file=sys.stderr,
            )
            return 1
        try:
            current = OUTPUT.read_bytes().decode("utf-8")
        except UnicodeDecodeError as exc:
            print(
                f"LỖI: {relative_output} không phải UTF-8 hợp lệ: {exc}",
                file=sys.stderr,
            )
            return 1
        # Git trên Windows có thể checkout CRLF; so sánh sau khi chuẩn hoá xuống dòng.
        current = current.replace("\r\n", "\n").replace("\r", "\n")
        if current != content:
            print(
                "LỖI: THIRD_PARTY_NOTICES.md không khớp bản sinh lại. Hãy chạy "
                "`python scripts/generate-third-party-notices.py` rồi kiểm tra diff.",
                file=sys.stderr,
            )
            return 1
        print(f"OK: {relative_output} khớp bản sinh lại.")
        return 0

    OUTPUT.write_bytes(encoded)
    print(f"Đã ghi {relative_output}.")
    return 0


if __name__ == "__main__":
    sys.exit(main())
